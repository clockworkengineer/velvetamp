use std::time::Duration;

use crate::backend::AudioBackend;
use crate::dsp::DspSettings;
use crate::error::CoreResult;
use crate::playlist::{Playlist, PlaylistSortKey, remap_moved_index};
use crate::state::{AbLoop, AudioLevels, PlaybackState, PlayerCommand, PlayerSnapshot, SleepTimer};
use crate::track::Track;

/// Threshold after which pressing "Previous" restarts the current track instead of
/// jumping to the previous track in the playlist.
const PREVIOUS_RESTART_THRESHOLD: Duration = Duration::from_secs(3);

/// Coordinates playlist state, playback transport, DSP, A-B loop, sleep timer,
/// volume/mute, and an `AudioBackend`.
pub struct PlayerController<B: AudioBackend> {
    backend: B,
    playlist: Playlist,
    state: PlaybackState,
    volume: f32,
    muted: bool,
    dsp: DspSettings,
    ab_loop: AbLoop,
    sleep_timer: Option<SleepTimer>,
    loaded_index: Option<usize>,
    active_stream_name: Option<String>,
    last_error: Option<String>,
}

impl<B: AudioBackend> PlayerController<B> {
    pub fn new(mut backend: B) -> Self {
        let volume = 0.85;
        let dsp = DspSettings::default();
        backend.set_volume(volume);
        backend.set_dsp(dsp);
        Self {
            backend,
            playlist: Playlist::new(),
            state: PlaybackState::Stopped,
            volume,
            muted: false,
            dsp,
            ab_loop: AbLoop::default(),
            sleep_timer: None,
            loaded_index: None,
            active_stream_name: None,
            last_error: None,
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn playlist(&self) -> &Playlist {
        &self.playlist
    }

    pub fn playlist_mut(&mut self) -> &mut Playlist {
        &mut self.playlist
    }

    pub fn state(&self) -> PlaybackState {
        self.state
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn dsp(&self) -> DspSettings {
        self.dsp
    }

    pub fn ab_loop(&self) -> AbLoop {
        self.ab_loop
    }

    pub fn sleep_remaining(&self) -> Option<Duration> {
        self.sleep_timer.map(|t| t.remaining())
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn clear_error(&mut self) {
        self.last_error = None;
    }

    /// Adds a single track to the playlist.
    pub fn add_track(&mut self, track: Track) -> usize {
        self.playlist.add_track(track)
    }

    /// Adds multiple tracks to the playlist.
    pub fn add_tracks(&mut self, tracks: impl IntoIterator<Item = Track>) {
        self.playlist.add_tracks(tracks);
    }

    /// Removes a track from the playlist, stopping playback if the active track was removed.
    pub fn remove_track(&mut self, index: usize) -> CoreResult<Track> {
        let was_loaded = self.loaded_index == Some(index);
        let removed = self.playlist.remove_track(index)?;
        if was_loaded {
            let _ = self.backend.stop();
            self.state = PlaybackState::Stopped;
            self.loaded_index = None;
            self.ab_loop.clear();
        } else if let Some(loaded) = self.loaded_index
            && loaded > index
        {
            self.loaded_index = Some(loaded - 1);
        }
        Ok(removed)
    }

    /// Moves a track within the playlist while keeping `loaded_index` synchronized.
    pub fn move_track(&mut self, from: usize, to: usize) -> CoreResult<()> {
        self.playlist.move_track(from, to)?;
        if let Some(loaded) = self.loaded_index {
            self.loaded_index = Some(remap_moved_index(loaded, from, to));
        }
        Ok(())
    }

    /// Sorts the playlist while keeping `loaded_index` synchronized.
    pub fn sort_playlist(&mut self, key: PlaylistSortKey) {
        let loaded_id = self
            .loaded_index
            .and_then(|i| self.playlist.get(i))
            .map(|t| t.id);
        self.playlist.sort_by(key);
        self.loaded_index =
            loaded_id.and_then(|id| self.playlist.tracks().iter().position(|t| t.id == id));
    }

    /// Reverses the playlist while keeping `loaded_index` synchronized.
    pub fn reverse_playlist(&mut self) {
        let loaded_id = self
            .loaded_index
            .and_then(|i| self.playlist.get(i))
            .map(|t| t.id);
        self.playlist.reverse();
        self.loaded_index =
            loaded_id.and_then(|id| self.playlist.tracks().iter().position(|t| t.id == id));
    }

    /// Deduplicates tracks by file path, returning how many duplicates were removed.
    pub fn remove_duplicates(&mut self) -> usize {
        let loaded_path = self
            .loaded_index
            .and_then(|i| self.playlist.get(i))
            .map(|t| t.path.clone());
        let removed = self.playlist.remove_duplicates();
        if removed > 0 {
            self.loaded_index =
                loaded_path.and_then(|p| self.playlist.tracks().iter().position(|t| t.path == p));
        }
        removed
    }

    /// Clears the playlist and stops playback.
    pub fn clear_playlist(&mut self) {
        let _ = self.backend.stop();
        self.playlist.clear();
        self.state = PlaybackState::Stopped;
        self.loaded_index = None;
        self.ab_loop.clear();
        self.last_error = None;
    }

    /// Executes a `PlayerCommand`, storing any error in `last_error` as well as returning it.
    pub fn execute(&mut self, command: PlayerCommand) -> CoreResult<()> {
        let result = self.execute_inner(command);
        match &result {
            Ok(()) => self.last_error = None,
            Err(err) => self.last_error = Some(err.to_string()),
        }
        result
    }

    fn execute_inner(&mut self, command: PlayerCommand) -> CoreResult<()> {
        match command {
            PlayerCommand::PlayIndex(index) => self.load_and_play(index),
            PlayerCommand::Play => self.play(),
            PlayerCommand::Pause => self.pause(),
            PlayerCommand::TogglePlayPause => match self.state {
                PlaybackState::Playing => self.pause(),
                PlaybackState::Paused | PlaybackState::Stopped => self.play(),
            },
            PlayerCommand::Stop => self.stop(),
            PlayerCommand::Next => {
                if let Some(next_idx) = self.playlist.advance_next(true) {
                    self.load_and_play(next_idx)
                } else {
                    self.stop()
                }
            }
            PlayerCommand::Previous => {
                if self.state != PlaybackState::Stopped
                    && self.backend.position() > PREVIOUS_RESTART_THRESHOLD
                {
                    return self.backend.seek(Duration::ZERO);
                }
                if let Some(prev_idx) = self.playlist.advance_previous() {
                    self.load_and_play(prev_idx)
                } else {
                    self.stop()
                }
            }
            PlayerCommand::Seek(pos) => self.seek(pos),
            PlayerCommand::SeekRelativeSecs(delta) => {
                let cur = self.backend.position().as_secs_f64();
                let target = (cur + delta as f64).max(0.0);
                self.seek(Duration::from_secs_f64(target))
            }
            PlayerCommand::SetVolume(vol) => {
                self.volume = vol.clamp(0.0, 1.0);
                if self.volume > 0.0 && self.muted {
                    self.muted = false;
                }
                self.apply_effective_volume();
                Ok(())
            }
            PlayerCommand::ToggleMute => {
                self.muted = !self.muted;
                self.apply_effective_volume();
                Ok(())
            }
            PlayerCommand::SetRepeat(mode) => {
                self.playlist.set_repeat_mode(mode);
                Ok(())
            }
            PlayerCommand::CycleRepeat => {
                self.playlist.cycle_repeat_mode();
                Ok(())
            }
            PlayerCommand::ToggleShuffle => {
                self.playlist.toggle_shuffle();
                Ok(())
            }
            PlayerCommand::SetDsp(mut settings) => {
                settings.balance = settings.balance.clamp(-1.0, 1.0);
                settings.speed = settings.speed.clamp(0.5, 2.0);
                self.dsp = settings;
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetEqEnabled(enabled) => {
                self.dsp.eq.enabled = enabled;
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::ApplyEqPreset(preset) => {
                self.dsp.eq.apply_preset(preset);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetEqBand { band, gain_db } => {
                self.dsp.eq.set_band(band, gain_db);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetEqPreamp(preamp_db) => {
                self.dsp.eq.set_preamp(preamp_db);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetBalance(balance) => {
                self.dsp.balance = balance.clamp(-1.0, 1.0);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetSpeed(speed) => {
                self.dsp.speed = speed.clamp(0.5, 2.0);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetReplayGain(mode) => {
                self.dsp.replaygain = mode;
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetCrossfadeSecs(secs) => {
                self.dsp.crossfade_secs = secs.clamp(0.0, 10.0);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetGapless(enabled) => {
                self.dsp.gapless = enabled;
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetStereoWidth(width) => {
                self.dsp.stereo_width = width.clamp(0.0, 2.0);
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::SetCrossfeed(enabled) => {
                self.dsp.crossfeed = enabled;
                self.backend.set_dsp(self.dsp);
                Ok(())
            }
            PlayerCommand::CycleAbLoop => {
                if self.loaded_index.is_some() {
                    let pos = self.backend.position();
                    self.ab_loop.cycle_with(pos);
                }
                Ok(())
            }
            PlayerCommand::ClearAbLoop => {
                self.ab_loop.clear();
                Ok(())
            }
            PlayerCommand::SetSleepTimer(opt) => {
                self.sleep_timer = opt.map(SleepTimer::new);
                Ok(())
            }
            PlayerCommand::ToggleFavorite(idx) => {
                self.playlist.toggle_favorite(idx)?;
                Ok(())
            }
            PlayerCommand::EnqueueNext(idx) => self.playlist.enqueue_next(idx),
            PlayerCommand::ClearQueue => {
                self.playlist.clear_queue();
                Ok(())
            }
            PlayerCommand::PlayStream { name, url } => {
                self.backend.load_url(&url)?;
                self.ab_loop.clear();
                self.apply_effective_volume();
                self.backend.set_track_replaygain(None, None);
                self.backend.set_dsp(self.dsp);
                self.backend.play()?;
                self.loaded_index = None;
                self.active_stream_name = Some(name);
                self.state = PlaybackState::Playing;
                Ok(())
            }
        }
    }

    /// Periodic update hook called by the UI loop to handle sleep timer, A-B loop,
    /// and auto-advance on track completion.
    pub fn tick(&mut self) {
        // Check sleep timer expiration
        if let Some(timer) = self.sleep_timer
            && timer.is_expired()
        {
            self.sleep_timer = None;
            let _ = self.pause();
            return;
        }

        if self.state != PlaybackState::Playing {
            return;
        }

        // Enforce A-B loop if active
        if let (Some(a), Some(b)) = (self.ab_loop.point_a, self.ab_loop.point_b)
            && b > a
            && self.backend.position() >= b
        {
            let _ = self.backend.seek(a);
            return;
        }

        // Trigger early crossfade transition when crossfade_secs > 0 and track is nearing its end.
        if self.dsp.crossfade_secs > 0.1
            && !self.ab_loop.is_active()
            && let Some(dur) = self
                .playlist
                .current_track()
                .and_then(|t| t.metadata.duration)
        {
            let fade = Duration::from_secs_f32(self.dsp.crossfade_secs);
            if dur > fade + Duration::from_secs(2)
                && self.backend.position() >= dur.saturating_sub(fade)
                && let Some(next_idx) = self.playlist.advance_next(false)
            {
                if let Err(err) = self.load_and_play(next_idx) {
                    self.last_error = Some(err.to_string());
                    self.state = PlaybackState::Stopped;
                }
                return;
            }
        }

        if self.backend.is_finished() {
            if let Some(next_idx) = self.playlist.advance_next(false) {
                if let Err(err) = self.load_and_play(next_idx) {
                    self.last_error = Some(err.to_string());
                    self.state = PlaybackState::Stopped;
                }
            } else {
                let _ = self.backend.stop();
                self.state = PlaybackState::Stopped;
            }
        }
    }

    /// Returns a UI-friendly snapshot of the current player state.
    pub fn snapshot(&self) -> PlayerSnapshot {
        let duration = self
            .playlist
            .current_track()
            .and_then(|t| t.metadata.duration);
        let levels = if self.state == PlaybackState::Playing {
            self.backend.levels()
        } else {
            AudioLevels::default()
        };
        PlayerSnapshot {
            state: self.state,
            current_index: if self.active_stream_name.is_some() {
                None
            } else {
                self.playlist.current_index()
            },
            active_stream_name: self.active_stream_name.clone(),
            position: self.backend.position(),
            duration,
            volume: self.volume,
            muted: self.muted,
            repeat: self.playlist.repeat_mode(),
            shuffle: self.playlist.is_shuffle(),
            dsp: self.dsp,
            ab_loop: self.ab_loop,
            sleep_remaining: self.sleep_remaining(),
            queue_len: self.playlist.up_next().len(),
            levels,
            last_error: self.last_error.clone(),
        }
    }

    fn load_and_play(&mut self, index: usize) -> CoreResult<()> {
        let (path, rg_track, rg_album, cue_start_ms) = {
            let track = self.playlist.select(index)?;
            (
                track.path.clone(),
                track.metadata.replaygain_track_db,
                track.metadata.replaygain_album_db,
                track.metadata.cue_start_ms,
            )
        };
        let decoded_duration = self.backend.load(&path)?;
        if let Some(dur) = decoded_duration
            && let Some(track) = self.playlist.get_mut(index)
            && track.metadata.duration.is_none()
        {
            track.metadata.duration = Some(dur);
        }
        if let Some(start_ms) = cue_start_ms
            && start_ms > 0
        {
            let _ = self.backend.seek(Duration::from_millis(start_ms));
        }
        self.ab_loop.clear();
        self.apply_effective_volume();
        self.backend.set_track_replaygain(rg_track, rg_album);
        self.backend.set_dsp(self.dsp);
        self.backend.play()?;
        self.loaded_index = Some(index);
        self.active_stream_name = None;
        self.state = PlaybackState::Playing;
        Ok(())
    }

    fn play(&mut self) -> CoreResult<()> {
        if self.playlist.is_empty() {
            return Ok(());
        }
        match self.state {
            PlaybackState::Playing => Ok(()),
            PlaybackState::Paused if self.loaded_index == self.playlist.current_index() => {
                self.backend.play()?;
                self.state = PlaybackState::Playing;
                Ok(())
            }
            _ => {
                let idx = self.playlist.current_index().unwrap_or(0);
                self.load_and_play(idx)
            }
        }
    }

    fn pause(&mut self) -> CoreResult<()> {
        if self.state == PlaybackState::Playing {
            self.backend.pause()?;
            self.state = PlaybackState::Paused;
        }
        Ok(())
    }

    fn stop(&mut self) -> CoreResult<()> {
        self.backend.stop()?;
        self.state = PlaybackState::Stopped;
        self.active_stream_name = None;
        self.ab_loop.clear();
        Ok(())
    }

    fn seek(&mut self, position: Duration) -> CoreResult<()> {
        if self.loaded_index.is_none() {
            return Ok(());
        }
        let clamped = if let Some(dur) = self
            .playlist
            .current_track()
            .and_then(|t| t.metadata.duration)
        {
            position.min(dur)
        } else {
            position
        };
        self.backend.seek(clamped)
    }

    fn apply_effective_volume(&mut self) {
        let effective = if self.muted { 0.0 } else { self.volume };
        self.backend.set_volume(effective);
    }
}
