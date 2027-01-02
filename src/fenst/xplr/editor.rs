// editor.rs ------------------------------------------------------------------------------------------------------
mod syntax;

use crate::history::{History, Kind};
use crate::search::{self, PreviewRow, Query, Results};
use crate::ui::style::{BLUE, BORDER, MUTED, WHITE};
use eframe::egui::*;
use egui_phosphor::regular as ic;
use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};
use syntax::{Language, Syntax};

// Built-in text editor pane with find, replace and folder-wide replacement workflows.

/// Archive text owns only its contents and syntax layout, with no writable document or save path.
pub(super) struct ReadOnlyText {
    _text: String,
    _syntax: Syntax,
    _find: String,
    _matches: usize,
    _current: usize,
    _copied: bool,
}

impl ReadOnlyText {
    pub(super) fn new(path: &Path, text: String) -> Self {
        Self {
            _text: text,
            _syntax: Syntax::New(path),
            _find: String::new(),
            _matches: 0,
            _current: 0,
            _copied: false,
        }
    }

    // Recompute simple case-insensitive match count for the read-only find bar.
    fn update_matches(&mut self) {
        if self._find.is_empty() {
            self._matches = 0;
            self._current = 0;
            return;
        }
        let needle = self._find.to_lowercase();
        let haystack = self._text.to_lowercase();
        self._matches = haystack.matches(&needle).count();
        if self._matches == 0 || self._current >= self._matches {
            self._current = 0;
        }
    }

    // A borrowed str allows selection and copying without accepting edits.
    pub(super) fn show(&mut self, ui: &mut Ui, path: &Path) {
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("Read-only · {} bytes", self._text.len()));
            ui.separator();
            let copy_label = if self._copied { "Copied" } else { "Copy all" };
            if ui.button(format!("{}  {copy_label}", ic::COPY)).clicked() {
                ui.ctx().copy_text(self._text.clone());
                self._copied = true;
            }
            ui.separator();
            let edit = ui.add(
                TextEdit::singleline(&mut self._find)
                    .hint_text("Find…")
                    .desired_width(140.),
            );
            if edit.changed() {
                self._current = 0;
                self.update_matches();
            }
            if !self._find.is_empty() {
                let status = if self._matches == 0 {
                    "0 matches".to_string()
                } else {
                    format!("{} of {}", self._current + 1, self._matches)
                };
                ui.weak(status);
                if self._matches > 1 {
                    if ui.small_button(ic::CARET_UP).clicked() {
                        self._current = (self._current + self._matches - 1) % self._matches;
                    }
                    if ui.small_button(ic::CARET_DOWN).clicked() {
                        self._current = (self._current + 1) % self._matches;
                    }
                }
            }
        });
        ui.separator();
        ScrollArea::both().id_salt(path).show(ui, |ui| {
            let mut layout = |ui: &Ui, buffer: &dyn TextBuffer, width: f32| {
                let job = self._syntax.Layout(buffer.as_str(), width);
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            ui.add(
                TextEdit::multiline(&mut self._text.as_str())
                    .id_salt(path)
                    .code_editor()
                    .frame(false)
                    .layouter(&mut layout)
                    .desired_width(f32::INFINITY),
            );
        });
    }
}

/// Open text buffer, its original disk contents and current match positions.
struct Document {
    _path: PathBuf,
    _original: String,
    _text: String,
    _syntax: Syntax,
    _pattern: Option<regex::Regex>,
    // egui positions count characters, while regex matches use byte offsets.
    _matches: Vec<Range<usize>>,
    _current: usize,
    _reveal: bool,
}

impl Document {
    fn open(path: &Path) -> io::Result<Self> {
        let original = search::read(path)?;
        Ok(Self {
            _path: path.into(),
            _text: original.clone(),
            _syntax: Syntax::New(path),
            _original: original,
            _pattern: None,
            _matches: vec![],
            _current: 0,
            _reveal: false,
        })
    }

