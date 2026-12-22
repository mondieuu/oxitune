// Yayın derlemesinde arkada konsol penceresi açılmasın.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clipboard;
mod covers;
mod enrich;
mod logo;
mod secret;
mod state;
mod taskbar;
mod theme;

use eframe::egui;

/// Uygulamanın görünen adı (pencere başlığı, başlık çubuğu iletileri).
pub const APP_NAME: &str = "Oxitune";

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: logo::render_rgba(128),
                width: 128,
                height: 128,
            }))
            .with_inner_size([1120.0, 780.0])
            .with_min_inner_size([400.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
