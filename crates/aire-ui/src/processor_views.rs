use aire_core::AppCore;
use aire_dsp::ProcessorId;
use egui::{Align2, Color32, Rect, Stroke, Ui, pos2};

use crate::theme::{colors, mono_font, sans_font};
use crate::widgets::{format_db, format_hz, numeric_stepper};

/// Render the transfer/response graph for non-EQ processors when selected.
pub fn draw_processor_graph(ui: &mut Ui, rect: Rect, core: &AppCore) {
    let plot = Rect::from_min_max(
        pos2(rect.left() + 42.0, rect.top() + 20.0),
        pos2(rect.right() - 18.0, rect.bottom() - 24.0),
    );
    let p = ui.painter().with_clip_rect(rect);

    // Subtle grid
    for i in 0..=6 {
        let t = i as f32 / 6.0;
        let y = plot.top() + t * plot.height();
        let x = plot.left() + t * plot.width();
        p.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, colors::GRID),
        );
        p.line_segment(
            [pos2(x, plot.top()), pos2(x, plot.bottom())],
            Stroke::new(1.0, colors::GRID),
        );
    }

    let accent = if core.config.chain.is_enabled(core.selected_processor) {
        colors::ACCENT
    } else {
        colors::DISABLED
    };

    match core.selected_processor {
        ProcessorId::Compressor => {
            let c = core.config.chain.compressor;
            // Diagonal 1:1 reference
            p.line_segment(
                [
                    pos2(plot.left(), plot.bottom()),
                    pos2(plot.right(), plot.top()),
                ],
                Stroke::new(1.0, colors::BORDER),
            );
            let mut pts = Vec::with_capacity(121);
            for i in 0..=120 {
                let t = i as f32 / 120.0;
                let in_db = -60.0 + t * 60.0;
                let out_db = c.transfer_output_db(in_db).clamp(-60.0, 0.0);
                let u = (out_db + 60.0) / 60.0;
                pts.push(pos2(
                    plot.left() + t * plot.width(),
                    plot.bottom() - u * plot.height(),
                ));
            }
            p.add(egui::Shape::line(pts, Stroke::new(2.2, accent)));
            p.text(
                pos2(plot.left() + 8.0, plot.top() + 12.0),
                Align2::LEFT_CENTER,
                format!("GR {:.1} dB", core.telemetry.comp_gr_db.min(0.0)),
                mono_font(12.0),
                colors::TEXT_PRIMARY,
            );
        }
        ProcessorId::Gate => {
            let g = core.config.chain.gate;
            p.line_segment(
                [
                    pos2(plot.left(), plot.bottom()),
                    pos2(plot.right(), plot.top()),
                ],
                Stroke::new(1.0, colors::BORDER),
            );
            let mut pts = Vec::with_capacity(121);
            for i in 0..=120 {
                let t = i as f32 / 120.0;
                let in_db = -60.0 + t * 60.0;
                let out_db = g.transfer_output_db(in_db).clamp(-60.0, 0.0);
                let u = (out_db + 60.0) / 60.0;
                pts.push(pos2(
                    plot.left() + t * plot.width(),
                    plot.bottom() - u * plot.height(),
                ));
            }
            p.add(egui::Shape::line(pts, Stroke::new(2.2, accent)));
        }
        ProcessorId::Limiter => {
            let l = core.config.chain.limiter;
            let ceil_norm = ((l.ceiling_db + 60.0) / 60.0).clamp(0.0, 1.0);
            let ceil_y = plot.bottom() - ceil_norm * plot.height();
            p.line_segment(
                [pos2(plot.left(), ceil_y), pos2(plot.right(), ceil_y)],
                Stroke::new(2.0, accent),
            );
            // Stylized peak-limited waveform
            let segs = 160usize;
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let t = i as f32 / segs as f32;
                let env = (t * 28.0).sin().abs();
                let raw = (t * 140.0).sin() * env * 0.65;
                let limited = raw.clamp(-0.36, 0.36);
                let y = plot.center().y - limited * plot.height() * 0.85;
                pts.push(pos2(plot.left() + t * plot.width(), y));
            }
            p.add(egui::Shape::line(
                pts,
                Stroke::new(1.2, colors::TEXT_PRIMARY),
            ));
            p.text(
                pos2(plot.right() - 8.0, ceil_y - 10.0),
                Align2::RIGHT_CENTER,
                format!("Ceiling {}", format_db(l.ceiling_db)),
                mono_font(11.0),
                accent,
            );
        }
        ProcessorId::Denoise => {
            let d = core.config.chain.denoise;
            let segs = 160usize;
            let mut before = Vec::with_capacity(segs + 1);
            let mut after = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let t = i as f32 / segs as f32;
                let wave = (t * 160.0).sin() * (0.15 + 0.55 * (1.0 - t).powi(2));
                before.push(pos2(
                    plot.left() + t * plot.width(),
                    plot.center().y - wave * plot.height() * 0.35,
                ));
                let reduced = wave * (1.0 - d.strength * 0.72 * t);
                after.push(pos2(
                    plot.left() + t * plot.width(),
                    plot.center().y - reduced * plot.height() * 0.35,
                ));
            }
            p.add(egui::Shape::line(
                before,
                Stroke::new(1.0, colors::SPECTRUM_DOT),
            ));
            p.add(egui::Shape::line(after, Stroke::new(1.8, accent)));
            p.text(
                pos2(plot.left() + 8.0, plot.top() + 12.0),
                Align2::LEFT_CENTER,
                format!(
                    "Adaptive floor suppressor · {:.0}% strength",
                    d.strength * 100.0
                ),
                sans_font(11.5),
                colors::TEXT_SECONDARY,
            );
        }
        ProcessorId::DeEsser => {
            let d = core.config.chain.de_esser;
            let center_t = ((d.freq_hz.ln() - 20.0_f32.ln()) / (20_000.0_f32.ln() - 20.0_f32.ln()))
                .clamp(0.0, 1.0);
            let segs = 160usize;
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let t = i as f32 / segs as f32;
                let bell = (-((t - center_t) / (0.14 / d.q.sqrt())).powi(2)).exp();
                let y = plot.center().y + bell * (d.reduction_db / 18.0) * plot.height() * 0.38;
                pts.push(pos2(plot.left() + t * plot.width(), y));
            }
            p.add(egui::Shape::line(pts, Stroke::new(2.2, accent)));
            p.text(
                pos2(plot.left() + 8.0, plot.top() + 12.0),
                Align2::LEFT_CENTER,
                format!("Sibilance detector · {}", format_hz(d.freq_hz)),
                mono_font(11.5),
                colors::TEXT_SECONDARY,
            );
        }
        ProcessorId::Equalizer => {}
    }

    p.rect_stroke(
        plot,
        0,
        Stroke::new(1.0, Color32::TRANSPARENT),
        egui::StrokeKind::Inside,
    );
}