    // Stage CRLF normalization so a failed write leaves the user's buffer intact.
    fn save(&mut self) -> io::Result<()> {
        if self._original == self._text {
            return Ok(());
        }
        let mut normalized = String::new();
        let mut start = 0;
        if self._original.contains("\r\n")
            && !self._original.split("\r\n").any(|part| part.contains('\n'))
        {
            for (end, _) in self._text.match_indices('\n') {
                if !self._text[..end].ends_with('\r') {
                    normalized.push_str(&self._text[start..end]);
                    normalized.push_str("\r\n");
                    start = end + 1;
                }
            }
        }
        if start > 0 {
            normalized.push_str(&self._text[start..]);
            search::save(&self._path, &self._original, &normalized)?;
            self._text = normalized;
            self.rescan();
        } else {
            search::save(&self._path, &self._original, &self._text)?;
        }
        self._original.clone_from(&self._text);
        Ok(())
    }

    // Only a new query or document needs a fresh expression.
    fn find(&mut self, query: &Query) -> Result<(), String> {
        self._current = 0;
        self._pattern = None;
        self._matches.clear();
        if !query.find.is_empty() {
            self._pattern = Some(query.compile()?);
            self.rescan();
        }
        Ok(())
    }

    // Convert each gap and match once, then reuse the positions on every frame.
    fn rescan(&mut self) {
        self._matches.clear();
        let Some(pattern) = &self._pattern else {
            return;
        };
        let mut byte = 0;
        let mut character = 0;
        for hit in pattern.find_iter(&self._text) {
            let start = character + self._text[byte..hit.start()].chars().count();
            character = start + hit.as_str().chars().count();
            byte = hit.end();
            self._matches.push(start..character);
        }
        self._current = self._current.min(self._matches.len().saturating_sub(1));
    }

    fn body(&mut self, ui: &mut Ui) -> bool {
        let id = Id::new(("document", &self._path));
        let mut changed = false;
        let width = ui.available_width();
        ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, width: f32| {
                    let job = self._syntax.Layout(buffer.as_str(), width);
                    ui.fonts_mut(|fonts| fonts.layout_job(job))
                };
                let mut output = TextEdit::multiline(&mut self._text)
                    .id(id)
                    .code_editor()
                    .margin(Margin {
                        left: 58,
                        top: 8,
                        ..Default::default()
                    })
                    .frame(false)
                    .font(FontId::monospace(syntax::FONT_SIZE))
                    .layouter(&mut layouter)
                    .desired_width(f32::INFINITY)
                    .desired_rows(30)
                    .min_size(vec2(width - 58., ui.available_height()))
                    .show(ui);
                let clip = ui.clip_rect();
                let origin = output.galley_pos;
                let mut line_number = 1;
                for (i, row) in output.galley.rows.iter().enumerate() {
                    let y = origin.y + row.rect().center().y;
                    if y > clip.bottom() + 12. {
                        break;
                    }
                    if i > 0 && !output.galley.rows[i - 1].ends_with_newline {
                        continue;
                    }
                    if y >= clip.top() - 12. {
                        ui.painter().text(
                            pos2(origin.x - 18., y),
                            Align2::RIGHT_CENTER,
                            line_number.to_string(),
                            FontId::monospace(12.),
                            MUTED,
                        );
                    }
                    line_number += 1;
                }
                ui.painter()
                    .vline(origin.x - 10., clip.y_range(), Stroke::new(1_f32, BORDER));
                if output.response.changed() {
                    changed = true;
                    self._current = 0;
                    self.rescan();
                }
                if let Some(range) = self._matches.get(self._current) {
                    let from = text::CCursor::new(range.start);
                    let to = text::CCursor::new(range.end);
                    let position = |cursor| {
                        output
                            .galley
                            .pos_from_cursor(cursor)
                            .translate(output.galley_pos.to_vec2())
                    };
                    let a = position(from);
                    let b = position(to);
                    if a.top() == b.top() {
                        ui.painter().rect_filled(
                            a.union(b).expand(1.),
                            2,
                            Color32::from_rgba_unmultiplied(255, 186, 0, 90),
                        );
                    }
                    if self._reveal {
                        output
                            .state
                            .cursor
                            .set_char_range(Some(text::CCursorRange::two(from, to)));
                        output.state.store(ui.ctx(), id);
                        ui.scroll_to_rect(a, Some(Align::Center));
                        self._reveal = false;
                    }
                }
            });
        changed
    }
}

