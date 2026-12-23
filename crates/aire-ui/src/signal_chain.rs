use aire_core::AppCore;
use aire_dsp::ProcessorId;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::icons::draw_power_icon;
use crate::theme::{RADIUS_CARD, colors, sans_font};

/// Bottom horizontal Signal Chain with 6 reorderable processor cards & miniature graphs.
pub fn draw_signal_chain(ui: &mut Ui, core: &mut AppCore) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Signal chain")
                .font(sans_font(17.0))
                .strong()
                .color(colors::TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        let (plus_rect, plus_resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
        let bg = if plus_resp.hovered() {
            colors::HOVER
        } else {
            colors::SURFACE
        };
        ui.painter()
            .rect_filled(plus_rect, CornerRadius::same(6), bg);
        ui.painter().rect_stroke(
            plus_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, colors::BORDER),
            StrokeKind::Inside,
        );
        ui.painter().text(
            plus_rect.center(),
            Align2::CENTER_CENTER,
            "+",
            sans_font(15.0),
            colors::TEXT_PRIMARY,
        );
        if plus_resp.clicked() {
            core.notify("Third-party plugin slots arrive in a future release");
        }
    });

    ui.add_space(6.0);

    let avail_w = ui.available_width();
    let card_h = 104.0;
    let gap = 14.0;
    let card_w = ((avail_w - gap * 5.0) / 6.0).max(120.0);

    let order = core.config.chain.order;
    let mut swap_request: Option<(usize, usize)> = None;
    let drag_id = ui.scope_id().with("chain_drag_from");
    let mut dragging_from: Option<usize> = ui.data(|d| d.get_temp(drag_id));

    let (row_rect, _) = ui.allocate_exact_size(vec2(avail_w, card_h), Sense::hover());

    for (idx, id) in order.iter().copied().enumerate() {
        let x0 = row_rect.left() + idx as f32 * (card_w + gap);
        let card_rect = Rect::from_min_size(pos2(x0, row_rect.top()), vec2(card_w, card_h));

        // Connecting line to next card
        if idx < 5 {
            let line_y = card_rect.center().y;
            ui.painter().line_segment(
                [
                    pos2(card_rect.right(), line_y),
                    pos2(card_rect.right() + gap, line_y),
                ],
                Stroke::new(1.2, colors::BORDER),
            );
        }

        let is_selected = core.selected_processor == id;
        let is_enabled = core.config.chain.is_enabled(id);

        let card_resp = ui.interact(
            card_rect,
            ui.scope_id().with("chain_card").with(idx),
            Sense::click_and_drag(),
        );

        if card_resp.drag_started() {
            dragging_from = Some(idx);
            ui.data_mut(|d| d.insert_temp(drag_id, idx));
        }
        if let Some(from) = dragging_from
            && ui.input(|i| i.pointer.any_released())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && card_rect.contains(pos)
            && from != idx
        {
            swap_request = Some((from, idx));
        }

        let bg = if card_resp.hovered() && !is_selected {
            colors::SURFACE_SUBTLE
        } else {
            colors::SURFACE
        };
        let border_color = if is_selected {
            colors::ACCENT
        } else {
            colors::BORDER
        };
        let border_w = if is_selected { 1.8 } else { 1.0 };

        ui.painter()
            .rect_filled(card_rect, CornerRadius::same(RADIUS_CARD), bg);
        ui.painter().rect_stroke(
            card_rect,
            CornerRadius::same(RADIUS_CARD),
            Stroke::new(border_w, border_color),
            StrokeKind::Inside,
        );

        // Power toggle hit area
        let power_rect = Rect::from_min_size(
            pos2(card_rect.left() + 8.0, card_rect.top() + 8.0),
            vec2(22.0, 22.0),
        );
        let power_resp = ui.interact(
            power_rect,
            ui.scope_id().with("chain_pwr").with(idx),
            Sense::click(),
        );
        let power_color = if !is_enabled {
            colors::DISABLED
        } else {
            colors::TEXT_PRIMARY
        };
        draw_power_icon(ui.painter(), power_rect.center(), 14.0, power_color);
        if power_resp.clicked() {
            core.push_undo_snapshot();
            core.config.chain.set_enabled(id, !is_enabled);
            core.sync_chain();
        } else if card_resp.clicked() {
            core.selected_processor = id;
        }

        // Title
        let title_color = if is_enabled {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        };
        ui.painter().text(
            pos2(power_rect.right() + 6.0, power_rect.center().y),
            Align2::LEFT_CENTER,
            id.label(),
            sans_font(12.5),
            title_color,
        );

        // Mini procedural preview graph
        let mini_rect = Rect::from_min_max(
            pos2(card_rect.left() + 10.0, card_rect.top() + 34.0),
            pos2(card_rect.right() - 10.0, card_rect.bottom() - 10.0),
        );
        let graph_color = if !is_enabled {
            colors::DISABLED
        } else if is_selected {
            colors::ACCENT
        } else {
            colors::TEXT_PRIMARY
        };
        draw_mini_graph(ui.painter(), mini_rect, id, graph_color);

        if card_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    if ui.input(|i| i.pointer.any_released()) {
        ui.data_mut(|d| d.remove::<usize>(drag_id));
    }
    if let Some((from, to)) = swap_request {
        core.reorder_processor(from, to);
    }
}

