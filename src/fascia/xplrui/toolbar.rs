// toolbar.rs -----------------------------------------------------------------------------------------------------
use super::*;

// Toolbar commands, context menus and view options.

// Pair the menu label with its icon and a drop-down arrow.
fn menu_button(ui: &mut Ui, rect: Rect, icon: &str, text: &str) -> Response {
    let response = ui.allocate_rect(rect, Sense::click());
    if response.hovered() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response)) {
        ui.painter().rect_filled(rect, 4, HOVER);
    }
    centered(ui, rect.left_center() + vec2(16., 0.), icon, 18., BLUE);
    centered(ui, rect.center() + vec2(3., 0.), text, 14., INK);
    centered(
        ui,
        rect.right_center() - vec2(12., 0.),
        ic::CARET_DOWN,
        12.,
        MUTED,
    );
    response
}

impl Explorer {
    // Keep the same visibility controls in View and the sidebar options.
    pub(super) fn visibility_options(&mut self, ui: &mut Ui) {
        let mut extensions = self.extensions();
        if ui
            .checkbox(&mut extensions, "File name extensions")
            .changed()
        {
            self.set_extensions(extensions);
        }
        let mut hidden = self.browser.show_hidden();
        if ui.checkbox(&mut hidden, "Hidden items").changed() {
            self.browser.set_show_hidden(hidden);
        }
    }

