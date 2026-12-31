// listing.rs -----------------------------------------------------------------------------------------------------
use super::*;

// Folder listing table and grid views.

fn columns(r: Rect, pc: bool) -> Vec<(Rect, Sort, &'static str)> {
    if pc {
        return vec![
            (
                area(r.left() + 22., r.top(), r.width() * 0.45, r.height()),
                Sort::Name,
                "Name",
            ),
            (
                area(r.center().x, r.top(), r.width() * 0.45, r.height()),
                Sort::Kind,
                "Type",
            ),
        ];
    }
    let mut right = r.right() - 18.;
    let mut result = Vec::new();
    for (width, limit, field, name) in [
        (86., 420., Sort::Size, "Size"),
        (126., 680., Sort::Kind, "Type"),
        (176., 525., Sort::Modified, "Date modified"),
    ] {
        if r.width() >= limit {
            right -= width;
            result.push((area(right, r.top(), width - 10., r.height()), field, name));
        }
    }
    result.push((
        area(r.left() + 22., r.top(), right - r.left() - 34., r.height()),
        Sort::Name,
        "Name",
    ));
    result
}

impl Explorer {
    pub(super) fn file_click(&mut self, ui: &Ui, res: &Response, pos: usize) {
        if res.clicked() {
            let m = ui.input(|i| i.modifiers);
            self.browser.select(pos, m.command, m.shift);
            if !m.command && !m.shift && !self.browser.entry(pos).folder {
                self.view_selected();
            }
        } else if res.secondary_clicked() && !self.browser.is_selected(pos) {
            self.browser.select(pos, false, false);
        }
        if res.double_clicked() && self.viewing().is_none() {
            self.open(ui.ctx(), pos);
        }
    }

