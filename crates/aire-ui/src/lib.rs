//! Custom `egui` design system and Studio interface for `aire.`.

mod eq_graph;
mod icons;
mod meters;
mod processor_views;
mod profiles_view;
mod routing_bar;
mod settings_view;
mod signal_chain;
mod status_bar;
mod theme;
mod top_bar;
mod widgets;

use aire_core::{AbSlot, ActiveView, AppCore};
use aire_dsp::{FilterType, ProcessorId};
use egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

pub use theme::configure_theme;

use crate::eq_graph::draw_eq_canvas;
use crate::icons::{
    draw_analyzer_icon, draw_chevron_down, draw_filter_shape, draw_headphones_icon, draw_redo_icon,
    draw_undo_icon,
};
use crate::meters::draw_io_meters;
use crate::processor_views::{draw_processor_controls, draw_processor_graph};
use crate::profiles_view::draw_profiles_view;
use crate::routing_bar::draw_routing_bar;
use crate::settings_view::draw_settings_view;
use crate::signal_chain::draw_signal_chain;
use crate::status_bar::draw_status_bar;
use crate::theme::{RADIUS_CARD, RADIUS_CONTROL, colors, sans_font};
use crate::top_bar::draw_top_bar;
use crate::widgets::{format_db, format_hz, numeric_stepper, pill_toggle, surface_button};

/// Render the complete `aire.` window UI.
pub fn render_app(ui: &mut egui::Ui, core: &mut AppCore) {
    core.tick();

    egui::Panel::top("aire_top_bar")
        .exact_size(50.0)
        .frame(egui::Frame::new().fill(colors::SURFACE))
        .show(ui, |ui| {
            draw_top_bar(ui, core);
        });

    egui::Panel::bottom("aire_status_bar")
        .exact_size(30.0)
        .frame(egui::Frame::new().fill(colors::BG))
        .show(ui, |ui| {
            draw_status_bar(ui, core);
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(colors::BG)
                .inner_margin(egui::Margin::symmetric(18, 12)),
        )
        .show(ui, |ui| match core.active_view {
            ActiveView::Studio => draw_studio_view(ui, core),
            ActiveView::Profiles => draw_profiles_view(ui, core),
            ActiveView::Settings => draw_settings_view(ui, core),
        });

    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(16));
}

fn draw_studio_view(ui: &mut Ui, core: &mut AppCore) {
    draw_routing_bar(ui, core);
    ui.add_space(10.0);

    // Reserve space for the bottom signal chain (~142 px)
    let chain_reserve = 148.0;
    let card_h = (ui.available_height() - chain_reserve).max(260.0);

    egui::Frame::new()
        .fill(colors::SURFACE)
        .stroke(Stroke::new(1.0, colors::BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(egui::Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_min_height(card_h - 28.0);
            draw_processor_header(ui, core);
            ui.add_space(6.0);

            let params_bar_h = 48.0;
            let graph_h = (ui.available_height() - params_bar_h - 10.0).max(160.0);
            let (body_rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), graph_h), Sense::hover());

            if core.selected_processor == ProcessorId::Equalizer {
                let meter_w = 88.0;
                let graph_rect = Rect::from_min_max(
                    body_rect.min,
                    pos2(
                        (body_rect.right() - meter_w - 8.0).max(body_rect.left() + 200.0),
                        body_rect.bottom(),
                    ),
                );
                let meter_rect = Rect::from_min_max(
                    pos2(graph_rect.right() + 8.0, body_rect.top()),
                    body_rect.max,
                );
                draw_eq_canvas(ui, graph_rect, core);
                draw_io_meters(
                    ui,
                    meter_rect,
                    core.telemetry.in_meter,
                    core.telemetry.out_meter,
                );
            } else {
                draw_processor_graph(ui, body_rect, core);
            }

            ui.add_space(6.0);
            draw_param_strip(ui, core);
        });

    ui.add_space(12.0);
    draw_signal_chain(ui, core);
}