/// Result sent back from a background folder search or replacement worker.
enum Outcome {
    Search(Results),
    Replaced(String),
}

/// Action to resume if the user accepts the editor dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirmation {
    Replace,
    Back,
    Close,
    Reload,
}

/// Owns the active document, search query, background worker channel and dialog flags.
#[derive(Default)]
pub struct Editor {
    _root: Option<PathBuf>,
    _doc: Option<Document>,
    _query: Query,
    _replace: String,
    _preserve: bool,
    _show_replace: bool,
    _back_requested: bool,
    _focus: bool,
    _note: String,
    _results: Option<Results>,
    _pending: Option<Receiver<Outcome>>,
    _cancel: Arc<AtomicBool>,
    _replacing: bool,
    _confirm: Option<Confirmation>,
}

impl Editor {
    pub fn document_path(&self) -> Option<&Path> {
        self._doc.as_ref().map(|d| d._path.as_path())
    }

    pub fn has_document(&self) -> bool {
        self._doc.is_some()
    }

    pub fn dirty(&self) -> bool {
        self._doc.as_ref().is_some_and(|d| d._text != d._original)
    }

    pub fn busy(&self) -> bool {
        self._replacing || self._confirm.is_some()
    }

    pub fn request_back(&mut self) {
        self._back_requested = true;
    }

    pub fn save_document(&mut self) {
        self.save();
    }

    pub fn document_text(&self) -> Option<&str> {
        self._doc.as_ref().map(|d| d._text.as_str())
    }

    pub fn query_mut(&mut self) -> &mut String {
        &mut self._query.find
    }

    pub fn query(&self) -> &str {
        &self._query.find
    }

    pub fn take_focus_request(&mut self) -> bool {
        std::mem::take(&mut self._focus)
    }

    // Re-run find immediately when the top navigation search input changes.
    pub fn apply_find(&mut self) {
        self._note.clear();
        self._results = None;
        if let Some(doc) = &mut self._doc {
            if let Err(e) = doc.find(&self._query) {
                self._note = e;
            }
            doc._reveal = true;
        }
    }

    // Step to the next match or start a folder search when Enter is pressed in the nav bar.
    pub fn submit_find(&mut self, ctx: &Context, history: &mut History) {
        if let Some(doc) = &mut self._doc {
            if !self._query.find.is_empty() {
                history.Remember(Kind::Find, &self._query.find);
            }
            if !doc._matches.is_empty() {
                doc._current = (doc._current + 1) % doc._matches.len();
                doc._reveal = true;
            }
        } else {
            self.start_search(ctx, history);
        }
    }

    pub fn reload_document(&mut self) {
        if self.busy() {
            return;
        }
        if self.dirty() {
            self._confirm = Some(Confirmation::Reload);
            return;
        }
        self.do_reload();
    }

    fn do_reload(&mut self) {
        let Some(doc) = &self._doc else {
            return;
        };
        let path = doc._path.clone();
        let lang = doc._syntax.Language();
        match Document::open(&path) {
            Ok(mut fresh) => {
                fresh._syntax.SetLanguage(lang);
                if !self._query.find.is_empty() {
                    let _ = fresh.find(&self._query);
                }
                self._doc = Some(fresh);
                self._note = "Reloaded from disk.".into();
            }
            Err(e) => {
                self._note = format!("Could not reload. {e}");
            }
        }
    }

    pub fn query_case(&mut self) -> &mut bool {
        &mut self._query.case
    }

