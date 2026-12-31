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

struct Document {
    path: PathBuf,
    original: String,
    text: String,
    matches: Vec<Range<usize>>,
    current: usize,
    reveal: bool,
}

impl Document {
    fn open(path: &Path) -> io::Result<Self> {
        let original = search::read(path)?;
        Ok(Self {
            path: path.into(),
            text: original.clone(),
            original,
            matches: vec![],
            current: 0,
            reveal: false,
        })
    }

    fn save(&mut self) -> io::Result<()> {
        if self.original == self.text {
            return Ok(());
        }
        if self.original.contains("\r\n") && !self.original.replace("\r\n", "").contains('\n') {
            self.text = self.text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        search::save(&self.path, &self.original, &self.text)?;
        self.original.clone_from(&self.text);
        Ok(())
    }

    fn find(&mut self, query: &Query) -> Result<(), String> {
        self.current = 0;
        self.matches.clear();
        if !query.find.is_empty() {
            self.matches = query
                .compile()?
                .find_iter(&self.text)
                .map(|m| m.range())
                .collect();
        }
        Ok(())
    }

    fn body(&mut self, ui: &mut Ui) -> bool {
        let id = Id::new(("document", &self.path));
        let mut changed = false;
        let width = ui.available_width();
        ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut output = TextEdit::multiline(&mut self.text)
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
                    self.matches.clear();
                    self.current = 0;
                }
                if let Some(range) = self.matches.get(self.current) {
                    let from = text::CCursor::new(self.text[..range.start].chars().count());
                    let to =
                        text::CCursor::new(from.index + self.text[range.clone()].chars().count());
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
                    if self.reveal {
                        output
                            .state
                            .cursor
                            .set_char_range(Some(text::CCursorRange::two(from, to)));
                        output.state.store(ui.ctx(), id);
                        ui.scroll_to_rect(a, Some(Align::Center));
                        self.reveal = false;
                    }
                }
            });
        changed
    }
}

enum Outcome {
    Search(Results),
    Replaced(String),
}

#[derive(Default)]
pub struct Editor {
    root: Option<PathBuf>,
    doc: Option<Document>,
    query: Query,
    replace: String,
    preserve: bool,
    focus: bool,
    note: String,
    results: Option<Results>,
    pending: Option<Receiver<Outcome>>,
    cancel: Arc<AtomicBool>,
    replacing: bool,
    confirm: bool,
    discard: bool,
}

impl Editor {
    pub fn document_path(&self) -> Option<&Path> {
        self.doc.as_ref().map(|d| d.path.as_path())
    }

    pub fn can_leave(&mut self) -> bool {
        if self.replacing || self.discard || self.confirm {
            return false;
        }
        if self.doc.as_ref().is_some_and(|d| d.text != d.original) {
            self.note =
                "Save your edits or use Back to discard them before switching files.".into();
            return false;
        }
        self.cancel.store(true, Ordering::Relaxed);
        true
    }

    pub fn focus_find(&mut self) {
        self.focus = true;
    }

    pub fn report_error(&mut self, message: String) {
        self.note = message;
    }

    pub fn clear_document(&mut self) {
        self.doc = None;
        self.note.clear();
    }

    pub fn in_folder_search(&self) -> bool {
        self.root.is_some()
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let mut editor = Self::default();
        editor.open_document(path, 0)?;
        Ok(editor)
    }

    pub fn open_document(&mut self, path: &Path, index: usize) -> io::Result<()> {
        let mut doc = Document::open(path)?;
        self.note = doc.find(&self.query).err().unwrap_or_default();
        doc.current = index.min(doc.matches.len().saturating_sub(1));
        doc.reveal = !doc.matches.is_empty();
        self.doc = Some(doc);
        Ok(())
    }

