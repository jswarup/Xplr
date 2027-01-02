// mod.rs ---------------------------------------------------------------------------------------------------------
mod icons;
mod listing;
mod navigation;
mod recents;
pub(crate) mod style;
mod toolbar;
mod tree;

use std::path::PathBuf;

use eframe::egui::*;
use egui_phosphor::regular as ic;

use crate::{
    app::{Dialog, Explorer},
    browser::Sort,
    files::{self, Change, Entry, format_size},
    history::Kind,
};
pub use icons::IconTheme;
pub use listing::View;
pub use navigation::places;
pub(crate) use recents::history_input;
use style::*;
pub use style::{configure, window_icon};

// Desktop UI layout, panels, image preview pane and modal dialogs.

fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn line(ui: &Ui, from: Pos2, to: Pos2) {
    ui.painter()
        .line_segment([from, to], Stroke::new(1_f32, BORDER));
}

fn count(n: usize) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{n} items")
    }
}

impl Explorer {
    pub fn draw(&mut self, ctx: &Context) {
        self.poll();
        let had_popup = Popup::is_any_open(ctx);
        let viewing = self.editor.is_some() || self.preview_path().is_some();
        let editing = self.editor.is_some();
        if !viewing && !had_popup {
            self.shortcuts(ctx);
        }
        let tools = if editing {
            0.
        } else if self.classic && !self.icons_only() {
            72.
        } else {
            48.
        };
        TopBottomPanel::top("commands")
            .exact_height(52. + tools)
            .frame(Frame::NONE.fill(WHITE))
            .show(ctx, |ui| {
                if self.busy()
                    || self.dialog.is_some()
                    || self.preview.expanded()
                    || self.preview.saving()
                {
                    ui.disable();
                }
                let r = ui.max_rect();
                self.navigation(ui, r.with_max_y(r.top() + 52.));
                if !editing {
                    self.toolbar(ui, r.with_min_y(r.top() + 52.));
                }
            });
        let max_side = (ctx.content_rect().width() - 560.).clamp(162., 520.);
        SidePanel::left("folders")
            .default_width(240.)
            .width_range(162.0..=max_side)
            .frame(Frame::NONE.fill(WHITE))
            .show(ctx, |ui| {
                if self.busy()
                    || self.dialog.is_some()
                    || self.preview.expanded()
                    || self.preview.saving()
                {
                    ui.disable();
                }
                let rect = ui.max_rect();
                self.sidebar(ui, rect);
            });
        if let Some(path) = self.preview_path().map(PathBuf::from) {
            self.preview_pane(ctx, &path);
            return;
        }
        if let Some((editor, history)) = self.editor_with_history() {
            if editor.show(ctx, history, !had_popup) {
                self.editor = None;
                self.refresh(ctx);
            } else if let Some(path) = editor.document_path().map(PathBuf::from)
                && path.parent() != Some(self.browser.folder())
                && !self.busy()
                && self.error.is_none()
            {
                self.follow_document(ctx, &path);
            }
            return;
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(WHITE))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let w = rect.right();
                let side = rect.left();
                let mut main = ui.new_child(UiBuilder::new().max_rect(rect));
                if self.busy() || self.dialog.is_some() {
                    main.disable();
                }
                let bottom = rect.bottom() - 34.;
                let base = rect.top();
                let top = if self.error.is_some() {
                    base + 44.
                } else {
                    base
                };
                self.listing(&mut main, area(side, top, w - side, bottom - top));
                if let Some(error) = &self.error {
                    let r = area(side, base, w - side, 44.);
                    ui.painter()
                        .rect_filled(r, 0, Color32::from_rgb(255, 243, 241));
                    centered(
                        ui,
                        pos2(side + 26., base + 22.),
                        ic::WARNING_CIRCLE,
                        19.,
                        RED,
                    );
                    label(
                        ui,
                        area(side + 46., base, w - side - 92., 44.),
                        error,
                        14.,
                        RED,
                    );
                    ui.interact(r, Id::new("error"), Sense::hover())
                        .on_hover_text(error);
                    if icon_button(
                        ui,
                        area(w - 40., base + 6., 32., 32.),
                        ic::X,
                        "Dismiss",
                        true,
                        false,
                    ) {
                        self.error = None;
                    }
                }
                let bar = area(side, bottom, w - side, 34.);
                ui.painter().rect_filled(bar, 0, PALE);
                line(ui, bar.left_top(), bar.right_top());
                let mut status = count(self.browser.visible_len());
                if self.browser.has_selection() {
                    status += &format!("     •     {} selected", self.browser.selected_count());
                }
                label(ui, area(side + 16., bottom, 210., 34.), &status, 13., INK);
                let note = if self.busy() {
                    self.status.into()
                } else if self.archive().is_some() {
                    "Space to preview".into()
                } else if let Some(c) = &self.clipboard {
                    format!(
                        "{} ready to {}",
                        count(c.paths.len()),
                        if c.cut { "move" } else { "paste" }
                    )
                } else {
                    String::new()
                };
                label(
                    ui,
                    area(side + 230., bottom, bar.width() - 316., 34.),
                    &note,
                    13.,
                    BLUE,
                );
                for (view, x) in [(View::Details, w - 72.), (View::Large, w - 40.)] {
                    if icon_button(
                        &mut main,
                        area(x, bottom + 3., 30., 28.),
                        view.icon(),
                        view.name(),
                        true,
                        self.view() == view,
                    ) {
                        self.set_view(view);
                    }
                }
            });
        self.show_dialog(ctx);
    }

    fn preview_pane(&mut self, ctx: &Context, path: &std::path::Path) {
        let mut back = !self.preview.expanded()
            && !Popup::is_any_open(ctx)
            && ctx.input(|i| i.key_pressed(Key::Escape));
        let loaded = self.preview.loaded(path);
        let archive = self.archive().map(PathBuf::from);
        CentralPanel::default()
            .frame(Frame::new().fill(WHITE).inner_margin(18))
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 28.;
                ui.horizontal(|ui| {
                    back |= ui.button(format!("{}  Back", ic::ARROW_LEFT)).clicked();
                    if archive.is_some() {
                        ui.weak("ZIP · Read-only");
                    }
                    ui.add(
                        Label::new(
                            RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                                .strong(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(path.display().to_string());
                });
                ui.separator();
                self.preview.show(ui, path, archive.as_deref());
            });
        if archive.is_none() && !loaded && self.preview.loaded(path) {
            self.recents().Visit(Kind::Image, path);
        }
        if self.preview.saving() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if back && !self.preview.saving() {
            self.close_preview();
            if archive.is_some() {
                return;
            }
            if !self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.in_folder_search())
            {
                self.editor = None;
                self.refresh(ctx);
            }
        }
        if self.preview.take_saved_copy() && !back {
            self.refresh(ctx);
        }
    }

    fn show_dialog(&mut self, ctx: &Context) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let (title, action, color, kind) = match dialog {
            Dialog::Create => ("New folder", "Create", BLUE, Some(Kind::Create)),
            Dialog::Rename(_) => ("Rename item", "Rename", BLUE, Some(Kind::Rename)),
            Dialog::Move(_) => ("Move to folder", "Move", BLUE, Some(Kind::Move)),
            Dialog::Trash(_) => ("Move to trash?", "Move to trash", RED, None),
        };
        let trash = if let Dialog::Trash(paths) = dialog {
            Some(if paths.len() == 1 {
                format!(
                    "“{}”",
                    paths[0].file_name().unwrap_or_default().to_string_lossy()
                )
            } else {
                count(paths.len())
            })
        } else {
            None
        };
        let mut accept = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("dialog"))
            .frame(Frame::window(&ctx.style()).inner_margin(22))
            .show(ctx, |ui| {
                ui.set_width(364.);
                ui.heading(title);
                ui.add_space(8.);
                let valid = if let Some(name) = trash {
                    ui.label(format!("This will move {name} to the system trash."));
                    true
                } else {
                    let edit = ui
                        .horizontal(|ui| {
                            let (input, history) = self.dialog_input();
                            history_input(ui, history, kind.unwrap(), input, "", 344.)
                        })
                        .inner;
                    if self.focus_name {
                        focus_all(ui, &edit, self.input.chars().count());
                        self.focus_name = false;
                    }
                    let check = if kind == Some(Kind::Move) {
                        if self.input.is_empty() {
                            Err(std::io::Error::other("Enter the destination folder path."))
                        } else {
                            Ok(())
                        }
                    } else {
                        files::validate_name(&self.input)
                    };
                    if let Err(e) = &check {
                        ui.colored_label(RED, e.to_string());
                    }
                    accept = edit.lost_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter))
                        && check.is_ok();
                    check.is_ok()
                };
                ui.add_space(10.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    accept |= ui
                        .add_enabled(
                            valid,
                            Button::new(RichText::new(action).color(WHITE)).fill(color),
                        )
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel || modal.should_close() {
            self.dialog = None;
        } else if accept {
            if let Some(kind) = kind {
                let (input, history) = self.dialog_input();
                history.Remember(kind, input);
            }
            let change = match self.dialog.take().unwrap() {
                Dialog::Create => Change::NewFolder(self.input.clone()),
                Dialog::Rename(path) => Change::Rename(path, self.input.clone()),
                Dialog::Move(paths) => Change::Move(paths, self.browser.folder().join(&self.input)),
                Dialog::Trash(paths) => Change::Trash(paths),
            };
            self.change(ctx, change);
        }
    }
}

//-------------------------------------------------------------------------------------------------
