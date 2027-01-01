use std::f32::consts::PI;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::Source;
use velvetamp_core::AudioLevels;

const FFT_SIZE: usize = 512;

/// Raw PCM window captured on the real-time audio thread with zero FFT/trig overhead.
#[derive(Debug, Clone)]
pub struct RawMeterTap {
    pub mono_buf: [f32; FFT_SIZE],
    pub left_rms: f32,
    pub right_rms: f32,
    pub sample_rate: f32,
    pub generation: u64,
}

impl Default for RawMeterTap {
    fn default() -> Self {
        Self {
            mono_buf: [0.0; FFT_SIZE],
            left_rms: 0.0,
            right_rms: 0.0,
            sample_rate: 44_100.0,
            generation: 0,
        }
    }
}

/// Lightweight real-time `rodio::Source` wrapper that ONLY captures raw 512-frame PCM windows
/// and stereo RMS energy into `RawMeterTap` via non-blocking `try_lock()`.
/// All FFT / dB / smoothing work is offloaded to `MeterAnalyzer` on the UI thread.
pub struct MeteringSource<S> {
    inner: S,
    tap: Arc<Mutex<RawMeterTap>>,
    channels: usize,
    sample_rate: f32,
    channel_cursor: usize,
    mono_buf: [f32; FFT_SIZE],
    frame_idx: usize,
    left_sq_sum: f32,
    right_sq_sum: f32,
    left_count: usize,
    right_count: usize,
}

impl<S> MeteringSource<S>
where
    S: Source<Item = f32>,
{
    pub fn new(inner: S, tap: Arc<Mutex<RawMeterTap>>) -> Self {
        let channels = inner.channels().max(1) as usize;
        let sample_rate = inner.sample_rate().max(8_000) as f32;
        Self {
            inner,
            tap,
            channels,
            sample_rate,
            channel_cursor: 0,
            mono_buf: [0.0; FFT_SIZE],
            frame_idx: 0,
            left_sq_sum: 0.0,
            right_sq_sum: 0.0,
            left_count: 0,
            right_count: 0,
        }
    }

    fn flush_window(&mut self) {
        let left_rms = if self.left_count > 0 {
            (self.left_sq_sum / self.left_count as f32).sqrt()
        } else {
            0.0
        };
        let right_rms = if self.right_count > 0 {
            (self.right_sq_sum / self.right_count as f32).sqrt()
        } else {
            left_rms
        };

        // Non-blocking try_lock ensures the audio callback never stalls waiting on the UI thread.
        if let Ok(mut guard) = self.tap.try_lock() {
            guard.mono_buf = self.mono_buf;
            guard.left_rms = left_rms;
            guard.right_rms = right_rms;
            guard.sample_rate = self.sample_rate;
            guard.generation = guard.generation.wrapping_add(1);
        }

        self.frame_idx = 0;
        self.left_sq_sum = 0.0;
        self.right_sq_sum = 0.0;
        self.left_count = 0;
        self.right_count = 0;
    }
}

impl<S> Iterator for MeteringSource<S>
where
    S: Source<Item = f32>,
{
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let sample = self.inner.next()?;
        let ch = self.channel_cursor;
        self.channel_cursor = (self.channel_cursor + 1) % self.channels;

        if ch == 0 {
            self.left_sq_sum += sample * sample;
            self.left_count += 1;
            self.mono_buf[self.frame_idx] = sample;
            if self.channels == 1 {
                self.frame_idx += 1;
            }
        } else if ch == 1 {
            self.right_sq_sum += sample * sample;
            self.right_count += 1;
            self.mono_buf[self.frame_idx] = 0.5 * (self.mono_buf[self.frame_idx] + sample);
            self.frame_idx += 1;
        }

        if self.frame_idx >= FFT_SIZE {
            self.flush_window();
        }

        Some(sample)
    }
}

impl<S> Source for MeteringSource<S>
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
        self.frame_idx = 0;
        self.channel_cursor = 0;
        self.inner.try_seek(pos)
    }
}

/// UI-side FFT spectrum, peak-hold, and oscilloscope analyzer.
/// Runs lazily at UI frame rate (~30fps) instead of inside the real-time audio callback.
pub struct MeterAnalyzer {
    hann: [f32; FFT_SIZE],
    cached_sample_rate: f32,
    band_bins: [(usize, usize); 16],
    last_generation: u64,
    levels: AudioLevels,
}

