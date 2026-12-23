use aire_analyzer::{freq_to_norm, norm_to_freq};
use aire_core::AppCore;
use aire_dsp::FilterType;
use egui::{
    Align2, Color32, CornerRadius, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::theme::{colors, mono_font, sans_font};
use crate::widgets::{format_db, format_hz};

const DB_MIN: f32 = -36.0;
const DB_MAX: f32 = 12.0;

fn db_to_y(rect: Rect, db: f32) -> f32 {
    let t = ((db - DB_MIN) / (DB_MAX - DB_MIN)).clamp(0.0, 1.0);
    rect.bottom() - t * rect.height()
}

fn y_to_db(rect: Rect, y: f32) -> f32 {
    let t = ((rect.bottom() - y) / rect.height()).clamp(0.0, 1.0);
    DB_MIN + t * (DB_MAX - DB_MIN)
}

fn freq_to_x(rect: Rect, freq: f32) -> f32 {
    rect.left() + freq_to_norm(freq) * rect.width()
}

fn x_to_freq(rect: Rect, x: f32) -> f32 {
    let t = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    norm_to_freq(t)
}

/// Interactive logarithmic 20 Hz–20 kHz × -36..+12 dB parametric EQ canvas.
pub fn draw_eq_canvas(ui: &mut Ui, rect: Rect, core: &mut AppCore) {
    let plot_rect = Rect::from_min_max(
        pos2(rect.left() + 34.0, rect.top() + 18.0),
        pos2(rect.right() - 10.0, rect.bottom() - 20.0),
    );

    let p = ui.painter().with_clip_rect(rect);

    // Axis labels
    p.text(
        pos2(plot_rect.left() - 6.0, plot_rect.top() - 10.0),
        Align2::RIGHT_CENTER,
        "dB",
        sans_font(10.0),
        colors::TEXT_SECONDARY,
    );
    for db in [12, 9, 6, 3, 0, -3, -6, -9, -12, -24, -36] {
        let y = db_to_y(plot_rect, db as f32);
        let label = if db > 0 {
            format!("+{db}")
        } else {
            format!("{db}")
        };
        p.text(
            pos2(plot_rect.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            label,
            mono_font(10.0),
            colors::TEXT_SECONDARY,
        );
        draw_dotted_hline(
            &p,
            plot_rect.left(),
            plot_rect.right(),
            y,
            if db == 0 {
                colors::BORDER
            } else {
                colors::GRID
            },
        );
    }

    for (freq, lbl) in [
        (20.0, "20"),
        (50.0, "50"),
        (100.0, "100"),
        (200.0, "200"),
        (500.0, "500"),
        (1000.0, "1k"),
        (2000.0, "2k"),
        (5000.0, "5k"),
        (10000.0, "10k"),
        (20000.0, "20k"),
    ] {
        let x = freq_to_x(plot_rect, freq);
        draw_dotted_vline(&p, x, plot_rect.top(), plot_rect.bottom(), colors::GRID);
        p.text(
            pos2(x, plot_rect.bottom() + 10.0),
            Align2::CENTER_CENTER,
            lbl,
            mono_font(10.0),
            colors::TEXT_SECONDARY,
        );
    }
    p.text(
        pos2(plot_rect.right() - 2.0, plot_rect.bottom() + 10.0),
        Align2::RIGHT_CENTER,
        "Hz",
        sans_font(9.5),
        colors::TEXT_SECONDARY,
    );

    // Spectrum fill with halftone dot texture + crisp gray contour
    if core.config.ui.analyzer_visible {
        let spec_bins = &core.telemetry.spectrum_db;
        let plot_p = ui.painter().with_clip_rect(plot_rect);
        let dot_step = 4.0_f32;
        let cols = (plot_rect.width() / dot_step) as usize;
        let mut contour_pts = Vec::with_capacity(cols + 1);
        for c in 0..=cols {
            let t = c as f32 / cols.max(1) as f32;
            let x = plot_rect.left() + t * plot_rect.width();
            let bin_f = t * (spec_bins.len().saturating_sub(1)) as f32;
            let i0 = bin_f.floor() as usize;
            let i1 = (i0 + 1).min(spec_bins.len().saturating_sub(1));
            let frac = bin_f - i0 as f32;
            let db = spec_bins[i0] * (1.0 - frac) + spec_bins[i1] * frac;
            // Shift spectrum visually into the EQ graph dynamic range
            let mapped_db = (db + 16.0).clamp(DB_MIN, DB_MAX);
            let y = db_to_y(plot_rect, mapped_db);
            contour_pts.push(pos2(x, y));

            if c < cols {
                let mut dy = plot_rect.bottom() - 2.0;
                while dy > y + 2.0 {
                    let row_alpha =
                        (((dy - y) / (plot_rect.height() * 0.65)).clamp(0.12, 0.55) * 255.0) as u8;
                    let col = Color32::from_rgba_unmultiplied(0xA8, 0xA8, 0xA8, row_alpha);
                    plot_p.rect_filled(Rect::from_center_size(pos2(x, dy), vec2(1.4, 1.4)), 0, col);
                    dy -= dot_step;
                }
            }
        }
        plot_p.add(egui::Shape::line(
            contour_pts,
            Stroke::new(1.0, colors::SPECTRUM_LINE),
        ));
    }

    // Handle canvas interactions
    let canvas_resp = ui.interact(
        plot_rect,
        ui.scope_id().with("eq_canvas"),
        Sense::click_and_drag(),
    );
    let sr = core.telemetry.sample_rate.max(8_000) as f32;

    if canvas_resp.double_clicked()
        && let Some(pos) = canvas_resp.interact_pointer_pos()
    {
        let freq = x_to_freq(plot_rect, pos.x);
        let gain = y_to_db(plot_rect, pos.y).clamp(-24.0, 18.0);
        core.add_eq_band(freq, gain);
    }

    if canvas_resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.1
            && let Some(band) = core.config.chain.eq.bands.get_mut(core.selected_eq_band)
        {
            band.q = (band.q + scroll_y * 0.008).clamp(0.15, 18.0);
            core.sync_chain();
        }
    }

    if ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        && !ui.ctx().egui_wants_keyboard_input()
    {
        core.remove_selected_eq_band();
    }

    // Compute and draw live EQ frequency response curve
    let eq_curve_p = ui.painter().with_clip_rect(plot_rect);
    let samples = 220usize;
    let mut curve_pts = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let t = i as f32 / samples as f32;
        let freq = norm_to_freq(t);
        let mag_db = core.config.chain.eq.magnitude_db_at(freq, sr);
        let x = plot_rect.left() + t * plot_rect.width();
        let y = db_to_y(plot_rect, mag_db);
        curve_pts.push(pos2(x, y));
    }
    let curve_color = if core.config.chain.eq.bypassed {
        colors::DISABLED
    } else {
        colors::ACCENT
    };
    eq_curve_p.add(egui::Shape::line(curve_pts, Stroke::new(2.0, curve_color)));

    // Draw interactive band nodes
    let mut changed = false;
    let mut selected_tooltip: Option<(Pos2, String)> = None;
    let band_count = core.config.chain.eq.bands.len();
    for idx in 0..band_count {
        let band = core.config.chain.eq.bands[idx];
        if !band.active {
            continue;
        }
        let bx = freq_to_x(plot_rect, band.freq_hz);
        let by = db_to_y(
            plot_rect,
            if matches!(
                band.filter_type,
                FilterType::HighPass | FilterType::LowPass | FilterType::Notch
            ) {
                0.0
            } else {
                band.gain_db
            },
        );
        let center = pos2(bx, by);
        let hit = Rect::from_center_size(center, vec2(22.0, 22.0));
        let resp = ui.interact(
            hit,
            ui.scope_id().with("eq_band").with(idx),
            Sense::click_and_drag(),
        );

        if resp.clicked() || resp.drag_started() {
            core.selected_eq_band = idx;
            if resp.drag_started() {
                core.push_undo_snapshot();
            }
        }
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let new_freq = x_to_freq(plot_rect, pos.x);
            let new_gain = y_to_db(plot_rect, pos.y).clamp(-24.0, 18.0);
            if let Some(b) = core.config.chain.eq.bands.get_mut(idx) {
                b.freq_hz = new_freq;
                if !matches!(
                    b.filter_type,
                    FilterType::HighPass | FilterType::LowPass | FilterType::Notch
                ) {
                    b.gain_db = new_gain;
                }
                changed = true;
            }
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        resp.context_menu(|ui| {
            for ft in FilterType::ALL {
                if ui.button(ft.label()).clicked() {
                    core.push_undo_snapshot();
                    if let Some(b) = core.config.chain.eq.bands.get_mut(idx) {
                        b.filter_type = ft;
                        changed = true;
                    }
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Delete band").clicked() {
                core.selected_eq_band = idx;
                core.remove_selected_eq_band();
                ui.close();
            }
        });

        let is_selected = idx == core.selected_eq_band;
        if is_selected {
            eq_curve_p.circle_filled(
                center,
                12.0,
                Color32::from_rgba_unmultiplied(0xFF, 0x3B, 0x30, 0x32),
            );
            eq_curve_p.circle_filled(center, 5.5, colors::ACCENT);
            eq_curve_p.circle_stroke(center, 5.5, Stroke::new(1.5, Color32::WHITE));
            let label = format!("{}  {}", format_hz(band.freq_hz), format_db(band.gain_db));
            selected_tooltip = Some((center, label));
        } else {
            eq_curve_p.circle_filled(center, 4.5, Color32::WHITE);
            eq_curve_p.circle_stroke(center, 4.5, Stroke::new(1.8, curve_color));
        }
    }

    if let Some((node_pos, label)) = selected_tooltip {
        let font = mono_font(11.5);
        let text_size = ui
            .painter()
            .layout_no_wrap(label.clone(), font.clone(), Color32::WHITE)
            .size();
        let pill_w = text_size.x + 18.0;
        let pill_h = 24.0;
        let cx = node_pos.x.clamp(
            plot_rect.left() + pill_w * 0.5 + 4.0,
            plot_rect.right() - pill_w * 0.5 - 4.0,
        );
        let bottom = (node_pos.y - 16.0).max(plot_rect.top() + pill_h + 2.0);
        let pill_rect = Rect::from_min_max(
            pos2(cx - pill_w * 0.5, bottom - pill_h),
            pos2(cx + pill_w * 0.5, bottom),
        );

        let tp = ui.painter();
        tp.rect_filled(pill_rect, CornerRadius::same(6), colors::TOOLTIP_BG);
        // Little downward triangle pointer
        let tri = vec![
            pos2(
                node_pos
                    .x
                    .clamp(pill_rect.left() + 8.0, pill_rect.right() - 8.0)
                    - 4.0,
                pill_rect.bottom(),
            ),
            pos2(
                node_pos
                    .x
                    .clamp(pill_rect.left() + 8.0, pill_rect.right() - 8.0)
                    + 4.0,
                pill_rect.bottom(),
            ),
            pos2(
                node_pos
                    .x
                    .clamp(pill_rect.left() + 8.0, pill_rect.right() - 8.0),
                pill_rect.bottom() + 5.0,
            ),
        ];
        tp.add(egui::Shape::convex_polygon(
            tri,
            colors::TOOLTIP_BG,
            Stroke::NONE,
        ));
        tp.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            Color32::WHITE,
        );
    }

    if changed {
        core.sync_chain();
    }
    p.rect_stroke(
        plot_rect,
        0,
        Stroke::new(1.0, Color32::TRANSPARENT),
        StrokeKind::Inside,
    );
}

fn draw_dotted_hline(p: &egui::Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let mut x = x0;
    while x < x1 {
        p.line_segment(
            [pos2(x, y), pos2((x + 2.0).min(x1), y)],
            Stroke::new(1.0, color),
        );
        x += 5.0;
    }
}

fn draw_dotted_vline(p: &egui::Painter, x: f32, y0: f32, y1: f32, color: Color32) {
    let mut y = y0;
    while y < y1 {
        p.line_segment(
            [pos2(x, y), pos2(x, (y + 2.0).min(y1))],
            Stroke::new(1.0, color),
        );
        y += 5.0;
    }
}
