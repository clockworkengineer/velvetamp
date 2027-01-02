use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dsp::DspSettings;
use crate::error::CoreResult;
use crate::library::LibraryView;
use crate::playlist::RepeatMode;
use crate::storage::{config_file_path, load_json, save_json_atomic};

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
    pub output_device: Option<String>,
    pub global_hotkeys: bool,
    pub discord_rpc: bool,
    pub listenbrainz_token: String,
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
            output_device: None,
            global_hotkeys: true,
            discord_rpc: false,
            listenbrainz_token: String::new(),
        }
    }
}

impl SessionState {
    /// Returns the default OS-appropriate path for `session.json`.
    pub fn default_path() -> Option<PathBuf> {
        config_file_path("session.json")
    }

    pub fn load_from_path(path: &Path) -> CoreResult<Self> {
        load_json(path, "session")
    }

    pub fn save_to_path(&self, path: &Path) -> CoreResult<()> {
        save_json_atomic(path, self, "session")
    }
}