    pub fn folder(path: PathBuf) -> Self {
        Self {
            root: Some(path),
            focus: true,
            ..Self::default()
        }
    }
    fn start(&mut self, ctx: &Context, operation: impl FnOnce() -> Outcome + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.pending = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(operation());
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(Outcome::Search(results)) => {
                self.note.clear();
                self.results = Some(results);
            }
            Ok(Outcome::Replaced(message)) => self.note = message,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.note = "Operation interrupted.".into(),
        }
        self.pending = None;
        self.replacing = false;
    }

    fn start_search(&mut self, ctx: &Context) {
        match self.query.compile() {
            Err(e) => self.note = e,
            Ok(re) => {
                self.note = "Searching…".into();
                self.results = None;
                let root = self.root.clone().unwrap();
                self.cancel = Arc::default();
                let cancel = self.cancel.clone();
                self.start(ctx, move || {
                    Outcome::Search(search::scan(&root, &re, cancel))
                });
            }
        }
    }

    fn run_replace(&mut self, ctx: &Context) {
        let results = self.results.take().unwrap();
        let query = self.query.clone();
        let replacement = self.replace.clone();
        let preserve = self.preserve;
        self.replacing = true;
        self.note = "Replacing…".into();
        self.start(ctx, move || {
            Outcome::Replaced(search::replace_files(results, query, replacement, preserve))
        });
    }

    fn save(&mut self) {
        if let Some(doc) = &mut self.doc {
            self.note = match doc.save() {
                Ok(()) => "Saved".into(),
                Err(e) => format!("Could not save. {e}"),
            };
            let _ = doc.find(&self.query);
            self.results = None;
        }
    }

    fn find_bar(&mut self, ui: &mut Ui) {
        let previous = self.query.clone();
        let mut run = false;
        let mut step = 0isize;
        let mut replace = false;
        let mut all = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Find");
            let search = ui.add(
                TextEdit::singleline(&mut self.query.find)
                    .background_color(PALE)
                    .margin(Margin::symmetric(9, 6))
                    .desired_width(226.)
                    .hint_text("Find text"),
            );
            if self.focus {
                search.request_focus();
                self.focus = false;
            }
            run = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.toggle_value(&mut self.query.case, "Aa")
                .on_hover_text("Match case");
            ui.toggle_value(&mut self.query.whole, "Word")
                .on_hover_text("Whole words");
            ui.toggle_value(&mut self.query.regex, ".*")
                .on_hover_text("Regular expression");
            if let Some(doc) = &self.doc {
                if ui.button(ic::ARROW_UP).on_hover_text("Previous").clicked() {
                    step = -1;
                }
                if ui.button(ic::ARROW_DOWN).on_hover_text("Next").clicked()
                    || run
                    || ui.input(|i| i.key_pressed(Key::F3))
                {
                    step = 1;
                }
                let n = doc.matches.len();
                ui.label(if n == 0 {
                    "No matches".into()
                } else {
                    format!("{} of {n}", doc.current + 1)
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
                TextEdit::singleline(&mut self.replace)
                    .background_color(PALE)
                    .margin(Margin::symmetric(9, 6))
                    .desired_width(226.)
                    .hint_text("Replace with"),
            );
            ui.checkbox(&mut self.preserve, "Preserve case");
            if self.doc.is_some() {
                replace = ui.button("Replace").clicked();
                all = ui
                    .add(Button::new(RichText::new("Replace all").color(WHITE)).fill(BLUE))
                    .clicked();
            } else {
                let enabled = self
                    .results
                    .as_ref()
                    .is_some_and(|r| !r.limited && r.files.iter().any(|f| f.included))
                    && previous == self.query;
                if ui
                    .add_enabled(enabled, Button::new("Replace in selected files…"))
                    .clicked()
                {
                    self.confirm = true;
                }
            }
        });
        if previous != self.query {
            self.note.clear();
            self.results = None;
        }
        if let Some(doc) = &mut self.doc {
            if previous != self.query || (doc.matches.is_empty() && (step != 0 || replace || all)) {
                if let Err(e) = doc.find(&self.query) {
                    self.note = e;
                }
                doc.reveal = true;
            } else if step != 0 {
                doc.current =
                    (doc.current as isize + step).rem_euclid(doc.matches.len() as isize) as usize;
                doc.reveal = true;
            }
            if !doc.matches.is_empty() && (replace || all) {
                let current = doc.current;
                let n = if all { doc.matches.len() } else { 1 };
                match self.query.replace(
                    &doc.text,
                    &self.replace,
                    self.preserve,
                    replace.then_some(current),
                ) {
                    Ok(text) => {
                        doc.text = text;
                        let _ = doc.find(&self.query);
                        doc.current = current.min(doc.matches.len().saturating_sub(1));
                        doc.reveal = true;
                        self.note = format!("{n} replacements. Save to write changes.");
                    }
                    Err(e) => self.note = e,
                }
            }
        } else if run {
            self.start_search(ui.ctx());
        }
    }

    fn result_list(&mut self, ui: &mut Ui) {
        let Some(results) = &mut self.results else {
            if self.pending.is_none() {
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
        let root = self.root.as_ref().unwrap();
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
                self.note = e.to_string();
            }
        }
    }

    pub fn show(&mut self, ctx: &Context) -> bool {
        self.poll();
        let mut back = false;
        let dirty = self.doc.as_ref().is_some_and(|d| d.text != d.original);
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && (dirty || self.replacing) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.discard = dirty;
        }
        if !self.confirm && !self.discard && self.pending.is_none() {
            if ctx
                .input(|i| i.modifiers.command && (i.key_pressed(Key::F) || i.key_pressed(Key::H)))
            {
                self.focus = true;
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
                if self.confirm || self.discard {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    back |= ui
                        .add_enabled(
                            !self.replacing,
                            Button::new(format!("{}  Back", ic::ARROW_LEFT)),
                        )
                        .clicked();
                    if self.doc.is_some()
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
                        .doc
                        .as_ref()
                        .map(|d| &d.path)
                        .or(self.root.as_ref())
                        .unwrap();
                    let tag = if self.doc.is_none() {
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
                ui.add_enabled_ui(self.pending.is_none(), |ui| self.find_bar(ui));
                if !self.note.is_empty() {
                    ui.label(&self.note);
                }
                ui.separator();
                if let Some(doc) = &mut self.doc {
                    if doc.body(ui) {
                        self.note.clear();
                        if let Err(e) = doc.find(&self.query) {
                            self.note = e;
                        }
                    }
                } else {
                    self.result_list(ui);
                }
            });
        if back && self.doc.as_ref().is_some_and(|d| d.text != d.original) {
            self.discard = true;
            back = false;
        }
        if self.confirm || self.discard {
            let mut accept = false;
            let mut cancel = false;
            let modal = Modal::new(Id::new("editor-confirm")).show(ctx, |ui| {
                ui.set_width(380.);
                if self.discard {
                    ui.heading("Discard unsaved edits?");
                    ui.label("Go back without saving this file?");
                } else {
                    let files = &self.results.as_ref().unwrap().files;
                    let selected = files.iter().filter(|f| f.included);
                    let hits: usize = selected.clone().map(|f| f.matches.len()).sum();
                    ui.heading(format!("Replace {hits} matches in {} files?", selected.count()));
                    ui.label(format!("Find “{}” and replace with “{}”.", self.query.find, self.replace));
                    ui.label("This writes to disk immediately. Files changed since the search will be skipped.");
                }
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    let action = if self.discard { "Discard" } else { "Replace files" };
                    accept = ui.button(action).clicked();
                });
            });
            if accept {
                if self.discard {
                    back = true;
                } else {
                    self.run_replace(ctx);
                }
            }
            if accept || cancel || modal.should_close() {
                self.confirm = false;
                self.discard = false;
            }
        }
        if back && self.doc.is_some() && self.in_folder_search() {
            self.clear_document();
            return false;
        }
        if back {
            self.cancel.store(true, Ordering::Relaxed);
        }
        back
    }
}
