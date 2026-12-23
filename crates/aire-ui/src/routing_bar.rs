use aire_core::AppCore;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::icons::{
    draw_chevron_down, draw_chevron_left, draw_chevron_right, draw_mic_icon, draw_waveform_icon,
};
use crate::theme::{RADIUS_CONTROL, colors, sans_font};

/// Routing bar: Input device ····· < [Preset dropdown] > ····· Output device.
pub fn draw_routing_bar(ui: &mut Ui, core: &mut AppCore) {
    let avail_w = ui.available_width();
    let row_h = 38.0;
    let sel_w = (avail_w * 0.21).clamp(180.0, 260.0);
    let preset_w = (avail_w * 0.21).clamp(180.0, 240.0);

    let (row_rect, _) = ui.allocate_exact_size(vec2(avail_w, row_h), Sense::hover());
    let cy = row_rect.center().y;

    let in_rect = Rect::from_min_size(pos2(row_rect.left(), cy - 17.0), vec2(sel_w, 34.0));
    let out_rect =
        Rect::from_min_size(pos2(row_rect.right() - sel_w, cy - 17.0), vec2(sel_w, 34.0));
    let preset_rect = Rect::from_center_size(pos2(row_rect.center().x, cy), vec2(preset_w, 34.0));
    let prev_rect = Rect::from_center_size(pos2(preset_rect.left() - 22.0, cy), vec2(26.0, 26.0));
    let next_rect = Rect::from_center_size(pos2(preset_rect.right() + 22.0, cy), vec2(26.0, 26.0));

    // Dotted connecting lines
    draw_dots(
        ui.painter(),
        in_rect.right() + 14.0,
        prev_rect.left() - 12.0,
        cy,
    );
    draw_dots(
        ui.painter(),
        next_rect.right() + 12.0,
        out_rect.left() - 14.0,
        cy,
    );

    // Input device selector
    let current_in = core
        .config
        .audio
        .input_device
        .clone()
        .unwrap_or_else(|| "Default microphone".to_string());
    let in_resp = draw_selector_box(ui, in_rect, "input_dev_sel", &current_in, true);
    let mut new_in: Option<String> = None;
    egui::Popup::menu(&in_resp).show(|ui| {
        ui.set_min_width(sel_w);
        if ui.button("↻ Refresh devices").clicked() {
            core.refresh_devices();
            ui.close();
        }
        ui.separator();
        for dev in &core.input_devices {
            let selected = current_in == dev.name;
            if ui.selectable_label(selected, &dev.name).clicked() {
                new_in = Some(dev.name.clone());
                ui.close();
            }
        }
    });
    if let Some(name) = new_in {
        core.set_input_device(name);
    }

    // Output device selector
    let current_out = core
        .config
        .audio
        .output_device
        .clone()
        .unwrap_or_else(|| "aire microphone (VB-CABLE)".to_string());
    let out_resp = draw_selector_box(ui, out_rect, "output_dev_sel", &current_out, false);
    let mut new_out: Option<String> = None;
    egui::Popup::menu(&out_resp).show(|ui| {
        ui.set_min_width(sel_w);
        if ui.button("↻ Refresh devices").clicked() {
            core.refresh_devices();
            ui.close();
        }
        ui.separator();
        for dev in &core.output_devices {
            let selected = current_out == dev.name;
            let suffix = if aire_platform::is_virtual_cable_device(&dev.name) {
                " (virtual)"
            } else {
                ""
            };
            if ui
                .selectable_label(selected, format!("{}{}", dev.name, suffix))
                .clicked()
            {
                new_out = Some(dev.name.clone());
                ui.close();
            }
        }
    });
    if let Some(name) = new_out {
        core.set_output_device(name);
    }

    // Preset prev/next chevrons
    let prev_resp = ui.interact(prev_rect, ui.scope_id().with("preset_prev"), Sense::click());
    draw_chevron_left(
        ui.painter(),
        prev_rect.center(),
        12.0,
        if prev_resp.hovered() {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        },
    );
    if prev_resp.clicked() {
        core.cycle_preset(-1);
    }

    let next_resp = ui.interact(next_rect, ui.scope_id().with("preset_next"), Sense::click());
    draw_chevron_right(
        ui.painter(),
        next_rect.center(),
        12.0,
        if next_resp.hovered() {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        },
    );
    if next_resp.clicked() {
        core.cycle_preset(1);
    }

    // Active preset dropdown
    let current_preset = core.config.active_preset.clone();
    let pr_resp = draw_selector_box_plain(ui, preset_rect, "preset_sel", &current_preset);
    let mut pick_preset: Option<String> = None;
    let presets = core.all_presets();
    egui::Popup::menu(&pr_resp).show(|ui| {
        ui.set_min_width(preset_w);
        for preset in &presets {
            let selected = preset.name == current_preset;
            if ui.selectable_label(selected, &preset.name).clicked() {
                pick_preset = Some(preset.name.clone());
                ui.close();
            }
        }
    });
    if let Some(name) = pick_preset {
        core.apply_preset_by_name(&name);
    }
}

fn draw_selector_box(
    ui: &mut Ui,
    rect: Rect,
    id_salt: &str,
    text: &str,
    is_mic: bool,
) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id_salt), Sense::click());
    let bg = if resp.hovered() {
        colors::SURFACE_SUBTLE
    } else {
        colors::SURFACE
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0, colors::BORDER),
        StrokeKind::Inside,
    );

    let icon_c = pos2(rect.left() + 18.0, rect.center().y);
    if is_mic {
        draw_mic_icon(p, icon_c, 15.0, colors::TEXT_PRIMARY);
    } else {
        draw_waveform_icon(p, icon_c, 15.0, colors::TEXT_PRIMARY);
    }

    let truncated = truncate_label(text, 24);
    p.text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncated,
        sans_font(12.5),
        colors::TEXT_PRIMARY,
    );
    draw_chevron_down(
        p,
        pos2(rect.right() - 16.0, rect.center().y),
        11.0,
        colors::TEXT_SECONDARY,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn draw_selector_box_plain(ui: &mut Ui, rect: Rect, id_salt: &str, text: &str) -> egui::Response {
    let resp = ui.interact(rect, ui.scope_id().with(id_salt), Sense::click());
    let bg = if resp.hovered() {
        colors::SURFACE_SUBTLE
    } else {
        colors::SURFACE
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0, colors::BORDER),
        StrokeKind::Inside,
    );
    p.text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncate_label(text, 22),
        sans_font(12.5),
        colors::TEXT_PRIMARY,
    );
    draw_chevron_down(
        p,
        pos2(rect.right() - 16.0, rect.center().y),
        11.0,
        colors::TEXT_SECONDARY,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn draw_dots(p: &egui::Painter, x0: f32, x1: f32, y: f32) {
    let mut x = x0;
    while x < x1 {
        p.circle_filled(pos2(x, y), 1.15, Color32::from_rgb(0xB5, 0xB5, 0xB5));
        x += 8.0;
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