    // Choose the layout independently of the command bar style.
    pub(super) fn view_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(204.);
        for view in View::ALL {
            if ui
                .selectable_label(
                    view == self.view(),
                    format!("{}   {}", view.icon(), view.name()),
                )
                .clicked()
            {
                self.set_view(view);
                ui.close();
            }
        }
        ui.separator();
        let mut compact = self.compact();
        if ui.checkbox(&mut compact, "Compact view").changed() {
            self.set_compact(compact);
        }
        self.visibility_options(ui);
    }

    // Offer the same ordering on the toolbar and the folder's context menu.
    pub(super) fn sort_menu(&mut self, ui: &mut Ui) {
        for (sort, name) in [
            (Sort::Name, "Name"),
            (Sort::Modified, "Date modified"),
            (Sort::Kind, "Type"),
            (Sort::Size, "Size"),
        ] {
            if self.browser.is_pc() && matches!(sort, Sort::Modified | Sort::Size) {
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
    }

    // The ribbon and command bar share actions and menus at every window width.
    pub fn toolbar(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let n = self.browser.selected_count();
        let pc = self.browser.is_pc();
        let archive = self.archive().is_some();
        let viewing = self.editor.is_some() || self.preview_path().is_some();
        let selected_entry =
            (n == 1).then(|| self.browser.entry(self.browser.first_selected().unwrap()));
        let image_file = selected_entry.is_some_and(crate::preview::supported);
        let text_file = selected_entry.is_some_and(|e| !e.folder);
        let mut x = r.left() + 12.;
        let y = r.center().y;
        if self.classic {
            ui.painter().rect_filled(r, 0, Color32::from_gray(246));
        }
        let icons_only = self.icons_only();
        if archive {
            if icons_only {
                let badge = area(x, y - 16., 32., 32.);
                ui.allocate_rect(badge, Sense::hover())
                    .on_hover_text("ZIP · Read-only");
                centered(ui, badge.center(), ic::PACKAGE, 22., BLUE);
                x += 38.;
            } else {
                centered(ui, pos2(x + 15., y), ic::PACKAGE, 23., BLUE);
                label(
                    ui,
                    area(x + 36., r.top(), 150., r.height()),
                    "ZIP · Read-only",
                    17.,
                    INK,
                );
                x += 190.;
            }
        } else if pc {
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
            (ic::FOLDER_PLUS, "New folder", "Ctrl+Shift+N", !viewing),
            (ic::SCISSORS, "Cut", "Ctrl+X", !viewing && n > 0),
            (ic::COPY, "Copy", "Ctrl+C", !viewing && n > 0),
            (
                ic::CLIPBOARD,
                "Paste",
                "Ctrl+V",
                !viewing && self.clipboard.is_some(),
            ),
            (ic::PENCIL_SIMPLE, "Rename", "F2", !viewing && n == 1),
            (ic::TRASH, "Trash", "Delete", !viewing && n > 0),
            (ic::FILE_ARROW_UP, "Move to", "Ctrl+M", !viewing && n > 0),
            (ic::LINK_SIMPLE, "Copy as path", "Ctrl+Shift+C", true),
            (ic::TERMINAL_WINDOW, "Terminal", "Open in terminal", true),
            if image_file {
                (ic::IMAGE, "View image", "Space / F4", !viewing)
            } else {
                (ic::NOTE, "Edit text", "F4", !viewing && text_file)
            },
            (ic::FILE_SEARCH, "Find text", "Ctrl+Shift+F", n <= 1),
        ];
        let compact = r.width() < if self.classic { 960. } else { 780. };
        for (i, (icon, title, key, enabled)) in actions.into_iter().enumerate() {
            if archive && i != 7 || pc && (n != 1 || !matches!(i, 7 | 8 | 10)) {
                continue;
            }
            let hint = format!("{title}    {key}");
            let clicked = if self.classic && !compact && !icons_only {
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
                    ui.painter().rect_filled(tile, 2, ACTIVE);
                }
                if i == 0 || i == 5 || i == 8 {
                    let divider = tile.right() + 3.;
                    line(ui, pos2(divider, y - 23.), pos2(divider, y + 23.));
                    x += 6.;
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
            } else if i == 0 && !icons_only {
                let tile = area(x, y - 17., 110., 34.);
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
                let res = if enabled {
                    res.on_hover_cursor(CursorIcon::PointingHand)
                } else {
                    res
                };
                if enabled && res.hovered() {
                    ui.painter().rect_filled(tile, 4, HOVER);
                }
                centered(
                    ui,
                    tile.left_center() + vec2(18., 0.),
                    icon,
                    20.,
                    if enabled { BLUE } else { Color32::GRAY },
                );
                centered(
                    ui,
                    tile.center() + vec2(11., 0.),
                    title,
                    14.,
                    if enabled { INK } else { Color32::GRAY },
                );
                x += 116.;
                line(ui, pos2(x, y - 11.), pos2(x, y + 11.));
                x += 5.;
                enabled && res.clicked()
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

        let right = r.right() - 12.;
        if icons_only {
            let sort = area(right - 112., y - 16., 32., 32.);
            let response = ui.allocate_rect(sort, Sense::click()).on_hover_text("Sort");
            if response.hovered()
                || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response))
            {
                ui.painter().rect_filled(sort, 4, HOVER);
            }
            centered(ui, sort.center(), ic::ARROWS_DOWN_UP, 18., BLUE);
            Popup::menu(&response).show(|ui| self.sort_menu(ui));
            let view = area(right - 76., y - 16., 32., 32.);
            let response = ui.allocate_rect(view, Sense::click()).on_hover_text("View");
            if response.hovered()
                || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response))
            {
                ui.painter().rect_filled(view, 4, HOVER);
            }
            centered(ui, view.center(), self.view().icon(), 18., BLUE);
            Popup::menu(&response)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.view_menu(ui));
        } else {
            let sort = area(right - 228., y - 17., 90., 34.);
            let response = menu_button(ui, sort, ic::ARROWS_DOWN_UP, "Sort");
            Popup::menu(&response).show(|ui| self.sort_menu(ui));
            let view = area(right - 136., y - 17., 92., 34.);
            let response = menu_button(ui, view, self.view().icon(), "View");
            Popup::menu(&response)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.view_menu(ui));
        }
        line(ui, pos2(right - 39., y - 11.), pos2(right - 39., y + 11.));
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
        if self.archive().is_some() {
            if single && command(ui, ic::FOLDER_OPEN, if folder { "Open" } else { "Preview" }) {
                self.open(&ctx, index);
            }
            if command(ui, ic::LINK_SIMPLE, "Copy as path") {
                self.copy_path(&ctx);
            }
            return;
        }
        if single && command(ui, ic::FOLDER_OPEN, "Open") {
            self.open(&ctx, index);
        }
        if single
            && !folder
            && self.browsable(index)
            && command(ui, ic::ARROW_UP_RIGHT, "Open in default app")
        {
            self.open_external(&self.browser.entry(index).path.clone());
        }
        if single
            && !folder
            && command(
                ui,
                if crate::preview::supported(self.browser.entry(index)) {
                    ic::IMAGE
                } else {
                    ic::NOTE
                },
                if crate::preview::supported(self.browser.entry(index)) {
                    "Preview image"
                } else {
                    "View / edit text"
                },
            )
        {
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