fn draw_mini_graph(p: &egui::Painter, rect: Rect, id: ProcessorId, color: Color32) {
    let s = Stroke::new(1.5, color);
    let cy = rect.center().y + 4.0;
    match id {
        ProcessorId::Denoise => {
            let n = 64usize;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let decay = (1.0 - t).powf(1.8);
                let wave = (t * 95.0).sin() * decay * rect.height() * 0.42;
                pts.push(pos2(rect.left() + t * rect.width(), cy + wave));
            }
            p.add(egui::Shape::line(pts, Stroke::new(1.1, color)));
        }
        ProcessorId::Gate => {
            let l = rect.left();
            let r = rect.right();
            let b = rect.bottom() - 4.0;
            let t = rect.top() + 6.0;
            let pts = vec![
                pos2(l, b),
                pos2(l + rect.width() * 0.28, b),
                pos2(l + rect.width() * 0.36, t + 4.0),
                pos2(l + rect.width() * 0.46, t),
                pos2(r, t),
            ];
            p.add(egui::Shape::line(pts, s));
        }
        ProcessorId::Equalizer => {
            let n = 48usize;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let hpf = (t * 6.0).clamp(0.0, 1.0).powf(0.45);
                let dip = -(-((t - 0.32) / 0.14).powi(2)).exp() * 0.22;
                let lift = (-((t - 0.78) / 0.22).powi(2)).exp() * 0.28;
                let y = rect.bottom() - (0.12 + (0.45 + dip + lift) * hpf) * rect.height();
                pts.push(pos2(rect.left() + t * rect.width(), y));
            }
            p.add(egui::Shape::line(pts, s));
        }
        ProcessorId::Compressor => {
            let l = rect.left();
            let r = rect.right();
            let b = rect.bottom() - 4.0;
            let t = rect.top() + 6.0;
            let knee_x = l + rect.width() * 0.48;
            let knee_y = b - rect.height() * 0.56;
            let pts = vec![pos2(l, b), pos2(knee_x, knee_y), pos2(r, t + 4.0)];
            p.add(egui::Shape::line(pts, s));
        }
        ProcessorId::DeEsser => {
            let n = 56usize;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let env = (-((t - 0.52) / 0.18).powi(2)).exp();
                let spike = (t * 85.0).sin().abs() * env * rect.height() * 0.72;
                pts.push(pos2(
                    rect.left() + t * rect.width(),
                    rect.bottom() - 4.0 - spike,
                ));
            }
            p.add(egui::Shape::line(pts, Stroke::new(1.1, color)));
        }
        ProcessorId::Limiter => {
            let top = rect.top() + 8.0;
            let mid = rect.center().y + 2.0;
            let n = 64usize;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let raw = (t * 110.0).sin() * 0.95;
                let clamped = raw.clamp(-0.6, 0.6);
                pts.push(pos2(
                    rect.left() + t * rect.width(),
                    mid - clamped * rect.height() * 0.5,
                ));
            }
            p.line_segment(
                [pos2(rect.left(), top), pos2(rect.right(), top)],
                Stroke::new(1.1, color),
            );
            p.add(egui::Shape::line(pts, Stroke::new(1.0, color)));
        }
    }
}