fn draw_processor_header(ui: &mut Ui, core: &mut AppCore) {
    let selected = core.selected_processor;
    let anims = core.config.ui.animations_enabled;

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(selected.label())
                .font(sans_font(20.0))
                .strong()
                .color(colors::TEXT_PRIMARY),
        );
        ui.add_space(6.0);

        let mut enabled = core.config.chain.is_enabled(selected);
        if pill_toggle(ui, &mut enabled, true, anims).changed() {
            core.push_undo_snapshot();
            core.config.chain.set_enabled(selected, enabled);
            core.sync_chain();
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Analyzer toggle button
            let an_on = core.config.ui.analyzer_visible;
            let (an_rect, an_resp) = ui.allocate_exact_size(vec2(96.0, 30.0), Sense::click());
            ui.painter().rect_filled(
                an_rect,
                CornerRadius::same(RADIUS_CONTROL),
                if an_resp.hovered() {
                    colors::HOVER
                } else {
                    colors::SURFACE
                },
            );
            ui.painter().rect_stroke(
                an_rect,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(
                    1.0,
                    if an_on {
                        colors::BORDER
                    } else {
                        colors::DISABLED
                    },
                ),
                StrokeKind::Inside,
            );
            draw_analyzer_icon(
                ui.painter(),
                pos2(an_rect.left() + 18.0, an_rect.center().y),
                14.0,
                if an_on {
                    colors::TEXT_PRIMARY
                } else {
                    colors::DISABLED
                },
            );
            ui.painter().text(
                pos2(an_rect.left() + 34.0, an_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Analyzer",
                sans_font(12.5),
                if an_on {
                    colors::TEXT_PRIMARY
                } else {
                    colors::TEXT_SECONDARY
                },
            );
            if an_resp.clicked() {
                core.config.ui.analyzer_visible = !an_on;
                core.mark_dirty();
            }

            // Undo / Redo joined control
            let (ur_rect, _) = ui.allocate_exact_size(vec2(62.0, 30.0), Sense::hover());
            ui.painter()
                .rect_filled(ur_rect, CornerRadius::same(RADIUS_CONTROL), colors::SURFACE);
            ui.painter().rect_stroke(
                ur_rect,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, colors::BORDER),
                StrokeKind::Inside,
            );
            let undo_rect =
                Rect::from_min_max(ur_rect.min, pos2(ur_rect.center().x, ur_rect.bottom()));
            let redo_rect =
                Rect::from_min_max(pos2(ur_rect.center().x, ur_rect.top()), ur_rect.max);
            let undo_resp = ui.interact(undo_rect, ui.scope_id().with("btn_undo"), Sense::click());
            let redo_resp = ui.interact(redo_rect, ui.scope_id().with("btn_redo"), Sense::click());
            draw_undo_icon(
                ui.painter(),
                undo_rect.center(),
                14.0,
                if core.can_undo() {
                    colors::TEXT_PRIMARY
                } else {
                    colors::DISABLED
                },
            );
            draw_redo_icon(
                ui.painter(),
                redo_rect.center(),
                14.0,
                if core.can_redo() {
                    colors::TEXT_PRIMARY
                } else {
                    colors::DISABLED
                },
            );
            if undo_resp.clicked() {
                core.undo();
            }
            if redo_resp.clicked() {
                core.redo();
            }

            // A / B slot toggle
            let ab_label = match core.active_slot {
                AbSlot::A => "A / B",
                AbSlot::B => "B / A",
            };
            if surface_button(ui, ab_label, core.active_slot == AbSlot::B).clicked() {
                core.toggle_ab();
            }
        });
    });
}

