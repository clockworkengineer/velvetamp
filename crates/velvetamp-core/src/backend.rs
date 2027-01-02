use std::path::Path;
use std::time::Duration;

use crate::dsp::DspSettings;
use crate::error::CoreResult;
use crate::state::AudioLevels;
use crate::track::Track;

/// Core audio transport contract (load, play/pause/stop, seek, volume, position).
pub trait AudioTransport {
    /// Loads a track from disk and prepares it for playback (paused or stopped).
    /// Returns the decoded duration if known.
    fn load(&mut self, path: &Path) -> CoreResult<Option<Duration>>;

    /// Loads a live HTTP/HTTPS audio stream URL (e.g. Internet Radio / Icecast / SHOUTcast).
    fn load_url(&mut self, url: &str) -> CoreResult<()> {
        Err(crate::error::CoreError::AudioBackend(format!(
            "URL streaming not supported by this backend: {url}"
        )))
    }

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

    /// Returns the current playback position.
    fn position(&self) -> Duration;

    /// Returns `true` when the currently loaded track has reached its end.
    fn is_finished(&self) -> bool;

    /// Lists available OS audio output device names.
    fn list_output_devices(&self) -> Vec<String> {
        Vec::new()
    }

    /// Returns the currently selected output device name (`None` = OS default).
    fn output_device(&self) -> Option<String> {
        None
    }

    /// Switches audio output to the named device (`None` = OS default).
    fn set_output_device(&mut self, _device: Option<&str>) -> CoreResult<()> {
        Ok(())
    }
}

/// Segregated DSP control contract (10-band EQ, preamp, balance, playback speed, ReplayGain).
pub trait AudioDspControl {
    fn set_dsp(&mut self, _settings: DspSettings) {}

    /// Updates the active track's ReplayGain tags (`track_db`, `album_db`) in decibels.
    fn set_track_replaygain(&mut self, _track_db: Option<f32>, _album_db: Option<f32>) {}
}

/// Segregated real-time audio metering contract for UI visualizers.
pub trait AudioMetering {
    fn levels(&self) -> AudioLevels {
        AudioLevels::default()
    }
}

/// Full audio backend capability composed from segregated transport, DSP, and metering traits.
pub trait AudioBackend: AudioTransport + AudioDspControl + AudioMetering {}

impl<T: AudioTransport + AudioDspControl + AudioMetering> AudioBackend for T {}

/// Abstraction for extracting tag and stream metadata from an audio file (DIP).
pub trait MetadataReader: Send + Sync {
    fn read_track(&self, path: &Path) -> Track;
}
