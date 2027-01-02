// app.rs ---------------------------------------------------------------------------------------------------------
use eframe::egui::{Context, Event, Key, PointerButton};
use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use crate::{
    browser::{Browser, Travel},
    files::{self, Change, Clipboard, Entry},
    history::{History, Item, Kind},
    ui::{View, places},
};

// Shared desktop application state, background file loading and command coordination.

/// Modal action waiting for user confirmation in the desktop UI.
pub enum Dialog {
    Create,
    Rename(PathBuf),
    Move(Vec<PathBuf>),
    Trash(Vec<PathBuf>),
}

/// Completed background folder read waiting to be applied on the UI thread.
struct Load {
    folder: PathBuf,
    archive: Option<PathBuf>,
    travel: Travel,
    entries: io::Result<Vec<Entry>>,
    selection: Option<io::Result<Vec<PathBuf>>>,
}

/// Shared desktop application state owning browser, tree, editor, preview and dialog state.
pub struct Explorer {
    pub classic: bool,
    pub icon_theme: crate::ui::IconTheme,
    pub editor: Option<crate::editor::Editor>,
    pub browser: Browser,
    pub places: Vec<(&'static str, String, PathBuf)>,
    _view: View,
    _drive_view: View,
    _compact: bool,
    _extensions: bool,
    _click_preview: bool,
    _icons_only: bool,
    _recents: History,
    _archive: Option<PathBuf>,
    _reopen: Option<Item>,
    pub columns: usize,
    pub tree: crate::tree::FolderTree,
    pub quick_access: bool,
    _preview_path: Option<PathBuf>,
    pub preview: crate::preview::Preview,
    pub clipboard: Option<Clipboard>,
    pub address: Option<String>,
    pub focus_address: bool,
    pub focus_search: bool,
    pub dialog: Option<Dialog>,
    pub input: String,
    pub focus_name: bool,
    pub error: Option<String>,
    pub status: &'static str,
    pending: Option<Receiver<Load>>,
}

impl Explorer {
    pub fn new(ctx: &Context, folder: PathBuf) -> Self {
        let mut browser = Browser::new(folder);
        browser.set_show_hidden(crate::platform::browse_flag("hidden"));
        let mut app = Self {
            classic: crate::platform::classic(),
            icon_theme: crate::ui::IconTheme::from_id(&crate::platform::icon_theme()),
            editor: None,
            browser,
            places: places(),
            _view: View::from_name(&crate::platform::preference("view")).unwrap_or_default(),
            _drive_view: View::from_name(&crate::platform::preference("drive-view"))
                .unwrap_or(View::Tiles),
            _compact: crate::platform::browse_flag("compact"),
            _extensions: crate::platform::browse_flag("extensions"),
            _click_preview: crate::platform::browse_flag("click-preview"),
            _icons_only: crate::platform::browse_flag("icons-only"),
            _recents: History::default(),
            _archive: None,
            _reopen: None,
            columns: 1,
            tree: Default::default(),
            quick_access: crate::platform::quick_access(),
            _preview_path: None,
            preview: Default::default(),
            clipboard: None,
            address: None,
            focus_address: false,
            focus_search: false,
            dialog: None,
            input: String::new(),
            focus_name: false,
            error: None,
            status: "",
            pending: None,
        };
        app.load(ctx, app.browser.folder().to_owned(), Travel::Visit, None);
        app
    }

    // Only the desktop entry point reads the user's history. Tests start with empty lists.
    pub fn load_history(&mut self) {
        if let Some(path) = crate::platform::preference_path("history") {
            match History::Load(&path) {
                Ok(history) => self._recents = history,
                Err(err) => self.error = Some(format!("Cannot read history. {err}")),
            }
        }
    }

    pub fn recents(&mut self) -> &mut History {
        &mut self._recents
    }

    pub fn dialog_input(&mut self) -> (&mut String, &mut History) {
        (&mut self.input, &mut self._recents)
    }

    pub fn remember_filter(&mut self) {
        self._recents.Remember(Kind::Filter, self.browser.query());
    }

    // Lend the editor the same lists used by the browser, including folder searches.
    pub fn editor_with_history(&mut self) -> Option<(&mut crate::editor::Editor, &mut History)> {
        Some((self.editor.as_mut()?, &mut self._recents))
    }

