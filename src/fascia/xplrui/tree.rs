// tree.rs --------------------------------------------------------------------------------------------------------
use super::*;
use crate::{platform, tree::Node};

// Sidebar folder and sibling file tree rendering.

impl Explorer {
    pub(super) fn navigation_tree(&mut self, ui: &mut Ui, r: Rect) {
        let active = self.viewing().map(PathBuf::from);
        self.tree.sync(ui.ctx(), &self.browser, active.as_deref());
        let mut tree = ui.new_child(UiBuilder::new().max_rect(r));
        tree.spacing_mut().item_spacing = Vec2::ZERO;
        let height = if self.compact() { 24. } else { 32. };
        let shortcuts = if self.quick_access {
            1 + self.places.len()
        } else {
            0
        };
        let total = shortcuts + self.tree.rows().len();
        let mut scroll = ScrollArea::vertical()
            .id_salt("tree")
            .scroll_source(scroll_area::ScrollSource {
                drag: false,
                ..Default::default()
            })
            .auto_shrink([false, false]);
        if let Some(i) = self.tree.take_reveal() {
            let offset = scroll_area::State::load(ui.ctx(), tree.make_persistent_id("tree"))
                .unwrap_or_default()
                .offset
                .y;
            let y = (shortcuts + i) as f32 * height;
            let margin = (3. * height).min((r.height() - height).max(0.) / 2.);
            let top = (y - margin).max(0.);
            let bottom = (y + height + margin - r.height()).max(0.).min(top);
            scroll = scroll.vertical_scroll_offset(offset.clamp(bottom, top));
        }
        let mut visit = None;
        let mut toggle = None;
        let mut select = None;
        scroll.show_rows(&mut tree, height, total, |ui, rows| {
            for i in rows {
                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                if i < shortcuts {
                    if i == 0 {
                        centered(ui, row.left_center() + vec2(23., 0.), ic::STAR, 17., BLUE);
                        label(
                            ui,
                            row.with_min_x(row.left() + 40.),
                            "Quick access",
                            14.,
                            INK,
                        );
                    } else {
                        let (icon, name, path) = &self.places[i - 1];
                        let res = ui
                            .interact(
                                row,
                                ui.make_persistent_id(("shortcut", path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(path.display().to_string());
                        if res.hovered() {
                            ui.painter()
                                .rect_filled(row.shrink2(vec2(7., 1.)), 6, HOVER);
                        }
                        centered(ui, row.left_center() + vec2(43., 0.), icon, 17., BLUE);
                        label(ui, row.with_min_x(row.left() + 60.), name, 14., INK);
                        if res.clicked() {
                            visit = Some(path.clone());
                        }
                    }
                    continue;
                }
                let node = &self.tree.rows()[i - shortcuts];
                let indent = (node.depth as f32 * 15.).min((row.width() - 132.).max(0.));
                let left = row.left() + 9. + indent;
                let y = row.center().y;
                let radius = if self.classic { 0 } else { 6 };
                let bg = row.shrink2(vec2(6., 1.));
                let text_rect = bg.with_min_x(left + 51.);
                if node.depth > 0 {
                    let guide = left - 5.;
                    line(ui, pos2(guide, row.top()), pos2(guide, row.bottom()));
                }
                match &node.node {
                    Node::Folder(path) => {
                        let expanded = self.tree.expanded(path);
                        let current = path == self.browser.folder();
                        let pc = platform::is_pc(path);
                        let root = path.parent().is_none();
                        let name = if pc {
                            "This PC".into()
                        } else {
                            path.file_name()
                                .unwrap_or(path.as_os_str())
                                .to_string_lossy()
                        };
                        let arrow = area(left, row.top(), 22., height);
                        let fold = ui
                            .interact(
                                arrow,
                                ui.make_persistent_id(("expand", path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let res = ui
                            .interact(
                                row.with_min_x(arrow.right()),
                                ui.make_persistent_id(("folder", path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if pc {
                                "This PC".into()
                            } else {
                                path.display().to_string()
                            });
                        let selected = current && active.is_none();
                        if selected || res.hovered() || fold.hovered() {
                            ui.painter().rect_filled(
                                bg,
                                radius,
                                if selected { ACTIVE } else { HOVER },
                            );
                        }
                        centered(
                            ui,
                            arrow.center(),
                            if expanded {
                                ic::CARET_DOWN
                            } else {
                                ic::CARET_RIGHT
                            },
                            13.,
                            if fold.hovered() { BLUE } else { MUTED },
                        );
                        let center = pos2(left + 34., y);
                        if root {
                            centered(
                                ui,
                                center,
                                if pc { ic::DESKTOP } else { ic::HARD_DRIVE },
                                19.,
                                BLUE,
                            );
                        } else {
                            self.icon_theme
                                .folder(ui, center, 18., &name.to_lowercase(), expanded);
                        }
                        label(ui, text_rect, &name, 14., if current { BLUE } else { INK });
                        if fold.clicked() {
                            toggle = Some(path.clone());
                        }
                        if res.clicked() {
                            visit = Some(path.clone());
                        }
                    }
                    Node::File(index) => {
                        let file = &self.browser.entries()[*index];
                        let selected = active.as_ref() == Some(&file.path);
                        let res = ui
                            .interact(
                                row,
                                ui.make_persistent_id(("tree-file", &file.path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(&file.name);
                        if selected || res.hovered() {
                            ui.painter().rect_filled(
                                bg,
                                radius,
                                if selected { ACTIVE } else { HOVER },
                            );
                        }
                        self.icon_theme.item(ui, pos2(left + 34., y), 18., file);
                        label(
                            ui,
                            text_rect,
                            self.display_name(file),
                            13.,
                            if selected {
                                BLUE
                            } else if file.hidden {
                                MUTED
                            } else {
                                INK
                            },
                        );
                        if res.clicked() {
                            select = Some(*index);
                        }
                    }
                    Node::Note(note) => {
                        label(ui, bg.with_min_x(left + 12.), note, 12., MUTED);
                        ui.interact(row, ui.make_persistent_id(("note", i)), Sense::hover())
                            .on_hover_text(note);
                    }
                }
            }
        });
        if let Some(path) = toggle {
            self.tree.toggle(&path);
        }
        if let Some(path) = visit {
            self.visit(ui.ctx(), path);
        }
        if let Some(index) = select {
            self.view_file(ui.ctx(), index);
        }
    }
}

//-------------------------------------------------------------------------------------------------
