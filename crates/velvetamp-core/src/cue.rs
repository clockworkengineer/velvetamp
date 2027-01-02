use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::CoreResult;
use crate::track::{Track, TrackMetadata};

/// A single virtual track parsed from a `.cue` sheet referencing an audio file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrack {
    pub track_number: u32,
    pub title: String,
    pub performer: Option<String>,
    pub file: PathBuf,
    pub start: Duration,
    pub duration: Option<Duration>,
}

/// Parsed CD/album `.cue` sheet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CueSheet {
    pub album_title: Option<String>,
    pub album_performer: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u32>,
    pub tracks: Vec<CueTrack>,
}

impl CueSheet {
    /// Converts all parsed CUE tracks into playable VelvetAmp `Track` items.
    pub fn into_tracks(self) -> Vec<Track> {
        let album = self.album_title;
        let album_artist = self.album_performer;
        let genre = self.genre;
        let year = self.year;

        self.tracks
            .into_iter()
            .map(|ct| {
                let meta = TrackMetadata {
                    title: Some(ct.title),
                    artist: ct.performer.or_else(|| album_artist.clone()),
                    album: album.clone(),
                    genre: genre.clone(),
                    year,
                    track_number: Some(ct.track_number),
                    duration: ct.duration,
                    cue_start_ms: Some(ct.start.as_millis() as u64),
                    ..Default::default()
                };
                Track::with_metadata(ct.file, meta)
            })
            .collect()
    }
}

/// Returns `true` if `path` has a `.cue` extension (ASCII case-insensitive).
pub fn is_cue_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cue"))
}

/// Loads and parses a `.cue` sheet from disk, resolving relative `FILE` paths against the CUE's parent directory.
pub fn load_cue_file(path: &Path) -> CoreResult<CueSheet> {
    let raw = fs::read_to_string(path)?;
    Ok(parse_cue_str(&raw, path.parent()))
}

/// Parses a `.cue` sheet string into a `CueSheet`.
pub fn parse_cue_str(content: &str, base_dir: Option<&Path>) -> CueSheet {
    let mut sheet = CueSheet::default();
    let mut current_file: Option<PathBuf> = None;
    let mut in_track = false;
    let mut cur_track_num: u32 = 0;
    let mut cur_title: Option<String> = None;
    let mut cur_performer: Option<String> = None;
    let mut cur_start: Option<Duration> = None;

    let flush_track = |tracks: &mut Vec<CueTrack>,
                       file: &Option<PathBuf>,
                       num: u32,
                       title: &mut Option<String>,
                       perf: &mut Option<String>,
                       start: &mut Option<Duration>| {
        if let (Some(f), Some(st)) = (file.as_ref(), start.take()) {
            let t = title
                .take()
                .unwrap_or_else(|| format!("Track {num:02}"));
            tracks.push(CueTrack {
                track_number: num,
                title: t,
                performer: perf.take(),
                file: f.clone(),
                start: st,
                duration: None,
            });
        } else {
            *title = None;
            *perf = None;
            *start = None;
        }
    };

    for raw_line in content.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();

        if upper.starts_with("REM GENRE ") {
            sheet.genre = Some(unquote(&line[10..]));
        } else if upper.starts_with("REM DATE ") {
            if let Ok(y) = unquote(&line[9..]).parse::<u32>() {
                sheet.year = Some(y);
            }
        } else if upper.starts_with("FILE ") {
            if in_track {
                flush_track(
                    &mut sheet.tracks,
                    &current_file,
                    cur_track_num,
                    &mut cur_title,
                    &mut cur_performer,
                    &mut cur_start,
                );
                in_track = false;
            }
            let file_arg = extract_file_name(&line[5..]);
            let p = PathBuf::from(file_arg);
            current_file = Some(match (p.is_relative(), base_dir) {
                (true, Some(dir)) => dir.join(p),
                _ => p,
            });
        } else if upper.starts_with("TRACK ") {
            if in_track {
                flush_track(
                    &mut sheet.tracks,
                    &current_file,
                    cur_track_num,
                    &mut cur_title,
                    &mut cur_performer,
                    &mut cur_start,
                );
            }
            in_track = true;
            cur_track_num = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or((sheet.tracks.len() + 1) as u32);
        } else if upper.starts_with("TITLE ") {
            let val = unquote(&line[6..]);
            if in_track {
                cur_title = Some(val);
            } else {
                sheet.album_title = Some(val);
            }
        } else if upper.starts_with("PERFORMER ") {
            let val = unquote(&line[10..]);
            if in_track {
                cur_performer = Some(val);
            } else {
                sheet.album_performer = Some(val);
            }
        } else if upper.starts_with("INDEX 01 ") && in_track {
            cur_start = parse_cue_timestamp(line[9..].trim());
        }
    }

    if in_track {
        flush_track(
            &mut sheet.tracks,
            &current_file,
            cur_track_num,
            &mut cur_title,
            &mut cur_performer,
            &mut cur_start,
        );
    }

    // Populate duration for consecutive tracks sharing the same parent audio file.
    for i in 0..sheet.tracks.len().saturating_sub(1) {
        if sheet.tracks[i].file == sheet.tracks[i + 1].file {
            let next_start = sheet.tracks[i + 1].start;
            let cur_s = sheet.tracks[i].start;
            if next_start > cur_s {
                sheet.tracks[i].duration = Some(next_start - cur_s);
            }
        }
    }

    sheet
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn extract_file_name(rest: &str) -> String {
    let trimmed = rest.trim();
    if let Some(after_open) = trimmed.strip_prefix('"')
        && let Some(end_quote) = after_open.find('"')
    {
        return after_open[..end_quote].to_string();
    }
    trimmed
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Parses CUE timestamp `MM:SS:FF` (where `FF` is CD frames at 75 fps).
fn parse_cue_timestamp(s: &str) -> Option<Duration> {
    let mut parts = s.split(':');
    let mins: u64 = parts.next()?.trim().parse().ok()?;
    let secs: u64 = parts.next()?.trim().parse().ok()?;
    let frames: u64 = parts.next().unwrap_or("0").trim().parse().ok()?;
    let total_ms = (mins * 60 + secs) * 1000 + (frames * 1000) / 75;
    Some(Duration::from_millis(total_ms))
}
