#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use std::env;

use velvetamp_app::app::{VelvetAmpApp, collect_cli_paths};
use velvetamp_app::window::WindowManager;
use velvetamp_core::SessionState;

fn main() -> eframe::Result<()> {
    let initial_paths = collect_cli_paths(env::args());

    let session = SessionState::default_path()
        .and_then(|p| SessionState::load_from_path(&p).ok())
        .unwrap_or_default();

    let native_options = eframe::NativeOptions {
        viewport: WindowManager::build_startup_viewport(&session),
        ..Default::default()
    };

    eframe::run_native(
        "VelvetAmp",
        native_options,
        Box::new(move |cc| Ok(Box::new(VelvetAmpApp::new_with_cc(initial_paths, Some(cc))))),
    )
}
