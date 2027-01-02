use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::TagExt;
use lofty::tag::{ItemKey, Tag};
use rodio::{Decoder, Source};
use velvetamp_core::{CoreError, CoreResult};

/// Reference loudness target (-18.0 dBFS RMS, matching the standard ReplayGain 2.0 / -18 LUFS target).
const REPLAYGAIN_REF_DBFS: f32 = -18.0;

/// Scans an audio file's decoded PCM loudness, computes the recommended ReplayGain track gain
/// in decibels (`-24.0..=+24.0 dB`), and writes `REPLAYGAIN_TRACK_GAIN` to the file's tags via `lofty`.
pub fn scan_and_write_replaygain(path: &Path) -> CoreResult<f32> {
    let gain_db = compute_track_replaygain_db(path)?;
    write_replaygain_tag(path, gain_db)?;
    Ok(gain_db)
}

/// Scans an entire album's tracks, computes per-track ReplayGain AND combined gated-RMS
/// album ReplayGain, and writes both `REPLAYGAIN_TRACK_GAIN` and `REPLAYGAIN_ALBUM_GAIN`
/// to every file via `lofty`.
pub fn scan_and_write_album_replaygain(paths: &[PathBuf]) -> CoreResult<(f32, Vec<(PathBuf, f32)>)> {
    let mut all_blocks: Vec<f64> = Vec::new();
    let mut per_track: Vec<(PathBuf, f32)> = Vec::with_capacity(paths.len());

    for path in paths {
        let (gain_db, blocks) = analyze_gated_blocks(path)?;
        all_blocks.extend(blocks);
        per_track.push((path.clone(), gain_db));
    }

    let album_gain_db = gain_from_blocks(&all_blocks);
    for (path, track_gain_db) in &per_track {
        write_replaygain_tags(path, *track_gain_db, Some(album_gain_db))?;
    }

    Ok((album_gain_db, per_track))
}

/// Computes the ReplayGain track adjustment (in dB) from gated RMS blocks.
pub fn compute_track_replaygain_db(path: &Path) -> CoreResult<f32> {
    let (gain_db, _) = analyze_gated_blocks(path)?;
    Ok(gain_db)
}

fn analyze_gated_blocks(path: &Path) -> CoreResult<(f32, Vec<f64>)> {
    let file = File::open(path)?;
    let decoder = Decoder::new(BufReader::with_capacity(256 * 1024, file))
        .map_err(|e| CoreError::AudioBackend(format!("failed to decode for ReplayGain: {e}")))?;

    let channels = decoder.channels().max(1) as usize;
    let sample_rate = decoder.sample_rate().max(8_000) as usize;
    // 400ms loudness blocks (ITU-R BS.1770 / ReplayGain 2.0 window)
    let block_samples = (sample_rate * channels * 2 / 5).max(1024);

    let mut block_powers: Vec<f64> = Vec::new();
    let mut sq_sum = 0.0_f64;
    let mut count = 0usize;

    for sample in decoder.convert_samples::<f32>() {
        let s = sample as f64;
        sq_sum += s * s;
        count += 1;
        if count >= block_samples {
            let mean_sq = sq_sum / count as f64;
            // Absolute silence gate (~ -70 dBFS)
            if mean_sq > 1e-7 {
                block_powers.push(mean_sq);
            }
            sq_sum = 0.0;
            count = 0;
        }
    }
    if count > 0 {
        let mean_sq = sq_sum / count as f64;
        if mean_sq > 1e-7 {
            block_powers.push(mean_sq);
        }
    }

    let gain = gain_from_blocks(&block_powers);
    Ok((gain, block_powers))
}

fn gain_from_blocks(block_powers: &[f64]) -> f32 {
    if block_powers.is_empty() {
        return 0.0;
    }

    // Relative gate: average all blocks above -10 dB relative to the ungated average.
    let ungated_avg = block_powers.iter().sum::<f64>() / block_powers.len() as f64;
    let rel_gate = ungated_avg * 0.1; // -10 dB in power
    let mut gated_sum = 0.0_f64;
    let mut gated_count = 0usize;
    for &p in block_powers {
        if p >= rel_gate {
            gated_sum += p;
            gated_count += 1;
        }
    }

    let final_power = if gated_count > 0 {
        gated_sum / gated_count as f64
    } else {
        ungated_avg
    };

    let measured_dbfs = (10.0 * final_power.max(1e-12).log10()) as f32;
    let gain_db = (REPLAYGAIN_REF_DBFS - measured_dbfs).clamp(-24.0, 24.0);
    // Round to 2 decimal places for clean tag formatting.
    (gain_db * 100.0).round() / 100.0
}

/// Writes `REPLAYGAIN_TRACK_GAIN` (e.g. `"-6.42 dB"`) to `path`'s primary tag.
pub fn write_replaygain_tag(path: &Path, gain_db: f32) -> CoreResult<()> {
    write_replaygain_tags(path, gain_db, None)
}

/// Writes `REPLAYGAIN_TRACK_GAIN` and optionally `REPLAYGAIN_ALBUM_GAIN` to `path`'s primary tag.
pub fn write_replaygain_tags(
    path: &Path,
    track_gain_db: f32,
    album_gain_db: Option<f32>,
) -> CoreResult<()> {
    let mut tagged = lofty::read_from_path(path)
        .map_err(|e| CoreError::AudioBackend(format!("failed to read tags: {e}")))?;

    let tag_type = tagged.primary_tag_type();
    let tag = match tagged.primary_tag_mut() {
        Some(t) => t,
        None => {
            tagged.insert_tag(Tag::new(tag_type));
            tagged
                .primary_tag_mut()
                .ok_or_else(|| CoreError::AudioBackend("failed to create tag".into()))?
        }
    };

    tag.insert_text(ItemKey::ReplayGainTrackGain, format!("{track_gain_db:+.2} dB"));
    if let Some(alb) = album_gain_db {
        tag.insert_text(ItemKey::ReplayGainAlbumGain, format!("{alb:+.2} dB"));
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| CoreError::AudioBackend(format!("failed to write ReplayGain tag: {e}")))?;
    Ok(())
}
