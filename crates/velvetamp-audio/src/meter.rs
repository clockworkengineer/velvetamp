use std::f32::consts::PI;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::Source;
use velvetamp_core::AudioLevels;

const FFT_SIZE: usize = 512;

/// Transparent `rodio::Source` wrapper that taps outgoing PCM samples to compute:
/// - Real-time stereo L/R RMS + falling peak-hold VU levels
/// - Real 512-point Hann-windowed Radix-2 FFT 16-band log-spaced spectrum + peak-hold caps
/// - 64-point real-time oscilloscope waveform
pub struct MeteringSource<S> {
    inner: S,
    levels: Arc<Mutex<AudioLevels>>,
    channels: usize,
    channel_cursor: usize,
    mono_buf: [f32; FFT_SIZE],
    frame_idx: usize,
    left_sq_sum: f32,
    right_sq_sum: f32,
    left_count: usize,
    right_count: usize,
    hann: [f32; FFT_SIZE],
    band_bins: [(usize, usize); 16],
}

impl<S> MeteringSource<S>
where
    S: Source<Item = f32>,
{
    pub fn new(inner: S, levels: Arc<Mutex<AudioLevels>>) -> Self {
        let channels = inner.channels().max(1) as usize;
        let sample_rate = inner.sample_rate().max(8_000) as f32;
        let mut hann = [0.0; FFT_SIZE];
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos());
        }

        // Precompute log-spaced 16 frequency bin ranges (40 Hz .. 16 kHz) once.
        let half = FFT_SIZE / 2;
        let min_hz = 40.0_f32;
        let max_hz = (sample_rate * 0.45).clamp(400.0, 16_000.0);
        let ratio = (max_hz / min_hz).powf(1.0 / 16.0);
        let hz_per_bin = sample_rate / FFT_SIZE as f32;
        let mut band_bins = [(1usize, 2usize); 16];
        for (b, slot) in band_bins.iter_mut().enumerate() {
            let f_lo = min_hz * ratio.powi(b as i32);
            let f_hi = min_hz * ratio.powi(b as i32 + 1);
            let bin_lo = ((f_lo / hz_per_bin).floor() as usize).clamp(1, half - 1);
            let bin_hi = ((f_hi / hz_per_bin).ceil() as usize).clamp(bin_lo + 1, half);
            *slot = (bin_lo, bin_hi);
        }

        Self {
            inner,
            levels,
            channels,
            channel_cursor: 0,
            mono_buf: [0.0; FFT_SIZE],
            frame_idx: 0,
            left_sq_sum: 0.0,
            right_sq_sum: 0.0,
            left_count: 0,
            right_count: 0,
            hann,
            band_bins,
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

        let norm_left = (left_rms * 2.2).clamp(0.0, 1.0);
        let norm_right = (right_rms * 2.2).clamp(0.0, 1.0);

        // Compute 512-point Hann-windowed FFT.
        let mut re = [0.0_f32; FFT_SIZE];
        let mut im = [0.0_f32; FFT_SIZE];
        for (i, slot) in re.iter_mut().enumerate() {
            *slot = self.mono_buf[i] * self.hann[i];
        }
        fft_in_place(&mut re, &mut im);

        // Accumulate precomputed log-spaced 16 frequency bands.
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
            // Convert magnitude to dB-like perceptual scale [-52dB..0dB] -> [0..1]
            let db = 20.0 * (max_mag + 1e-6).log10();
            let tilt = b as f32 * 0.55;
            *slot = ((db + 52.0 + tilt) / 52.0).clamp(0.0, 1.0);
        }

        // Downsample 512 mono frames into 64 oscilloscope waveform points.
        let mut waveform = [0.0_f32; 64];
        let step = FFT_SIZE / 64;
        for (i, w) in waveform.iter_mut().enumerate() {
            *w = self.mono_buf[i * step].clamp(-1.0, 1.0);
        }

        // Non-blocking try_lock ensures the audio callback never stalls waiting on UI frames.
        if let Ok(mut guard) = self.levels.try_lock() {
            guard.left = smooth(guard.left, norm_left);
            guard.right = smooth(guard.right, norm_right);
            guard.left_peak = update_peak(guard.left_peak, guard.left, 0.015);
            guard.right_peak = update_peak(guard.right_peak, guard.right, 0.015);

            for (i, &band_val) in raw_bands.iter().enumerate() {
                guard.bands[i] = smooth(guard.bands[i], band_val);
                guard.peak_bands[i] = update_peak(guard.peak_bands[i], guard.bands[i], 0.018);
            }
            guard.waveform = waveform;
        }

        self.frame_idx = 0;
        self.left_sq_sum = 0.0;
        self.right_sq_sum = 0.0;
        self.left_count = 0;
        self.right_count = 0;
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

    // Bit-reversal permutation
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

    // Butterfly passes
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

impl<S> Iterator for MeteringSource<S>
where
    S: Source<Item = f32>,
{
    type Item = f32;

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
