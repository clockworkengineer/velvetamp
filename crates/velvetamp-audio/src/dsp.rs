use std::f32::consts::PI;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::Source;
use velvetamp_core::{DspSettings, EQ_BAND_FREQS};

/// Shared live DSP state updated from the UI thread and polled by the audio thread.
#[derive(Debug, Clone, Default)]
pub struct SharedDspState {
    pub settings: DspSettings,
    pub version: u64,
}

/// Direct Form II Transposed biquad filter for a single EQ band on up to 2 channels.
#[derive(Debug, Clone, Copy)]
struct BiquadBand {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
    bypass: bool,
}

impl Default for BiquadBand {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: [0.0; 2],
            z2: [0.0; 2],
            bypass: true,
        }
    }
}

impl BiquadBand {
    /// Configures RBJ peaking EQ coefficients for `freq_hz`, `sample_rate`, `q`, and `gain_db`.
    fn configure_peaking(&mut self, freq_hz: f32, sample_rate: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 || freq_hz >= sample_rate * 0.48 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            self.bypass = true;
            return;
        }

        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
        self.bypass = false;
    }

    #[inline]
    fn process(&mut self, x: f32, ch: usize) -> f32 {
        if self.bypass {
            return x;
        }
        let c = ch.min(1);
        let y = self.b0 * x + self.z1[c];
        self.z1[c] = self.b1 * x - self.a1 * y + self.z2[c];
        self.z2[c] = self.b2 * x - self.a2 * y;
        y
    }

    fn reset_state(&mut self) {
        self.z1 = [0.0; 2];
        self.z2 = [0.0; 2];
    }
}

/// Real-time `rodio::Source` DSP processor implementing:
/// - 10-band cascaded RBJ biquad graphic equalizer
/// - Preamp gain
/// - Stereo L/R balance
/// - Smooth soft-clipping limiter to prevent harsh digital distortion
pub struct DspSource<S> {
    inner: S,
    shared: Arc<Mutex<SharedDspState>>,
    applied_version: u64,
    settings: DspSettings,
    bands: [BiquadBand; 10],
    preamp_linear: f32,
    left_gain: f32,
    right_gain: f32,
    eq_active: bool,
    balance_active: bool,
    channels: usize,
    sample_rate: f32,
    channel_cursor: usize,
    poll_countdown: usize,
}

impl<S> DspSource<S>
where
    S: Source<Item = f32>,
{
    pub fn new(inner: S, shared: Arc<Mutex<SharedDspState>>) -> Self {
        let channels = inner.channels().max(1) as usize;
        let sample_rate = inner.sample_rate().max(8_000) as f32;
        let initial = shared
            .lock()
            .map(|g| (g.settings, g.version))
            .unwrap_or_default();

        let mut source = Self {
            inner,
            shared,
            applied_version: initial.1,
            settings: initial.0,
            bands: [BiquadBand::default(); 10],
            preamp_linear: 1.0,
            left_gain: 1.0,
            right_gain: 1.0,
            eq_active: false,
            balance_active: false,
            channels,
            sample_rate,
            channel_cursor: 0,
            poll_countdown: 256,
        };
        source.recompute_coefficients();
        source
    }

    fn poll_shared_settings(&mut self) {
        let updated = if let Ok(guard) = self.shared.try_lock()
            && guard.version != self.applied_version
        {
            Some((guard.settings, guard.version))
        } else {
            None
        };

        if let Some((settings, version)) = updated {
            self.settings = settings;
            self.applied_version = version;
            self.recompute_coefficients();
        }
    }

    fn recompute_coefficients(&mut self) {
        // Octave-spaced 10-band graphic EQ Q factor (~1.414)
        const Q: f32 = 1.414;

        if self.settings.eq.enabled && !self.settings.eq.is_flat() {
            self.eq_active = true;
            self.preamp_linear = 10.0_f32.powf(self.settings.eq.preamp_db / 20.0);
            for (i, &freq) in EQ_BAND_FREQS.iter().enumerate() {
                self.bands[i].configure_peaking(
                    freq,
                    self.sample_rate,
                    Q,
                    self.settings.eq.bands_db[i],
                );
            }
        } else {
            self.eq_active = false;
            self.preamp_linear = 1.0;
            for band in &mut self.bands {
                band.bypass = true;
            }
        }

        // Balance: -1.0 attenuates right to 0; +1.0 attenuates left to 0.
        let bal = self.settings.balance.clamp(-1.0, 1.0);
        self.balance_active = self.channels >= 2 && bal.abs() > 0.001;
        self.left_gain = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        self.right_gain = if bal < 0.0 { 1.0 + bal } else { 1.0 };
    }
}

/// Gentle soft-clipping limiter above 0.92 to protect against EQ boost clipping.
#[inline]
fn soft_limit(sample: f32) -> f32 {
    if sample.abs() <= 0.92 {
        sample
    } else {
        sample.signum() * (0.92 + 0.08 * ((sample.abs() - 0.92) / 0.08).tanh())
    }
}

impl<S> Iterator for DspSource<S>
where
    S: Source<Item = f32>,
{
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        let mut sample = self.inner.next()?;

        if self.poll_countdown == 0 {
            self.poll_shared_settings();
            self.poll_countdown = 256;
        } else {
            self.poll_countdown -= 1;
        }

        let ch = self.channel_cursor;
        self.channel_cursor = (self.channel_cursor + 1) % self.channels;

        if !self.eq_active && !self.balance_active {
            return Some(sample);
        }

        if self.eq_active {
            sample *= self.preamp_linear;
            for band in &mut self.bands {
                sample = band.process(sample, ch);
            }
        }

        if self.balance_active {
            if ch == 0 {
                sample *= self.left_gain;
            } else if ch == 1 {
                sample *= self.right_gain;
            }
        }

        Some(soft_limit(sample))
    }
}

impl<S> Source for DspSource<S>
where
    S: Source<Item = f32>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        for band in &mut self.bands {
            band.reset_state();
        }
        self.channel_cursor = 0;
        self.inner.try_seek(pos)
    }
}
