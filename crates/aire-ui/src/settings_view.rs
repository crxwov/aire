use aire_core::AppCore;
use egui::{CornerRadius, Stroke, Ui};

use crate::theme::{RADIUS_CARD, colors, mono_font, sans_font};
use crate::widgets::{pill_toggle, surface_button};

/// Application & Audio Engine settings view.
pub fn draw_settings_view(ui: &mut Ui, core: &mut AppCore) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("Settings")
            .font(sans_font(20.0))
            .strong()
            .color(colors::TEXT_PRIMARY),
    );
    ui.label(
        egui::RichText::new("Local-first configuration. No accounts, telemetry, or cloud sync.")
            .font(sans_font(12.5))
            .color(colors::TEXT_SECONDARY),
    );
    ui.add_space(12.0);

    let anims = core.config.ui.animations_enabled;

    egui::Frame::new()
        .fill(colors::SURFACE)
        .stroke(Stroke::new(1.0, colors::BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(18.0)
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("Audio Engine")
                    .font(sans_font(14.5))
                    .strong(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Backend: {}",
                        aire_platform::audio_backend_name()
                    ))
                    .font(mono_font(12.0))
                    .color(colors::TEXT_SECONDARY),
                );
                ui.add_space(16.0);
                let label = if core.engine_status.is_live() {
                    "Stop Live Audio"
                } else {
                    "Start Live Audio"
                };
                if surface_button(ui, label, core.engine_status.is_live()).clicked() {
                    core.toggle_audio();
                }
            });
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label("Sample rate");
                for sr in [44_100_u32, 48_000, 88_200, 96_000] {
                    let active = core.config.audio.sample_rate == sr;
                    if surface_button(ui, &format!("{} kHz", sr as f32 / 1000.0), active).clicked()
                    {
                        core.config.audio.sample_rate = sr;
                        core.mark_dirty();
                        if core.engine_status.is_live() {
                            core.start_audio();
                        }
                    }
                }
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label("Buffer size");
                for bs in [64_u32, 128, 256, 512] {
                    let active = core.config.audio.buffer_size == bs;
                    if surface_button(ui, &format!("{bs}"), active).clicked() {
                        core.config.audio.buffer_size = bs;
                        core.mark_dirty();
                        if core.engine_status.is_live() {
                            core.start_audio();
                        }
                    }
                }
            });
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                let mut auto_start = core.config.audio.auto_start;
                if pill_toggle(ui, &mut auto_start, true, anims).changed() {
                    core.config.audio.auto_start = auto_start;
                    core.mark_dirty();
                }
                ui.label("Auto-start audio engine on launch");
            });
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label("Voice Mirror device (headphones):");
                let selected_label = core
                    .config
                    .audio
                    .monitor_device
                    .clone()
                    .unwrap_or_else(|| "System default playback".to_string());
                let mut pick: Option<Option<String>> = None;
                egui::ComboBox::from_id_salt("monitor_device_combo")
                    .selected_text(selected_label)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                core.config.audio.monitor_device.is_none(),
                                "System default playback",
                            )
                            .clicked()
                        {
                            pick = Some(None);
                        }
                        for dev in &core.output_devices {
                            if aire_platform::is_virtual_cable_device(&dev.name) {
                                continue;
                            }
                            let sel = core.config.audio.monitor_device.as_deref()
                                == Some(dev.name.as_str());
                            if ui.selectable_label(sel, &dev.name).clicked() {
                                pick = Some(Some(dev.name.clone()));
                            }
                        }
                    });
                if let Some(choice) = pick {
                    core.set_monitor_device(choice);
                }
            });
        });

    ui.add_space(12.0);

    egui::Frame::new()
        .fill(colors::SURFACE)
        .stroke(Stroke::new(1.0, colors::BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(18.0)
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("Interface")
                    .font(sans_font(14.5))
                    .strong(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let mut demo = core.config.ui.demo_mode;
                if pill_toggle(ui, &mut demo, true, anims).changed() {
                    core.set_demo_mode(demo);
                }
                ui.label("Demo spectrum preview (clearly labeled Demo when audio is stopped)");
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let mut a = core.config.ui.animations_enabled;
                if pill_toggle(ui, &mut a, true, anims).changed() {
                    core.config.ui.animations_enabled = a;
                    core.mark_dirty();
                }
                ui.label("Enable interface animations (150 ms transitions)");
            });
        });

    ui.add_space(12.0);

    egui::Frame::new()
        .fill(colors::SURFACE)
        .stroke(Stroke::new(1.0, colors::BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(18.0)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Virtual Microphone").font(sans_font(14.5)).strong());
            ui.add_space(6.0);
            let vm_text = match aire_platform::virtual_mic_status() {
                aire_platform::VirtualMicStatus::NotInstalled => {
                    "Native \"aire microphone\" driver is planned for a future release. On Windows, select VB-CABLE \"CABLE Input\" as your output in aire., and \"CABLE Output\" as your microphone in Discord / OBS / Telegram."
                }
                aire_platform::VirtualMicStatus::Ready => "Native \"aire microphone\" driver is ready.",
            };
            ui.label(egui::RichText::new(vm_text).font(sans_font(12.0)).color(colors::TEXT_SECONDARY));
            if let Some(cfg_path) = aire_platform::config_file_path() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Config file: {}", cfg_path.display()))
                        .font(mono_font(11.0))
                        .color(colors::TEXT_SECONDARY),
                );
            }
        });
}
