use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::track::Track;

/// Repeat behavior when reaching the end of a track or playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::All => "All",
            Self::One => "One",
        }
    }
}

/// Key used to sort playlist tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistSortKey {
    Title,
    Artist,
    Album,
    Duration,
    Format,
    TrackNumber,
}

/// Ordered playlist with selection, repeat, shuffle, sorting, deduplication, and Up Next queue.
#[derive(Debug, Clone, Default)]
pub struct Playlist {
    tracks: Vec<Track>,
    current_index: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
    shuffle_order: Vec<usize>,
    up_next: VecDeque<usize>,
    version: u64,
}

impl Playlist {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    fn bump_version(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn get(&self, index: usize) -> Option<&Track> {
        self.tracks.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Track> {
        self.tracks.get_mut(index)
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current_index.and_then(|i| self.tracks.get(i))
    }

    pub fn repeat_mode(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat_mode(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }

    pub fn cycle_repeat_mode(&mut self) -> RepeatMode {
        self.repeat = self.repeat.cycle();
        self.repeat
    }

    pub fn is_shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        if enabled {
            self.rebuild_shuffle_order();
        } else {
            self.shuffle_order.clear();
        }
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.set_shuffle(!self.shuffle);
        self.shuffle
    }

    /// Returns the Up Next play queue indices.
    pub fn up_next(&self) -> &VecDeque<usize> {
        &self.up_next
    }

    /// Returns the 1-based position of `index` in the Up Next queue, if queued.
    pub fn queue_position(&self, index: usize) -> Option<usize> {
        self.up_next.iter().position(|&i| i == index).map(|p| p + 1)
    }

    /// Adds a track index to the Up Next queue.
    pub fn enqueue_next(&mut self, index: usize) -> CoreResult<()> {
        if index >= self.tracks.len() {
            return Err(CoreError::InvalidTrackIndex {
                index,
                len: self.tracks.len(),
            });
        }
        self.up_next.push_back(index);
        Ok(())
    }

    /// Clears the Up Next queue.
    pub fn clear_queue(&mut self) {
        self.up_next.clear();
    }

    /// Toggles the favorite star on a track.
    pub fn toggle_favorite(&mut self, index: usize) -> CoreResult<bool> {
        let len = self.tracks.len();
        let track = self
            .tracks
            .get_mut(index)
            .ok_or(CoreError::InvalidTrackIndex { index, len })?;
        track.favorite = !track.favorite;
        let fav = track.favorite;
        self.bump_version();
        Ok(fav)
    }

    /// Adds a track and returns its index.
    pub fn add_track(&mut self, track: Track) -> usize {
        let idx = self.tracks.len();
        self.tracks.push(track);
        if self.shuffle {
            self.shuffle_order.push(idx);
        }
        self.bump_version();
        idx
    }

    /// Adds multiple tracks to the end of the playlist.
    pub fn add_tracks(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let start = self.tracks.len();
        self.tracks.extend(tracks);
        if self.tracks.len() > start {
            if self.shuffle {
                self.rebuild_shuffle_order();
            }
            self.bump_version();
        }
    }

    /// Selects a track by index.
    pub fn select(&mut self, index: usize) -> CoreResult<&Track> {
        if index >= self.tracks.len() {
            return Err(CoreError::InvalidTrackIndex {
                index,
                len: self.tracks.len(),
            });
        }
        self.current_index = Some(index);
        if self.shuffle && !self.shuffle_order.contains(&index) {
            self.rebuild_shuffle_order();
        }
        Ok(&self.tracks[index])
    }

    /// Removes a track by index and keeps `current_index` and `up_next` consistent.
    pub fn remove_track(&mut self, index: usize) -> CoreResult<Track> {
        if index >= self.tracks.len() {
            return Err(CoreError::InvalidTrackIndex {
                index,
                len: self.tracks.len(),
            });
        }
        let removed = self.tracks.remove(index);
        self.current_index = match self.current_index {
            None => None,
            Some(_) if self.tracks.is_empty() => None,
            Some(cur) if cur == index => Some(index.min(self.tracks.len() - 1)),
            Some(cur) if cur > index => Some(cur - 1),
            Some(cur) => Some(cur),
        };
        self.up_next.retain_mut(|q| {
            if *q == index {
                false
            } else {
                if *q > index {
                    *q -= 1;
                }
                true
            }
        });
        if self.shuffle {
            self.rebuild_shuffle_order();
        }
        self.bump_version();
        Ok(removed)
    }

    /// Moves a track from `from` to `to`, updating `current_index` and `up_next`.
    pub fn move_track(&mut self, from: usize, to: usize) -> CoreResult<()> {
        let len = self.tracks.len();
        if from >= len {
            return Err(CoreError::InvalidTrackIndex { index: from, len });
        }
        if to >= len {
            return Err(CoreError::InvalidTrackIndex { index: to, len });
        }
        if from == to {
            return Ok(());
        }

        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);

        let remap = |cur: usize| {
            if cur == from {
                to
            } else if from < cur && cur <= to {
                cur - 1
            } else if to <= cur && cur < from {
                cur + 1
            } else {
                cur
            }
        };

        if let Some(cur) = self.current_index {
            self.current_index = Some(remap(cur));
        }
        for q in &mut self.up_next {
            *q = remap(*q);
        }

        if self.shuffle {
            self.rebuild_shuffle_order();
        }
        self.bump_version();
        Ok(())
    }

    /// Sorts tracks by `key` while preserving the currently selected track.
    pub fn sort_by(&mut self, key: PlaylistSortKey) {
        let current_id = self.current_track().map(|t| t.id);

        self.tracks.sort_by(|a, b| match key {
            PlaylistSortKey::Title => a
                .display_title()
                .to_ascii_lowercase()
                .cmp(&b.display_title().to_ascii_lowercase()),
            PlaylistSortKey::Artist => a
                .display_artist()
                .to_ascii_lowercase()
                .cmp(&b.display_artist().to_ascii_lowercase())
                .then_with(|| {
                    a.display_album()
                        .to_ascii_lowercase()
                        .cmp(&b.display_album().to_ascii_lowercase())
                })
                .then_with(|| a.metadata.track_number.cmp(&b.metadata.track_number)),
            PlaylistSortKey::Album => a
                .display_album()
                .to_ascii_lowercase()
                .cmp(&b.display_album().to_ascii_lowercase())
                .then_with(|| a.metadata.track_number.cmp(&b.metadata.track_number))
                .then_with(|| {
                    a.display_title()
                        .to_ascii_lowercase()
                        .cmp(&b.display_title().to_ascii_lowercase())
                }),
            PlaylistSortKey::Duration => a.metadata.duration.cmp(&b.metadata.duration),
            PlaylistSortKey::Format => a.format.label().cmp(b.format.label()),
            PlaylistSortKey::TrackNumber => a
                .metadata
                .track_number
                .unwrap_or(u32::MAX)
                .cmp(&b.metadata.track_number.unwrap_or(u32::MAX))
                .then_with(|| {
                    a.display_title()
                        .to_ascii_lowercase()
                        .cmp(&b.display_title().to_ascii_lowercase())
                }),
        });

        self.current_index = current_id.and_then(|id| self.tracks.iter().position(|t| t.id == id));
        self.up_next.clear();
        if self.shuffle {
            self.rebuild_shuffle_order();
        }
        self.bump_version();
    }

    /// Reverses the order of tracks while preserving the currently selected track.
    pub fn reverse(&mut self) {
        let current_id = self.current_track().map(|t| t.id);
        self.tracks.reverse();
        self.current_index = current_id.and_then(|id| self.tracks.iter().position(|t| t.id == id));
        self.up_next.clear();
        if self.shuffle {
            self.rebuild_shuffle_order();
        }
        self.bump_version();
    }

    /// Removes duplicate tracks sharing the same file path, returning the number removed.
    pub fn remove_duplicates(&mut self) -> usize {
        let current_path = self.current_track().map(|t| t.path.clone());
        let mut seen = HashSet::new();
        let before = self.tracks.len();
        self.tracks.retain(|t| seen.insert(t.path.clone()));
        let removed = before - self.tracks.len();
        if removed > 0 {
            self.current_index =
                current_path.and_then(|p| self.tracks.iter().position(|t| t.path == p));
            self.up_next.clear();
            if self.shuffle {
                self.rebuild_shuffle_order();
            }
            self.bump_version();
        }
        removed
    }

    /// Clears all tracks, queue, and selection.
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current_index = None;
        self.shuffle_order.clear();
        self.up_next.clear();
        self.bump_version();
    }

