use std::f32::consts::TAU;

use aire_dsp::FilterType;
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2, vec2};

/// Draw the custom three-wave `aire.` brand mark.
pub fn draw_aire_logo(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.2, color);
    let cy = rect.center().y;
    let offsets = [-6.5_f32, 0.0, 6.5];
    let segs = 24;
    for dy in offsets {
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let x = rect.left() + t * rect.width();
            let y = cy + dy + (t * TAU).sin() * 2.5;
            pts.push(pos2(x, y));
        }
        painter.add(egui::Shape::line(pts, stroke));
    }
}

/// Thin monochrome microphone glyph.
pub fn draw_mic_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.35, color);
    let r = size * 0.22;
    let cap_rect =
        Rect::from_center_size(center + vec2(0.0, -size * 0.08), vec2(r * 2.0, size * 0.48));
    painter.rect_stroke(
        cap_rect,
        egui::CornerRadius::same((r.max(2.0)) as u8),
        s,
        egui::StrokeKind::Middle,
    );

    let arc_r = size * 0.32;
    let arc_cy = center.y + size * 0.04;
    let mut pts = Vec::with_capacity(13);
    for i in 0..=12 {
        let a = (i as f32 / 12.0) * std::f32::consts::PI;
        pts.push(pos2(center.x + a.cos() * arc_r, arc_cy + a.sin() * arc_r));
    }
    painter.add(egui::Shape::line(pts, s));
    painter.line_segment(
        [
            pos2(center.x, arc_cy + arc_r),
            pos2(center.x, center.y + size * 0.46),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(center.x - size * 0.2, center.y + size * 0.46),
            pos2(center.x + size * 0.2, center.y + size * 0.46),
        ],
        s,
    );
}

/// Minimal vertical waveform bars representing virtual microphone output.
pub fn draw_waveform_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.4, color);
    let heights = [0.28, 0.55, 0.85, 0.42, 0.72, 0.30];
    let step = size / (heights.len() as f32);
    let start_x = center.x - (heights.len() as f32 - 1.0) * 0.5 * step;
    for (i, h) in heights.iter().enumerate() {
        let x = start_x + i as f32 * step;
        let half = size * h * 0.48;
        painter.line_segment([pos2(x, center.y - half), pos2(x, center.y + half)], s);
    }
}

/// Thin monochrome headphones glyph for monitoring toggle.
pub fn draw_headphones_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.35, color);
    let r = size * 0.38;
    let mut arc = Vec::with_capacity(17);
    for i in 0..=16 {
        let a = std::f32::consts::PI + (i as f32 / 16.0) * std::f32::consts::PI;
        arc.push(pos2(
            center.x + a.cos() * r,
            center.y + size * 0.04 + a.sin() * r,
        ));
    }
    painter.add(egui::Shape::line(arc, s));
    let left_cup = Rect::from_min_size(
        pos2(center.x - r - 1.2, center.y + 0.0),
        vec2(4.0, size * 0.34),
    );
    let right_cup = Rect::from_min_size(
        pos2(center.x + r - 2.8, center.y + 0.0),
        vec2(4.0, size * 0.34),
    );
    painter.rect_stroke(left_cup, 2, s, egui::StrokeKind::Middle);
    painter.rect_stroke(right_cup, 2, s, egui::StrokeKind::Middle);
}

/// Power button glyph for processor cards.
pub fn draw_power_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.4, color);
    let r = size * 0.36;
    let mut pts = Vec::with_capacity(20);
    let start = -std::f32::consts::FRAC_PI_2 + 0.55;
    let end = start + TAU - 1.1;
    for i in 0..=18 {
        let a = start + (i as f32 / 18.0) * (end - start);
        pts.push(pos2(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    painter.add(egui::Shape::line(pts, s));
    painter.line_segment(
        [
            pos2(center.x, center.y - r - 1.0),
            pos2(center.x, center.y - r * 0.15),
        ],
        s,
    );
}

pub fn draw_undo_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.4, color);
    let y = center.y - size * 0.12;
    let left = center.x - size * 0.34;
    let right = center.x + size * 0.22;
    painter.line_segment([pos2(left, y), pos2(right, y)], s);
    painter.line_segment([pos2(left, y), pos2(left + 3.8, y - 3.5)], s);
    painter.line_segment([pos2(left, y), pos2(left + 3.8, y + 3.5)], s);
    let mut arc = Vec::with_capacity(10);
    let r = size * 0.24;
    let ac = pos2(right, y + r);
    for i in 0..=8 {
        let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / 8.0) * std::f32::consts::PI;
        arc.push(pos2(ac.x + a.cos() * r, ac.y + a.sin() * r));
    }
    painter.add(egui::Shape::line(arc, s));
    painter.line_segment(
        [pos2(right - 4.0, y + r * 2.0), pos2(right, y + r * 2.0)],
        s,
    );
}