fn draw_param_strip(ui: &mut Ui, core: &mut AppCore) {
    let anims = core.config.ui.animations_enabled;
    egui::Frame::new()
        .fill(colors::SURFACE)
        .stroke(Stroke::new(1.0, colors::BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL + 2))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if core.selected_processor != ProcessorId::Equalizer {
                draw_processor_controls(ui, core);
                return;
            }

            let idx = core
                .selected_eq_band
                .min(core.config.chain.eq.bands.len().saturating_sub(1));
            if core.config.chain.eq.bands.is_empty() {
                ui.label("Double-click the graph to add an EQ band.");
                return;
            }
            let mut band = core.config.chain.eq.bands[idx];
            let mut changed = false;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                // Filter type selector
                let (ft_rect, ft_resp) = ui.allocate_exact_size(vec2(146.0, 30.0), Sense::click());
                ui.painter().rect_filled(
                    ft_rect,
                    CornerRadius::same(RADIUS_CONTROL),
                    if ft_resp.hovered() {
                        colors::SURFACE_SUBTLE
                    } else {
                        colors::SURFACE
                    },
                );
                ui.painter().rect_stroke(
                    ft_rect,
                    CornerRadius::same(RADIUS_CONTROL),
                    Stroke::new(1.0, colors::BORDER),
                    StrokeKind::Inside,
                );
                draw_filter_shape(
                    ui.painter(),
                    Rect::from_min_size(
                        pos2(ft_rect.left() + 8.0, ft_rect.center().y - 8.0),
                        vec2(22.0, 16.0),
                    ),
                    band.filter_type,
                    colors::TEXT_PRIMARY,
                );
                ui.painter().text(
                    pos2(ft_rect.left() + 36.0, ft_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    band.filter_type.label(),
                    sans_font(12.5),
                    colors::TEXT_PRIMARY,
                );
                draw_chevron_down(
                    ui.painter(),
                    pos2(ft_rect.right() - 14.0, ft_rect.center().y),
                    10.0,
                    colors::TEXT_SECONDARY,
                );
                egui::Popup::menu(&ft_resp).show(|ui| {
                    for ft in FilterType::ALL {
                        if ui
                            .selectable_label(band.filter_type == ft, ft.label())
                            .clicked()
                        {
                            band.filter_type = ft;
                            changed = true;
                            ui.close();
                        }
                    }
                });

                ui.label(egui::RichText::new("|").color(colors::BORDER));

                ui.label(
                    egui::RichText::new("Frequency")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "eq_freq",
                    &mut band.freq_hz,
                    20.0..=20_000.0,
                    10.0,
                    280.0,
                    format_hz,
                    92.0,
                )
                .changed();

                ui.label(
                    egui::RichText::new("Gain")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "eq_gain",
                    &mut band.gain_db,
                    -24.0..=18.0,
                    0.5,
                    0.0,
                    format_db,
                    92.0,
                )
                .changed();

                ui.label(
                    egui::RichText::new("Q")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "eq_q",
                    &mut band.q,
                    0.15..=18.0,
                    0.1,
                    1.0,
                    |v| format!("{v:.2}"),
                    76.0,
                )
                .changed();

                ui.label(egui::RichText::new("|").color(colors::BORDER));

                ui.label(
                    egui::RichText::new("Dynamic")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                if pill_toggle(ui, &mut band.dynamic, true, anims).changed() {
                    changed = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (solo_rect, solo_resp) =
                        ui.allocate_exact_size(vec2(76.0, 30.0), Sense::click());
                    ui.painter().rect_filled(
                        solo_rect,
                        CornerRadius::same(RADIUS_CONTROL),
                        if band.solo {
                            colors::TEXT_PRIMARY
                        } else if solo_resp.hovered() {
                            colors::HOVER
                        } else {
                            colors::SURFACE
                        },
                    );
                    ui.painter().rect_stroke(
                        solo_rect,
                        CornerRadius::same(RADIUS_CONTROL),
                        Stroke::new(
                            1.0,
                            if band.solo {
                                colors::TEXT_PRIMARY
                            } else {
                                colors::BORDER
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    let fg = if band.solo {
                        egui::Color32::WHITE
                    } else {
                        colors::TEXT_PRIMARY
                    };
                    draw_headphones_icon(
                        ui.painter(),
                        pos2(solo_rect.left() + 18.0, solo_rect.center().y),
                        14.0,
                        fg,
                    );
                    ui.painter().text(
                        pos2(solo_rect.left() + 34.0, solo_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Solo",
                        sans_font(12.5),
                        fg,
                    );
                    if solo_resp.clicked() {
                        band.solo = !band.solo;
                        changed = true;
                    }
                });
            });

            if changed {
                core.config.chain.eq.bands[idx] = band.clamped();
                core.sync_chain();
            }
        });
}
