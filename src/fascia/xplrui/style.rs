// style.rs -------------------------------------------------------------------------------------------------------
use super::*;

// Colors, typography, shared controls and window icon rendering.

pub const BLUE: Color32 = Color32::from_rgb(38, 96, 219);
pub const INK: Color32 = Color32::from_rgb(26, 39, 62);
pub const MUTED: Color32 = Color32::from_rgb(90, 105, 129);
pub const BORDER: Color32 = Color32::from_rgb(223, 229, 238);
pub const PALE: Color32 = Color32::from_rgb(246, 248, 252);
pub const HOVER: Color32 = Color32::from_rgb(237, 241, 248);
pub const ACTIVE: Color32 = Color32::from_rgb(224, 235, 255);
pub const RED: Color32 = Color32::from_rgb(193, 57, 60);
pub const WHITE: Color32 = Color32::WHITE;

pub fn configure(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    ctx.set_visuals(Visuals::light());
    ctx.style_mut(|s| {
        s.visuals.override_text_color = Some(INK);
        s.visuals.panel_fill = WHITE;
        s.visuals.window_fill = WHITE;
        s.visuals.selection.bg_fill = ACTIVE;
        s.visuals.selection.stroke = Stroke::new(1.5_f32, BLUE);
        s.visuals.widgets.hovered.bg_fill = HOVER;
        s.visuals.widgets.inactive.weak_bg_fill = PALE;
        s.visuals.window_corner_radius = CornerRadius::same(12);
        s.spacing.button_padding = vec2(10., 6.);
        s.spacing.item_spacing = vec2(6., 6.);
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
    });
}

pub fn window_icon() -> IconData {
    let mut rgba = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let color = if (22..57).contains(&y) && (3..61).contains(&x) {
                if (32..36).contains(&y) && (12..34).contains(&x) {
                    WHITE
                } else {
                    BLUE
                }
            } else if (9..25).contains(&y) && (3..29).contains(&x)
                || (16..22).contains(&y) && (3..60).contains(&x)
            {
                Color32::from_rgb(114, 172, 255)
            } else {
                Color32::TRANSPARENT
            };
            rgba.extend(color.to_array());
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}

pub fn centered(ui: &Ui, at: Pos2, text: &str, size: f32, color: Color32) {
    ui.painter().text(
        at,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(size),
        color,
    );
}

pub fn label(ui: &Ui, rect: Rect, value: &str, size: f32, color: Color32) {
    if rect.width() <= 1. {
        return;
    }
    let job = text::LayoutJob {
        wrap: text::TextWrapping {
            max_width: rect.width(),
            max_rows: 1,
            break_anywhere: true,
            ..Default::default()
        },
        ..text::LayoutJob::simple_singleline(value.into(), FontId::proportional(size), color)
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        rect.left_center() - vec2(0., galley.size().y / 2.),
        galley,
        color,
    );
}

pub fn field(ui: &Ui, rect: Rect, focused: bool) {
    ui.painter().rect(
        rect,
        8,
        if focused { WHITE } else { PALE },
        Stroke::new(1_f32, if focused { BLUE } else { BORDER }),
        StrokeKind::Inside,
    );
}

pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    icon: &str,
    hint: &str,
    enabled: bool,
    active: bool,
) -> bool {
    let res = ui.allocate_rect(
        rect,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if active || (enabled && res.hovered()) {
        ui.painter()
            .rect_filled(rect, 6, if active { ACTIVE } else { HOVER });
    }
    let color = if !enabled {
        Color32::from_rgb(164, 176, 195)
    } else if active {
        BLUE
    } else if icon == ic::TRASH {
        RED
    } else {
        INK
    };
    centered(ui, rect.center(), icon, 19., color);
    let clicked = enabled && res.clicked();
    if enabled {
        res.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(hint);
    }
    clicked
}

pub fn focus_all(ui: &Ui, response: &Response, len: usize) {
    response.request_focus();
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), response.id) {
        state.cursor.set_char_range(Some(text::CCursorRange::two(
            text::CCursor::new(0),
            text::CCursor::new(len),
        )));
        state.store(ui.ctx(), response.id);
    }
}

pub fn folder_icon(ui: &Ui, at: Pos2, size: f32, brand: bool) {
    let (back, edge, front) = if brand {
        (Color32::from_rgb(126, 184, 255), WHITE, BLUE)
    } else {
        (
            Color32::from_rgb(235, 153, 33),
            Color32::from_rgb(255, 237, 174),
            Color32::from_rgb(255, 196, 70),
        )
    };
    let start = at - vec2(size * 0.5, size * 0.4);
    let paint = |x, y, w, h, r: f32, color| {
        ui.painter().rect_filled(
            Rect::from_min_size(start + vec2(x, y) * size, vec2(w, h) * size),
            size * r,
            color,
        );
    };
    paint(0., 0., 0.46, 0.34, 0.09, back);
    paint(0., 0.12, 1., 0.66, 0.09, back);
    paint(0.07, 0.20, 0.86, 0.20, 0.04, edge);
    paint(0., 0.26, 1., 0.54, 0.08, front);
    if brand {
        paint(0.16, 0.42, 0.38, 0.07, 0.03, WHITE);
    }
}

//-------------------------------------------------------------------------------------------------
