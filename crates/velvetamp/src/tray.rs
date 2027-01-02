/// Actions emitted by clicking items in the OS system tray menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    TogglePlayPause,
    Next,
    Previous,
    ToggleWindow,
    Quit,
}

/// Fault-tolerant cross-platform OS system tray icon & menu (`tray-icon`).
pub struct OsTray {
    #[cfg(not(target_os = "android"))]
    _tray: Option<tray_icon::TrayIcon>,
    #[cfg(not(target_os = "android"))]
    id_play_pause: Option<tray_icon::menu::MenuId>,
    #[cfg(not(target_os = "android"))]
    id_next: Option<tray_icon::menu::MenuId>,
    #[cfg(not(target_os = "android"))]
    id_prev: Option<tray_icon::menu::MenuId>,
    #[cfg(not(target_os = "android"))]
    id_toggle_win: Option<tray_icon::menu::MenuId>,
    #[cfg(not(target_os = "android"))]
    id_quit: Option<tray_icon::menu::MenuId>,
}

impl OsTray {
    #[cfg(not(target_os = "android"))]
    pub fn new() -> Self {
        use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
        use tray_icon::TrayIconBuilder;

        let icon = load_embedded_tray_icon();
        let Some(icon) = icon else {
            return Self::empty();
        };

        let menu = Menu::new();
        let play_pause = MenuItem::new("Play / Pause", true, None);
        let next = MenuItem::new("Next Track", true, None);
        let prev = MenuItem::new("Previous Track", true, None);
        let toggle_win = MenuItem::new("Show / Hide VelvetAmp", true, None);
        let quit = MenuItem::new("Quit VelvetAmp", true, None);

        let id_play_pause = Some(play_pause.id().clone());
        let id_next = Some(next.id().clone());
        let id_prev = Some(prev.id().clone());
        let id_toggle_win = Some(toggle_win.id().clone());
        let id_quit = Some(quit.id().clone());

        let _ = menu.append(&play_pause);
        let _ = menu.append(&next);
        let _ = menu.append(&prev);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&toggle_win);
        let _ = menu.append(&quit);

        let tray = TrayIconBuilder::new()
            .with_tooltip("VelvetAmp")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()
            .ok();

        Self {
            _tray: tray,
            id_play_pause,
            id_next,
            id_prev,
            id_toggle_win,
            id_quit,
        }
    }

    #[cfg(not(target_os = "android"))]
    fn empty() -> Self {
        Self {
            _tray: None,
            id_play_pause: None,
            id_next: None,
            id_prev: None,
            id_toggle_win: None,
            id_quit: None,
        }
    }

    #[cfg(target_os = "android")]
    pub fn new() -> Self {
        Self {}
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        #[cfg(not(target_os = "android"))]
        {
            let mut actions = Vec::new();
            while let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                if self.id_play_pause.as_ref() == Some(&ev.id) {
                    actions.push(TrayAction::TogglePlayPause);
                } else if self.id_next.as_ref() == Some(&ev.id) {
                    actions.push(TrayAction::Next);
                } else if self.id_prev.as_ref() == Some(&ev.id) {
                    actions.push(TrayAction::Previous);
                } else if self.id_toggle_win.as_ref() == Some(&ev.id) {
                    actions.push(TrayAction::ToggleWindow);
                } else if self.id_quit.as_ref() == Some(&ev.id) {
                    actions.push(TrayAction::Quit);
                }
            }
            actions
        }
        #[cfg(target_os = "android")]
        {
            Vec::new()
        }
    }
}

impl Default for OsTray {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_os = "android"))]
fn load_embedded_tray_icon() -> Option<tray_icon::Icon> {
    // Procedurally render a crisp 32x32 VelvetAmp vinyl disc icon in RGBA.
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let center = (SIZE as f32 - 1.0) * 0.5;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let r = (dx * dx + dy * dy).sqrt();
            let px = if r > 15.0 {
                [0, 0, 0, 0]
            } else if r > 13.5 {
                // Outer velvet rim
                [214, 52, 92, 255]
            } else if r > 6.5 {
                // Dark vinyl grooves
                let groove = if ((r as i32) % 2) == 0 { 26 } else { 38 };
                [groove, 20, 34, 255]
            } else if r > 2.2 {
                // Crimson center label
                [224, 58, 98, 255]
            } else {
                // Gold spindle hole
                [248, 206, 108, 255]
            };
            let idx = (y * SIZE + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    tray_icon::Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).ok()
}
