// toolbar.rs -----------------------------------------------------------------------------------------------------
use super::*;

// Toolbar commands, context menus and view options.

impl Explorer {
    pub fn toolbar(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let n = self.browser.selected_count();
        let pc = self.browser.is_pc();
        let text_file = n == 1
            && !self
                .browser
                .entry(self.browser.first_selected().unwrap())
                .folder;
        let mut x = r.left() + 18.;
        let y = r.center().y;
        if self.classic {
            ui.painter().rect_filled(r, 0, Color32::from_gray(246));
        }
        if pc {
            label(
                ui,
                area(x + 4., r.top(), 190., r.height()),
                "Devices and drives",
                19.,
                INK,
            );
            x += 195.;
        }
        let actions = [
            (ic::FOLDER_PLUS, "New folder", "Ctrl+Shift+N", true),
            (ic::SCISSORS, "Cut", "Ctrl+X", n > 0),
            (ic::COPY, "Copy", "Ctrl+C", n > 0),
            (ic::CLIPBOARD, "Paste", "Ctrl+V", self.clipboard.is_some()),
            (ic::PENCIL_SIMPLE, "Rename", "F2", n == 1),
            (ic::TRASH, "Trash", "Delete", n > 0),
            (ic::FILE_ARROW_UP, "Move to", "Ctrl+M", n > 0),
            (ic::LINK_SIMPLE, "Copy as path", "Ctrl+Shift+C", true),
            (ic::TERMINAL_WINDOW, "Terminal", "Open in terminal", true),
            (ic::NOTE, "Edit text", "F4", text_file),
            (ic::FILE_SEARCH, "Find text", "Ctrl+Shift+F", n <= 1),
        ];
        let compact = r.width() < if self.classic { 866. } else { 688. };
        for (i, (icon, title, key, enabled)) in actions.into_iter().enumerate() {
            if pc && (n != 1 || !matches!(i, 7 | 8 | 10)) {
                continue;
            }
            let hint = format!("{title}    {key}");
            let clicked = if self.classic && !compact {
                let width = if i == 0 || i == 7 { 80. } else { 58. };
                let tile = area(x, y - 32., width, 64.);
                let res = ui
                    .allocate_rect(
                        tile,
                        if enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    )
                    .on_hover_text(hint);
                if enabled && res.hovered() {
                    ui.painter().rect_filled(tile, 0, ACTIVE);
                }
                let color = if i == 5 { RED } else { BLUE };
                centered(
                    ui,
                    pos2(tile.center().x, y - 10.),
                    icon,
                    25.,
                    if enabled { color } else { Color32::GRAY },
                );
                centered(
                    ui,
                    pos2(tile.center().x, y + 16.),
                    title,
                    12.,
                    if enabled { INK } else { Color32::GRAY },
                );
                x += width;
                enabled && res.clicked()
            } else if i == 0 && !compact {
                let tile = area(x, y - 17., 118., 34.);
                let res = ui
                    .allocate_rect(tile, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(hint);
                ui.painter().rect_filled(
                    tile,
                    7,
                    if res.hovered() {
                        Color32::from_rgb(27, 77, 187)
                    } else {
                        BLUE
                    },
                );
                centered(ui, tile.left_center() + vec2(20., 0.), icon, 18., WHITE);
                centered(ui, tile.center() + vec2(11., 0.), title, 14., WHITE);
                x += 132.;
                res.clicked()
            } else {
                let clicked =
                    icon_button(ui, area(x, y - 16., 32., 32.), icon, &hint, enabled, false);
                x += if compact { 33. } else { 37. };
                if i == 5 && !compact {
                    line(ui, pos2(x + 4., y - 11.), pos2(x + 4., y + 11.));
                    x += 14.;
                }
                clicked
            };
            if clicked {
                match i {
                    0 => self.prompt(Dialog::Create),
                    1 => self.copy(&ctx, true),
                    2 => self.copy(&ctx, false),
                    3 => self.paste(&ctx),
                    4 => self.rename(),
                    5 => self.trash(),
                    6 => self.move_to(),
                    7 => self.copy_path(&ctx),
                    8 => self.terminal_here(),
                    9 => self.edit(),
                    _ => self.find_in_files(),
                }
            }
        }

        let right = r.right() - 18.;
        let sort = area(right - 153., y - 16., 32., 32.);
        let response = ui
            .allocate_rect(sort, Sense::click())
            .on_hover_text("Sort by");
        centered(ui, sort.center(), ic::ARROWS_DOWN_UP, 18., INK);
        Popup::menu(&response).show(|ui| {
            for (sort, name) in [
                (Sort::Name, "Name"),
                (Sort::Modified, "Date modified"),
                (Sort::Kind, "Type"),
                (Sort::Size, "Size"),
            ] {
                if pc && matches!(sort, Sort::Modified | Sort::Size) {
                    continue;
                }
                if ui
                    .selectable_label(self.browser.sort() == sort, name)
                    .clicked()
                {
                    self.browser.sort_by(sort);
                    ui.close();
                }
            }
            ui.separator();
            for desc in [false, true] {
                if ui
                    .selectable_label(
                        self.browser.descending() == desc,
                        if desc { "Descending" } else { "Ascending" },
                    )
                    .clicked()
                {
                    if self.browser.descending() != desc {
                        self.browser.sort_by(self.browser.sort());
                    }
                    ui.close();
                }
            }
        });
        ui.painter().rect_filled(
            area(right - 115., y - 18., 72., 36.),
            if self.classic { 0 } else { 8 },
            PALE,
        );
        for (grid, icon, hint, x) in [
            (false, ic::LIST, "List view", right - 113.),
            (true, ic::SQUARES_FOUR, "Grid view", right - 79.),
        ] {
            if icon_button(
                ui,
                area(x, y - 16., 34., 32.),
                icon,
                hint,
                true,
                self.grid == grid,
            ) {
                self.grid = grid;
                self.browser.reveal_cursor_or_start();
            }
        }
        let info = area(right - 32., y - 16., 32., 32.);
        let response = ui
            .allocate_rect(info, Sense::click())
            .on_hover_text("Properties");
        centered(ui, info.center(), ic::INFO, 19., INK);
        Popup::menu(&response).show(|ui| {
            ui.set_max_width(360.);
            if n == 1 {
                let entry = self.browser.entry(self.browser.first_selected().unwrap());
                ui.strong(&entry.name);
                ui.label(&entry.kind);
                if let Some(size) = entry.size {
                    ui.label(format_size(size));
                }
                ui.label(&entry.date);
                ui.label(entry.path.display().to_string());
            } else {
                ui.strong(if self.browser.is_pc() {
                    "This PC".to_string()
                } else {
                    self.browser.folder().display().to_string()
                });
                ui.label(count(if n == 0 {
                    self.browser.visible_len()
                } else {
                    n
                }));
            }
        });
        line(ui, r.left_bottom(), r.right_bottom());
    }

    pub fn menu(&mut self, ui: &mut Ui, index: usize) {
        let ctx = ui.ctx().clone();
        let single = self.browser.selected_count() == 1;
        let folder = self.browser.entry(index).folder;
        ui.set_min_width(176.);
        let command = |ui: &mut Ui, glyph: &str, name: &str| {
            if ui.button(format!("{glyph}   {name}")).clicked() {
                ui.close();
                true
            } else {
                false
            }
        };
        if single && command(ui, ic::FOLDER_OPEN, "Open") {
            self.open(&ctx, index);
        }
        if single && !folder && command(ui, ic::NOTE, "View / edit text") {
            self.edit();
        }
        if single && command(ui, ic::FILE_SEARCH, "Find and replace…") {
            self.find_in_files();
        }
        if single && folder && command(ui, ic::TERMINAL_WINDOW, "Open in terminal") {
            self.terminal(&self.browser.entry(index).path.clone());
        }
        if self.browser.is_pc() {
            if command(ui, ic::LINK_SIMPLE, "Copy as path") {
                self.copy_path(&ctx);
            }
            return;
        }
        ui.separator();
        if command(ui, ic::SCISSORS, "Cut") {
            self.copy(&ctx, true);
        }
        if command(ui, ic::COPY, "Copy") {
            self.copy(&ctx, false);
        }
        if command(ui, ic::LINK_SIMPLE, "Copy as path") {
            self.copy_path(&ctx);
        }
        if command(ui, ic::FILE_ARROW_UP, "Move to…") {
            self.move_to();
        }
        if single && command(ui, ic::PENCIL_SIMPLE, "Rename") {
            self.rename();
        }
        ui.separator();
        if command(ui, ic::TRASH, "Move to trash") {
            self.trash();
        }
    }
}

//-------------------------------------------------------------------------------------------------
