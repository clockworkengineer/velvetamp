use std::time::Duration;

/// A single line of lyrics, optionally synchronized to a playback timestamp (`.lrc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub timestamp: Option<Duration>,
    pub text: String,
}

/// Parsed lyrics for a track (either time-synced `.lrc` or plain unsynced text).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub synced: bool,
}

impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the index of the currently active lyric line for `position` (if synced).
    pub fn active_line_index(&self, position: Duration) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let mut active = None;
        for (i, line) in self.lines.iter().enumerate() {
            if let Some(ts) = line.timestamp {
                if ts <= position {
                    active = Some(i);
                } else {
                    break;
                }
            }
        }
        active
    }
}

/// Parses `.lrc` synchronized lyrics (supporting `[mm:ss.xx]`, `[mm:ss.xxx]`, `[mm:ss]`,
/// and multi-timestamp lines like `[00:12.00][01:05.50]Chorus`) or falls back to plain unsynced lines.
pub fn parse_lyrics(input: &str) -> Lyrics {
    let mut synced_lines: Vec<LyricLine> = Vec::new();
    let mut plain_lines: Vec<LyricLine> = Vec::new();

    for raw in input.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }

        let mut rest = line;
        let mut timestamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close_idx) = after_open.find(']') else {
                break;
            };
            let tag = &after_open[..close_idx];
            if let Some(ts) = parse_lrc_timestamp(tag) {
                timestamps.push(ts);
                rest = &after_open[close_idx + 1..];
            } else {
                // Metadata tag like [ar:Artist] or [ti:Title] — skip line if no text follows.
                rest = &after_open[close_idx + 1..];
                break;
            }
        }

        let text = rest.trim();
        if !timestamps.is_empty() {
            for ts in timestamps {
                synced_lines.push(LyricLine {
                    timestamp: Some(ts),
                    text: text.to_string(),
                });
            }
        } else if !text.is_empty() {
            plain_lines.push(LyricLine {
                timestamp: None,
                text: text.to_string(),
            });
        }
    }

    if !synced_lines.is_empty() {
        synced_lines.sort_by_key(|l| l.timestamp.unwrap_or(Duration::ZERO));
        Lyrics {
            lines: synced_lines,
            synced: true,
        }
    } else {
        Lyrics {
            lines: plain_lines,
            synced: false,
        }
    }
}

fn parse_lrc_timestamp(tag: &str) -> Option<Duration> {
    let (min_str, sec_part) = tag.split_once(':')?;
    let mins: u64 = min_str.trim().parse().ok()?;
    let (secs, millis) = if let Some((s_str, frac_str)) = sec_part.split_once('.') {
        let s: u64 = s_str.trim().parse().ok()?;
        let frac = frac_str.trim();
        let ms: u64 = match frac.len() {
            1 => frac.parse::<u64>().ok()? * 100,
            2 => frac.parse::<u64>().ok()? * 10,
            3 => frac.parse::<u64>().ok()?,
            n if n > 3 => frac[..3].parse::<u64>().ok()?,
            _ => 0,
        };
        (s, ms)
    } else {
        (sec_part.trim().parse::<u64>().ok()?, 0)
    };
    Some(Duration::from_millis((mins * 60 + secs) * 1000 + millis))
}