    pub fn query_whole(&mut self) -> &mut bool {
        &mut self._query.whole
    }

    pub fn query_regex(&mut self) -> &mut bool {
        &mut self._query.regex
    }

    pub fn toggle_replace(&mut self) {
        self._show_replace = !self._show_replace;
    }

    pub fn show_replace(&self) -> bool {
        self._show_replace
    }

    pub fn step_match(&mut self, delta: isize, history: &mut History) {
        if let Some(doc) = &mut self._doc {
            if !self._query.find.is_empty() {
                history.Remember(Kind::Find, &self._query.find);
            }
            if !doc._matches.is_empty() {
                doc._current = (doc._current as isize + delta)
                    .rem_euclid(doc._matches.len() as isize)
                    as usize;
                doc._reveal = true;
            }
        }
    }

    pub fn match_status(&self) -> Option<String> {
        let doc = self._doc.as_ref()?;
        if self._query.find.is_empty() {
            return None;
        }
        let n = doc._matches.len();
        Some(if n == 0 {
            "No matches".into()
        } else {
            format!("{} of {n}", doc._current + 1)
        })
    }

    pub fn language(&self) -> Option<Language> {
        self._doc.as_ref().map(|d| d._syntax.Language())
    }

    pub fn set_language(&mut self, language: Language) {
        if let Some(doc) = &mut self._doc {
            doc._syntax.SetLanguage(language);
        }
    }

