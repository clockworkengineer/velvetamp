use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dsp::DspSettings;
use crate::error::{CoreError, CoreResult};
use crate::library::LibraryView;
use crate::playlist::RepeatMode;

/// Persisted VelvetAmp user preferences, window layout, and last session state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub volume: f32,
    pub muted: bool,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    pub dsp: DspSettings,
    pub theme_id: String,
    pub visualizer_mode: String,
    pub show_remaining_time: bool,
    pub show_eq_drawer: bool,
    pub compact_mode: bool,
    pub window_size: Option<[f32; 2]>,
    pub window_pos: Option<[f32; 2]>,
    pub window_maximized: bool,
    pub active_tab: String,
    pub library_view: LibraryView,
    pub playlist_paths: Vec<PathBuf>,
    pub favorite_paths: Vec<PathBuf>,
    pub current_index: Option<usize>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            volume: 0.85,
            muted: false,
            repeat: RepeatMode::Off,
            shuffle: false,
            dsp: DspSettings::default(),
            theme_id: "velvet".to_string(),
            visualizer_mode: "spectrum".to_string(),
            show_remaining_time: false,
            show_eq_drawer: false,
            compact_mode: false,
            window_size: None,
            window_pos: None,
            window_maximized: false,
            active_tab: "playlist".to_string(),
            library_view: LibraryView::ByArtist,
            playlist_paths: Vec::new(),
            favorite_paths: Vec::new(),
            current_index: None,
        }
    }
}

impl SessionState {
    /// Returns the default OS-appropriate path for `session.json`.
    pub fn default_path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        let base = std::env::var_os("APPDATA").map(PathBuf::from);
        #[cfg(not(target_os = "windows"))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

        base.map(|dir| dir.join("VelvetAmp").join("session.json"))
    }

    pub fn load_from_path(path: &Path) -> CoreResult<Self> {
        let data = fs::read_to_string(path)?;
        serde_json::from_str(&data)
            .map_err(|e| CoreError::Serialization(format!("failed to parse session: {e}")))
    }

    pub fn save_to_path(&self, path: &Path) -> CoreResult<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec(self)
            .map_err(|e| CoreError::Serialization(format!("failed to serialize session: {e}")))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, json)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}
