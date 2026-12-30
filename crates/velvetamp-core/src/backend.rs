use std::path::Path;
use std::time::Duration;

use crate::dsp::DspSettings;
use crate::error::CoreResult;
use crate::state::AudioLevels;

/// Abstraction over the audio decoding and output engine.
///
/// Implemented by `velvetamp-audio` for real playback and by mocks in unit tests.
pub trait AudioBackend {
    /// Loads a track from disk and prepares it for playback (paused or stopped).
    /// Returns the decoded duration if known.
    fn load(&mut self, path: &Path) -> CoreResult<Option<Duration>>;

    /// Starts or resumes audio playback.
    fn play(&mut self) -> CoreResult<()>;

    /// Pauses audio playback while retaining current position.
    fn pause(&mut self) -> CoreResult<()>;

    /// Stops playback and resets position to zero.
    fn stop(&mut self) -> CoreResult<()>;

    /// Seeks to `position` within the currently loaded track.
    fn seek(&mut self, position: Duration) -> CoreResult<()>;

    /// Sets linear output gain in `[0.0, 1.0]`.
    fn set_volume(&mut self, volume: f32);

    /// Updates real-time DSP settings (10-band EQ, preamp, balance, speed).
    fn set_dsp(&mut self, _settings: DspSettings) {}

    /// Returns the current playback position.
    fn position(&self) -> Duration;

    /// Returns `true` when the currently loaded track has reached its end.
    fn is_finished(&self) -> bool;

    /// Returns live audio levels / FFT spectrum / oscilloscope waveform for visualization.
    fn levels(&self) -> AudioLevels {
        AudioLevels::default()
    }
}
