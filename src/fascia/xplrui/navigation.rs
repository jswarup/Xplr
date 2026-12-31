// navigation.rs --------------------------------------------------------------------------------------------------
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
        ui.painter()
            .rect_filled(r, 0, if self.classic { WHITE } else { PALE });
        line(ui, r.right_top(), r.right_bottom());
        folder_icon(ui, pos2(36., 33.), 30., true);
        label(ui, area(62., 0., w - 68., 66.), "Xplr", 24., INK);
        self.navigation_tree(ui, area(0., 66., w, r.height() - 126.));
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
            if ui
                .checkbox(self.browser.show_hidden_mut(), "Show hidden items")
                .changed()
            {
                self.browser.filter();
            }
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
        let x = r.left() + 14.;
        let y = r.top() + 16.;
        let ctx = ui.ctx().clone();
        let b = &self.browser;
        let buttons = [
            (ic::ARROW_LEFT, "Back   Alt+Left", !b.back().is_empty()),
            (
                ic::ARROW_RIGHT,
                "Forward   Alt+Right",
                !b.forward().is_empty(),
            ),
            (ic::ARROW_UP, "Up   Alt+Up", b.parent().is_some()),
            (ic::ARROW_CLOCKWISE, "Refresh   F5", true),
        ];
        for (i, (icon, hint, enabled)) in buttons.into_iter().enumerate() {
            if icon_button(
                ui,
                area(x + 36. * i as f32, y, 33., 34.),
                icon,
                hint,
                enabled,
                false,
            ) {
                match i {
                    0 => self.history(&ctx, true),
                    1 => self.history(&ctx, false),
                    2 => self.up(&ctx),
                    _ => self.refresh(&ctx),
                }
            }
        }
        let search_width = (r.width() * 0.27).clamp(150., 300.);
        let search = area(r.right() - search_width - 20., y - 2., search_width, 38.);
        let address = area(x + 154., y - 2., search.left() - x - 166., 38.);
        self.path_bar(ui, address);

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
        let hint = if crate::platform::is_pc(self.browser.folder()) {
            "Search drives"
        } else {
            "Search folder"
        };
        let edit = ui.put(
            area(search.left() + 34., y + 4., search.width() - 60., 26.),
            TextEdit::singleline(self.browser.query_mut())
                .id(search_id)
                .frame(false)
                .hint_text(hint),
        );
        if self.focus_search {
            focus_all(ui, &edit, self.browser.query().chars().count());
            self.focus_search = false;
        }
        let clear = !self.browser.query().is_empty()
            && icon_button(
                ui,
                area(search.right() - 29., y + 4., 26., 26.),
                ic::X,
                "Clear search",
                true,
                false,
            );
        if clear || (focused && ui.input(|i| i.key_pressed(Key::Escape))) {
            self.browser.clear_query();
            self.browser.filter();
        } else if edit.changed() {
            self.browser.filter();
        }
        line(ui, r.left_bottom(), r.right_bottom());
    }

    fn input_bg(&self, ui: &Ui, r: Rect, focused: bool) {
        if self.classic {
            ui.painter().rect_stroke(
                r,
                0,
                Stroke::new(1_f32, if focused { BLUE } else { MUTED }),
                StrokeKind::Inside,
            );
        } else {
            field(ui, r, focused);
        }
    }

    fn path_bar(&mut self, ui: &mut Ui, r: Rect) {
        self.input_bg(ui, r, self.address.is_some());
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
        if self.browser.is_pc() {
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
        centered(
            ui,
            r.left_center() + vec2(20., 0.),
            ic::FOLDER_OPEN,
            19.,
            BLUE,
        );
        let mut room = r.width() - 48.;
        let mut crumbs = vec![];
        for p in self.browser.folder().ancestors() {
            let name = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy();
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
            let last = path == self.browser.folder();
            let crumb = area(x, r.top() + 5., width, 28.);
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
