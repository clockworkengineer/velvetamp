//! VelvetAmp native GUI application library (`eframe` / `egui`), shared by
//! the desktop binary (`main.rs`) and the Android `cdylib` (`android_main`).

pub mod app;
pub mod hotkeys;
pub mod integrations;
pub mod media_controls;
pub mod scanner;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod visualizer;
pub mod window;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use std::path::PathBuf;

    let mut initial_paths = Vec::new();
    for dir in ["/storage/emulated/0/Music", "/sdcard/Music"] {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            initial_paths.push(p);
            break;
        }
    }

    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };

    let _ = eframe::run_native(
        "VelvetAmp",
        options,
        Box::new(move |_cc| Ok(Box::new(app::VelvetAmpApp::new(initial_paths)))),
    );
}

#[cfg(test)]
mod tests {
    use velvetamp_core::SessionState;

    use crate::theme::{THEME_SPECS, ThemeId};
    use crate::visualizer::{VISUALIZER_SPECS, VisualizerMode};
    use crate::window::{WindowManager, is_valid_window_pos, mini_window_size};

    #[test]
    fn theme_and_visualizer_ocp_tables_round_trip_and_cycle() {
        let mut theme = ThemeId::default();
        for spec in THEME_SPECS {
            assert_eq!(ThemeId::from_id_str(spec.key), spec.id);
            assert_eq!(spec.id.id_str(), spec.key);
            assert_eq!(spec.id.label(), spec.label);
            theme = theme.cycle();
        }
        assert_eq!(theme, ThemeId::default());

        let mut vis = VisualizerMode::default();
        for spec in VISUALIZER_SPECS {
            assert_eq!(VisualizerMode::from_id_str(spec.key), spec.mode);
            assert_eq!(spec.mode.label(), spec.label);
            vis = vis.cycle();
        }
        assert_eq!(vis, VisualizerMode::default());
    }

    #[test]
    fn window_manager_restores_session_and_validates_positions() {
        let session = SessionState {
            compact_mode: true,
            window_size: Some([1000.0, 700.0]),
            window_pos: Some([100.0, 50.0]),
            ..Default::default()
        };
        let mut wm = WindowManager::from_session(&session);
        assert!(wm.compact_mode);
        assert_eq!(wm.saved_full_size, [1000.0, 700.0]);
        assert!(is_valid_window_pos([100.0, 50.0]));
        assert!(!is_valid_window_pos([-32000.0, -32000.0]));
        assert!(mini_window_size(true)[1] > mini_window_size(false)[1]);

        wm.toggle_compact();
        assert!(!wm.compact_mode);
    }
}