    pub fn listing(&mut self, ui: &mut Ui, mut r: Rect) {
        let ctx = ui.ctx().clone();
        let classic = self.classic;
        if !self.grid {
            let header = area(
                r.left(),
                r.top(),
                r.width(),
                if classic { 30. } else { 38. },
            );
            ui.painter()
                .rect_filled(header, 0, if classic { WHITE } else { PALE });
            line(ui, header.left_bottom(), header.right_bottom());
            for (col, field, title) in columns(header, self.browser.is_pc()) {
                let sorted = field == self.browser.sort();
                let arrow = if self.browser.descending() {
                    ic::CARET_DOWN
                } else {
                    ic::CARET_UP
                };
                let title = if sorted {
                    format!("{title}   {arrow}")
                } else {
                    title.to_string()
                };
                let res = ui
                    .allocate_rect(col, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if res.clicked() {
                    self.browser.sort_by(field);
                }
                label(ui, col, &title, 13., if sorted { BLUE } else { MUTED });
            }
            r.min.y = header.bottom();
        }
        self.columns = if self.grid {
            (r.width() / 140.).floor().max(1.) as usize
        } else {
            1
        };
        let cols = self.columns;
        let total = self.browser.visible_len();
        let height = match (self.grid, classic) {
            (true, _) => 120.,
            (_, true) => 30.,
            _ => 43.,
        };
        let mut list = ui.new_child(UiBuilder::new().max_rect(r));
        list.spacing_mut().item_spacing.y = 0.;
        let background = list.interact(r, Id::new("empty"), Sense::click());
        if background.clicked() || background.secondary_clicked() {
            self.browser.clear();
        }
        background.context_menu(|ui| {
            if self.browser.is_pc() {
                if ui.button("Refresh").clicked() {
                    self.refresh(&ctx);
                    ui.close();
                }
                return;
            }
            if ui.button("New folder").clicked() {
                self.prompt(Dialog::Create);
                ui.close();
            }
            if ui
                .add_enabled(self.clipboard.is_some(), Button::new("Paste"))
                .clicked()
            {
                self.paste(&ctx);
                ui.close();
            }
            if ui.button("Find in folder…").clicked() {
                self.find_in_files();
                ui.close();
            }
            if ui.button("Open in terminal").clicked() {
                let folder = self.browser.folder().to_path_buf();
                self.terminal(&folder);
                ui.close();
            }
            if ui.button("Refresh").clicked() {
                self.refresh(&ctx);
                ui.close();
            }
        });
        if total == 0 {
            if !self.busy() && self.error.is_none() {
                let empty = self.browser.query().is_empty();
                let at = r.center() - vec2(0., 24.);
                centered(
                    ui,
                    at,
                    if empty {
                        ic::FOLDER_OPEN
                    } else {
                        ic::FILE_SEARCH
                    },
                    48.,
                    MUTED,
                );
                centered(
                    ui,
                    at + vec2(0., 46.),
                    if empty {
                        "This folder is empty"
                    } else {
                        "No matching items"
                    },
                    17.,
                    INK,
                );
            }
            return;
        }
        let id = "items";
        let mut scroll = ScrollArea::vertical()
            .scroll_source(scroll_area::ScrollSource {
                drag: false,
                ..Default::default()
            })
            .id_salt(id)
            .auto_shrink([false, false]);
        if let Some(pos) = self.browser.take_reveal() {
            let y = (pos / cols) as f32 * height;
            let state =
                scroll_area::State::load(&ctx, list.make_persistent_id(id)).unwrap_or_default();
            let offset = state.offset.y.clamp((y + height - r.height()).max(0.), y);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        scroll.show_rows(&mut list, height, total.div_ceil(cols), |ui, range| {
            for row in range {
                let (row_rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                let width = row_rect.width() / cols as f32;
                for col in 0..cols {
                    let pos = row * cols + col;
                    if pos >= total {
                        break;
                    }
                    let rect = area(
                        row_rect.left() + col as f32 * width,
                        row_rect.top(),
                        width,
                        height,
                    );
                    let res =
                        ui.interact(rect, ui.make_persistent_id(("entry", pos)), Sense::click());
                    self.file_click(ui, &res, pos);
                    if res.hovered() || self.browser.is_selected(pos) {
                        ui.painter().rect_filled(
                            if classic {
                                rect
                            } else {
                                rect.shrink2(vec2(8., 1.))
                            },
                            if classic { 0 } else { 6 },
                            if self.browser.is_selected(pos) {
                                ACTIVE
                            } else {
                                PALE
                            },
                        );
                    }
                    let entry = self.browser.entry(pos);
                    let cut = self
                        .clipboard
                        .as_ref()
                        .is_some_and(|c| c.cut && c.paths.contains(&entry.path));
                    let color = if cut || entry.hidden { MUTED } else { INK };
                    if self.grid {
                        self.icon_theme
                            .item(ui, rect.center() - vec2(0., 12.), 50., entry);
                        let name = rect.shrink2(vec2(12., 0.)).with_min_y(rect.bottom() - 44.);
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(entry.name.clone(), FontId::proportional(14.), color)
                            .size()
                            .x;
                        label(
                            ui,
                            name.translate(vec2(((name.width() - text_width) * 0.5).max(0.), 0.)),
                            &entry.name,
                            14.,
                            color,
                        );
                    } else {
                        for (mut cell, field, _) in columns(rect, self.browser.is_pc()) {
                            match field {
                                Sort::Name => {
                                    self.icon_theme.item(
                                        ui,
                                        cell.left_center() + vec2(12., 0.),
                                        if classic { 19. } else { 24. },
                                        entry,
                                    );
                                    cell.min.x += if classic { 31. } else { 37. };
                                    label(ui, cell, &entry.name, 14., color);
                                }
                                Sort::Modified => label(ui, cell, &entry.date, 13., MUTED),
                                Sort::Kind => label(ui, cell, &entry.kind, 13., MUTED),
                                Sort::Size => {
                                    if let Some(n) = entry.size {
                                        label(ui, cell, &format_size(n), 13., MUTED);
                                    }
                                }
                            }
                        }
                    }
                    let res = res.on_hover_text(&entry.name);
                    res.context_menu(|ui| self.menu(ui, pos));
                }
            }
        });
    }
}

//-------------------------------------------------------------------------------------------------
