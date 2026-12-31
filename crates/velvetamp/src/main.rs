#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use std::env;

use eframe::egui;
use velvetamp_app::app::{
    DEFAULT_FULL_WINDOW_SIZE, MIN_FULL_WINDOW_SIZE, VelvetAmpApp, collect_cli_paths,
    mini_window_size,
};
use velvetamp_core::SessionState;

fn main() -> eframe::Result<()> {
    let initial_paths = collect_cli_paths(env::args());

    let session = SessionState::default_path()
        .and_then(|p| SessionState::load_from_path(&p).ok())
        .unwrap_or_default();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("VelvetAmp")
        .with_drag_and_drop(true);

    if let Some([x, y]) = session.window_pos
        && x.is_finite()
        && y.is_finite()
        && x > -4000.0
        && y > -4000.0
    {
        viewport = viewport.with_position([x, y]);
    }

    if session.compact_mode {
        let mini = mini_window_size(session.show_eq_drawer);
        viewport = viewport
            .with_inner_size(mini)
            .with_min_inner_size(mini)
            .with_max_inner_size(mini)
            .with_resizable(false);
    } else {
        let size = session
            .window_size
            .map(|[w, h]| [w.max(MIN_FULL_WINDOW_SIZE[0]), h.max(MIN_FULL_WINDOW_SIZE[1])])
            .unwrap_or(DEFAULT_FULL_WINDOW_SIZE);
        viewport = viewport
            .with_inner_size(size)
            .with_min_inner_size(MIN_FULL_WINDOW_SIZE)
            .with_resizable(true)
            .with_maximized(session.window_maximized);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "VelvetAmp",
        native_options,
        Box::new(move |_cc| Ok(Box::new(VelvetAmpApp::new(initial_paths)))),
    )
}