/// Bottom parameter strip for non-EQ processors.
pub fn draw_processor_controls(ui: &mut Ui, core: &mut AppCore) {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        match core.selected_processor {
            ProcessorId::Denoise => {
                let d = &mut core.config.chain.denoise;
                ui.label(
                    egui::RichText::new("Strength")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                let mut pct = d.strength * 100.0;
                if numeric_stepper(
                    ui,
                    "dn_str",
                    &mut pct,
                    0.0..=100.0,
                    5.0,
                    45.0,
                    |v| format!("{v:.0}%"),
                    84.0,
                )
                .changed()
                {
                    d.strength = pct / 100.0;
                    changed = true;
                }
                ui.label(
                    egui::RichText::new("Threshold")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "dn_thr",
                    &mut d.threshold_db,
                    -80.0..=-20.0,
                    1.0,
                    -46.0,
                    format_db,
                    96.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("HPF")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "dn_hpf",
                    &mut d.hpf_hz,
                    20.0..=200.0,
                    5.0,
                    60.0,
                    format_hz,
                    92.0,
                )
                .changed();
            }
            ProcessorId::Gate => {
                let g = &mut core.config.chain.gate;
                ui.label(
                    egui::RichText::new("Threshold")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "gt_thr",
                    &mut g.threshold_db,
                    -80.0..=0.0,
                    1.0,
                    -42.0,
                    format_db,
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Range")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "gt_rng",
                    &mut g.range_db,
                    -80.0..=0.0,
                    1.0,
                    -36.0,
                    format_db,
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Attack")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "gt_atk",
                    &mut g.attack_ms,
                    0.2..=100.0,
                    1.0,
                    4.0,
                    |v| format!("{v:.1} ms"),
                    90.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Release")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "gt_rel",
                    &mut g.release_ms,
                    5.0..=1000.0,
                    10.0,
                    140.0,
                    |v| format!("{v:.0} ms"),
                    92.0,
                )
                .changed();
            }
            ProcessorId::Compressor => {
                let c = &mut core.config.chain.compressor;
                ui.label(
                    egui::RichText::new("Threshold")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "cp_thr",
                    &mut c.threshold_db,
                    -60.0..=0.0,
                    1.0,
                    -20.0,
                    format_db,
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Ratio")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "cp_rat",
                    &mut c.ratio,
                    1.0..=20.0,
                    0.5,
                    3.5,
                    |v| format!("{v:.1}:1"),
                    84.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Attack")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "cp_atk",
                    &mut c.attack_ms,
                    0.2..=200.0,
                    1.0,
                    8.0,
                    |v| format!("{v:.1} ms"),
                    88.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Release")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "cp_rel",
                    &mut c.release_ms,
                    5.0..=1500.0,
                    10.0,
                    120.0,
                    |v| format!("{v:.0} ms"),
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Makeup")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "cp_mkp",
                    &mut c.makeup_db,
                    -12.0..=24.0,
                    0.5,
                    2.5,
                    format_db,
                    92.0,
                )
                .changed();
            }
            ProcessorId::DeEsser => {
                let d = &mut core.config.chain.de_esser;
                ui.label(
                    egui::RichText::new("Frequency")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "ds_frq",
                    &mut d.freq_hz,
                    2500.0..=12000.0,
                    100.0,
                    6500.0,
                    format_hz,
                    96.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Threshold")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "ds_thr",
                    &mut d.threshold_db,
                    -60.0..=0.0,
                    1.0,
                    -26.0,
                    format_db,
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Reduction")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "ds_red",
                    &mut d.reduction_db,
                    0.0..=18.0,
                    0.5,
                    6.0,
                    |v| format!("{v:.1} dB"),
                    88.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Q")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "ds_q",
                    &mut d.q,
                    0.5..=10.0,
                    0.1,
                    2.0,
                    |v| format!("{v:.2}"),
                    78.0,
                )
                .changed();
            }
            ProcessorId::Limiter => {
                let l = &mut core.config.chain.limiter;
                ui.label(
                    egui::RichText::new("Ceiling")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "lm_cl",
                    &mut l.ceiling_db,
                    -24.0..=0.0,
                    0.5,
                    -1.0,
                    format_db,
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Release")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "lm_rel",
                    &mut l.release_ms,
                    10.0..=1000.0,
                    10.0,
                    80.0,
                    |v| format!("{v:.0} ms"),
                    92.0,
                )
                .changed();
                ui.label(
                    egui::RichText::new("Drive")
                        .color(colors::TEXT_SECONDARY)
                        .size(12.0),
                );
                changed |= numeric_stepper(
                    ui,
                    "lm_drv",
                    &mut l.input_gain_db,
                    -12.0..=18.0,
                    0.5,
                    0.0,
                    format_db,
                    92.0,
                )
                .changed();
            }
            ProcessorId::Equalizer => {}
        }
    });
    if changed {
        core.sync_chain();
    }
}
