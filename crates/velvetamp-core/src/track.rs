use std::cmp::Ordering as CmpOrdering;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

static NEXT_TRACK_ID: AtomicU64 = AtomicU64::new(1);

/// File extensions supported by VelvetAmp.
pub const SUPPORTED_EXTENSIONS: &[&str] =
    &["mp3", "mp2", "mp1", "mpeg", "flac", "wav", "ogg", "m4a", "aac"];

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

mod option_duration_ms {
    use std::time::Duration;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(val: &Option<Duration>, ser: S) -> Result<S::Ok, S::Error> {
        match val {
            Some(d) => ser.serialize_some(&(d.as_millis() as u64)),
            None => ser.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Duration>, D::Error> {
        let opt = Option::<u64>::deserialize(de)?;
        Ok(opt.map(Duration::from_millis))
    }
}

/// Rich tag and stream metadata extracted from an audio file.
/// Shared as the single source of truth by both `Track` and `LibraryTrack`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    #[serde(rename = "duration_ms", with = "option_duration_ms", default)]
    pub duration: Option<Duration>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
    pub file_size_bytes: Option<u64>,
    pub has_cover_art: bool,
    pub replaygain_track_db: Option<f32>,
    pub replaygain_album_db: Option<f32>,
    pub cue_start_ms: Option<u64>,
}

/// Editable subset of track tag metadata written back to audio files via the Tag Editor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackTagEdit {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: String,
    pub track_number: String,
    pub comment: String,
}

impl TrackTagEdit {
    pub fn from_metadata(meta: &TrackMetadata) -> Self {
        Self {
            title: meta.title.clone().unwrap_or_default(),
            artist: meta.artist.clone().unwrap_or_default(),
            album: meta.album.clone().unwrap_or_default(),
            genre: meta.genre.clone().unwrap_or_default(),
            year: meta.year.map(|y| y.to_string()).unwrap_or_default(),
            track_number: meta.track_number.map(|n| n.to_string()).unwrap_or_default(),
            comment: meta.comment.clone().unwrap_or_default(),
        }
    }

    /// Applies edited fields onto `meta` in memory.
    pub fn apply_to(&self, meta: &mut TrackMetadata) {
        let non_empty = |s: &str| {
            let t = s.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        };
        meta.title = non_empty(&self.title);
        meta.artist = non_empty(&self.artist);
        meta.album = non_empty(&self.album);
        meta.genre = non_empty(&self.genre);
        meta.comment = non_empty(&self.comment);
        meta.year = self.year.trim().parse::<u32>().ok();
        meta.track_number = self.track_number.trim().parse::<u32>().ok();
    }
}

/// Parses a ReplayGain string such as `"-6.42 dB"` or `"+1.5 dB"` into decibels.
pub fn parse_replaygain_db(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .trim_end_matches("dB")
        .trim_end_matches("db")
        .trim_end_matches("DB")
        .trim();
    let val: f32 = cleaned.parse().ok()?;
    if val.is_finite() {
        Some(val.clamp(-24.0, 24.0))
    } else {
        None
    }
}

impl TrackMetadata {
    pub fn display_title(&self, path: &Path) -> String {
        if let Some(title) = self.title.as_deref().map(str::trim)
            && !title.is_empty()
        {
            return title.to_string();
        }
        path.file_stem()
            .or_else(|| path.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown Track")
            .to_string()
    }

    pub fn display_artist(&self) -> &str {
        trimmed_or(&self.artist, "Unknown Artist")
    }

    pub fn display_album(&self) -> &str {
        trimmed_or(&self.album, "Unknown Album")
    }

    pub fn display_genre(&self) -> &str {
        trimmed_or(&self.genre, "Unknown Genre")
    }

    pub fn display_year(&self) -> String {
        self.year
            .map(|y| y.to_string())
            .unwrap_or_else(|| "Unknown Year".to_string())
    }

    pub fn formatted_duration(&self) -> String {
        self.duration
            .map(format_duration)
            .unwrap_or_else(|| "--:--".to_string())
    }

    /// Allocation-free case-insensitive search against a pre-lowercased query string.
    pub fn matches_query_lower(&self, path: &Path, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        if let Some(title) = self.title.as_deref().map(str::trim)
            && !title.is_empty()
            && contains_ignore_ascii_case(title, query_lower)
        {
            return true;
        }
        if let Some(y) = self.year
            && contains_ignore_ascii_case(&y.to_string(), query_lower)
        {
            return true;
        }
        contains_ignore_ascii_case(self.display_artist(), query_lower)
            || contains_ignore_ascii_case(self.display_album(), query_lower)
            || contains_ignore_ascii_case(self.display_genre(), query_lower)
            || path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| contains_ignore_ascii_case(n, query_lower))
    }

    pub fn cmp_title(&self, path: &Path, other: &Self, other_path: &Path) -> CmpOrdering {
        let a = self.title_str(path);
        let b = other.title_str(other_path);
        cmp_ascii_ci(a, b)
    }

    pub fn cmp_track_title(&self, path: &Path, other: &Self, other_path: &Path) -> CmpOrdering {
        self.track_number
            .unwrap_or(u32::MAX)
            .cmp(&other.track_number.unwrap_or(u32::MAX))
            .then_with(|| self.cmp_title(path, other, other_path))
    }

    pub fn cmp_album_track_title(
        &self,
        path: &Path,
        other: &Self,
        other_path: &Path,
    ) -> CmpOrdering {
        cmp_ascii_ci(self.display_album(), other.display_album())
            .then_with(|| self.cmp_track_title(path, other, other_path))
    }

    pub fn cmp_artist_album_track_title(
        &self,
        path: &Path,
        other: &Self,
        other_path: &Path,
    ) -> CmpOrdering {
        cmp_ascii_ci(self.display_artist(), other.display_artist())
            .then_with(|| self.cmp_album_track_title(path, other, other_path))
    }

    fn title_str<'a>(&'a self, path: &'a Path) -> &'a str {
        if let Some(t) = self.title.as_deref().map(str::trim)
            && !t.is_empty()
        {
            return t;
        }
        path.file_stem()
            .or_else(|| path.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown Track")
    }
}

fn trimmed_or<'a>(opt: &'a Option<String>, fallback: &'a str) -> &'a str {
    opt.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
}

/// An audio track in a playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: TrackId,
    pub path: PathBuf,
    pub format: AudioFormat,
    pub metadata: TrackMetadata,
    pub favorite: bool,
}

impl Track {
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self::with_metadata(path, TrackMetadata::default())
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
        self.metadata.display_title(&self.path)
    }

    pub fn display_artist(&self) -> &str {
        self.metadata.display_artist()
    }

    pub fn display_album(&self) -> &str {
        self.metadata.display_album()
    }

    pub fn display_genre(&self) -> &str {
        self.metadata.display_genre()
    }

    pub fn formatted_duration(&self) -> String {
        self.metadata.formatted_duration()
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim();
        if q.is_empty() {
            return true;
        }
        self.matches_query_lower(&q.to_ascii_lowercase())
    }

    pub fn matches_query_lower(&self, query_lower: &str) -> bool {
        self.metadata.matches_query_lower(&self.path, query_lower)
    }
}

/// Allocation-free ASCII case-insensitive lexicographical comparison.
#[inline]
pub fn cmp_ascii_ci(a: &str, b: &str) -> CmpOrdering {
    for (&ba, &bb) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
        let ord = ba.to_ascii_lowercase().cmp(&bb.to_ascii_lowercase());
        if ord != CmpOrdering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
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
