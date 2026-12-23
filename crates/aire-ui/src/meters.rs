use aire_analyzer::MeterReading;
use egui::{Align2, CornerRadius, Rect, Ui, pos2, vec2};

use crate::theme::{colors, mono_font, sans_font};

/// Dual vertical segmented IN / OUT meters with center `-60..0 dB` scale and red peak-hold.
pub fn draw_io_meters(ui: &mut Ui, rect: Rect, in_meter: MeterReading, out_meter: MeterReading) {
    let p = ui.painter();
    let label_y = rect.top() + 8.0;
    let bar_w = (rect.width() * 0.24).clamp(12.0, 18.0);
    let in_x = rect.left() + 2.0;
    let out_x = rect.right() - bar_w - 2.0;
    let meter_top = rect.top() + 24.0;
    let meter_bottom = rect.bottom() - 20.0;
    let meter_h = (meter_bottom - meter_top).max(60.0);

    p.text(
        pos2(in_x + bar_w * 0.5, label_y),
        Align2::CENTER_CENTER,
        "IN",
        sans_font(11.0),
        colors::TEXT_PRIMARY,
    );
    p.text(
        pos2(out_x + bar_w * 0.5, label_y),
        Align2::CENTER_CENTER,
        "OUT",
        sans_font(11.0),
        colors::TEXT_PRIMARY,
    );

    // dB scale between the bars
    let cx = (in_x + bar_w + out_x) * 0.5;
    p.text(
        pos2(cx, meter_top + 10.0),
        Align2::CENTER_CENTER,
        "dB",
        sans_font(9.5),
        colors::TEXT_SECONDARY,
    );
    for db in [0, -6, -12, -18, -24, -30, -36, -42, -48, -54, -60] {
        let norm = (db as f32 + 60.0) / 60.0;
        let y = meter_bottom - norm * (meter_h - 24.0) - 2.0;
        p.text(
            pos2(cx, y),
            Align2::CENTER_CENTER,
            format!("{db}"),
            mono_font(9.0),
            colors::TEXT_SECONDARY,
        );
    }

    draw_meter_column(
        p,
        Rect::from_min_max(
            pos2(in_x, meter_top + 22.0),
            pos2(in_x + bar_w, meter_bottom),
        ),
        in_meter,
    );
    draw_meter_column(
        p,
        Rect::from_min_max(
            pos2(out_x, meter_top + 22.0),
            pos2(out_x + bar_w, meter_bottom),
        ),
        out_meter,
    );
    let _ = ui;
}

fn draw_meter_column(painter: &egui::Painter, rect: Rect, reading: MeterReading) {
    let seg_count = 32usize;
    let gap = 2.0;
    let total_gap = gap * (seg_count - 1) as f32;
    let seg_h = ((rect.height() - total_gap) / seg_count as f32).max(2.0);
    let norm_peak = ((reading.peak_db + 60.0) / 60.0).clamp(0.0, 1.0);
    let norm_hold = ((reading.peak_hold_db + 60.0) / 60.0).clamp(0.0, 1.0);
    let lit_count = (norm_peak * seg_count as f32).round() as usize;
    let hold_idx = ((norm_hold * seg_count as f32).round() as usize).saturating_sub(1);

    for i in 0..seg_count {
        let y_bottom = rect.bottom() - i as f32 * (seg_h + gap);
        let seg_rect = Rect::from_min_size(
            pos2(rect.left(), y_bottom - seg_h),
            vec2(rect.width(), seg_h),
        );
        let is_hold = i == hold_idx && reading.peak_hold_db > -55.0;
        let is_lit = i < lit_count;
        let color = if is_hold {
            colors::ACCENT
        } else if is_lit {
            if i >= seg_count - 3 {
                colors::ACCENT
            } else {
                colors::METER_ON
            }
        } else {
            colors::METER_OFF
        };
        painter.rect_filled(seg_rect, CornerRadius::same(1), color);
    }
}
