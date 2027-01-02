use velvetamp_core::PlayerCommand;

/// Fault-tolerant system-wide background media hotkeys (`global-hotkey`).
/// Registers:
/// - `Ctrl+Alt+Space`: Play / Pause
/// - `Ctrl+Alt+Right`: Next Track
/// - `Ctrl+Alt+Left`: Previous Track
pub struct GlobalHotkeys {
    enabled: bool,
    #[cfg(not(target_os = "android"))]
    _manager: Option<global_hotkey::GlobalHotKeyManager>,
    #[cfg(not(target_os = "android"))]
    id_play_pause: Option<u32>,
    #[cfg(not(target_os = "android"))]
    id_next: Option<u32>,
    #[cfg(not(target_os = "android"))]
    id_prev: Option<u32>,
}

impl GlobalHotkeys {
    #[cfg(not(target_os = "android"))]
    pub fn new(enabled: bool) -> Self {
        use global_hotkey::GlobalHotKeyManager;
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};

        if !enabled {
            return Self::disabled();
        }

        let Ok(manager) = GlobalHotKeyManager::new() else {
            return Self::disabled();
        };

        let mods = Modifiers::CONTROL | Modifiers::ALT;
        let hk_play = HotKey::new(Some(mods), Code::Space);
        let hk_next = HotKey::new(Some(mods), Code::ArrowRight);
        let hk_prev = HotKey::new(Some(mods), Code::ArrowLeft);

        let id_play_pause = manager.register(hk_play).ok().map(|()| hk_play.id());
        let id_next = manager.register(hk_next).ok().map(|()| hk_next.id());
        let id_prev = manager.register(hk_prev).ok().map(|()| hk_prev.id());

        Self {
            enabled: true,
            _manager: Some(manager),
            id_play_pause,
            id_next,
            id_prev,
        }
    }

    #[cfg(not(target_os = "android"))]
    fn disabled() -> Self {
        Self {
            enabled: false,
            _manager: None,
            id_play_pause: None,
            id_next: None,
            id_prev: None,
        }
    }

    #[cfg(target_os = "android")]
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            *self = Self::new(enabled);
        }
    }

    pub fn poll_commands(&self) -> Vec<PlayerCommand> {
        #[cfg(not(target_os = "android"))]
        {
            if !self.enabled {
                return Vec::new();
            }
            let mut cmds = Vec::new();
            while let Ok(ev) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
                if ev.state == global_hotkey::HotKeyState::Pressed {
                    if self.id_play_pause == Some(ev.id) {
                        cmds.push(PlayerCommand::TogglePlayPause);
                    } else if self.id_next == Some(ev.id) {
                        cmds.push(PlayerCommand::Next);
                    } else if self.id_prev == Some(ev.id) {
                        cmds.push(PlayerCommand::Previous);
                    }
                }
            }
            cmds
        }
        #[cfg(target_os = "android")]
        {
            Vec::new()
        }
    }
}