impl Default for MeterAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl MeterAnalyzer {
    pub fn new() -> Self {
        let mut hann = [0.0; FFT_SIZE];
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos());
        }
        let mut analyzer = Self {
            hann,
            cached_sample_rate: 0.0,
            band_bins: [(1, 2); 16],
            last_generation: 0,
            levels: AudioLevels::default(),
        };
        analyzer.ensure_band_bins(44_100.0);
        analyzer
    }

    pub fn reset(&mut self) {
        self.levels = AudioLevels::default();
    }

    /// Computes updated `AudioLevels` from `tap` if a new 512-frame PCM window arrived.
    pub fn analyze(&mut self, tap: &Mutex<RawMeterTap>) -> AudioLevels {
        let snapshot = match tap.lock() {
            Ok(g) => {
                if g.generation == self.last_generation {
                    return self.levels;
                }
                g.clone()
            }
            Err(_) => return self.levels,
        };
        self.last_generation = snapshot.generation;
        self.ensure_band_bins(snapshot.sample_rate);

        let norm_left = (snapshot.left_rms * 2.2).clamp(0.0, 1.0);
        let norm_right = (snapshot.right_rms * 2.2).clamp(0.0, 1.0);

        let mut re = [0.0_f32; FFT_SIZE];
        let mut im = [0.0_f32; FFT_SIZE];
        for (i, slot) in re.iter_mut().enumerate() {
            *slot = snapshot.mono_buf[i] * self.hann[i];
        }
        fft_in_place(&mut re, &mut im);

        let inv_scale = 1.0 / (FFT_SIZE as f32 * 0.25);
        let mut raw_bands = [0.0_f32; 16];
        for (b, slot) in raw_bands.iter_mut().enumerate() {
            let (bin_lo, bin_hi) = self.band_bins[b];
            let mut max_mag_sq = 0.0_f32;
            for k in bin_lo..bin_hi {
                let mag_sq = re[k] * re[k] + im[k] * im[k];
                if mag_sq > max_mag_sq {
                    max_mag_sq = mag_sq;
                }
            }
            let max_mag = max_mag_sq.sqrt() * inv_scale;
            let db = 20.0 * (max_mag + 1e-6).log10();
            let tilt = b as f32 * 0.55;
            *slot = ((db + 52.0 + tilt) / 52.0).clamp(0.0, 1.0);
        }

        let mut waveform = [0.0_f32; 64];
        let step = FFT_SIZE / 64;
        for (i, w) in waveform.iter_mut().enumerate() {
            *w = snapshot.mono_buf[i * step].clamp(-1.0, 1.0);
        }

        self.levels.left = smooth(self.levels.left, norm_left);
        self.levels.right = smooth(self.levels.right, norm_right);
        self.levels.left_peak = update_peak(self.levels.left_peak, self.levels.left, 0.015);
        self.levels.right_peak = update_peak(self.levels.right_peak, self.levels.right, 0.015);

        for (i, &band_val) in raw_bands.iter().enumerate() {
            self.levels.bands[i] = smooth(self.levels.bands[i], band_val);
            self.levels.peak_bands[i] =
                update_peak(self.levels.peak_bands[i], self.levels.bands[i], 0.018);
        }
        self.levels.waveform = waveform;
        self.levels
    }

    fn ensure_band_bins(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8_000.0);
        if (sr - self.cached_sample_rate).abs() < 1.0 {
            return;
        }
        self.cached_sample_rate = sr;
        let half = FFT_SIZE / 2;
        let min_hz = 40.0_f32;
        let max_hz = (sr * 0.45).clamp(400.0, 16_000.0);
        let ratio = (max_hz / min_hz).powf(1.0 / 16.0);
        let hz_per_bin = sr / FFT_SIZE as f32;
        for (b, slot) in self.band_bins.iter_mut().enumerate() {
            let f_lo = min_hz * ratio.powi(b as i32);
            let f_hi = min_hz * ratio.powi(b as i32 + 1);
            let bin_lo = ((f_lo / hz_per_bin).floor() as usize).clamp(1, half - 1);
            let bin_hi = ((f_hi / hz_per_bin).ceil() as usize).clamp(bin_lo + 1, half);
            *slot = (bin_lo, bin_hi);
        }
    }
}

fn smooth(prev: f32, target: f32) -> f32 {
    if target > prev {
        prev * 0.30 + target * 0.70
    } else {
        prev * 0.76 + target * 0.24
    }
}

fn update_peak(prev_peak: f32, current: f32, decay: f32) -> f32 {
    if current >= prev_peak {
        current
    } else {
        (prev_peak - decay).max(current).max(0.0)
    }
}

/// In-place Radix-2 Cooley-Tukey FFT (`re.len()` must be a power of two).
pub(crate) fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);

    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let half = len / 2;

        let mut i = 0;
        while i < n {
            let mut w_re = 1.0_f32;
            let mut w_im = 0.0_f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;

                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;

                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
            }
            i += len;
        }
        len <<= 1;
    }
}
