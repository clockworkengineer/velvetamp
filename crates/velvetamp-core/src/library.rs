use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::storage::{config_file_path, load_json, save_json_atomic};
use crate::track::{AudioFormat, Track, TrackMetadata};

/// A named timestamp bookmark inside a long track (podcast / audiobook).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackBookmark {
    pub position_ms: u64,
    pub label: String,
}

impl TrackBookmark {
    pub fn position(&self) -> Duration {
        Duration::from_millis(self.position_ms)
    }
}

/// A saved Internet Radio / Icecast / SHOUTcast stream station.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadioStation {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub genre: Option<String>,
}

/// How the persistent Music Library is organized in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LibraryView {
    #[default]
    AllTracks,
    ByArtist,
    ByAlbum,
    ByGenre,
    ByYear,
    Playlists,
    Radio,
    Favorites,
    MostPlayed,
    RecentlyPlayed,
    RecentlyAdded,
    NeverPlayed,
}

impl LibraryView {
    pub const ALL: &'static [Self] = &[
        Self::AllTracks,
        Self::ByArtist,
        Self::ByAlbum,
        Self::ByGenre,
        Self::ByYear,
        Self::Playlists,
        Self::Radio,
        Self::Favorites,
        Self::MostPlayed,
        Self::RecentlyPlayed,
        Self::RecentlyAdded,
        Self::NeverPlayed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AllTracks => "All Tracks",
            Self::ByArtist => "Artists",
            Self::ByAlbum => "Albums",
            Self::ByGenre => "Genres",
            Self::ByYear => "Years",
            Self::Playlists => "Playlists",
            Self::Radio => "Radio",
            Self::Favorites => "Favorites",
            Self::MostPlayed => "Top Played",
            Self::RecentlyPlayed => "Recent Plays",
            Self::RecentlyAdded => "Recent Adds",
            Self::NeverPlayed => "Unplayed",
        }
    }

    pub fn is_grouped(self) -> bool {
        matches!(
            self,
            Self::ByArtist | Self::ByAlbum | Self::ByGenre | Self::ByYear
        )
    }
}

/// A named custom playlist saved inside the persistent `MusicLibrary`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPlaylist {
    pub name: String,
    pub track_paths: Vec<PathBuf>,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryTrack {
    pub path: PathBuf,
    #[serde(flatten)]
    pub metadata: TrackMetadata,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub play_count: u32,
    #[serde(default)]
    pub date_added_secs: u64,
    #[serde(default)]
    pub last_played_secs: Option<u64>,
    #[serde(default)]
    pub resume_position_ms: Option<u64>,
    #[serde(default)]
    pub bookmarks: Vec<TrackBookmark>,
}

impl LibraryTrack {
    pub fn from_track(track: &Track) -> Self {
        Self {
            path: track.path.clone(),
            metadata: track.metadata.clone(),
            favorite: track.favorite,
            play_count: 0,
            date_added_secs: now_unix_secs(),
            last_played_secs: None,
            resume_position_ms: None,
            bookmarks: Vec::new(),
        }
    }

    pub fn to_track(&self) -> Track {
        let mut track = Track::with_metadata(self.path.clone(), self.metadata.clone());
        track.favorite = self.favorite;
        track
    }

    pub fn format(&self) -> AudioFormat {
        AudioFormat::from_path(&self.path)
    }

    pub fn duration(&self) -> Option<Duration> {
        self.metadata.duration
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

    pub fn display_year(&self) -> String {
        self.metadata.display_year()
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

/// Persistent music library persisted to `library.json` between launches.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicLibrary {
    pub watched_folders: Vec<PathBuf>,
    pub tracks: Vec<LibraryTrack>,
    #[serde(default)]
    pub saved_playlists: Vec<SavedPlaylist>,
    #[serde(default)]
    pub radio_stations: Vec<RadioStation>,
    #[serde(skip)]
    path_index: HashMap<PathBuf, usize>,
    #[serde(skip)]
    version: u64,
}

impl PartialEq for MusicLibrary {
    fn eq(&self, other: &Self) -> bool {
        self.watched_folders == other.watched_folders
            && self.tracks == other.tracks
            && self.saved_playlists == other.saved_playlists
            && self.radio_stations == other.radio_stations
    }
}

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
        config_file_path("library.json")
    }

    pub fn load_from_path(path: &Path) -> CoreResult<Self> {
        let mut lib: Self = load_json(path, "library")?;
        lib.rebuild_index();
        Ok(lib)
    }

