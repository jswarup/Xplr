// main.rs --------------------------------------------------------------------------------------------------------
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod fascia;
mod fenst;
mod pedestel;

use eframe::egui;
use fascia::xplrui as ui;
use fenst::xplr::{archive, browser, editor, files, history, platform, preview, search, tree};

// Desktop application entry point and native window setup.

fn main() -> eframe::Result {
    let folder = std::env::args_os()
        .nth(1)
        .and_then(|p| std::path::absolute(p).ok())
        .unwrap_or_else(platform::root);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([740.0, 460.0])
            .with_icon(ui::window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Xplr",
        options,
        Box::new(move |cc| {
            ui::configure(&cc.egui_ctx);
            let mut app = app::Explorer::new(&cc.egui_ctx, folder);
            app.load_history();
            Ok(Box::new(app))
        }),
    )
}

//-------------------------------------------------------------------------------------------------