    pub fn language_choices() -> &'static [Language] {
        &Language::ALL
    }

    pub fn language_tooltip(&self) -> &'static str {
        if self.dirty() {
            "Unsaved · UTF-8 — Syntax highlighting"
        } else {
            "UTF-8 — Syntax highlighting"
        }
    }

    pub fn can_leave(&mut self) -> bool {
        if self._replacing || self._confirm.is_some() {
            return false;
        }
        if self._doc.as_ref().is_some_and(|d| d._text != d._original) {
            self._note =
                "Save your edits or use Back to discard them before switching files.".into();
            return false;
        }
        self._cancel.store(true, Ordering::Relaxed);
        true
    }

    pub fn focus_find(&mut self) {
        self._focus = true;
    }

    pub fn report_error(&mut self, message: String) {
        self._note = message;
    }

    pub fn clear_document(&mut self) {
        self._doc = None;
        self._note.clear();
    }

    pub fn in_folder_search(&self) -> bool {
        self._root.is_some()
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let mut editor = Self::default();
        editor.open_document(path, 0)?;
        Ok(editor)
    }

    pub fn open_document(&mut self, path: &Path, index: usize) -> io::Result<()> {
        let mut doc = Document::open(path)?;
        self._note = doc.find(&self._query).err().unwrap_or_default();
        doc._current = index.min(doc._matches.len().saturating_sub(1));
        doc._reveal = !doc._matches.is_empty();
        self._doc = Some(doc);
        Ok(())
    }

    pub fn folder(path: PathBuf) -> Self {
        Self {
            _root: Some(path),
            _focus: true,
            ..Self::default()
        }
    }
    fn start(&mut self, ctx: &Context, operation: impl FnOnce() -> Outcome + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self._pending = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(operation());
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self._pending else { return };
        match rx.try_recv() {
            Ok(Outcome::Search(results)) => {
                self._note.clear();
                self._results = Some(results);
            }
            Ok(Outcome::Replaced(message)) => self._note = message,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self._note = "Operation interrupted.".into(),
        }
        self._pending = None;
        self._replacing = false;
    }

    fn start_search(&mut self, ctx: &Context, history: &mut History) {
        match self._query.compile() {
            Err(e) => self._note = e,
            Ok(re) => {
                history.Remember(Kind::Find, &self._query.find);
                self._note = "Searching…".into();
                self._results = None;
                let root = self._root.clone().unwrap();
                self._cancel = Arc::default();
                let cancel = self._cancel.clone();
                self.start(ctx, move || {
                    Outcome::Search(search::scan(&root, &re, cancel))
                });
            }
        }
    }

    fn run_replace(&mut self, ctx: &Context) {
        let results = self._results.take().unwrap();
        let query = self._query.clone();
        let replacement = self._replace.clone();
        let preserve = self._preserve;
        self._replacing = true;
        self._note = "Replacing…".into();
        self.start(ctx, move || {
            Outcome::Replaced(search::replace_files(results, query, replacement, preserve))
        });
    }

    fn save(&mut self) {
        if let Some(doc) = &mut self._doc {
            if let Err(e) = doc.save() {
                self._note = format!("Could not save. {e}");
                return;
            }
            self._note = "Saved".into();
            self._results = None;
        }
    }

    fn find_bar(&mut self, ui: &mut Ui, history: &mut History) {
        let mut replace = false;
        let mut all = false;
        if let Some(doc) = &mut self._doc
            && ui.input(|i| i.key_pressed(Key::F3))
            && !doc._matches.is_empty()
        {
            doc._current = (doc._current + 1) % doc._matches.len();
            doc._reveal = true;
        }
        if !self._show_replace && self._doc.is_some() {
            if self.dirty() {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.colored_label(Color32::from_rgb(180, 90, 0), "Unsaved");
                    });
                });
            }
            return;
        }
        if self._doc.is_none() {
            ui.horizontal(|ui| {
                if ui
                    .button(format!("{}  Search folder", ic::MAGNIFYING_GLASS))
                    .clicked()
                {
                    self.start_search(ui.ctx(), history);
                }
            });
        }
        if self._show_replace {
            ui.horizontal_wrapped(|ui| {
                ui.label("With");
                crate::ui::history_input(
                    ui,
                    history,
                    Kind::Replace,
                    &mut self._replace,
                    "Replace with",
                    226.,
                );
                ui.checkbox(&mut self._preserve, "Preserve case");
                if self._doc.is_some() {
                    replace = ui.button("Replace").clicked();
                    all = ui
                        .add(Button::new(RichText::new("Replace all").color(WHITE)).fill(BLUE))
                        .clicked();
                } else {
                    let enabled = self
                        ._results
                        .as_ref()
                        .is_some_and(|r| !r.limited && r.files.iter().any(|f| f.included));
                    if ui
                        .add_enabled(enabled, Button::new("Replace in selected files…"))
                        .clicked()
                    {
                        self._confirm = Some(Confirmation::Replace);
                    }
                }
            });
        }
        if let Some(doc) = &mut self._doc
            && !doc._matches.is_empty()
            && (replace || all)
        {
            let current = doc._current;
            let n = if all { doc._matches.len() } else { 1 };
            match self._query.replace(
                &doc._text,
                &self._replace,
                self._preserve,
                replace.then_some(current),
            ) {
                Ok(text) => {
                    history.Remember(Kind::Find, &self._query.find);
                    history.Remember(Kind::Replace, &self._replace);
                    doc._text = text;
                    doc.rescan();
                    doc._reveal = true;
                    self._note = format!("{n} replacements. Save to write changes.");
                }
                Err(e) => self._note = e,
            }
        }
    }

    // Draw only the headings and excerpts visible in the scroll area.
    fn result_list(&mut self, ui: &mut Ui, history: &mut History) {
        let Some(results) = &mut self._results else {
            if self._pending.is_none() {
                ui.label("Search UTF-8 text files up to 4 MiB in this folder and its subfolders.");
                ui.weak("Links, source control metadata, node_modules and target directories are skipped.");
            }
            return;
        };
        let files = results.files.len();
        ui.strong(format!(
            "{} {} in {files} {}   ·   {} skipped",
            results.hits,
            if results.hits == 1 {
                "match"
            } else {
                "matches"
            },
            if files == 1 { "file" } else { "files" },
            results.skipped
        ));
        if results.limited {
            ui.colored_label(
                Color32::DARK_RED,
                "Preview limit reached. Narrow the search before replacing.",
            );
        }
        let mut open = None;
        let root = self._root.as_ref().unwrap();
        let height = ui.spacing().interact_size.y;
        ScrollArea::vertical().show_rows(ui, height, results.rows.len(), |ui, rows| {
            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
            for row in &results.rows[rows] {
                ui.horizontal(|ui| match row {
                    PreviewRow::File(index) => {
                        let file = &mut results.files[*index as usize];
                        let name = file.path.strip_prefix(root).unwrap_or(&file.path);
                        ui.checkbox(&mut file.included, "");
                        if ui
                            .link(format!("{}    ({})", name.display(), file.hits))
                            .clicked()
                        {
                            open = Some((*index, 0));
                        }
                    }
                    PreviewRow::Match {
                        file,
                        index,
                        line,
                        range,
                    } => {
                        let text = &results.files[*file as usize].original;
                        let job = excerpt(text, range, *line);
                        if ui
                            .add(Label::new(job).truncate().sense(Sense::click()))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            open = Some((*file, *index));
                        }
                    }
                });
            }
        });
        if let Some((i, n)) = open {
            let path = results.files[i as usize].path.clone();
            if let Err(e) = self.open_document(&path, n as usize) {
                self._note = e.to_string();
            } else {
                history.Visit(Kind::File, &path);
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, history: &mut History, allow_escape: bool) -> bool {
        self.poll();
        let mut back = std::mem::take(&mut self._back_requested);
        let dirty = self._doc.as_ref().is_some_and(|d| d._text != d._original);
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && (dirty || self._replacing) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if dirty {
                self._confirm = Some(Confirmation::Close);
            }
        }
        if self._confirm.is_none() && self._pending.is_none() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
                self._focus = true;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::H)) {
                self._show_replace = true;
                self._focus = true;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
                self.save();
            }
            if allow_escape && !Popup::is_any_open(ctx) {
                back |= ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            }
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(vec2(18., 8.))
                    .fill(Color32::WHITE),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 26.;
                ui.spacing_mut().item_spacing = vec2(6., 6.);
                ui.style_mut()
                    .visuals
                    .widgets
                    .noninteractive
                    .bg_stroke
                    .color = BORDER;
                if self._confirm.is_some() {
                    ui.disable();
                }
                if back {
                    ui.memory_mut(|m| m.stop_text_input());
                }
                ui.add_enabled_ui(self._pending.is_none(), |ui| self.find_bar(ui, history));
                if !self._note.is_empty() {
                    ui.label(&self._note);
                }
                ui.separator();
                if let Some(doc) = &mut self._doc {
                    if doc.body(ui) && (doc._pattern.is_some() || self._query.find.is_empty()) {
                        self._note.clear();
                    }
                } else {
                    self.result_list(ui, history);
                }
            });
        if back && self._doc.as_ref().is_some_and(|d| d._text != d._original) {
            self._confirm = Some(Confirmation::Back);
            back = false;
        }
        if let Some(action) = self._confirm {
            let mut accept = false;
            let mut cancel = false;
            let modal = Modal::new(Id::new("editor-confirm")).show(ctx, |ui| {
                ui.set_width(380.);
                if action == Confirmation::Reload {
                    ui.heading("Reload from disk?");
                    ui.label("Discard unsaved edits and reload this file from disk?");
                } else if action != Confirmation::Replace {
                    ui.heading("Discard unsaved edits?");
                    ui.label(if action == Confirmation::Close {
                        "Close Xplr without saving this file?"
                    } else {
                        "Go back without saving this file?"
                    });
                } else {
                    let files = &self._results.as_ref().unwrap().files;
                    let selected = files.iter().filter(|f| f.included);
                    let hits: u32 = selected.clone().map(|f| f.hits).sum();
                    ui.heading(format!("Replace {hits} matches in {} files?", selected.count()));
                    ui.label(format!("Find “{}” and replace with “{}”.", self._query.find, self._replace));
                    ui.label("This writes to disk immediately. Files changed since the search will be skipped.");
                }
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    let label = match action {
                        Confirmation::Replace => "Replace files",
                        Confirmation::Reload => "Reload",
                        _ => "Discard",
                    };
                    accept = ui.button(label).clicked();
                });
            });
            if accept || cancel || modal.should_close() {
                self._confirm = None;
            }
            if accept {
                match action {
                    Confirmation::Replace => {
                        history.Remember(Kind::Find, &self._query.find);
                        history.Remember(Kind::Replace, &self._replace);
                        self.run_replace(ctx);
                    }
                    Confirmation::Reload => self.do_reload(),
                    Confirmation::Back => back = true,
                    Confirmation::Close => {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        return true;
                    }
                }
            }
        }
        if back && self._doc.is_some() && self.in_folder_search() {
            self.clear_document();
            return false;
        }
        if back {
            self._cancel.store(true, Ordering::Relaxed);
        }
        back
    }
}