    /// Computes and selects the next track index according to Up Next queue, shuffle, and repeat rules.
    ///
    /// When `manual` is `true`, `RepeatMode::One` still advances to the next track.
    pub fn advance_next(&mut self, manual: bool) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }

        if !manual && self.repeat == RepeatMode::One {
            if self.current_index.is_none() {
                self.current_index = Some(0);
            }
            return self.current_index;
        }

        // Honor Up Next queue before normal/shuffle progression.
        while let Some(queued) = self.up_next.pop_front() {
            if queued < self.tracks.len() {
                self.current_index = Some(queued);
                return Some(queued);
            }
        }

        let next = if self.shuffle {
            if self.shuffle_order.len() != self.tracks.len() {
                self.rebuild_shuffle_order();
            }
            match self.current_index {
                None => self.shuffle_order.first().copied(),
                Some(cur) => {
                    let pos = self
                        .shuffle_order
                        .iter()
                        .position(|&i| i == cur)
                        .unwrap_or(0);
                    if pos + 1 < self.shuffle_order.len() {
                        Some(self.shuffle_order[pos + 1])
                    } else if self.repeat == RepeatMode::All || manual {
                        self.rebuild_shuffle_order();
                        self.shuffle_order.first().copied()
                    } else {
                        None
                    }
                }
            }
        } else {
            match self.current_index {
                None => Some(0),
                Some(cur) if cur + 1 < self.tracks.len() => Some(cur + 1),
                Some(_) if self.repeat == RepeatMode::All || manual => Some(0),
                Some(_) => None,
            }
        };

        if let Some(idx) = next {
            self.current_index = Some(idx);
        }
        next
    }

    /// Computes and selects the previous track index.
    pub fn advance_previous(&mut self) -> Option<usize> {
        if self.tracks.is_empty() {
            return None;
        }

        let prev = if self.shuffle {
            if self.shuffle_order.len() != self.tracks.len() {
                self.rebuild_shuffle_order();
            }
            match self.current_index {
                None => self.shuffle_order.first().copied(),
                Some(cur) => {
                    let pos = self
                        .shuffle_order
                        .iter()
                        .position(|&i| i == cur)
                        .unwrap_or(0);
                    if pos > 0 {
                        Some(self.shuffle_order[pos - 1])
                    } else {
                        self.shuffle_order.last().copied()
                    }
                }
            }
        } else {
            match self.current_index {
                None => Some(0),
                Some(0) => Some(self.tracks.len() - 1),
                Some(cur) => Some(cur - 1),
            }
        };

        if let Some(idx) = prev {
            self.current_index = Some(idx);
        }
        prev
    }

    /// Returns the total known duration of all tracks in the playlist.
    pub fn total_duration(&self) -> Duration {
        self.tracks
            .iter()
            .filter_map(|t| t.metadata.duration)
            .sum()
    }

    /// Returns indices of tracks matching `query` (and optionally restricted to favorites).
    pub fn filtered_indices(&self, query: &str, favorites_only: bool) -> Vec<usize> {
        let q_lower = query.trim().to_ascii_lowercase();
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| (!favorites_only || t.favorite) && t.matches_query_lower(&q_lower))
            .map(|(i, _)| i)
            .collect()
    }

    fn rebuild_shuffle_order(&mut self) {
        let mut indices: Vec<usize> = (0..self.tracks.len()).collect();
        let mut rng = rand::rng();
        indices.shuffle(&mut rng);

        // Keep the currently selected track at the front of the shuffle order.
        if let Some(cur) = self.current_index
            && let Some(pos) = indices.iter().position(|&i| i == cur)
        {
            indices.swap(0, pos);
        }
        self.shuffle_order = indices;
    }
}
