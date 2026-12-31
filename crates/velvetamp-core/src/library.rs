use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::track::{AudioFormat, Track, TrackMetadata, contains_ignore_ascii_case};

/// How the persistent Music Library is organized in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LibraryView {
    #[default]
    AllTracks,
    ByArtist,
    ByAlbum,
    ByGenre,
    ByYear,
    Favorites,
    MostPlayed,
    RecentlyAdded,
}

impl LibraryView {
    pub const ALL: &'static [Self] = &[
        Self::AllTracks,
        Self::ByArtist,
        Self::ByAlbum,
        Self::ByGenre,
        Self::ByYear,
        Self::Favorites,
        Self::MostPlayed,
        Self::RecentlyAdded,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AllTracks => "All Tracks",
            Self::ByArtist => "Artists",
            Self::ByAlbum => "Albums",
            Self::ByGenre => "Genres",
            Self::ByYear => "Years",
            Self::Favorites => "Favorites",
            Self::MostPlayed => "Most Played",
            Self::RecentlyAdded => "Recent",
        }
    }

    pub fn is_grouped(self) -> bool {
        matches!(
            self,
            Self::ByArtist | Self::ByAlbum | Self::ByGenre | Self::ByYear
        )
    }
}

/// Summary row for a grouped library category (Artist, Album, Genre, or Year).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryGroup {
    pub key: String,
    pub subtitle: Option<String>,
    pub track_count: usize,
    pub total_duration: Duration,
}

/// Persistent metadata record stored in `library.json` so startup is instant
/// without re-reading tags from disk on every launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryTrack {
    pub path: PathBuf,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub duration_ms: Option<u64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
    pub file_size_bytes: Option<u64>,
    pub has_cover_art: bool,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub play_count: u32,
    #[serde(default)]
    pub date_added_secs: u64,
    #[serde(default)]
    pub last_played_secs: Option<u64>,
}

impl LibraryTrack {
    pub fn from_track(track: &Track) -> Self {
        Self {
            path: track.path.clone(),
            title: track.metadata.title.clone(),
            artist: track.metadata.artist.clone(),
            album: track.metadata.album.clone(),
            genre: track.metadata.genre.clone(),
            comment: track.metadata.comment.clone(),
            year: track.metadata.year,
            track_number: track.metadata.track_number,
            duration_ms: track.metadata.duration.map(|d| d.as_millis() as u64),
            bitrate_kbps: track.metadata.bitrate_kbps,
            sample_rate_hz: track.metadata.sample_rate_hz,
            channels: track.metadata.channels,
            file_size_bytes: track.metadata.file_size_bytes,
            has_cover_art: track.metadata.has_cover_art,
            favorite: track.favorite,
            play_count: 0,
            date_added_secs: now_unix_secs(),
            last_played_secs: None,
        }
    }

    pub fn to_track(&self) -> Track {
        let mut track = Track::with_metadata(
            self.path.clone(),
            TrackMetadata {
                title: self.title.clone(),
                artist: self.artist.clone(),
                album: self.album.clone(),
                genre: self.genre.clone(),
                comment: self.comment.clone(),
                year: self.year,
                track_number: self.track_number,
                duration: self.duration_ms.map(Duration::from_millis),
                bitrate_kbps: self.bitrate_kbps,
                sample_rate_hz: self.sample_rate_hz,
                channels: self.channels,
                file_size_bytes: self.file_size_bytes,
                has_cover_art: self.has_cover_art,
            },
        );
        track.favorite = self.favorite;
        track
    }

    pub fn format(&self) -> AudioFormat {
        AudioFormat::from_path(&self.path)
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration_ms.map(Duration::from_millis)
    }

    pub fn display_title(&self) -> String {
        if let Some(title) = self.title.as_deref().map(str::trim)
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
        self.artist
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Artist")
    }

    pub fn display_album(&self) -> &str {
        self.album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Album")
    }

    pub fn display_genre(&self) -> &str {
        self.genre
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Genre")
    }

    pub fn display_year(&self) -> String {
        self.year
            .map(|y| y.to_string())
            .unwrap_or_else(|| "Unknown Year".to_string())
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
            || self
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| contains_ignore_ascii_case(n, query_lower))
    }
}

/// Persistent music library persisted to `library.json` between launches.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicLibrary {
    pub watched_folders: Vec<PathBuf>,
    pub tracks: Vec<LibraryTrack>,
    #[serde(skip)]
    path_index: HashMap<PathBuf, usize>,
    #[serde(skip)]
    version: u64,
}

