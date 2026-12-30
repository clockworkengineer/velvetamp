use std::path::PathBuf;
use std::time::Duration;

/// Playback transport state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Playing,
    Paused,
}

/// Basic metadata and location for an audio track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub path: PathBuf,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration: Option<Duration>,
}

impl Track {
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            title: None,
            artist: None,
            duration: None,
        }
    }

    pub fn display_name(&self) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        self.path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown Track")
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_display_name_falls_back_to_filename() {
        let track = Track::from_path("music/midnight_groove.mp3");
        assert_eq!(track.display_name(), "midnight_groove.mp3");
    }
}
