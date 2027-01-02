use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rodio::{Decoder, Source};

/// Computes a normalized amplitude waveform overview (`num_bars` values in `0.0..=1.0`)
/// for rendering a SoundCloud-style interactive waveform seek bar.
///
/// Designed to be called from a background thread so playback and UI never stall.
pub fn compute_waveform_peaks(path: &Path, num_bars: usize) -> Option<Vec<f32>> {
    if num_bars == 0 {
        return None;
    }
    let file = File::open(path).ok()?;
    let decoder = Decoder::new(BufReader::with_capacity(128 * 1024, file)).ok()?;
    let channels = decoder.channels().max(1) as usize;
    let sample_rate = decoder.sample_rate().max(8_000) as usize;

    // Estimate total samples from duration if available; otherwise collect peak blocks dynamically.
    let estimated_samples = decoder
        .total_duration()
        .map(|d| (d.as_secs_f64() * sample_rate as f64 * channels as f64) as usize)
        .filter(|&n| n > 0);

    let mut bars = vec![0.0_f32; num_bars];
    let mut max_peak = 0.0_f32;

    if let Some(total_samples) = estimated_samples {
        let samples_per_bar = (total_samples / num_bars).max(1);
        let mut bar_idx = 0usize;
        let mut count_in_bar = 0usize;
        let mut local_peak = 0.0_f32;

        // Stride by 8 samples for ~8x faster scanning while preserving visual waveform envelope.
        let stride = (channels * 4).max(1);
        for (i, s) in decoder.convert_samples::<f32>().enumerate() {
            if i % stride == 0 {
                let a = s.abs();
                if a > local_peak {
                    local_peak = a;
                }
            }
            count_in_bar += 1;
            if count_in_bar >= samples_per_bar && bar_idx < num_bars {
                bars[bar_idx] = local_peak;
                if local_peak > max_peak {
                    max_peak = local_peak;
                }
                bar_idx += 1;
                count_in_bar = 0;
                local_peak = 0.0;
            }
        }
        if bar_idx < num_bars && count_in_bar > 0 {
            bars[bar_idx] = local_peak;
            if local_peak > max_peak {
                max_peak = local_peak;
            }
        }
    } else {
        // Fallback for streams without known duration: bucket into coarse blocks then resample.
        let block_size = (sample_rate * channels / 4).max(1024);
        let mut blocks = Vec::new();
        let mut local_peak = 0.0_f32;
        let mut in_block = 0usize;
        for (i, s) in decoder.convert_samples::<f32>().enumerate() {
            if i % 8 == 0 {
                local_peak = local_peak.max(s.abs());
            }
            in_block += 1;
            if in_block >= block_size {
                blocks.push(local_peak);
                max_peak = max_peak.max(local_peak);
                local_peak = 0.0;
                in_block = 0;
            }
        }
        if in_block > 0 {
            blocks.push(local_peak);
            max_peak = max_peak.max(local_peak);
        }
        if blocks.is_empty() {
            return None;
        }
        for (b, slot) in bars.iter_mut().enumerate() {
            let src_idx = (b * blocks.len() / num_bars).min(blocks.len() - 1);
            *slot = blocks[src_idx];
        }
    }

    if max_peak <= 1e-6 {
        return Some(vec![0.1; num_bars]);
    }

    // Normalize with a gentle perceptual curve so quiet passages remain visible.
    for v in &mut bars {
        *v = ((*v / max_peak).clamp(0.0, 1.0)).powf(0.75).max(0.06);
    }

    Some(bars)
}
