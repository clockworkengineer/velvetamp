use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static NEXT_TRACK_ID: AtomicU64 = AtomicU64::new(1);

/// File extensions supported by VelvetAmp.
pub const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "mp2", "mp1", "mpeg", "flac", "wav", "ogg", "m4a", "aac"];

/// Unique identifier for a track loaded into a playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackId(u64);

impl TrackId {
    pub fn next() -> Self {
        Self(NEXT_TRACK_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub fn raw(self) -> u64 {
        self.0
    }
}

/// Supported audio container/codec format inferred from file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioFormat {
    Mp3,
    Mpeg,
    Flac,
    Wav,
    Ogg,
    M4a,
    Aac,
    Unknown,
}

impl AudioFormat {
    pub fn from_path(path: &Path) -> Self {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return Self::Unknown;
        };
        match ext.to_ascii_lowercase().as_str() {
            "mp3" => Self::Mp3,
            "mp1" | "mp2" | "mpeg" => Self::Mpeg,
            "flac" => Self::Flac,
            "wav" => Self::Wav,
            "ogg" => Self::Ogg,
            "m4a" => Self::M4a,
            "aac" => Self::Aac,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Mpeg => "MPEG",
            Self::Flac => "FLAC",
            Self::Wav => "WAV",
            Self::Ogg => "OGG",
            Self::M4a => "M4A",
            Self::Aac => "AAC",
            Self::Unknown => "AUDIO",
        }
    }

    pub fn is_supported(self) -> bool {
        !matches!(self, Self::Unknown)
    }
}

pub fn is_supported_audio_path(path: &Path) -> bool {
    AudioFormat::from_path(path).is_supported()
}

/// Rich tag and stream metadata extracted from an audio file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub duration: Option<Duration>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
    pub file_size_bytes: Option<u64>,
    pub has_cover_art: bool,
}

/// An audio track in a playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: TrackId,
    pub path: PathBuf,
    pub format: AudioFormat,
    pub metadata: TrackMetadata,
    pub favorite: bool,
}

impl Track {
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let format = AudioFormat::from_path(&path);
        Self {
            id: TrackId::next(),
            path,
            format,
            metadata: TrackMetadata::default(),
            favorite: false,
        }
    }

    pub fn with_metadata(path: impl Into<PathBuf>, metadata: TrackMetadata) -> Self {
        let path = path.into();
        let format = AudioFormat::from_path(&path);
        Self {
            id: TrackId::next(),
            path,
            format,
            metadata,
            favorite: false,
        }
    }

    pub fn display_title(&self) -> String {
        if let Some(title) = self.metadata.title.as_deref().map(str::trim)
            && !title.is_empty()
        {
            return title.to_string();
        }
        self.path
            .file_stem()
            .or_else(|| self.path.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown Track")
            .to_string()
    }

    pub fn display_artist(&self) -> &str {
        self.metadata
            .artist
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Artist")
    }

    pub fn display_album(&self) -> &str {
        self.metadata
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Album")
    }

    pub fn display_genre(&self) -> &str {
        self.metadata
            .genre
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Genre")
    }

    pub fn formatted_duration(&self) -> String {
        self.metadata
            .duration
            .map(format_duration)
            .unwrap_or_else(|| "--:--".to_string())
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim();
        if q.is_empty() {
            return true;
        }
        let q_lower = q.to_ascii_lowercase();
        self.matches_query_lower(&q_lower)
    }

    /// Allocation-free case-insensitive search against a pre-lowercased query string.
    pub fn matches_query_lower(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        if let Some(title) = self.metadata.title.as_deref().map(str::trim)
            && !title.is_empty()
            && contains_ignore_ascii_case(title, query_lower)
        {
            return true;
        }
        contains_ignore_ascii_case(self.display_artist(), query_lower)
            || contains_ignore_ascii_case(self.display_album(), query_lower)
            || contains_ignore_ascii_case(self.display_genre(), query_lower)
            || self
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| contains_ignore_ascii_case(n, query_lower))
    }
}

/// Zero-allocation ASCII case-insensitive substring check (`needle_lower` must be ASCII lowercase).
#[inline]
pub fn contains_ignore_ascii_case(haystack: &str, needle_lower: &str) -> bool {
    let n_bytes = needle_lower.as_bytes();
    let h_bytes = haystack.as_bytes();
    if n_bytes.is_empty() {
        return true;
    }
    if n_bytes.len() > h_bytes.len() {
        return false;
    }
    h_bytes
        .windows(n_bytes.len())
        .any(|w| w.iter().zip(n_bytes).all(|(&h, &n)| h.to_ascii_lowercase() == n))
}

/// Formats a byte count into human-readable units (B, KB, MB, GB).
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a `Duration` as `MM:SS` or `HH:MM:SS`.
pub fn format_duration(duration: Duration) -> String {
    let total_secs = duration.as_secs();
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}
