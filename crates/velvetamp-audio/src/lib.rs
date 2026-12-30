use velvetamp_core::{PlaybackState, Track};

/// Placeholder audio engine managing playback state.
///
/// Ready to be wired to a decoder (e.g. `symphonia`) and audio output backend (e.g. `cpal`/`rodio`).
#[derive(Debug, Default)]
pub struct AudioEngine {
    state: PlaybackState,
    current_track: Option<Track>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> PlaybackState {
        self.state
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current_track.as_ref()
    }

    pub fn load(&mut self, track: Track) {
        self.current_track = Some(track);
        self.state = PlaybackState::Stopped;
    }

    pub fn play(&mut self) {
        if self.current_track.is_some() {
            self.state = PlaybackState::Playing;
        }
    }

    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing {
            self.state = PlaybackState::Paused;
        }
    }

    pub fn stop(&mut self) {
        self.state = PlaybackState::Stopped;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_transitions_through_playback_states() {
        let mut engine = AudioEngine::new();
        assert_eq!(engine.state(), PlaybackState::Stopped);

        engine.load(Track::from_path("demo.mp3"));
        engine.play();
        assert_eq!(engine.state(), PlaybackState::Playing);

        engine.pause();
        assert_eq!(engine.state(), PlaybackState::Paused);

        engine.stop();
        assert_eq!(engine.state(), PlaybackState::Stopped);
    }
}
