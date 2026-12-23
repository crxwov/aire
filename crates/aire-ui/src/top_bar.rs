use aire_core::{ActiveView, AppCore, EngineStatus};
use egui::{
    Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, ViewportCommand, pos2, vec2,
};

use crate::icons::{draw_aire_logo, draw_headphones_icon};
use crate::theme::{RADIUS_CONTROL, colors, sans_font};

/// Custom top navigation & title bar (`aire. by deytt. | Studio Profiles Settings | Live/Demo | Monitor | Window Controls`).
pub fn draw_top_bar(ui: &mut Ui, core: &mut AppCore) {
    let height = 50.0;
    let (rect, drag_resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());

    // Background + bottom hairline
    ui.painter().rect_filled(rect, 0, colors::SURFACE);
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.bottom()),
            pos2(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, colors::BORDER),
    );

    if drag_resp.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if drag_resp.double_clicked() {
        let is_max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!is_max));
    }

    let p = ui.painter();
    let cy = rect.center().y;

    // Left: Logo + "aire." + "by deytt."
    let logo_rect = Rect::from_min_size(pos2(rect.left() + 18.0, cy - 10.0), vec2(26.0, 20.0));
    draw_aire_logo(p, logo_rect, colors::TEXT_PRIMARY);
    let aire_pos = pos2(logo_rect.right() + 9.0, cy - 1.0);
    let aire_galley = p.layout_no_wrap("aire".to_string(), sans_font(22.0), colors::TEXT_PRIMARY);
    let aire_w = aire_galley.size().x;
    p.galley(
        pos2(aire_pos.x, cy - aire_galley.size().y * 0.5 - 1.0),
        aire_galley,
        colors::TEXT_PRIMARY,
    );
    p.circle_filled(
        pos2(aire_pos.x + aire_w + 4.0, cy + 5.0),
        3.0,
        colors::ACCENT,
    );
    p.text(
        pos2(aire_pos.x + aire_w + 15.0, cy + 2.0),
        Align2::LEFT_CENTER,
        "by deytt.",
        sans_font(11.5),
        colors::TEXT_SECONDARY,
    );

    // Center: Studio / Profiles / Settings tabs
    let tabs = [
        (ActiveView::Studio, "Studio"),
        (ActiveView::Profiles, "Profiles"),
        (ActiveView::Settings, "Settings"),
    ];
    let tab_w = 88.0;
    let total_tabs_w = tab_w * tabs.len() as f32;
    let tabs_start_x = rect.center().x - total_tabs_w * 0.5;
    for (i, (view, label)) in tabs.iter().copied().enumerate() {
        let tr = Rect::from_min_size(
            pos2(tabs_start_x + i as f32 * tab_w, rect.top()),
            vec2(tab_w, height),
        );
        let resp = ui.interact(tr, ui.scope_id().with("nav_tab").with(i), Sense::click());
        let active = core.active_view == view;
        let color = if active || resp.hovered() {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        };
        p.text(
            tr.center(),
            Align2::CENTER_CENTER,
            label,
            sans_font(13.5),
            color,
        );
        if active {
            p.rect_filled(
                Rect::from_min_max(
                    pos2(tr.left() + 18.0, tr.bottom() - 2.5),
                    pos2(tr.right() - 18.0, tr.bottom()),
                ),
                CornerRadius::same(1),
                colors::ACCENT,
            );
        }
        if resp.clicked() {
            core.active_view = view;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    // Right: Window controls, Monitoring icon button, Live/Demo status pill
    let win_btn_w = 34.0;
    let close_rect = Rect::from_min_size(
        pos2(rect.right() - win_btn_w - 8.0, cy - 14.0),
        vec2(win_btn_w, 28.0),
    );
    let max_rect = Rect::from_min_size(
        pos2(close_rect.left() - win_btn_w, cy - 14.0),
        vec2(win_btn_w, 28.0),
    );
    let min_rect = Rect::from_min_size(
        pos2(max_rect.left() - win_btn_w, cy - 14.0),
        vec2(win_btn_w, 28.0),
    );

    let min_resp = ui.interact(min_rect, ui.scope_id().with("win_min"), Sense::click());
    if min_resp.hovered() {
        p.rect_filled(min_rect, CornerRadius::same(5), colors::HOVER);
    }
    p.line_segment(
        [
            pos2(min_rect.center().x - 5.0, cy + 1.0),
            pos2(min_rect.center().x + 5.0, cy + 1.0),
        ],
        Stroke::new(1.2, colors::TEXT_PRIMARY),
    );
    if min_resp.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    let max_resp = ui.interact(max_rect, ui.scope_id().with("win_max"), Sense::click());
    if max_resp.hovered() {
        p.rect_filled(max_rect, CornerRadius::same(5), colors::HOVER);
    }
    p.rect_stroke(
        Rect::from_center_size(max_rect.center(), vec2(9.0, 9.0)),
        1,
        Stroke::new(1.2, colors::TEXT_PRIMARY),
        StrokeKind::Inside,
    );
    if max_resp.clicked() {
        let is_max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!is_max));
    }

    let close_resp = ui.interact(close_rect, ui.scope_id().with("win_close"), Sense::click());
    if close_resp.hovered() {
        p.rect_filled(close_rect, CornerRadius::same(5), colors::ACCENT);
    }
    let cc = if close_resp.hovered() {
        Color32::WHITE
    } else {
        colors::TEXT_PRIMARY
    };
    let cx = close_rect.center();
    p.line_segment(
        [pos2(cx.x - 4.5, cx.y - 4.5), pos2(cx.x + 4.5, cx.y + 4.5)],
        Stroke::new(1.3, cc),
    );
    p.line_segment(
        [pos2(cx.x + 4.5, cx.y - 4.5), pos2(cx.x - 4.5, cx.y + 4.5)],
        Stroke::new(1.3, cc),
    );
    if close_resp.clicked() {
        core.flush_config();
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }

    // Voice Mirror (listen to yourself on headphones/speakers)
    let mon_rect = Rect::from_min_size(pos2(min_rect.left() - 48.0, cy - 15.0), vec2(38.0, 30.0));
    let mon_resp = ui.interact(mon_rect, ui.scope_id().with("monitor_btn"), Sense::click());
    let mon_on = core.config.audio.monitoring_enabled;
    p.rect_filled(
        mon_rect,
        CornerRadius::same(RADIUS_CONTROL),
        if mon_on {
            Color32::from_rgba_unmultiplied(0xFF, 0x3B, 0x30, 0x1F)
        } else if mon_resp.hovered() {
            colors::HOVER
        } else {
            colors::SURFACE
        },
    );
    p.rect_stroke(
        mon_rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(
            1.0,
            if mon_on {
                colors::ACCENT
            } else {
                colors::BORDER
            },
        ),
        StrokeKind::Inside,
    );
    draw_headphones_icon(
        p,
        mon_rect.center(),
        15.0,
        if mon_on {
            colors::ACCENT
        } else {
            colors::TEXT_PRIMARY
        },
    );
    if mon_resp.clicked() {
        core.set_monitoring(!mon_on);
        core.notify(if !mon_on {
            "Voice Mirror ON (headphones)"
        } else {
            "Voice Mirror OFF"
        });
    }
    mon_resp.on_hover_text(if mon_on {
        "Voice Mirror (listen to yourself): ON"
    } else {
        "Voice Mirror (listen to yourself): OFF"
    });

    // Engine status pill (click to start/stop Live audio)
    let (dot_color, status_label) = match &core.engine_status {
        EngineStatus::Live => (colors::ACCENT, "Live"),
        EngineStatus::Demo => (Color32::from_rgb(0xFF, 0x95, 0x00), "Demo"),
        EngineStatus::Idle => (colors::DISABLED, "Idle"),
        EngineStatus::Error(_) => (colors::ACCENT, "Error"),
    };
    let pill_rect = Rect::from_min_size(pos2(mon_rect.left() - 78.0, cy - 14.0), vec2(68.0, 28.0));
    let pill_resp = ui.interact(
        pill_rect,
        ui.scope_id().with("engine_toggle"),
        Sense::click(),
    );
    if pill_resp.hovered() {
        p.rect_filled(pill_rect, CornerRadius::same(RADIUS_CONTROL), colors::HOVER);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    p.circle_filled(pos2(pill_rect.left() + 14.0, cy), 4.0, dot_color);
    p.text(
        pos2(pill_rect.left() + 24.0, cy),
        Align2::LEFT_CENTER,
        status_label,
        sans_font(12.5),
        colors::TEXT_PRIMARY,
    );
    if pill_resp.clicked() {
        core.toggle_audio();
    }
    let tip = match &core.engine_status {
        EngineStatus::Live => "Audio engine active — click to stop",
        EngineStatus::Demo => "Showing Demo preview — click to start Live audio",
        EngineStatus::Idle => "Audio engine idle — click to start Live audio",
        EngineStatus::Error(e) => e.as_str(),
    };
    pill_resp.on_hover_text(tip);
}