    pub fn save_to_path(&self, path: &Path) -> CoreResult<()> {
        save_json_atomic(path, self, "library")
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
    pub fn upsert_track(&mut self, track: &Track) -> bool {
        self.ensure_index();
        if let Some(&idx) = self.path_index.get(&track.path)
            && let Some(existing) = self.tracks.get_mut(idx)
        {
            existing.metadata = track.metadata.clone();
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

    /// Saves or clears a resume playback position for a track (e.g. podcasts/audiobooks).
    pub fn set_resume_position(&mut self, path: &Path, pos: Option<Duration>) {
        self.ensure_index();
        if let Some(&idx) = self.path_index.get(path)
            && let Some(entry) = self.tracks.get_mut(idx)
        {
            entry.resume_position_ms = pos.map(|d| d.as_millis() as u64);
            self.bump_version();
        }
    }

    pub fn resume_position(&self, path: &Path) -> Option<Duration> {
        self.get_by_path(path)
            .and_then(|t| t.resume_position_ms)
            .map(Duration::from_millis)
    }

    /// Adds a named timestamp bookmark to a track, kept sorted by position.
    pub fn add_bookmark(&mut self, path: &Path, position: Duration, label: impl Into<String>) -> bool {
        self.ensure_index();
        let Some(&idx) = self.path_index.get(path) else {
            return false;
        };
        let Some(entry) = self.tracks.get_mut(idx) else {
            return false;
        };
        let label = label.into().trim().to_string();
        let final_label = if label.is_empty() {
            format!("Bookmark {}", entry.bookmarks.len() + 1)
        } else {
            label
        };
        entry.bookmarks.push(TrackBookmark {
            position_ms: position.as_millis() as u64,
            label: final_label,
        });
        entry.bookmarks.sort_by_key(|b| b.position_ms);
        self.bump_version();
        true
    }

    pub fn remove_bookmark(&mut self, path: &Path, bookmark_idx: usize) -> bool {
        self.ensure_index();
        if let Some(&idx) = self.path_index.get(path)
            && let Some(entry) = self.tracks.get_mut(idx)
            && bookmark_idx < entry.bookmarks.len()
        {
            entry.bookmarks.remove(bookmark_idx);
            self.bump_version();
            return true;
        }
        false
    }

    pub fn bookmarks_for(&self, path: &Path) -> &[TrackBookmark] {
        self.get_by_path(path)
            .map(|t| t.bookmarks.as_slice())
            .unwrap_or(&[])
    }

    /// Adds or updates a saved Internet Radio station by URL.
    pub fn add_radio_station(&mut self, name: impl Into<String>, url: impl Into<String>, genre: Option<String>) {
        let name = name.into().trim().to_string();
        let url = url.into().trim().to_string();
        if name.is_empty() || url.is_empty() {
            return;
        }
        if let Some(existing) = self.radio_stations.iter_mut().find(|s| s.url == url) {
            existing.name = name;
            existing.genre = genre;
        } else {
            self.radio_stations.push(RadioStation { name, url, genre });
        }
        self.bump_version();
    }

    pub fn remove_radio_station(&mut self, url: &str) -> bool {
        let before = self.radio_stations.len();
        self.radio_stations.retain(|s| s.url != url);
        let removed = self.radio_stations.len() < before;
        if removed {
            self.bump_version();
        }
        removed
    }

    /// Creates or overwrites a named saved playlist in the library.
    pub fn save_named_playlist(&mut self, name: impl Into<String>, paths: Vec<PathBuf>) {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return;
        }
        if let Some(existing) = self
            .saved_playlists
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&name))
        {
            existing.track_paths = paths;
        } else {
            self.saved_playlists.push(SavedPlaylist {
                name,
                track_paths: paths,
            });
        }
        self.bump_version();
    }

