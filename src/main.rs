#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod artwork;
mod audio;
mod desktop;
mod downloads;
mod integrations;
mod library;
mod lyrics;
mod paths;
mod ui;
mod util;
mod ytdlp;
mod ytmusic;

use eframe::egui;

fn load_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.ico")).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width: w, height: h })
}

fn main() -> eframe::Result<()> {
    if !desktop::claim_single_instance() {
        // the running Melodify shows itself instead
        return Ok(());
    }
    let _ = paths::paths();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Melodify")
        .with_app_id("Melodify")
        .with_inner_size([1320.0, 840.0])
        .with_min_inner_size([940.0, 620.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        // Melodify remembers the window itself (see App::track_window):
        // eframe also saved it while minimized, which reopened it tiny
        persist_window: false,
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Melodify", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
