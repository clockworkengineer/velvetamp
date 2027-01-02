use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::cpal::traits::{DeviceTrait, HostTrait};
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
    selected_device: Option<String>,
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
            selected_device: None,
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

        let (speed, crossfade_secs) = self
            .dsp
            .lock()
            .map(|g| (g.settings.speed.clamp(0.5, 2.0), g.settings.crossfade_secs))
            .unwrap_or((1.0, 0.0));

        // Crossfade out the previous sink on a tiny fade thread if actively playing and crossfade > 0.
        let mut fade_in_secs = 0.0_f32;
        if let Some(old_sink) = self.sink.take() {
            if crossfade_secs > 0.1 && !old_sink.is_paused() && !old_sink.empty() {
                fade_in_secs = crossfade_secs;
                let start_vol = self.volume;
                std::thread::spawn(move || {
                    let steps = ((crossfade_secs * 1000.0) / 30.0).max(1.0) as u32;
                    for step in 1..=steps {
                        let frac = 1.0 - (step as f32 / steps as f32);
                        old_sink.set_volume((start_vol * frac).max(0.0));
                        std::thread::sleep(Duration::from_millis(30));
                        if old_sink.empty() {
                            break;
                        }
                    }
                    old_sink.stop();
                });
            } else {
                old_sink.stop();
            }
        }
        self.reset_levels();

        let handle = self.ensure_stream()?;
        let sink = Sink::try_new(handle)
            .map_err(|e| CoreError::AudioBackend(format!("failed to create audio sink: {e}")))?;
        sink.set_volume(self.volume);
        sink.set_speed(speed);
        sink.pause();

        // Pipeline:
        // [Background thread: File(256KB) -> Symphonia Decoder -> Lock-Free 2s PCM Ring Buffer]
        // [Real-time audio callback: Ring Pop -> DspSource (instant EQ/ReplayGain/fade-in) -> Raw Tap]
        let buffered = BufferedSource::new(decoder.convert_samples::<f32>(), PCM_BUFFER_SECS);
        let dsp_source = DspSource::with_fade_in(buffered, Arc::clone(&self.dsp), fade_in_secs);
        let metered = MeteringSource::new(dsp_source, Arc::clone(&self.meter_tap));
        sink.append(metered);

        self.sink = Some(sink);
        self.has_loaded = true;
        Ok(duration)
    }

    fn load_url(&mut self, url: &str) -> CoreResult<()> {
        let resp = ureq::get(url)
            .timeout(Duration::from_secs(10))
            .call()
            .map_err(|e| CoreError::AudioBackend(format!("stream connection failed: {e}")))?;

        let stream_reader = StreamReadSeek::new(resp.into_reader());
        let decoder = Decoder::new(BufReader::with_capacity(64 * 1024, stream_reader))
            .map_err(|e| CoreError::AudioBackend(format!("failed to decode stream {url}: {e}")))?;

        if let Some(old_sink) = self.sink.take() {
            old_sink.stop();
        }
        self.reset_levels();

        let speed = self
            .dsp
            .lock()
            .map(|g| g.settings.speed.clamp(0.5, 2.0))
            .unwrap_or(1.0);

        let handle = self.ensure_stream()?;
        let sink = Sink::try_new(handle)
            .map_err(|e| CoreError::AudioBackend(format!("failed to create audio sink: {e}")))?;
        sink.set_volume(self.volume);
        sink.set_speed(speed);
        sink.pause();

        let buffered = BufferedSource::new(decoder.convert_samples::<f32>(), PCM_BUFFER_SECS);
        let dsp_source = DspSource::new(buffered, Arc::clone(&self.dsp));
        let metered = MeteringSource::new(dsp_source, Arc::clone(&self.meter_tap));
        sink.append(metered);

        self.sink = Some(sink);
        self.has_loaded = true;
        Ok(())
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

    fn list_output_devices(&self) -> Vec<String> {
        let host = rodio::cpal::default_host();
        let Ok(devices) = host.output_devices() else {
            return Vec::new();
        };
        let mut names: Vec<String> = devices.filter_map(|d| d.name().ok()).collect();
        names.sort();
        names.dedup();
        names
    }

    fn output_device(&self) -> Option<String> {
        self.selected_device.clone()
    }

    fn set_output_device(&mut self, device_name: Option<&str>) -> CoreResult<()> {
        let (stream, handle, chosen) = match device_name {
            None => {
                let (s, h) = OutputStream::try_default().map_err(|e| {
                    CoreError::AudioBackend(format!("default audio output failed: {e}"))
                })?;
                (s, h, None)
            }
            Some(target) => {
                let host = rodio::cpal::default_host();
                let dev = host
                    .output_devices()
                    .map_err(|e| CoreError::AudioBackend(format!("device enumeration failed: {e}")))?
                    .find(|d| d.name().ok().as_deref() == Some(target))
                    .ok_or_else(|| {
                        CoreError::AudioBackend(format!("audio device not found: {target}"))
                    })?;
                let (s, h) = OutputStream::try_from_device(&dev).map_err(|e| {
                    CoreError::AudioBackend(format!("failed to open audio device {target}: {e}"))
                })?;
                (s, h, Some(target.to_string()))
            }
        };

        if let Some(old) = self.sink.take() {
            old.stop();
        }
        self._stream = Some(stream);
        self.stream_handle = Some(handle);
        self.selected_device = chosen;
        self.has_loaded = false;
        self.reset_levels();
        Ok(())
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

    fn set_track_replaygain(&mut self, track_db: Option<f32>, album_db: Option<f32>) {
        if let Ok(mut guard) = self.dsp.lock() {
            guard.replaygain_track_db = track_db;
            guard.replaygain_album_db = album_db;
            guard.version = guard.version.wrapping_add(1);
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

/// Adapter wrapping a non-seekable HTTP response `Read` stream so `rodio::Decoder` / `symphonia`
/// can decode live Icecast/SHOUTcast MP3, OGG, and AAC radio streams.
struct StreamReadSeek {
    inner: Mutex<Box<dyn Read + Send>>,
    bytes_read: u64,
}

impl StreamReadSeek {
    fn new(reader: Box<dyn Read + Send>) -> Self {
        Self {
            inner: Mutex::new(reader),
            bytes_read: 0,
        }
    }
}

impl Read for StreamReadSeek {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| io::Error::other("stream lock poisoned"))?;
        let n = guard.read(buf)?;
        self.bytes_read += n as u64;
        Ok(n)
    }
}

impl Seek for StreamReadSeek {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match pos {
            SeekFrom::Current(0) => Ok(self.bytes_read),
            _ => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "live stream is not seekable",
            )),
        }
    }
}