    /// Appends track paths to an existing named playlist (creating it if needed).
    pub fn add_to_named_playlist(&mut self, name: &str, paths: impl IntoIterator<Item = PathBuf>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(pl) = self
            .saved_playlists
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(trimmed))
        {
            pl.track_paths.extend(paths);
        } else {
            self.saved_playlists.push(SavedPlaylist {
                name: trimmed.to_string(),
                track_paths: paths.into_iter().collect(),
            });
        }
        self.bump_version();
    }

    /// Deletes a named saved playlist by name.
    pub fn delete_named_playlist(&mut self, name: &str) -> bool {
        let before = self.saved_playlists.len();
        self.saved_playlists
            .retain(|p| !p.name.eq_ignore_ascii_case(name));
        let removed = self.saved_playlists.len() < before;
        if removed {
            self.bump_version();
        }
        removed
    }

    /// Resolves a named saved playlist's track paths into library indices.
    pub fn saved_playlist_track_indices(&self, name: &str, query: &str) -> Vec<usize> {
        let Some(pl) = self
            .saved_playlists
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
        else {
            return Vec::new();
        };
        let q_lower = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for path in &pl.track_paths {
            let idx_opt = self.path_index.get(path).copied().or_else(|| {
                self.tracks.iter().position(|t| &t.path == path)
            });
            if let Some(idx) = idx_opt
                && let Some(track) = self.tracks.get(idx)
                && track.matches_query_lower(&q_lower)
            {
                out.push(idx);
            }
        }
        out
    }

    /// Returns saved playlists summarized as `LibraryGroup` rows.
    pub fn saved_playlist_groups(&self, query: &str) -> Vec<LibraryGroup> {
        let q_lower = query.trim().to_ascii_lowercase();
        self.saved_playlists
            .iter()
            .filter(|pl| {
                q_lower.is_empty()
                    || pl.name.to_ascii_lowercase().contains(&q_lower)
                    || !self.saved_playlist_track_indices(&pl.name, query).is_empty()
            })
            .map(|pl| {
                let indices = self.saved_playlist_track_indices(&pl.name, "");
                let total_duration: Duration = indices
                    .iter()
                    .filter_map(|&i| self.tracks.get(i).and_then(LibraryTrack::duration))
                    .sum();
                LibraryGroup {
                    key: pl.name.clone(),
                    subtitle: Some("Saved Playlist".to_string()),
                    track_count: indices.len(),
                    total_duration,
                }
            })
            .collect()
    }

    /// Returns grouped categories (Artists, Albums, Genres, or Years) matching `query`.
    pub fn groups(&self, view: LibraryView, query: &str) -> Vec<LibraryGroup> {
        if !view.is_grouped() {
            return Vec::new();
        }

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
                    LibraryView::ByArtist | LibraryView::ByYear => {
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
        let q_lower = query.trim().to_ascii_lowercase();
        let mut map: BTreeMap<String, (String, Option<u32>, usize, Duration)> = BTreeMap::new();

        for track in &self.tracks {
            if !track.matches_query_lower(&q_lower) || !matches_group(track, view, group_key) {
                continue;
            }

            let album_name = track.display_album().to_string();
            let sort_key = album_name.to_ascii_lowercase();
            let entry = map
                .entry(sort_key)
                .or_insert_with(|| (album_name, track.metadata.year, 0, Duration::ZERO));
            if entry.1.is_none() {
                entry.1 = track.metadata.year;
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
        let q_lower = query.trim().to_ascii_lowercase();
        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.matches_query_lower(&q_lower)
                    && t.display_album().eq_ignore_ascii_case(album)
                    && parent_filter
                        .is_none_or(|(v, k)| matches_group(t, v, k))
            })
            .map(|(i, _)| i)
            .collect();

        indices.sort_by(|&ai, &bi| {
            let a = &self.tracks[ai];
            let b = &self.tracks[bi];
            a.metadata.cmp_track_title(&a.path, &b.metadata, &b.path)
        });
        indices
    }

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
        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.matches_query_lower(&q_lower))
            .filter(|(_, t)| match view {
                LibraryView::Favorites => t.favorite,
                LibraryView::MostPlayed => t.play_count > 0,
                LibraryView::RecentlyPlayed => t.last_played_secs.is_some(),
                LibraryView::NeverPlayed => t.play_count == 0,
                LibraryView::ByArtist
                | LibraryView::ByAlbum
                | LibraryView::ByGenre
                | LibraryView::ByYear => group_key.is_none_or(|g| matches_group(t, view, g)),
                LibraryView::AllTracks
                | LibraryView::RecentlyAdded
                | LibraryView::Playlists
                | LibraryView::Radio => {
                    true
                }
            })
            .map(|(i, _)| i)
            .collect();

        indices.sort_by(|&ai, &bi| {
            let a = &self.tracks[ai];
            let b = &self.tracks[bi];
            match view {
                LibraryView::ByAlbum => a.metadata.cmp_track_title(&a.path, &b.metadata, &b.path),
                LibraryView::ByArtist | LibraryView::ByGenre | LibraryView::ByYear => a
                    .metadata
                    .cmp_album_track_title(&a.path, &b.metadata, &b.path),
                LibraryView::MostPlayed => b
                    .play_count
                    .cmp(&a.play_count)
                    .then_with(|| b.last_played_secs.cmp(&a.last_played_secs)),
                LibraryView::RecentlyPlayed => b
                    .last_played_secs
                    .cmp(&a.last_played_secs)
                    .then_with(|| b.play_count.cmp(&a.play_count)),
                LibraryView::RecentlyAdded => b
                    .date_added_secs
                    .cmp(&a.date_added_secs)
                    .then_with(|| a.metadata.cmp_title(&a.path, &b.metadata, &b.path)),
                LibraryView::AllTracks
                | LibraryView::Favorites
                | LibraryView::NeverPlayed
                | LibraryView::Playlists
                | LibraryView::Radio => a
                    .metadata
                    .cmp_artist_album_track_title(&a.path, &b.metadata, &b.path),
            }
        });

        indices
    }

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

fn matches_group(track: &LibraryTrack, view: LibraryView, group_key: &str) -> bool {
    match view {
        LibraryView::ByArtist => track.display_artist().eq_ignore_ascii_case(group_key),
        LibraryView::ByAlbum => track.display_album().eq_ignore_ascii_case(group_key),
        LibraryView::ByGenre => track.display_genre().eq_ignore_ascii_case(group_key),
        LibraryView::ByYear => track.display_year().eq_ignore_ascii_case(group_key),
        _ => false,
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
