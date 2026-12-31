// editor.rs ------------------------------------------------------------------------------------------------------
use crate::search::{self, Query, Results};
use crate::ui::style::{BLUE, BORDER, MUTED, PALE, WHITE};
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

// Built-in text editor pane with find, replace and folder-wide replacement workflows.

/// Open text buffer, its original disk contents and current match positions.
struct Document {
    _path: PathBuf,
    _original: String,
    _text: String,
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
            _original: original,
            _matches: vec![],
            _current: 0,
            _reveal: false,
        })
    }

    fn save(&mut self) -> io::Result<()> {
        if self._original == self._text {
            return Ok(());
        }
        if self._original.contains("\r\n") && !self._original.replace("\r\n", "").contains('\n') {
            self._text = self._text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        search::save(&self._path, &self._original, &self._text)?;
        self._original.clone_from(&self._text);
        Ok(())
    }

    fn find(&mut self, query: &Query) -> Result<(), String> {
        self._current = 0;
        self._matches.clear();
        if !query.find.is_empty() {
            self._matches = query
                .compile()?
                .find_iter(&self._text)
                .map(|m| m.range())
                .collect();
        }
        Ok(())
    }

    fn body(&mut self, ui: &mut Ui) -> bool {
        let id = Id::new(("document", &self._path));
        let mut changed = false;
        let width = ui.available_width();
        ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut output = TextEdit::multiline(&mut self._text)
                    .id(id)
                    .code_editor()
                    .margin(Margin {
                        left: 58,
                        top: 8,
                        ..Default::default()
                    })
                    .frame(false)
                    .font(FontId::monospace(15.))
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
                    self._matches.clear();
                    self._current = 0;
                }
                if let Some(range) = self._matches.get(self._current) {
                    let from = text::CCursor::new(self._text[..range.start].chars().count());
                    let to =
                        text::CCursor::new(from.index + self._text[range.clone()].chars().count());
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

/// Owns the active document, search query, background worker channel and dialog flags.
#[derive(Default)]
pub struct Editor {
    _root: Option<PathBuf>,
    _doc: Option<Document>,
    _query: Query,
    _replace: String,
    _preserve: bool,
    _focus: bool,
    _note: String,
    _results: Option<Results>,
    _pending: Option<Receiver<Outcome>>,
    _cancel: Arc<AtomicBool>,
    _replacing: bool,
    _confirm: bool,
    _discard: bool,
}

impl Editor {
    pub fn document_path(&self) -> Option<&Path> {
        self._doc.as_ref().map(|d| d._path.as_path())
    }

    pub fn can_leave(&mut self) -> bool {
        if self._replacing || self._discard || self._confirm {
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

    fn start_search(&mut self, ctx: &Context) {
        match self._query.compile() {
            Err(e) => self._note = e,
            Ok(re) => {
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
            self._note = match doc.save() {
                Ok(()) => "Saved".into(),
                Err(e) => format!("Could not save. {e}"),
            };
            let _ = doc.find(&self._query);
            self._results = None;
        }
    }

    fn find_bar(&mut self, ui: &mut Ui) {
        let previous = self._query.clone();
        let mut run = false;
        let mut step = 0isize;
        let mut replace = false;
        let mut all = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Find");
            let search = ui.add(
                TextEdit::singleline(&mut self._query.find)
                    .background_color(PALE)
                    .margin(Margin::symmetric(9, 6))
                    .desired_width(226.)
                    .hint_text("Find text"),
            );
            if self._focus {
                search.request_focus();
                self._focus = false;
            }
            run = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.toggle_value(&mut self._query.case, "Aa")
                .on_hover_text("Match case");
            ui.toggle_value(&mut self._query.whole, "Word")
                .on_hover_text("Whole words");
            ui.toggle_value(&mut self._query.regex, ".*")
                .on_hover_text("Regular expression");
            if let Some(doc) = &self._doc {
                if ui.button(ic::ARROW_UP).on_hover_text("Previous").clicked() {
                    step = -1;
                }
                if ui.button(ic::ARROW_DOWN).on_hover_text("Next").clicked()
                    || run
                    || ui.input(|i| i.key_pressed(Key::F3))
                {
                    step = 1;
                }
                let n = doc._matches.len();
                ui.label(if n == 0 {
                    "No matches".into()
                } else {
                    format!("{} of {n}", doc._current + 1)
                });
            } else {
                run |= ui
                    .button(format!("{}  Search folder", ic::MAGNIFYING_GLASS))
                    .clicked();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("With");
            ui.add(
                TextEdit::singleline(&mut self._replace)
                    .background_color(PALE)
                    .margin(Margin::symmetric(9, 6))
                    .desired_width(226.)
                    .hint_text("Replace with"),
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
                    .is_some_and(|r| !r.limited && r.files.iter().any(|f| f.included))
                    && previous == self._query;
                if ui
                    .add_enabled(enabled, Button::new("Replace in selected files…"))
                    .clicked()
                {
                    self._confirm = true;
                }
            }
        });
        if previous != self._query {
            self._note.clear();
            self._results = None;
        }
        if let Some(doc) = &mut self._doc {
            if previous != self._query || (doc._matches.is_empty() && (step != 0 || replace || all))
            {
                if let Err(e) = doc.find(&self._query) {
                    self._note = e;
                }
                doc._reveal = true;
            } else if step != 0 {
                doc._current =
                    (doc._current as isize + step).rem_euclid(doc._matches.len() as isize) as usize;
                doc._reveal = true;
            }
            if !doc._matches.is_empty() && (replace || all) {
                let current = doc._current;
                let n = if all { doc._matches.len() } else { 1 };
                match self._query.replace(
                    &doc._text,
                    &self._replace,
                    self._preserve,
                    replace.then_some(current),
                ) {
                    Ok(text) => {
                        doc._text = text;
                        let _ = doc.find(&self._query);
                        doc._current = current.min(doc._matches.len().saturating_sub(1));
                        doc._reveal = true;
                        self._note = format!("{n} replacements. Save to write changes.");
                    }
                    Err(e) => self._note = e,
                }
            }
        } else if run {
            self.start_search(ui.ctx());
        }
    }

    fn result_list(&mut self, ui: &mut Ui) {
        let Some(results) = &mut self._results else {
            if self._pending.is_none() {
                ui.label("Search UTF-8 text files up to 4 MiB in this folder and its subfolders.");
                ui.weak("Links, source control metadata, node_modules and target directories are skipped.");
            }
            return;
        };
        let hits: usize = results.files.iter().map(|f| f.matches.len()).sum();
        ui.strong(format!(
            "{hits} matches in {} files   ·   {} skipped",
            results.files.len(),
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
        ScrollArea::vertical().show(ui, |ui| {
            for (index, file) in results.files.iter_mut().enumerate() {
                ui.separator();
                let name = file.path.strip_prefix(root).unwrap_or(&file.path);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut file.included, "");
                    if ui
                        .link(format!("{}    ({})", name.display(), file.matches.len()))
                        .clicked()
                    {
                        open = Some((index, 0));
                    }
                });
                for (n, m) in file.matches.iter().take(3).enumerate() {
                    let before = &file.original[..m.start];
                    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
                    let prefix = before.rsplit('\n').next().unwrap_or_default();
                    let left: String = prefix
                        .chars()
                        .rev()
                        .take(48)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect();
                    let right: String = file.original[m.end..]
                        .chars()
                        .take_while(|c| *c != '\n')
                        .take(70)
                        .collect();
                    let hit: String = file.original[m.clone()].chars().take(60).collect();
                    let mut job = text::LayoutJob::default();
                    let font = FontId::monospace(13.);
                    job.append(
                        &format!("    {line:>4}   {left}"),
                        0.,
                        TextFormat::simple(font.clone(), Color32::DARK_GRAY),
                    );
                    job.append(
                        &hit,
                        0.,
                        TextFormat {
                            background: Color32::from_rgb(255, 228, 157),
                            ..TextFormat::simple(font.clone(), Color32::BLACK)
                        },
                    );
                    job.append(&right, 0., TextFormat::simple(font, Color32::DARK_GRAY));
                    if ui
                        .add(Label::new(job).truncate().sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        open = Some((index, n));
                    }
                }
            }
        });
        if let Some((i, n)) = open {
            let path = results.files[i].path.clone();
            if let Err(e) = self.open_document(&path, n) {
                self._note = e.to_string();
            }
        }
    }

    pub fn show(&mut self, ctx: &Context) -> bool {
        self.poll();
        let mut back = false;
        let dirty = self._doc.as_ref().is_some_and(|d| d._text != d._original);
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && (dirty || self._replacing) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self._discard = dirty;
        }
        if !self._confirm && !self._discard && self._pending.is_none() {
            if ctx
                .input(|i| i.modifiers.command && (i.key_pressed(Key::F) || i.key_pressed(Key::H)))
            {
                self._focus = true;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
                self.save();
            }
            back = ctx.input(|i| i.key_pressed(Key::Escape));
        }
        CentralPanel::default()
            .frame(Frame::new().inner_margin(18).fill(Color32::WHITE))
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 28.;
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                ui.style_mut()
                    .visuals
                    .widgets
                    .noninteractive
                    .bg_stroke
                    .color = BORDER;
                if self._confirm || self._discard {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    back |= ui
                        .add_enabled(
                            !self._replacing,
                            Button::new(format!("{}  Back", ic::ARROW_LEFT)),
                        )
                        .clicked();
                    if self._doc.is_some()
                        && ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{}  Save", ic::FLOPPY_DISK))
                                        .color(WHITE),
                                )
                                .fill(BLUE),
                            )
                            .clicked()
                    {
                        self.save();
                    }
                    let path = self
                        ._doc
                        .as_ref()
                        .map(|d| &d._path)
                        .or(self._root.as_ref())
                        .unwrap();
                    let tag = if self._doc.is_none() {
                        "Find in folder"
                    } else if dirty {
                        "Unsaved"
                    } else {
                        "UTF-8"
                    };
                    ui.add(
                        Label::new(RichText::new(format!("{tag}    {}", path.display())).strong())
                            .truncate(),
                    );
                });
                ui.separator();
                ui.add_enabled_ui(self._pending.is_none(), |ui| self.find_bar(ui));
                if !self._note.is_empty() {
                    ui.label(&self._note);
                }
                ui.separator();
                if let Some(doc) = &mut self._doc {
                    if doc.body(ui) {
                        self._note.clear();
                        if let Err(e) = doc.find(&self._query) {
                            self._note = e;
                        }
                    }
                } else {
                    self.result_list(ui);
                }
            });
        if back && self._doc.as_ref().is_some_and(|d| d._text != d._original) {
            self._discard = true;
            back = false;
        }
        if self._confirm || self._discard {
            let mut accept = false;
            let mut cancel = false;
            let modal = Modal::new(Id::new("editor-confirm")).show(ctx, |ui| {
                ui.set_width(380.);
                if self._discard {
                    ui.heading("Discard unsaved edits?");
                    ui.label("Go back without saving this file?");
                } else {
                    let files = &self._results.as_ref().unwrap().files;
                    let selected = files.iter().filter(|f| f.included);
                    let hits: usize = selected.clone().map(|f| f.matches.len()).sum();
                    ui.heading(format!("Replace {hits} matches in {} files?", selected.count()));
                    ui.label(format!("Find “{}” and replace with “{}”.", self._query.find, self._replace));
                    ui.label("This writes to disk immediately. Files changed since the search will be skipped.");
                }
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    let action = if self._discard { "Discard" } else { "Replace files" };
                    accept = ui.button(action).clicked();
                });
            });
            if accept {
                if self._discard {
                    back = true;
                } else {
                    self.run_replace(ctx);
                }
            }
            if accept || cancel || modal.should_close() {
                self._confirm = false;
                self._discard = false;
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

//-------------------------------------------------------------------------------------------------