pub fn draw_redo_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.4, color);
    let y = center.y - size * 0.12;
    let right = center.x + size * 0.34;
    let left = center.x - size * 0.22;
    painter.line_segment([pos2(left, y), pos2(right, y)], s);
    painter.line_segment([pos2(right, y), pos2(right - 3.8, y - 3.5)], s);
    painter.line_segment([pos2(right, y), pos2(right - 3.8, y + 3.5)], s);
    let mut arc = Vec::with_capacity(10);
    let r = size * 0.24;
    let ac = pos2(left, y + r);
    for i in 0..=8 {
        let a = -std::f32::consts::FRAC_PI_2 - (i as f32 / 8.0) * std::f32::consts::PI;
        arc.push(pos2(ac.x + a.cos() * r, ac.y + a.sin() * r));
    }
    painter.add(egui::Shape::line(arc, s));
    painter.line_segment([pos2(left, y + r * 2.0), pos2(left + 4.0, y + r * 2.0)], s);
}

pub fn draw_analyzer_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.35, color);
    let h = [0.35, 0.72, 0.96, 0.55, 0.80];
    let step = size * 0.2;
    let start_x = center.x - step * 2.0;
    let base_y = center.y + size * 0.38;
    for (i, v) in h.iter().enumerate() {
        let x = start_x + i as f32 * step;
        painter.line_segment([pos2(x, base_y), pos2(x, base_y - size * 0.76 * v)], s);
    }
}

pub fn draw_chevron_down(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.35, color);
    let hw = size * 0.35;
    let hh = size * 0.18;
    painter.line_segment(
        [
            pos2(center.x - hw, center.y - hh),
            pos2(center.x, center.y + hh),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(center.x, center.y + hh),
            pos2(center.x + hw, center.y - hh),
        ],
        s,
    );
}

pub fn draw_chevron_left(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.35, color);
    let hh = size * 0.32;
    let hw = size * 0.18;
    painter.line_segment(
        [
            pos2(center.x + hw, center.y - hh),
            pos2(center.x - hw, center.y),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(center.x - hw, center.y),
            pos2(center.x + hw, center.y + hh),
        ],
        s,
    );
}

pub fn draw_chevron_right(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = Stroke::new(1.35, color);
    let hh = size * 0.32;
    let hw = size * 0.18;
    painter.line_segment(
        [
            pos2(center.x - hw, center.y - hh),
            pos2(center.x + hw, center.y),
        ],
        s,
    );
    painter.line_segment(
        [
            pos2(center.x + hw, center.y),
            pos2(center.x - hw, center.y + hh),
        ],
        s,
    );
}

pub fn draw_filter_shape(painter: &Painter, rect: Rect, filter: FilterType, color: Color32) {
    let s = Stroke::new(1.4, color);
    let l = rect.left() + 2.0;
    let r = rect.right() - 2.0;
    let b = rect.bottom() - 2.0;
    let t = rect.top() + 2.0;
    let m = rect.center().y + 1.0;

    let mut pts = Vec::with_capacity(21);
    for i in 0..=20 {
        let u = i as f32 / 20.0;
        let x = l + u * (r - l);
        let y = match filter {
            FilterType::Bell => {
                let g = (-((u - 0.5) / 0.2).powi(2)).exp();
                b - g * (b - t)
            }
            FilterType::LowShelf => {
                let v = 1.0 / (1.0 + ((u - 0.45) * 10.0).exp());
                b - v * (b - t) * 0.85
            }
            FilterType::HighShelf => {
                let v = 1.0 / (1.0 + (-(u - 0.55) * 10.0).exp());
                b - v * (b - t) * 0.85
            }
            FilterType::HighPass => {
                if u < 0.3 {
                    b
                } else {
                    let v = ((u - 0.3) / 0.35).clamp(0.0, 1.0);
                    b - (1.0 - (1.0 - v).powi(2)) * (b - m)
                }
            }
            FilterType::LowPass => {
                if u > 0.7 {
                    b
                } else {
                    let v = ((0.7 - u) / 0.35).clamp(0.0, 1.0);
                    b - (1.0 - (1.0 - v).powi(2)) * (b - m)
                }
            }
            FilterType::Notch => {
                let g = (-((u - 0.5) / 0.14).powi(2)).exp();
                t + g * (b - t)
            }
        };
        pts.push(pos2(x, y));
    }
    painter.add(egui::Shape::line(pts, s));
}
