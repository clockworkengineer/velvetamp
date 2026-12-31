pub mod app;
pub mod scanner;
pub mod theme;
pub mod ui;
pub mod visualizer;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: eframe::egui_winit::winit::platform::android::activity::AndroidApp) {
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
