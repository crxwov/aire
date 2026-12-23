use aire_core::AppCore;
use egui::{Align2, Stroke, Ui, pos2, vec2};

use crate::theme::{colors, mono_font, sans_font};

/// Bottom telemetry bar (`48 kHz | 128 samples | 5.3 ms          | CPU 3%`).
pub fn draw_status_bar(ui: &mut Ui, core: &AppCore) {
    let height = 30.0;
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0, colors::BG);
    p.line_segment(
        [
            pos2(rect.left(), rect.top()),
            pos2(rect.right(), rect.top()),
        ],
        Stroke::new(1.0, colors::BORDER),
    );

    let cy = rect.center().y;
    let sr_khz = core.telemetry.sample_rate as f32 / 1000.0;
    let left_text = format!(
        "{sr_khz:.0} kHz   |   {} samples   |   {:.1} ms",
        core.telemetry.buffer_size, core.telemetry.latency_ms
    );
    p.text(
        pos2(rect.left() + 18.0, cy),
        Align2::LEFT_CENTER,
        left_text,
        mono_font(11.5),
        colors::TEXT_SECONDARY,
    );

    if let Some((toast, _)) = &core.status_toast {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            toast,
            sans_font(11.5),
            colors::TEXT_PRIMARY,
        );
    }

    let right_text = format!(
        "|   CPU {:.0}%",
        core.telemetry.cpu_percent.clamp(0.0, 99.0)
    );
    p.text(
        pos2(rect.right() - 18.0, cy),
        Align2::RIGHT_CENTER,
        right_text,
        mono_font(11.5),
        colors::TEXT_SECONDARY,
    );
}
