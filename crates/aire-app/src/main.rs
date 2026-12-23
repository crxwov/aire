#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use aire_config::AppConfig;
use aire_core::AppCore;
use anyhow::{Context, Result};
use eframe::egui;

struct AireApp {
    core: AppCore,
}

impl eframe::App for AireApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        aire_ui::render_app(ui, &mut self.core);
    }

    fn on_exit(&mut self) {
        self.core.flush_config();
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,aire=debug".into()),
        )
        .init();

    let config = AppConfig::load_default().unwrap_or_else(|err| {
        tracing::warn!(%err, "using default configuration");
        AppConfig::default()
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("aire.")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 680.0])
            .with_decorations(false),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "aire.",
        options,
        Box::new(move |cc| {
            aire_ui::configure_theme(&cc.egui_ctx);
            Ok(Box::new(AireApp {
                core: AppCore::new(config),
            }))
        }),
    )
    .map_err(|err| anyhow::anyhow!("eframe failed: {err}"))
    .context("failed to launch aire. window")
}
