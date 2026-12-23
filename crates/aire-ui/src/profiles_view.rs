use aire_core::AppCore;
use egui::{CornerRadius, Stroke, Ui};

use crate::theme::{RADIUS_CARD, colors, sans_font};
use crate::widgets::surface_button;

/// Profiles & Presets management page.
pub fn draw_profiles_view(ui: &mut Ui, core: &mut AppCore) {
    let presets = core.all_presets();
    let active = core.config.active_preset.clone();
    let name_id = ui.scope_id().with("new_preset_name");
    let desc_id = ui.scope_id().with("new_preset_desc");
    let mut new_name: String = ui.data(|d| d.get_temp(name_id)).unwrap_or_default();
    let mut new_desc: String = ui.data(|d| d.get_temp(desc_id)).unwrap_or_default();

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("Profiles & Presets")
            .font(sans_font(20.0))
            .strong()
            .color(colors::TEXT_PRIMARY),
    );
    ui.label(
        egui::RichText::new("Switch between studio chains or save your current setup locally.")
            .font(sans_font(12.5))
            .color(colors::TEXT_SECONDARY),
    );
    ui.add_space(12.0);

    egui::Frame::new()
        .fill(colors::SURFACE)
        .stroke(Stroke::new(1.0, colors::BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut new_name)
                        .hint_text("Preset name")
                        .desired_width(220.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut new_desc)
                        .hint_text("Short description")
                        .desired_width(340.0),
                );
                if surface_button(ui, "Save current chain", true).clicked()
                    && !new_name.trim().is_empty()
                {
                    core.save_user_preset(new_name.clone(), new_desc.clone());
                    new_name.clear();
                    new_desc.clear();
                }
            });
        });

    ui.data_mut(|d| {
        d.insert_temp(name_id, new_name);
        d.insert_temp(desc_id, new_desc);
    });

    ui.add_space(12.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        for preset in presets {
            let is_active = preset.name == active;
            let is_user = core
                .config
                .user_presets
                .iter()
                .any(|p| p.name == preset.name);
            egui::Frame::new()
                .fill(colors::SURFACE)
                .stroke(Stroke::new(
                    if is_active { 1.6 } else { 1.0 },
                    if is_active {
                        colors::ACCENT
                    } else {
                        colors::BORDER
                    },
                ))
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(&preset.name)
                                    .font(sans_font(15.0))
                                    .strong()
                                    .color(colors::TEXT_PRIMARY),
                            );
                            ui.label(
                                egui::RichText::new(&preset.description)
                                    .font(sans_font(12.0))
                                    .color(colors::TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_user && surface_button(ui, "Delete", false).clicked() {
                                core.delete_user_preset(&preset.name);
                            }
                            let btn_lbl = if is_active { "Active" } else { "Load" };
                            if surface_button(ui, btn_lbl, is_active).clicked() {
                                core.apply_preset_by_name(&preset.name);
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
    });
}
