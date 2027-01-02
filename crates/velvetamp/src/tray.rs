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
        let mut actions = Vec::new();
        #[cfg(not(target_os = "android"))]
        {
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
        }
        actions
    }
}

impl Default for OsTray {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_os = "android"))]
fn load_embedded_tray_icon() -> Option<tray_icon::Icon> {
    const ICON_PNG: &[u8] = include_bytes!("../../../assets/velvetamp.png");
    let img = image::load_from_memory(ICON_PNG)
        .ok()?
        .resize_exact(32, 32, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let (w, h) = img.dimensions();
    tray_icon::Icon::from_rgba(img.into_raw(), w, h).ok()
}
