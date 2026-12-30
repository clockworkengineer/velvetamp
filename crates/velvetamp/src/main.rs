#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use std::env;

use eframe::egui;
use velvetamp_app::app::{VelvetAmpApp, collect_cli_paths};

fn main() -> eframe::Result<()> {
    let initial_paths = collect_cli_paths(env::args());

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VelvetAmp")
            .with_inner_size([860.0, 680.0])
            .with_min_inner_size([640.0, 320.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "VelvetAmp",
        native_options,
        Box::new(move |_cc| Ok(Box::new(VelvetAmpApp::new(initial_paths)))),
    )
}