impl PartialEq for MusicLibrary {
    fn eq(&self, other: &Self) -> bool {
        self.watched_folders == other.watched_folders && self.tracks == other.tracks
    }
}

impl Eq for MusicLibrary {}

impl MusicLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    fn bump_version(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    /// Rebuilds the internal `path -> index` lookup table.
    pub fn rebuild_index(&mut self) {
        self.path_index.clear();
        self.path_index.reserve(self.tracks.len());
        for (i, t) in self.tracks.iter().enumerate() {
            self.path_index.insert(t.path.clone(), i);
        }
    }

    fn ensure_index(&mut self) {
        if self.path_index.len() != self.tracks.len() {
            self.rebuild_index();
        }
    }

    pub fn get_by_path(&self, path: &Path) -> Option<&LibraryTrack> {
        if let Some(&idx) = self.path_index.get(path)
            && let Some(t) = self.tracks.get(idx)
            && t.path == path
        {
            return Some(t);
        }
        self.tracks.iter().find(|t| t.path == path)
    }

    pub fn default_path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        let base = std::env::var_os("APPDATA").map(PathBuf::from);
        #[cfg(not(target_os = "windows"))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

        base.map(|dir| dir.join("VelvetAmp").join("library.json"))
    }

    pub fn load_from_path(path: &Path) -> CoreResult<Self> {
        let data = fs::read_to_string(path)?;
        let mut lib: Self = serde_json::from_str(&data)
            .map_err(|e| CoreError::Serialization(format!("failed to parse library: {e}")))?;
        lib.rebuild_index();
        Ok(lib)
    }

    pub fn save_to_path(&self, path: &Path) -> CoreResult<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec(self)
            .map_err(|e| CoreError::Serialization(format!("failed to serialize library: {e}")))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, json)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn total_duration(&self) -> Duration {
        self.tracks.iter().filter_map(LibraryTrack::duration).sum()
    }

    pub fn add_watched_folder(&mut self, folder: PathBuf) -> bool {
        if self.watched_folders.iter().any(|f| f == &folder) {
            return false;
        }
        self.watched_folders.push(folder);
        self.bump_version();
        true
    }

    pub fn remove_watched_folder(&mut self, folder: &Path) -> bool {
        let before = self.watched_folders.len();
        self.watched_folders.retain(|f| f != folder);
        let removed = self.watched_folders.len() < before;
        if removed {
            self.bump_version();
        }
        removed
    }

    /// Inserts or updates a track by path in O(1) time, preserving user state
    /// (`favorite`, `play_count`, `date_added_secs`, `last_played_secs`).
    /// Returns `true` if a new track was added.
    pub fn upsert_track(&mut self, track: &Track) -> bool {
        self.ensure_index();
        if let Some(&idx) = self.path_index.get(&track.path)
            && let Some(existing) = self.tracks.get_mut(idx)
        {
            existing.title = track.metadata.title.clone();
            existing.artist = track.metadata.artist.clone();
            existing.album = track.metadata.album.clone();
            existing.genre = track.metadata.genre.clone();
            existing.comment = track.metadata.comment.clone();
            existing.year = track.metadata.year;
            existing.track_number = track.metadata.track_number;
            existing.duration_ms = track.metadata.duration.map(|d| d.as_millis() as u64);
            existing.bitrate_kbps = track.metadata.bitrate_kbps;
            existing.sample_rate_hz = track.metadata.sample_rate_hz;
            existing.channels = track.metadata.channels;
            existing.file_size_bytes = track.metadata.file_size_bytes;
            existing.has_cover_art = track.metadata.has_cover_art;
            if track.favorite {
                existing.favorite = true;
            }
            self.bump_version();
            false
        } else {
            let idx = self.tracks.len();
            self.path_index.insert(track.path.clone(), idx);
            self.tracks.push(LibraryTrack::from_track(track));
            self.bump_version();
            true
        }
    }

    /// Upserts multiple tracks in O(K) total time and returns the number of newly added tracks.
    pub fn upsert_tracks<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Track>) -> usize {
        self.ensure_index();
        let mut added = 0;
        for track in tracks {
            if self.upsert_track(track) {
                added += 1;
            }
        }
        added
    }

    /// Removes a track from the library by path.
    pub fn remove_by_path(&mut self, path: &Path) -> bool {
        let before = self.tracks.len();
        self.tracks.retain(|t| t.path != path);
        let removed = self.tracks.len() < before;
        if removed {
            self.rebuild_index();
            self.bump_version();
        }
        removed
    }

    /// Removes library entries whose underlying files no longer exist on disk.
    pub fn prune_missing(&mut self) -> usize {
        let before = self.tracks.len();
        self.tracks.retain(|t| t.path.exists());
        let removed = before - self.tracks.len();
        if removed > 0 {
            self.rebuild_index();
            self.bump_version();
        }
        removed
    }

    /// Records a playback event for `path` in O(1) time, incrementing `play_count`.
    pub fn record_play(&mut self, path: &Path) {
        self.ensure_index();
        if let Some(&idx) = self.path_index.get(path)
            && let Some(entry) = self.tracks.get_mut(idx)
        {
            entry.play_count = entry.play_count.saturating_add(1);
            entry.last_played_secs = Some(now_unix_secs());
            self.bump_version();
        }
    }

    /// Sets the favorite flag on a track by path in O(1) time.
    pub fn set_favorite(&mut self, path: &Path, favorite: bool) -> bool {
        self.ensure_index();
        if let Some(&idx) = self.path_index.get(path)
            && let Some(entry) = self.tracks.get_mut(idx)
        {
            entry.favorite = favorite;
            self.bump_version();
            true
        } else {
            false
        }
    }

    /// Toggles the favorite flag on a track by path in O(1) time, returning the new state.
    pub fn toggle_favorite(&mut self, path: &Path) -> Option<bool> {
        self.ensure_index();
        let &idx = self.path_index.get(path)?;
        let entry = self.tracks.get_mut(idx)?;
        entry.favorite = !entry.favorite;
        let fav = entry.favorite;
        self.bump_version();
        Some(fav)
    }

    pub fn is_favorite(&self, path: &Path) -> bool {
        self.get_by_path(path).is_some_and(|t| t.favorite)
    }

    /// Returns grouped categories (Artists, Albums, Genres, or Years) matching `query`.
    pub fn groups(&self, view: LibraryView, query: &str) -> Vec<LibraryGroup> {
        if !view.is_grouped() {
            return Vec::new();
        }

        // Accumulate (display_key, subtitle_candidates, count, duration) keyed by case-insensitive key
        let q_lower = query.trim().to_ascii_lowercase();
        let mut map: BTreeMap<String, (String, HashMap<String, usize>, usize, Duration)> =
            BTreeMap::new();

        for track in &self.tracks {
            if !track.matches_query_lower(&q_lower) {
                continue;
            }
            let (raw_key, subtitle_val) = match view {
                LibraryView::ByArtist => (
                    track.display_artist().to_string(),
                    track.display_album().to_string(),
                ),
                LibraryView::ByAlbum => (
                    track.display_album().to_string(),
                    track.display_artist().to_string(),
                ),
                LibraryView::ByGenre => (
                    track.display_genre().to_string(),
                    track.display_artist().to_string(),
                ),
                LibraryView::ByYear => (track.display_year(), track.display_album().to_string()),
                _ => continue,
            };

            let sort_key = raw_key.to_ascii_lowercase();
            let entry = map
                .entry(sort_key)
                .or_insert_with(|| (raw_key, HashMap::new(), 0, Duration::ZERO));
            *entry.1.entry(subtitle_val).or_insert(0) += 1;
            entry.2 += 1;
            if let Some(d) = track.duration() {
                entry.3 += d;
            }
        }

        let mut groups: Vec<LibraryGroup> = map
            .into_values()
            .map(|(key, sub_counts, track_count, total_duration)| {
                let subtitle = match view {
                    LibraryView::ByArtist => {
                        let albums = sub_counts.len();
                        Some(format!(
                            "{albums} {}",
                            if albums == 1 { "album" } else { "albums" }
                        ))
                    }
                    LibraryView::ByAlbum => {
                        if sub_counts.len() == 1 {
                            sub_counts.into_keys().next()
                        } else {
                            Some("Various Artists".to_string())
                        }
                    }
                    LibraryView::ByGenre => {
                        let artists = sub_counts.len();
                        Some(format!(
                            "{artists} {}",
                            if artists == 1 { "artist" } else { "artists" }
                        ))
                    }
                    LibraryView::ByYear => {
                        let albums = sub_counts.len();
                        Some(format!(
                            "{albums} {}",
                            if albums == 1 { "album" } else { "albums" }
                        ))
                    }
                    _ => None,
                };
                LibraryGroup {
                    key,
                    subtitle,
                    track_count,
                    total_duration,
                }
            })
            .collect();

        // Sort years newest-first with "Unknown Year" at the end
        if view == LibraryView::ByYear {
            groups.sort_by(|a, b| {
                let ya = a.key.parse::<u32>().ok();
                let yb = b.key.parse::<u32>().ok();
                yb.cmp(&ya)
            });
        }

        groups
    }

    /// Returns albums belonging to a specific artist, genre, or year (for WMP-style drill-down).
    pub fn albums_in_group(
        &self,
        view: LibraryView,
        group_key: &str,
        query: &str,
    ) -> Vec<LibraryGroup> {
        let key_lower = group_key.to_ascii_lowercase();
        let q_lower = query.trim().to_ascii_lowercase();
        let mut map: BTreeMap<String, (String, Option<u32>, usize, Duration)> = BTreeMap::new();

        for track in &self.tracks {
            if !track.matches_query_lower(&q_lower) {
                continue;
            }
            let matches_group = match view {
                LibraryView::ByArtist => track.display_artist().to_ascii_lowercase() == key_lower,
                LibraryView::ByGenre => track.display_genre().to_ascii_lowercase() == key_lower,
                LibraryView::ByYear => track.display_year().to_ascii_lowercase() == key_lower,
                _ => false,
            };
            if !matches_group {
                continue;
            }

            let album_name = track.display_album().to_string();
            let sort_key = album_name.to_ascii_lowercase();
            let entry = map
                .entry(sort_key)
                .or_insert_with(|| (album_name, track.year, 0, Duration::ZERO));
            if entry.1.is_none() {
                entry.1 = track.year;
            }
            entry.2 += 1;
            if let Some(d) = track.duration() {
                entry.3 += d;
            }
        }

        map.into_values()
            .map(|(key, year, track_count, total_duration)| LibraryGroup {
                key,
                subtitle: year.map(|y| y.to_string()),
                track_count,
                total_duration,
            })
            .collect()
    }

    /// Returns indices into `self.tracks` for a specific album, sorted naturally by track number then title.
    pub fn track_indices_for_album(
        &self,
        parent_filter: Option<(LibraryView, &str)>,
        album: &str,
        query: &str,
    ) -> Vec<usize> {
        let album_lower = album.to_ascii_lowercase();
        let q_lower = query.trim().to_ascii_lowercase();
        let parent_lower = parent_filter.map(|(v, k)| (v, k.to_ascii_lowercase()));

        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.matches_query_lower(&q_lower))
            .filter(|(_, t)| t.display_album().eq_ignore_ascii_case(&album_lower))
            .filter(|(_, t)| match &parent_lower {
                Some((LibraryView::ByArtist, k)) => t.display_artist().eq_ignore_ascii_case(k),
                Some((LibraryView::ByGenre, k)) => t.display_genre().eq_ignore_ascii_case(k),
                Some((LibraryView::ByYear, k)) => t.display_year().eq_ignore_ascii_case(k),
                _ => true,
            })
            .map(|(i, _)| i)
            .collect();

        indices.sort_by(|&ai, &bi| {
            let a = &self.tracks[ai];
            let b = &self.tracks[bi];
            a.track_number
                .unwrap_or(u32::MAX)
                .cmp(&b.track_number.unwrap_or(u32::MAX))
                .then_with(|| {
                    a.display_title()
                        .to_ascii_lowercase()
                        .cmp(&b.display_title().to_ascii_lowercase())
                })
        });
        indices
    }

    /// Returns all tracks in a specific album, optionally scoped to an artist/genre/year,
    /// sorted naturally by track number then title.
    pub fn tracks_for_album(
        &self,
        parent_filter: Option<(LibraryView, &str)>,
        album: &str,
        query: &str,
    ) -> Vec<&LibraryTrack> {
        self.track_indices_for_album(parent_filter, album, query)
            .into_iter()
            .map(|i| &self.tracks[i])
            .collect()
    }

    /// Returns indices into `self.tracks` matching `view`, optional `group_key`, and `query`.
    pub fn query_track_indices(
        &self,
        view: LibraryView,
        group_key: Option<&str>,
        query: &str,
    ) -> Vec<usize> {
        let q_lower = query.trim().to_ascii_lowercase();
        let group_lower = group_key.map(str::to_ascii_lowercase);

        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.matches_query_lower(&q_lower))
            .filter(|(_, t)| match view {
                LibraryView::Favorites => t.favorite,
                LibraryView::MostPlayed => t.play_count > 0,
                LibraryView::ByArtist => group_lower
                    .as_deref()
                    .is_none_or(|g| t.display_artist().eq_ignore_ascii_case(g)),
                LibraryView::ByAlbum => group_lower
                    .as_deref()
                    .is_none_or(|g| t.display_album().eq_ignore_ascii_case(g)),
                LibraryView::ByGenre => group_lower
                    .as_deref()
                    .is_none_or(|g| t.display_genre().eq_ignore_ascii_case(g)),
                LibraryView::ByYear => group_lower
                    .as_deref()
                    .is_none_or(|g| t.display_year().eq_ignore_ascii_case(g)),
                LibraryView::AllTracks | LibraryView::RecentlyAdded => true,
            })
            .map(|(i, _)| i)
            .collect();

        match view {
            LibraryView::ByAlbum => {
                indices.sort_by(|&ai, &bi| {
                    let a = &self.tracks[ai];
                    let b = &self.tracks[bi];
                    a.track_number
                        .unwrap_or(u32::MAX)
                        .cmp(&b.track_number.unwrap_or(u32::MAX))
                        .then_with(|| {
                            a.display_title()
                                .to_ascii_lowercase()
                                .cmp(&b.display_title().to_ascii_lowercase())
                        })
                });
            }
            LibraryView::ByArtist | LibraryView::ByGenre | LibraryView::ByYear => {
                indices.sort_by(|&ai, &bi| {
                    let a = &self.tracks[ai];
                    let b = &self.tracks[bi];
                    a.display_album()
                        .to_ascii_lowercase()
                        .cmp(&b.display_album().to_ascii_lowercase())
                        .then_with(|| {
                            a.track_number
                                .unwrap_or(u32::MAX)
                                .cmp(&b.track_number.unwrap_or(u32::MAX))
                        })
                        .then_with(|| {
                            a.display_title()
                                .to_ascii_lowercase()
                                .cmp(&b.display_title().to_ascii_lowercase())
                        })
                });
            }
            LibraryView::MostPlayed => {
                indices.sort_by(|&ai, &bi| {
                    let a = &self.tracks[ai];
                    let b = &self.tracks[bi];
                    b.play_count
                        .cmp(&a.play_count)
                        .then_with(|| b.last_played_secs.cmp(&a.last_played_secs))
                });
            }
            LibraryView::RecentlyAdded => {
                indices.sort_by(|&ai, &bi| {
                    let a = &self.tracks[ai];
                    let b = &self.tracks[bi];
                    b.date_added_secs
                        .cmp(&a.date_added_secs)
                        .then_with(|| {
                            a.display_title()
                                .to_ascii_lowercase()
                                .cmp(&b.display_title().to_ascii_lowercase())
                        })
                });
            }
            LibraryView::AllTracks | LibraryView::Favorites => {
                indices.sort_by(|&ai, &bi| {
                    let a = &self.tracks[ai];
                    let b = &self.tracks[bi];
                    a.display_artist()
                        .to_ascii_lowercase()
                        .cmp(&b.display_artist().to_ascii_lowercase())
                        .then_with(|| {
                            a.display_album()
                                .to_ascii_lowercase()
                                .cmp(&b.display_album().to_ascii_lowercase())
                        })
                        .then_with(|| {
                            a.track_number
                                .unwrap_or(u32::MAX)
                                .cmp(&b.track_number.unwrap_or(u32::MAX))
                        })
                        .then_with(|| {
                            a.display_title()
                                .to_ascii_lowercase()
                                .cmp(&b.display_title().to_ascii_lowercase())
                        })
                });
            }
        }

        indices
    }

    /// Returns tracks belonging to the given `view`, optional `group_key`, and search `query`,
    /// sorted naturally for that view.
    pub fn query_tracks(
        &self,
        view: LibraryView,
        group_key: Option<&str>,
        query: &str,
    ) -> Vec<&LibraryTrack> {
        self.query_track_indices(view, group_key, query)
            .into_iter()
            .map(|i| &self.tracks[i])
            .collect()
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