// Bound the context by characters so long lines and multibyte text stay cheap to display.
fn excerpt(text: &str, range: &Range<usize>, line: u32) -> text::LayoutJob {
    let start = text[..range.start]
        .char_indices()
        .rev()
        .take(48)
        .take_while(|&(_, ch)| ch != '\n')
        .last()
        .map_or(range.start, |(i, _)| i);
    let left = &text[start..range.start];
    let hit = &text[range.clone()];
    let right = &text[range.end..];
    let hit = &hit[..hit.char_indices().nth(60).map_or(hit.len(), |(i, _)| i)];
    let right = &right[..right.char_indices().nth(70).map_or(right.len(), |(i, _)| i)];
    let right = right.split('\n').next().unwrap_or_default();
    let mut job = text::LayoutJob {
        break_on_newline: false,
        ..Default::default()
    };
    let font = FontId::monospace(13.);
    let context = TextFormat::simple(font.clone(), Color32::DARK_GRAY);
    job.append(&format!("    {line:>4}   {left}"), 0., context.clone());
    job.append(
        hit,
        0.,
        TextFormat {
            background: Color32::from_rgb(255, 228, 157),
            ..TextFormat::simple(font, Color32::BLACK)
        },
    );
    job.append(right, 0., context);
    job
}

// The cursor uses Unicode character positions even after edits and query changes.
#[test]
fn rescanning_unicode_keeps_character_positions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text.txt");
    std::fs::write(&path, "🍒é / é").unwrap();
    let mut doc = Document::open(&path).unwrap();
    let mut query = Query {
        find: "é".into(),
        ..Default::default()
    };
    doc.find(&query).unwrap();
    assert_eq!(doc._matches, [1..2, 5..6]);
    doc._current = 1;
    doc._text = "中é".into();
    doc.rescan();
    assert_eq!(doc._current, 0);
    assert_eq!(doc._matches.first(), Some(&(1..2)));
    query.regex = true;
    query.find = "[".into();
    assert!(doc.find(&query).is_err());
    doc.rescan();
    assert!(doc._matches.is_empty());
}

// Save failures leave the exact unsaved text and original snapshot available for retry.
#[test]
fn failed_save_preserves_line_endings_and_search_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.txt");
    std::fs::write(&path, "first\r\nsecond").unwrap();
    let mut editor = Editor::open(&path).unwrap();
    editor._results = Some(Results::default());
    editor._doc.as_mut().unwrap()._text = "first\r\nsecond\nthird".into();
    std::fs::write(&path, "external").unwrap();
    editor.save();
    let doc = editor._doc.as_ref().unwrap();
    assert_eq!(doc._text, "first\r\nsecond\nthird");
    assert_eq!(doc._original, "first\r\nsecond");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
    assert!(editor._results.is_some());
    std::fs::write(&path, "first\r\nsecond").unwrap();
    editor.save();
    assert!(editor._results.is_none());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "first\r\nsecond\r\nthird"
    );
}

//-------------------------------------------------------------------------------------------------