    // Reopen internal files through the normal folder loader and unsaved-edit guard.
    pub fn open_recent(&mut self, ctx: &Context, item: Item) {
        let path = Path::new(&item.value);
        if self.busy() || self.viewing() == Some(path) {
            return;
        }
        if item.kind == Kind::Archive {
            self.visit(ctx, path.to_owned());
        } else if item.kind == Kind::External {
            self.open_external(path);
        } else if let Some(parent) = path.parent() {
            self.visit(ctx, parent.to_owned());
            if self.busy() {
                self._reopen = Some(item);
            }
        }
    }

    // Record an external open only when the system accepted the launch.
    pub fn open_external(&mut self, path: &Path) {
        if !path.is_file() {
            self.error = Some(format!("File unavailable. {}", path.display()));
        } else if let Err(e) = open::that_detached(path) {
            self.error = Some(format!("Cannot open {}. {e}", path.display()));
        } else {
            self._recents.Visit(Kind::External, path);
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn archive(&self) -> Option<&Path> {
        self._archive.as_deref()
    }

    pub fn writable_folder(&self) -> bool {
        !self.browser.is_pc() && self.archive().is_none()
    }

    pub fn view(&self) -> View {
        if self.browser.is_pc() {
            self._drive_view
        } else {
            self._view
        }
    }

    pub fn set_view(&mut self, view: View) {
        if self.browser.is_pc() {
            self._drive_view = view;
        } else {
            self._view = view;
        }
        self.browser.reveal_cursor_or_start();
    }

    pub fn compact(&self) -> bool {
        self._compact
    }

    pub fn set_compact(&mut self, compact: bool) {
        self._compact = compact;
        self.browser.reveal_cursor_or_start();
    }

    pub fn extensions(&self) -> bool {
        self._extensions
    }

    pub fn set_extensions(&mut self, show: bool) {
        self._extensions = show;
    }

    pub fn click_preview(&self) -> bool {
        self._click_preview
    }

    pub fn set_click_preview(&mut self, enabled: bool) {
        self._click_preview = enabled;
    }

    pub fn icons_only(&self) -> bool {
        self._icons_only
    }

    pub fn set_icons_only(&mut self, enabled: bool) {
        self._icons_only = enabled;
    }

    // Compare choices across a frame without saving defaults just because the user navigated.
    fn browse_preferences(&self) -> [(&'static str, &'static str); 7] {
        let flag = |enabled| if enabled { "on" } else { "off" };
        [
            ("view", self._view.name()),
            ("drive-view", self._drive_view.name()),
            ("compact", flag(self.compact())),
            ("extensions", flag(self.extensions())),
            ("hidden", flag(self.browser.show_hidden())),
            ("click-preview", flag(self.click_preview())),
            ("icons-only", flag(self.icons_only())),
        ]
    }

    fn load(&mut self, ctx: &Context, folder: PathBuf, travel: Travel, change: Option<Change>) {
        if self.busy() {
            return;
        }
        self.address = None;
        self.error = None;
        self.status = match change {
            Some(Change::Paste(_)) => "Transferring items…",
            Some(Change::Trash(_)) => "Moving to trash…",
            Some(_) => "Updating folder…",
            None => "Loading…",
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let archive = crate::archive::Root(&folder).map(PathBuf::from);
            let selection = change
                .filter(|_| archive.is_none())
                .map(|change| change.apply(&folder));
            let entries = match &archive {
                Some(root) => crate::archive::List(root, &folder),
                None => files::list(&folder),
            };
            let _ = tx.send(Load {
                folder,
                archive,
                travel,
                entries,
                selection,
            });
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        let result = rx.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        self.pending = None;
        let reopen = self._reopen.take();
        self.status = "";
        match result {
            Ok(load) => {
                match load.entries {
                    Ok(entries) => {
                        if let Err(message) = self.browser.loaded(load.folder, load.travel, entries)
                        {
                            self.error = Some(message.into());
                            return;
                        }
                        self._archive = load.archive;
                        if self._preview_path.is_none() {
                            self.preview.invalidate();
                        }
                        self.tree
                            .loaded(&self.browser, load.travel == Travel::Refresh);
                        if let Some(Ok(paths)) = &load.selection {
                            self.browser.restore(paths.iter());
                        }
                        if load.travel != Travel::Refresh {
                            if let Some(root) = &self._archive {
                                self._recents.Visit(Kind::Archive, root);
                            }
                            if self.archive() != Some(self.browser.folder()) {
                                self._recents.Visit(Kind::Folder, self.browser.folder());
                            }
                        }
                        if let Some(item) = reopen {
                            let path = Path::new(&item.value);
                            if let Some(index) = self
                                .browser
                                .entries()
                                .iter()
                                .position(|e| !e.folder && e.path == path)
                            {
                                self.view_entry(index, item.kind == Kind::File);
                            } else {
                                self.error = Some(format!("File unavailable. {}", item.value));
                            }
                        }
                    }
                    Err(e) => {
                        self.error = Some(format!("Cannot read {}. {e}", load.folder.display()))
                    }
                }
                if let Some(Err(e)) = load.selection {
                    self.error = Some(e.to_string());
                }
            }
            Err(_) => self.error = Some("The file operation was interrupted.".into()),
        }
    }

    pub fn visit(&mut self, ctx: &Context, path: PathBuf) {
        if self.editor.as_mut().is_some_and(|e| !e.can_leave()) {
            return;
        }
        self.editor = None;
        self.close_preview();
        if path == self.browser.folder() {
            self.browser.reveal_cursor();
            self.refresh(ctx);
        } else {
            self.load(ctx, path, Travel::Visit, None);
        }
    }

    pub fn refresh(&mut self, ctx: &Context) {
        self.load(
            ctx,
            self.browser.folder().to_path_buf(),
            Travel::Refresh,
            None,
        );
    }

    pub fn follow_document(&mut self, ctx: &Context, path: &Path) {
        if let Some(parent) = path.parent() {
            self.load(ctx, parent.to_owned(), Travel::Visit, None);
        }
    }

    pub fn history(&mut self, ctx: &Context, back: bool) {
        let (stack, travel) = if back {
            (self.browser.back(), Travel::Back)
        } else {
            (self.browser.forward(), Travel::Forward)
        };
        if let Some(path) = stack.last() {
            self.load(ctx, path.clone(), travel, None);
        }
    }

    pub fn up(&mut self, ctx: &Context) {
        if let Some(p) = self.browser.parent() {
            self.visit(ctx, p);
        }
    }

    pub fn edit_address(&mut self) {
        self.address = Some(self.browser.folder().to_string_lossy().into_owned());
        self.focus_address = true;
    }

    pub fn submit_address(&mut self, ctx: &Context, address: &str) {
        self._recents.Remember(Kind::Address, address);
        let path = Path::new(address);
        let target = if let Ok(tail) = path.strip_prefix("~")
            && let Some(home) = dirs::home_dir()
        {
            home.join(tail)
        } else {
            self.browser.folder().join(path)
        };
        match std::path::absolute(target) {
            Ok(path) => self.visit(ctx, path),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub fn preview_path(&self) -> Option<&Path> {
        self._preview_path.as_deref()
    }

    // Drop the requested path and its decoded contents together.
    pub fn close_preview(&mut self) {
        self._preview_path = None;
        self.preview.invalidate();
    }

    pub fn viewing(&self) -> Option<&Path> {
        self.preview_path()
            .or_else(|| self.editor.as_ref()?.document_path())
    }

    // Space and the preview sidebar can also browse a ZIP from disk.
    pub fn view_file(&mut self, ctx: &Context, index: usize) {
        let path = &self.browser.entries()[index].path;
        if self.archive().is_none() && crate::archive::Supported(path) {
            self.visit(ctx, path.clone());
        } else {
            self.view_entry(index, false);
        }
    }

    // Remember when a text file was explicitly opened with the editor, even for an image suffix.
    fn view_entry(&mut self, index: usize, force_text: bool) {
        let file = &self.browser.entries()[index];
        if file.folder || self.viewing() == Some(&file.path) {
            return;
        }
        if self.editor.as_mut().is_some_and(|e| !e.can_leave()) {
            return;
        }
        if self.archive().is_some() || !force_text && crate::preview::supported(file) {
            // Keep the search session available when browsing through images.
            if let Some(editor) = &mut self.editor {
                editor.clear_document();
            }
            self._preview_path = Some(file.path.clone());
        } else {
            let result = match &mut self.editor {
                Some(editor) => editor.open_document(&file.path, 0),
                None => {
                    crate::editor::Editor::open(&file.path).map(|editor| self.editor = Some(editor))
                }
            };
            if let Err(e) = result {
                let message = format!("Cannot preview {}. {e}", file.name);
                if self._preview_path.is_some() {
                    self.preview.report_error(message);
                } else if let Some(editor) = &mut self.editor {
                    editor.report_error(message);
                } else {
                    self.error = Some(message);
                }
                return;
            }
            self._recents.Visit(Kind::File, &file.path);
            self.close_preview();
        }
        self.error = None;
        self.browser.select_entry(index);
    }

    pub fn view_selected(&mut self, ctx: &Context) {
        if self.browser.selected_count() == 1
            && let Some(pos) = self.browser.first_selected()
        {
            self.view_file(ctx, self.browser.visible_entry_index(pos));
        }
    }

    // Treat ZIP files like folders for both click modes.
    pub fn browsable(&self, pos: usize) -> bool {
        let entry = self.browser.entry(pos);
        entry.folder || self.archive().is_none() && crate::archive::Supported(&entry.path)
    }

    pub fn open(&mut self, ctx: &Context, pos: usize) {
        let entry = self.browser.entry(pos);
        if self.browsable(pos) {
            self.visit(ctx, entry.path.clone());
        } else if self.archive().is_some() {
            self.view_file(ctx, self.browser.visible_entry_index(pos));
        } else {
            self.open_external(&entry.path.clone());
        }
    }

    pub fn change(&mut self, ctx: &Context, change: Change) {
        if !self.writable_folder() {
            return;
        }
        self.load(
            ctx,
            self.browser.folder().to_path_buf(),
            Travel::Refresh,
            Some(change),
        );
    }

    pub fn copy(&mut self, ctx: &Context, cut: bool) {
        if !self.writable_folder() {
            return;
        }
        if !self.browser.has_selection() {
            return;
        }
        let paths = self.browser.selection();
        ctx.copy_text(clipboard_text(&paths));
        self.clipboard = Some(Clipboard { paths, cut });
    }

    pub fn paste(&mut self, ctx: &Context) {
        if !self.writable_folder() {
            return;
        }
        if let Some(clipboard) = self.clipboard.clone() {
            if clipboard.cut {
                self.clipboard = None;
            }
            self.change(ctx, Change::Paste(clipboard));
        }
    }

    pub fn prompt(&mut self, dialog: Dialog) {
        if !self.writable_folder() {
            return;
        }
        self.input = match &dialog {
            Dialog::Move(_) => self.browser.folder().display().to_string(),
            Dialog::Rename(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            Dialog::Create => "New folder".into(),
            Dialog::Trash(_) => String::new(),
        };
        self.focus_name = true;
        self.dialog = Some(dialog);
    }

    pub fn rename(&mut self) {
        if self.browser.selected_count() == 1 {
            self.prompt(Dialog::Rename(self.browser.selection().remove(0)));
        }
    }

    pub fn trash(&mut self) {
        if self.browser.has_selection() {
            self.prompt(Dialog::Trash(self.browser.selection()));
        }
    }

    pub fn move_to(&mut self) {
        if self.browser.has_selection() {
            self.prompt(Dialog::Move(self.browser.selection()));
        }
    }

    pub fn copy_path(&mut self, ctx: &Context) {
        if self.browser.is_pc() && !self.browser.has_selection() {
            return;
        }
        let mut paths = self.browser.selection();
        if paths.is_empty() {
            paths.push(self.browser.folder().to_path_buf());
        }
        ctx.copy_text(clipboard_text(&paths));
        self.clipboard = None;
    }

    pub fn terminal(&mut self, path: &Path) {
        if self.archive().is_some() {
            return;
        }
        if let Err(e) = crate::platform::terminal(path) {
            self.error = Some(e.to_string());
        }
    }

    pub fn terminal_here(&mut self) {
        let target = self
            .browser
            .first_selected()
            .filter(|_| self.browser.selected_count() == 1)
            .map(|i| self.browser.entry(i))
            .filter(|entry| entry.folder)
            .map_or_else(
                || self.browser.folder().to_path_buf(),
                |entry| entry.path.clone(),
            );
        self.terminal(&target);
    }

    pub fn edit(&mut self) {
        if self.archive().is_some() {
            return;
        }
        if self.browser.selected_count() == 1
            && let Some(pos) = self.browser.first_selected()
        {
            let entry = self.browser.entry(pos);
            if crate::preview::supported(entry) {
                self._preview_path = Some(entry.path.clone());
                self.error = None;
                return;
            }
            let path = entry.path.clone();
            match crate::editor::Editor::open(&path) {
                Ok(editor) => {
                    self._recents.Visit(Kind::File, &path);
                    self.editor = Some(editor);
                }
                Err(e) => self.error = Some(format!("Cannot edit {}. {e}", path.display())),
            }
        }
    }

    pub fn find_in_files(&mut self) {
        if self.archive().is_some() || self.browser.is_pc() && self.browser.selected_count() != 1 {
            return;
        }
        let path = if self.browser.selected_count() == 1 {
            let item = self.browser.entry(self.browser.first_selected().unwrap());
            if !item.folder {
                self.edit();
                if let Some(editor) = &mut self.editor {
                    editor.focus_find();
                }
                return;
            }
            item.path.clone()
        } else {
            self.browser.folder().to_path_buf()
        };
        self.editor = Some(crate::editor::Editor::folder(path));
    }

    pub fn shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() || self.busy() {
            return;
        }
        let editing = ctx.memory(|m| {
            m.has_focus(eframe::egui::Id::new("search"))
                || m.has_focus(eframe::egui::Id::new("path"))
        });
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            if self.busy() || self.dialog.is_some() || self.viewing().is_some() {
                break;
            }
            match event {
                Event::PointerButton {
                    button: button @ (PointerButton::Extra1 | PointerButton::Extra2),
                    pressed: true,
                    ..
                } => {
                    self.history(ctx, button == PointerButton::Extra1);
                }
                Event::Copy if !editing && ctx.input(|i| i.modifiers.shift) => self.copy_path(ctx),
                Event::Copy | Event::Cut if !editing => self.copy(ctx, matches!(event, Event::Cut)),
                Event::Paste(text) if !editing => {
                    if self
                        .clipboard
                        .as_ref()
                        .is_some_and(|c| clipboard_text(&c.paths).replace("\r\n", "\n") == text)
                    {
                        self.paste(ctx);
                    }
                }
                Event::Key {
                    key,
                    modifiers: m,
                    pressed: true,
                    repeat,
                    ..
                } => {
                    if (m.command && key == Key::L) || (m.alt && key == Key::D) {
                        self.edit_address();
                        continue;
                    }
                    if m.command && (key == Key::F && m.shift || key == Key::H) {
                        self.find_in_files();
                        break;
                    }
                    if m.command && key == Key::F {
                        self.focus_search = true;
                        continue;
                    }
                    if editing {
                        continue;
                    }
                    if repeat
                        && !matches!(
                            key,
                            Key::ArrowDown | Key::ArrowUp | Key::ArrowLeft | Key::ArrowRight
                        )
                    {
                        continue;
                    }
                    let step = self.columns as isize;
                    match key {
                        Key::F5 => self.refresh(ctx),
                        Key::F4 => self.edit(),
                        Key::M if m.command => self.move_to(),
                        Key::ArrowLeft if m.alt => self.history(ctx, true),
                        Key::ArrowRight if m.alt => self.history(ctx, false),
                        Key::Backspace => self.up(ctx),
                        Key::ArrowUp if m.alt => self.up(ctx),
                        Key::ArrowUp => self.browser.step(-step, m.shift),
                        Key::ArrowDown => self.browser.step(step, m.shift),
                        Key::ArrowLeft if self.columns > 1 => self.browser.step(-1, m.shift),
                        Key::ArrowRight if self.columns > 1 => self.browser.step(1, m.shift),
                        Key::Space if m.is_none() => self.view_selected(ctx),
                        Key::Enter
                            if m.alt
                                && self.browser.selected_count() == 1
                                && self.archive().is_none() =>
                        {
                            let pos = self.browser.first_selected().unwrap();
                            let entry = self.browser.entry(pos);
                            if !entry.folder && crate::archive::Supported(&entry.path) {
                                self.open_external(&entry.path.clone());
                            }
                        }
                        Key::Enter if self.browser.selected_count() == 1 => {
                            self.open(ctx, self.browser.first_selected().unwrap())
                        }
                        Key::A if m.command => self.browser.select_all(),
                        Key::N if m.command && m.shift => self.prompt(Dialog::Create),
                        Key::F2 => self.rename(),
                        Key::Delete => self.trash(),
                        Key::Escape => {
                            if self.browser.query().is_empty() {
                                self.browser.clear();
                            } else {
                                self.browser.clear_query();
                                self.browser.filter();
                            }
                            self.error = None;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
}

fn clipboard_text(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\n")
}

impl eframe::App for Explorer {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let previous = self.browse_preferences();
        self.draw(ctx);
        if self._recents.TakeChanges() {
            let saved = crate::platform::preference_path("history")
                .ok_or_else(|| io::Error::other("Settings folder unavailable"))
                .and_then(|path| self._recents.Save(&path));
            if let Err(err) = saved {
                self.error = Some(format!("Cannot save history. {err}"));
            }
        }
        // Only explicit changes override Explorer's defaults on future launches.
        for ((_, before), (key, after)) in previous.into_iter().zip(self.browse_preferences()) {
            if before != after
                && let Err(err) = crate::platform::save_preference(key, after)
            {
                self.error = Some(err.to_string());
            }
        }
    }
}

//-------------------------------------------------------------------------------------------------
