// recents.rs -----------------------------------------------------------------------------------------------------
use super::*;
use crate::history::{History, Item, Kind};

// Reusable history dropdowns. The text and the remove button have disjoint hit targets.

// Record the completed value of a live input once, without adding every typed prefix.
pub(super) fn input_finished(edit: &Response) -> bool {
    let key = edit.id.with("history-edited");
    if edit.changed() {
        edit.ctx.data_mut(|data| data.insert_temp(key, true));
    }
    (edit.lost_focus() || edit.ctx.input(|i| i.viewport().close_requested()))
        && edit
            .ctx
            .data_mut(|data| data.remove_temp::<bool>(key))
            .unwrap_or(false)
}

// Keep the field editable. Choosing an earlier value never submits it.
pub(crate) fn history_input(
    ui: &mut Ui,
    history: &mut History,
    kind: Kind,
    value: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    let mut edit = ui.add(
        TextEdit::singleline(value)
            .background_color(PALE)
            .margin(Margin::symmetric(9, 6))
            .desired_width(width - 36.)
            .hint_text(hint),
    );
    if matches!(kind, Kind::Find | Kind::Replace) && input_finished(&edit) {
        history.Remember(kind, value);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(28., 28.), Sense::hover());
    if let Some(item) = history_button(ui, history, kind, rect) {
        *value = item.value;
        if matches!(kind, Kind::Find | Kind::Replace) {
            history.Remember(kind, value);
        }
        edit.mark_changed();
        focus_all(ui, &edit, value.chars().count());
    }
    edit
}

// A fixed popup ID keeps the dropdown open as paths, filter buttons and rows change.
pub(crate) fn history_button(
    ui: &mut Ui,
    history: &mut History,
    kind: Kind,
    rect: Rect,
) -> Option<Item> {
    let id = ui.make_persistent_id(("recents", kind as u8));
    let res = ui
        .interact(rect, id, Sense::click())
        .on_hover_text(kind.Title());
    if res.hovered() || Popup::is_id_open(ui.ctx(), id.with("menu")) {
        ui.painter().rect_filled(rect, 4, HOVER);
    }
    if kind == Kind::File {
        centered(
            ui,
            rect.left_center() + vec2(17., 0.),
            ic::CLOCK_COUNTER_CLOCKWISE,
            18.,
            BLUE,
        );
        label(
            ui,
            rect.with_min_x(rect.left() + 34.)
                .with_max_x(rect.right() - 22.),
            kind.Title(),
            14.,
            INK,
        );
    }
    centered(
        ui,
        rect.right_center() - vec2(14., 0.),
        ic::CARET_DOWN,
        14.,
        MUTED,
    );
    let mut choice = None;
    Popup::menu(&res)
        .id(id.with("menu"))
        .width(360.)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(344.);
            let typed = kind == Kind::Folder && history.Len(Kind::Address) > 0;
            choice = history_list(ui, history, kind, if typed { 140. } else { 224. });
            if typed {
                ui.separator();
                if let Some(item) = history_list(ui, history, Kind::Address, 112.) {
                    choice = Some(item);
                }
            }
            if choice.is_some() {
                ui.close();
            }
        });
    choice
}

// Keep the filename visible even when a long parent directory needs truncation.
fn history_label(ui: &Ui, body: Rect, item: &Item) {
    let icon = match item.kind {
        Kind::Folder => ic::FOLDER,
        Kind::File => ic::FILE_TEXT,
        Kind::Image => ic::IMAGE,
        Kind::External => ic::ARROW_UP_RIGHT,
        Kind::Archive => ic::PACKAGE,
        _ => {
            label(ui, body.shrink2(vec2(6., 0.)), &item.value, 14., INK);
            return;
        }
    };
    centered(ui, body.left_center() + vec2(14., 0.), icon, 18., BLUE);
    let text = body.with_min_x(body.left() + 30.);
    let name = std::path::Path::new(&item.value)
        .file_name()
        .and_then(|s| s.to_str());
    if let Some(name) = name {
        label(ui, text.with_max_y(text.center().y), name, 14., INK);
        label(
            ui,
            text.with_min_y(text.center().y),
            &item.value,
            12.,
            MUTED,
        );
    } else {
        label(ui, text, &item.value, 14., INK);
    }
}

// Virtualize long lists and apply any deletion only after painting the visible rows.
fn history_list(ui: &mut Ui, history: &mut History, kind: Kind, height: f32) -> Option<Item> {
    let count = history.Len(kind);
    let row_height = if matches!(kind, Kind::Folder | Kind::File) {
        44.
    } else {
        28.
    };
    let mut choice = None;
    let mut remove = None;
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.strong(kind.Title());
        if count != 0 {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clear = ui.small_button("Clear list").clicked();
            });
        }
    });
    if count == 0 {
        ui.weak("No history yet");
        return None;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical()
            .id_salt(kind as u8)
            .max_height(height)
            .auto_shrink([false, true])
            .show_rows(ui, row_height, count, |ui, rows| {
                for i in rows {
                    let item = history.At(kind, i);
                    let (row, _) = ui.allocate_exact_size(
                        vec2(ui.available_width() - 8., row_height),
                        Sense::hover(),
                    );
                    let remove_rect = row.with_min_x(row.right() - 28.);
                    let body = row.with_max_x(remove_rect.left());
                    let res =
                        ui.interact(body, ui.make_persistent_id((kind as u8, i)), Sense::click());
                    if res.hovered() {
                        ui.painter().rect_filled(body, 3, HOVER);
                    }
                    history_label(ui, body, item);
                    if res.on_hover_text(&item.value).clicked() {
                        choice = Some(item.clone());
                    }
                    if icon_button(ui, remove_rect, ic::X, "Remove from history", true, false) {
                        remove = Some(i);
                    }
                }
            });
    });
    if clear {
        history.Clear(kind);
    } else if let Some(i) = remove {
        history.Remove(kind, i);
    }
    choice
}

//-------------------------------------------------------------------------------------------------
