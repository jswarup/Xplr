// navigation.rs --------------------------------------------------------------------------------------------------
use super::recents::history_button;
use super::*;

// Navigation bar, address input, quick places and shortcuts.

pub fn places() -> Vec<(&'static str, String, PathBuf)> {
    let mut result = Vec::new();
    for (icon, name, location) in [
        (ic::HOUSE, "Home", dirs::home_dir()),
        (ic::DESKTOP, "Desktop", dirs::desktop_dir()),
        (ic::DOWNLOAD_SIMPLE, "Downloads", dirs::download_dir()),
        (ic::FILE_TEXT, "Documents", dirs::document_dir()),
        (ic::IMAGE, "Pictures", dirs::picture_dir()),
        (ic::MUSIC_NOTES, "Music", dirs::audio_dir()),
        (ic::FILM_STRIP, "Videos", dirs::video_dir()),
    ] {
        if let Some(path) = location
            && path.is_dir()
        {
            result.push((icon, name.into(), path));
        }
    }
    result
}

impl Explorer {
    pub fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let w = r.width();
        ui.set_min_width(w);
        ui.set_clip_rect(ui.clip_rect().intersect(r));
        line(ui, r.right_top(), r.right_bottom());
        let mut top = r.top() + 5.;
        if let Some(item) =
            history_button(ui, self.recents(), Kind::File, area(8., top, w - 16., 30.))
        {
            self.open_recent(ui.ctx(), item);
        }
        top += 34.;
        self.navigation_tree(ui, area(0., top, w, r.bottom() - top - 58.));
        let bottom = area(12., r.bottom() - 50., w - 24., 38.);
        line(
            ui,
            pos2(18., bottom.top() - 8.),
            pos2(w - 18., bottom.top() - 8.),
        );
        let res = ui.allocate_rect(bottom, Sense::click());
        if res.hovered() {
            ui.painter().rect_filled(bottom, 6, HOVER);
        }
        centered(ui, pos2(34., bottom.center().y), ic::GEAR_SIX, 20., MUTED);
        label(
            ui,
            area(54., bottom.top(), w - 65., 38.),
            "Options",
            14.,
            INK,
        );
        Popup::menu(&res).align(RectAlign::TOP_START).show(|ui| {
            ui.set_min_width(256.);
            ui.spacing_mut().item_spacing.y = 3.;
            ui.strong("Appearance");
            for (classic, title) in [(false, "Windows 11"), (true, "Windows 10")] {
                if ui
                    .selectable_label(self.classic == classic, title)
                    .clicked()
                {
                    self.classic = classic;
                    if let Err(e) = crate::platform::save_style(classic) {
                        self.error = Some(e.to_string());
                    }
                    ui.close();
                }
            }
            ui.separator();
            ui.strong("File icon theme");
            for theme in IconTheme::ALL {
                if theme.option(ui, theme == self.icon_theme) {
                    self.icon_theme = theme;
                    if let Err(err) = crate::platform::save_icon_theme(theme.id()) {
                        self.error = Some(err.to_string());
                    }
                    ui.close();
                }
            }
            ui.separator();
            let mut preview = self.click_preview();
            if ui
                .checkbox(&mut preview, "Preview files on single click")
                .changed()
            {
                self.set_click_preview(preview);
            }
            let mut icons_only = self.icons_only();
            if ui
                .checkbox(&mut icons_only, "Icons only in toolbar")
                .changed()
            {
                self.set_icons_only(icons_only);
            }
            self.visibility_options(ui);
            if ui
                .checkbox(&mut self.quick_access, "Show Quick Access")
                .changed()
                && let Err(err) = crate::platform::save_quick_access(self.quick_access)
            {
                self.error = Some(err.to_string());
            }
        });
    }

    pub fn navigation(&mut self, ui: &mut Ui, r: Rect) {
        let mut x = r.left() + 14.;
        let y = r.center().y - 17.;
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(r, 0, PALE);
        let editing = self.editor.is_some();
        let has_doc = self.editor.as_ref().is_some_and(|e| e.has_document());
        let dirty = self.editor.as_ref().is_some_and(|e| e.dirty());
        let editor_busy = self.editor.as_ref().is_some_and(|e| e.busy());
        let b = &self.browser;
        let nav_buttons = [
            (
                ic::ARROW_LEFT,
                if editing {
                    "Back   Esc"
                } else {
                    "Back   Alt+Left"
                },
                if editing {
                    !editor_busy
                } else {
                    !b.back().is_empty()
                },
            ),
            (
                ic::ARROW_RIGHT,
                "Forward   Alt+Right",
                !editing && !b.forward().is_empty(),
            ),
            (
                ic::ARROW_UP,
                "Up   Alt+Up",
                !editing && b.parent().is_some(),
            ),
        ];
        for (i, (icon, hint, enabled)) in nav_buttons.into_iter().enumerate() {
            if icon_button(ui, area(x, y, 33., 34.), icon, hint, enabled, false) {
                match i {
                    0 if editing => {
                        if let Some(editor) = &mut self.editor {
                            editor.request_back();
                        }
                    }
                    0 => self.history(&ctx, true),
                    1 => self.history(&ctx, false),
                    _ => self.up(&ctx),
                }
            }
            x += 36.;
        }
        // Keep Save, Copy, Copy as path and Terminal to the left of Reload in both folder and file views.
        let mut copy_doc = false;
        let mut copy_items = false;
        let mut copy_path = false;
        let mut term = false;
        if icon_button(
            ui,
            area(x, y, 33., 34.),
            ic::FLOPPY_DISK,
            if dirty {
                "Save (unsaved changes)   Ctrl+S"
            } else {
                "Save   Ctrl+S"
            },
            editing && has_doc && !editor_busy,
            dirty,
        ) && let Some(editor) = &mut self.editor
        {
            editor.save_document();
        }
        x += 34.;
        let can_copy_items = !editing && self.writable_folder() && self.browser.has_selection();
        if icon_button(
            ui,
            area(x, y, 33., 34.),
            ic::COPY,
            if editing {
                "Copy document text"
            } else {
                "Copy   Ctrl+C"
            },
            if editing {
                has_doc && !editor_busy
            } else {
                can_copy_items
            },
            false,
        ) {
            if editing {
                copy_doc = true;
            } else {
                copy_items = true;
            }
        }
        x += 34.;
        if icon_button(
            ui,
            area(x, y, 33., 34.),
            ic::LINK_SIMPLE,
            "Copy as path   Ctrl+Shift+C",
            true,
            false,
        ) {
            copy_path = true;
        }
        x += 34.;
        if icon_button(
            ui,
            area(x, y, 33., 34.),
            ic::TERMINAL_WINDOW,
            "Open in terminal",
            self.archive().is_none(),
            false,
        ) {
            term = true;
        }
        x += 36.;
        if copy_doc
            && let Some(text) = self
                .editor
                .as_ref()
                .and_then(|e| e.document_text().map(str::to_owned))
        {
            ctx.copy_text(text);
        }
        if copy_items {
            self.copy(&ctx, false);
        }
        if copy_path {
            if let Some(path) = self
                .editor
                .as_ref()
                .and_then(|e| e.document_path().map(PathBuf::from))
            {
                ctx.copy_text(path.to_string_lossy().into_owned());
            } else {
                self.copy_path(&ctx);
            }
        }
        if term {
            self.terminal_here();
        }
        if icon_button(
            ui,
            area(x, y, 33., 34.),
            ic::ARROW_CLOCKWISE,
            if has_doc {
                "Reload file from disk   F5"
            } else {
                "Refresh   F5"
            },
            !editor_busy,
            false,
        ) {
            if has_doc {
                if let Some(editor) = &mut self.editor {
                    editor.reload_document();
                }
            } else {
                self.refresh(&ctx);
            }
        }
        x += 42.;

        let find_tools_width = if editing { 156. } else { 0. };
        let search_width = if editing {
            (r.width() * 0.18).clamp(130., 220.)
        } else {
            (r.width() * 0.27).clamp(150., 300.)
        };
        let search_right = r.right() - 14. - find_tools_width;
        let search = area(search_right - search_width, y, search_width, 34.);
        let lang_gap = if has_doc { 6. } else { 0. };
        let lang_width = if has_doc { 78. } else { 0. };
        let address_right = search.left() - 10. - lang_width - lang_gap;
        let address = area(x, y, (address_right - x).max(80.), 34.);
        let doc_path = self
            .editor
            .as_ref()
            .and_then(|e| e.document_path().map(PathBuf::from));
        self.path_bar(ui, address, doc_path.as_deref());
        if let Some(item) = history_button(
            ui,
            self.recents(),
            Kind::Folder,
            area(address.right() - 30., y + 3., 28., 28.),
        ) {
            match item.kind {
                Kind::Address => {
                    self.address = Some(item.value);
                    self.focus_address = true;
                }
                Kind::Folder => {
                    self.visit(&ctx, PathBuf::from(item.value));
                }
                _ => {
                    self.open_recent(&ctx, item);
                }
            }
        }
        if has_doc {
            let lang_rect = area(address.right() + lang_gap, y, lang_width, 34.);
            let id = Id::new("editor-language");
            let popup_id = id.with("menu");
            let is_open = Popup::is_id_open(ui.ctx(), popup_id);
            self.input_bg(ui, lang_rect, is_open);
            if let Some(editor) = &mut self.editor {
                let res = ui
                    .interact(lang_rect, id, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(editor.language_tooltip());
                if res.hovered() && !is_open {
                    ui.painter().rect_filled(lang_rect, 4, HOVER);
                }
                if let Some(current) = editor.language() {
                    label(
                        ui,
                        lang_rect
                            .with_min_x(lang_rect.left() + 10.)
                            .with_max_x(lang_rect.right() - 22.),
                        current.Name(),
                        14.,
                        INK,
                    );
                    centered(
                        ui,
                        lang_rect.right_center() - vec2(12., 0.),
                        ic::CARET_DOWN,
                        12.,
                        MUTED,
                    );
                    let mut chosen = None;
                    Popup::menu(&res).id(popup_id).show(|ui| {
                        ui.set_min_width(120.);
                        for &choice in crate::editor::Editor::language_choices() {
                            if ui
                                .selectable_label(choice == current, choice.Name())
                                .clicked()
                            {
                                chosen = Some(choice);
                                ui.close();
                            }
                        }
                    });
                    if let Some(choice) = chosen {
                        editor.set_language(choice);
                    }
                }
            }
        }

        let search_id = Id::new("search");
        let focused = ui.memory(|m| m.has_focus(search_id));
        self.input_bg(ui, search, focused);
        centered(
            ui,
            search.left_center() + vec2(19., 0.),
            ic::MAGNIFYING_GLASS,
            18.,
            MUTED,
        );
        if let Some((editor, history)) = self.editor_with_history() {
            let hint = if editor.has_document() {
                "Find text"
            } else {
                "Find in folder"
            };
            let edit = ui.put(
                area(search.left() + 34., y + 4., search.width() - 92., 26.),
                TextEdit::singleline(editor.query_mut())
                    .id(search_id)
                    .frame(false)
                    .hint_text(hint),
            );
            let status_tip = editor.match_status();
            if let Some(status) = &status_tip {
                edit.clone().on_hover_text(status);
            }
            if editor.take_focus_request() {
                focus_all(ui, &edit, editor.query().chars().count());
            }
            if super::recents::input_finished(&edit) && !editor.query().is_empty() {
                history.Remember(Kind::Find, editor.query());
            }
            let selected = history_button(
                ui,
                history,
                Kind::Find,
                area(search.right() - 30., y + 3., 28., 28.),
            );
            let clear = !editor.query().is_empty()
                && icon_button(
                    ui,
                    area(search.right() - 56., y + 4., 26., 26.),
                    ic::X,
                    "Clear find",
                    true,
                    false,
                );
            if let Some(item) = selected {
                *editor.query_mut() = item.value;
                history.Remember(Kind::Find, editor.query());
                editor.apply_find();
            } else if clear {
                editor.query_mut().clear();
                editor.apply_find();
            } else if edit.changed() {
                editor.apply_find();
            } else if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                editor.submit_find(&ctx, history);
            }
            // Compact icon-only find/replace controls integrated right of search.
            let mut tx = search.right() + 6.;
            let ty = y + 3.;
            let draw_toggle = |ui: &mut Ui, x: f32, text: &str, tip: &str, active: bool| -> bool {
                let rect = area(x, ty, 24., 28.);
                let res = ui
                    .allocate_rect(rect, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(tip);
                if active {
                    ui.painter().rect_filled(rect, 4, ACTIVE);
                } else if res.hovered() {
                    ui.painter().rect_filled(rect, 4, HOVER);
                }
                centered(
                    ui,
                    rect.center(),
                    text,
                    12.,
                    if active { BLUE } else { INK },
                );
                res.clicked()
            };
            let mut changed = false;
            let case_active = *editor.query_case();
            if draw_toggle(ui, tx, "Aa", "Match case", case_active) {
                *editor.query_case() = !case_active;
                changed = true;
            }
            tx += 25.;
            let whole_active = *editor.query_whole();
            if draw_toggle(ui, tx, "W", "Whole words", whole_active) {
                *editor.query_whole() = !whole_active;
                changed = true;
            }
            tx += 25.;
            let regex_active = *editor.query_regex();
            if draw_toggle(ui, tx, ".*", "Regular expression", regex_active) {
                *editor.query_regex() = !regex_active;
                changed = true;
            }
            tx += 25.;
            if changed {
                editor.apply_find();
            }
            let prev_tip = status_tip
                .as_deref()
                .map_or_else(|| "Previous match".into(), |s| format!("Previous ({s})"));
            let next_tip = status_tip
                .as_deref()
                .map_or_else(|| "Next match   F3".into(), |s| format!("Next ({s})   F3"));
            if icon_button(
                ui,
                area(tx, ty, 24., 28.),
                ic::ARROW_UP,
                &prev_tip,
                editor.has_document(),
                false,
            ) {
                editor.step_match(-1, history);
            }
            tx += 25.;
            if icon_button(
                ui,
                area(tx, ty, 24., 28.),
                ic::ARROW_DOWN,
                &next_tip,
                editor.has_document(),
                false,
            ) {
                editor.step_match(1, history);
            }
            tx += 25.;
            if icon_button(
                ui,
                area(tx, ty, 24., 28.),
                ic::ARROWS_LEFT_RIGHT,
                "Show/hide replace   Ctrl+H",
                true,
                editor.show_replace(),
            ) {
                editor.toggle_replace();
            }
        } else {
            let hint = if self.browser.is_pc() {
                "Search This PC".into()
            } else {
                let path = self.browser.folder();
                format!(
                    "Search {}",
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                )
            };
            let edit = ui.put(
                area(search.left() + 34., y + 4., search.width() - 92., 26.),
                TextEdit::singleline(self.browser.query_mut())
                    .id(search_id)
                    .frame(false)
                    .hint_text(hint),
            );
            if self.focus_search {
                focus_all(ui, &edit, self.browser.query().chars().count());
                self.focus_search = false;
            }
            if super::recents::input_finished(&edit) {
                self.remember_filter();
            }
            let selected = history_button(
                ui,
                self.recents(),
                Kind::Filter,
                area(search.right() - 30., y + 3., 28., 28.),
            );
            let clear = !self.browser.query().is_empty()
                && icon_button(
                    ui,
                    area(search.right() - 56., y + 4., 26., 26.),
                    ic::X,
                    "Clear search",
                    true,
                    false,
                );
            if let Some(item) = selected {
                *self.browser.query_mut() = item.value;
                self.remember_filter();
                self.browser.filter();
            } else if clear || (focused && ui.input(|i| i.key_pressed(Key::Escape))) {
                self.browser.clear_query();
                self.browser.filter();
            } else if edit.changed() {
                self.browser.filter();
            }
        }
        line(ui, r.left_bottom(), r.right_bottom());
    }

    fn input_bg(&self, ui: &Ui, r: Rect, focused: bool) {
        if self.classic {
            ui.painter().rect_filled(r, 0, WHITE);
            ui.painter().rect_stroke(
                r,
                0,
                Stroke::new(
                    1_f32,
                    if focused {
                        BLUE
                    } else {
                        Color32::from_gray(185)
                    },
                ),
                StrokeKind::Inside,
            );
        } else {
            field(ui, r, focused);
        }
    }

    fn path_bar(&mut self, ui: &mut Ui, r: Rect, doc_path: Option<&std::path::Path>) {
        self.input_bg(ui, r, self.address.is_some());
        let r = r.with_max_x(r.right() - 31.);
        if let Some(value) = &mut self.address {
            let edit = ui.put(
                r.shrink2(vec2(10., 6.)),
                TextEdit::singleline(value).id(Id::new("path")).frame(false),
            );
            if self.focus_address {
                focus_all(ui, &edit, value.chars().count());
                self.focus_address = false;
            } else if edit.lost_focus() {
                let address = self.address.take().unwrap();
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.submit_address(ui.ctx(), &address);
                }
            }
            return;
        }
        if doc_path.is_none() && self.browser.is_pc() {
            centered(ui, r.left_center() + vec2(20., 0.), ic::DESKTOP, 19., BLUE);
            label(ui, r.with_min_x(r.left() + 40.), "This PC", 14., INK);
            if ui
                .allocate_rect(r, Sense::click())
                .on_hover_cursor(CursorIcon::Text)
                .clicked()
            {
                self.edit_address();
            }
            return;
        }
        let target = doc_path
            .map(PathBuf::from)
            .unwrap_or_else(|| self.browser.folder().to_path_buf());
        centered(
            ui,
            r.left_center() + vec2(20., 0.),
            if doc_path.is_some() {
                ic::FILE_TEXT
            } else {
                ic::FOLDER_OPEN
            },
            19.,
            BLUE,
        );
        let mut room = r.width() - 48.;
        let mut crumbs = vec![];
        let pc = std::path::Path::new("");
        for p in target.ancestors().chain(cfg!(windows).then_some(pc)) {
            let name = if crate::platform::is_pc(p) {
                "This PC".into()
            } else {
                p.file_name().unwrap_or(p.as_os_str()).to_string_lossy()
            };
            let width = ui
                .painter()
                .layout_no_wrap(name.to_string(), FontId::proportional(14.), INK)
                .size()
                .x
                + 14.;
            if width > room && !crumbs.is_empty() {
                break;
            }
            crumbs.push((p.to_owned(), name.into_owned(), width.min(room)));
            room -= width + 16.;
        }
        let mut x = r.left() + 35.;
        for (path, name, width) in crumbs.into_iter().rev() {
            let last = path == target;
            let crumb = area(x, r.top() + 3., width, 28.);
            if !last {
                let res = ui
                    .allocate_rect(crumb, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if res.hovered() {
                    ui.painter().rect_filled(crumb, 4, HOVER);
                }
                if res.clicked() {
                    self.visit(ui.ctx(), path);
                }
                centered(
                    ui,
                    crumb.right_center() + vec2(8., 0.),
                    ic::CARET_RIGHT,
                    12.,
                    MUTED,
                );
            }
            label(
                ui,
                crumb.shrink2(vec2(7., 0.)),
                &name,
                14.,
                if last { INK } else { MUTED },
            );
            if last {
                break;
            }
            x += width + 16.;
        }
        let edit = Rect::from_min_max(pos2(x, r.top()), r.right_bottom());
        if ui
            .allocate_rect(edit, Sense::click())
            .on_hover_cursor(CursorIcon::Text)
            .on_hover_text("Edit path   Ctrl+L")
            .clicked()
        {
            self.edit_address();
        }
    }
}

//-------------------------------------------------------------------------------------------------
