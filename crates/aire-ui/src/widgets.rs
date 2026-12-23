use egui::{Align2, Color32, CornerRadius, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::theme::{RADIUS_CONTROL, colors, mono_font, sans_font};

/// Animated pill toggle switch (`150 ms` transition, accent `#FF3B30` when on).
pub fn pill_toggle(ui: &mut Ui, value: &mut bool, accent_on: bool, animations: bool) -> Response {
    let desired = vec2(38.0, 21.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    let anim_t = if animations {
        ui.ctx().animate_bool_with_time(response.id, *value, 0.15)
    } else if *value {
        1.0
    } else {
        0.0
    };

    let track_color = if accent_on {
        lerp_color(colors::DISABLED, colors::ACCENT, anim_t)
    } else {
        lerp_color(colors::DISABLED, colors::TEXT_PRIMARY, anim_t)
    };

    let radius = (rect.height() * 0.5) as u8;
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius), track_color);

    let knob_r = rect.height() * 0.5 - 2.5;
    let x = egui::lerp(
        (rect.left() + knob_r + 2.5)..=(rect.right() - knob_r - 2.5),
        anim_t,
    );
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), knob_r, Color32::WHITE);

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Clean white bordered button matching the reference toolbar.
pub fn surface_button(ui: &mut Ui, label: &str, active: bool) -> Response {
    let font = sans_font(12.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), colors::TEXT_PRIMARY)
        .size()
        .x;
    let desired = vec2(text_w + 22.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if active {
        colors::TEXT_PRIMARY
    } else if response.hovered() {
        colors::HOVER
    } else {
        colors::SURFACE
    };
    let fg = if active {
        Color32::WHITE
    } else {
        colors::TEXT_PRIMARY
    };
    let border = if active {
        colors::TEXT_PRIMARY
    } else {
        colors::BORDER
    };

    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Compact stepper numeric box (`280 Hz`, `-3.0 dB`, `1.40`) with double-click reset & drag.
pub fn numeric_stepper(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    default_value: f32,
    format_fn: impl Fn(f32) -> String,
    width: f32,
) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click_and_drag());

    if response.double_clicked() {
        *value = default_value;
        response.mark_changed();
    } else if response.dragged() {
        let delta = -response.drag_delta().y * step * 0.5;
        *value = (*value + delta).clamp(*range.start(), *range.end());
        response.mark_changed();
    }

    let bg = if response.hovered() {
        colors::SURFACE_SUBTLE
    } else {
        colors::SURFACE
    };
    let border = if response.dragged() {
        colors::TEXT_PRIMARY
    } else {
        colors::BORDER
    };

    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    let text = format_fn(*value);
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        mono_font(12.0),
        colors::TEXT_PRIMARY,
    );

    // Mini up/down arrows on the right edge.
    let arrow_x = rect.right() - 12.0;
    let cy = rect.center().y;
    let arrow_stroke = Stroke::new(1.2, colors::TEXT_SECONDARY);
    let p = ui.painter();
    p.line_segment(
        [pos2(arrow_x - 3.0, cy - 2.5), pos2(arrow_x, cy - 5.5)],
        arrow_stroke,
    );
    p.line_segment(
        [pos2(arrow_x, cy - 5.5), pos2(arrow_x + 3.0, cy - 2.5)],
        arrow_stroke,
    );
    p.line_segment(
        [pos2(arrow_x - 3.0, cy + 2.5), pos2(arrow_x, cy + 5.5)],
        arrow_stroke,
    );
    p.line_segment(
        [pos2(arrow_x, cy + 5.5), pos2(arrow_x + 3.0, cy + 2.5)],
        arrow_stroke,
    );

    // Click top/bottom half of arrow region to nudge.
    let arrow_rect = egui::Rect::from_min_max(pos2(rect.right() - 22.0, rect.top()), rect.max);
    let arrow_resp = ui.interact(
        arrow_rect,
        ui.scope_id().with(id_salt).with("arrows"),
        Sense::click(),
    );
    if arrow_resp.clicked()
        && let Some(pos) = arrow_resp.interact_pointer_pos()
    {
        if pos.y < rect.center().y {
            *value = (*value + step).clamp(*range.start(), *range.end());
        } else {
            *value = (*value - step).clamp(*range.start(), *range.end());
        }
        response.mark_changed();
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    response
}

pub fn format_hz(freq: f32) -> String {
    if freq >= 1000.0 {
        format!("{:.1} kHz", freq / 1000.0)
    } else {
        format!("{:.0} Hz", freq)
    }
}

pub fn format_db(db: f32) -> String {
    if db >= 0.0 {
        format!("+{:.1} dB", db)
    } else {
        format!("{:.1} dB", db)
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        255,
    )
}
