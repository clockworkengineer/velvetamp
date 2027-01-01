use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use velvetamp_core::{
    AudioDspControl, AudioLevels, AudioMetering, AudioTransport, CoreError, CoreResult, DspSettings,
};

use crate::buffer::BufferedSource;
use crate::dsp::{DspSource, SharedDspState};
use crate::meter::{MeterAnalyzer, MeteringSource, RawMeterTap};

/// 256 KB sequential file read buffer to minimize disk syscalls under heavy I/O load.
const FILE_READ_BUFFER_BYTES: usize = 256 * 1024;
/// 2.0 seconds of pre-decoded lock-free PCM lookahead to ride through heavy CPU/disk spikes.
const PCM_BUFFER_SECS: f32 = 2.0;

/// Real audio playback backend powered by `rodio` + `symphonia`, with a decoupled background
/// pre-decoder ring buffer, live 10-band biquad EQ, stereo balance, playback speed control,
/// and UI-offloaded FFT spectrum + oscilloscope metering.
pub struct RodioBackend {
    _stream: Option<OutputStream>,
    stream_handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    volume: f32,
    dsp: Arc<Mutex<SharedDspState>>,
    has_loaded: bool,
    meter_tap: Arc<Mutex<RawMeterTap>>,
    analyzer: Mutex<MeterAnalyzer>,
}

impl RodioBackend {
    /// Initializes the default OS audio output stream.
    ///
    /// If no audio output device is available at startup, the backend still constructs
    /// cleanly and reports an error when attempting to load audio.
    pub fn new() -> Self {
        let (stream, handle) = match OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(_) => (None, None),
        };
        Self {
            _stream: stream,
            stream_handle: handle,
            sink: None,
            volume: 0.85,
            dsp: Arc::new(Mutex::new(SharedDspState::default())),
            has_loaded: false,
            meter_tap: Arc::new(Mutex::new(RawMeterTap::default())),
            analyzer: Mutex::new(MeterAnalyzer::new()),
        }
    }

    fn ensure_stream(&mut self) -> CoreResult<&OutputStreamHandle> {
        if self.stream_handle.is_none() {
            let (s, h) = OutputStream::try_default()
                .map_err(|e| CoreError::AudioBackend(format!("no audio output device: {e}")))?;
            self._stream = Some(s);
            self.stream_handle = Some(h);
        }
        self.stream_handle
            .as_ref()
            .ok_or_else(|| CoreError::AudioBackend("audio output stream unavailable".into()))
    }

    fn reset_levels(&self) {
        if let Ok(mut guard) = self.meter_tap.lock() {
            *guard = RawMeterTap::default();
        }
        if let Ok(mut analyzer) = self.analyzer.lock() {
            analyzer.reset();
        }
    }
}

impl Default for RodioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioTransport for RodioBackend {
    fn load(&mut self, path: &Path) -> CoreResult<Option<Duration>> {
        let file = File::open(path)?;
        let reader = BufReader::with_capacity(FILE_READ_BUFFER_BYTES, file);
        let decoder = Decoder::new(reader).map_err(|e| {
            CoreError::AudioBackend(format!("failed to decode {}: {e}", path.display()))
        })?;
        let duration = decoder.total_duration();

        // Stop any existing sink cleanly before creating the new one.
        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        self.reset_levels();

        let speed = self
            .dsp
            .lock()
            .map(|g| g.settings.speed)
            .unwrap_or(1.0)
            .clamp(0.5, 2.0);

        let handle = self.ensure_stream()?;
        let sink = Sink::try_new(handle)
            .map_err(|e| CoreError::AudioBackend(format!("failed to create audio sink: {e}")))?;
        sink.set_volume(self.volume);
        sink.set_speed(speed);
        sink.pause();

        // Pipeline:
        // [Background thread: File(256KB) -> Symphonia Decoder -> Lock-Free 2s PCM Ring Buffer]
        // [Real-time audio callback: Ring Pop -> DspSource (instant EQ/balance) -> Lightweight Raw Tap]
        let buffered = BufferedSource::new(decoder.convert_samples::<f32>(), PCM_BUFFER_SECS);
        let dsp_source = DspSource::new(buffered, Arc::clone(&self.dsp));
        let metered = MeteringSource::new(dsp_source, Arc::clone(&self.meter_tap));
        sink.append(metered);

        self.sink = Some(sink);
        self.has_loaded = true;
        Ok(duration)
    }

    fn play(&mut self) -> CoreResult<()> {
        if let Some(sink) = &self.sink {
            sink.play();
        }
        Ok(())
    }

    fn pause(&mut self) -> CoreResult<()> {
        if let Some(sink) = &self.sink {
            sink.pause();
        }
        self.reset_levels();
        Ok(())
    }

    fn stop(&mut self) -> CoreResult<()> {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.has_loaded = false;
        self.reset_levels();
        Ok(())
    }

    fn seek(&mut self, position: Duration) -> CoreResult<()> {
        if let Some(sink) = &self.sink {
            sink.try_seek(position)
                .map_err(|e| CoreError::AudioBackend(format!("seek failed: {e:?}")))?;
        }
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    fn position(&self) -> Duration {
        self.sink
            .as_ref()
            .map(Sink::get_pos)
            .unwrap_or(Duration::ZERO)
    }

    fn is_finished(&self) -> bool {
        self.has_loaded && self.sink.as_ref().is_none_or(Sink::empty)
    }
}

impl AudioDspControl for RodioBackend {
    fn set_dsp(&mut self, settings: DspSettings) {
        if let Ok(mut guard) = self.dsp.lock() {
            guard.settings = settings;
            guard.version = guard.version.wrapping_add(1);
        }
        if let Some(sink) = &self.sink {
            sink.set_speed(settings.speed.clamp(0.5, 2.0));
        }
    }
}

impl AudioMetering for RodioBackend {
    fn levels(&self) -> AudioLevels {
        self.analyzer
            .lock()
            .map(|mut a| a.analyze(&self.meter_tap))
            .unwrap_or_default()
    }
}
