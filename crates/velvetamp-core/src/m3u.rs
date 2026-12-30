use std::fs;
use std::path::{Path, PathBuf};

use crate::error::CoreResult;
use crate::track::Track;

/// Parses an M3U / M3U8 playlist string, resolving relative entries against `base_dir`.
///
/// Ignores comment/directive lines starting with `#` and blank lines.
pub fn parse_m3u_str(content: &str, base_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Skip remote URLs (http/https) for local file playback.
        if line.starts_with("http://") || line.starts_with("https://") {
            continue;
        }

        let candidate = PathBuf::from(line);
        let resolved = if candidate.is_absolute() {
            candidate
        } else if let Some(base) = base_dir {
            base.join(candidate)
        } else {
            candidate
        };
        paths.push(resolved);
    }

    paths
}

/// Loads track paths from an `.m3u` or `.m3u8` file on disk.
pub fn load_m3u_file(path: &Path) -> CoreResult<Vec<PathBuf>> {
    let content = fs::read_to_string(path)?;
    Ok(parse_m3u_str(&content, path.parent()))
}

/// Serializes a slice of tracks into an extended `#EXTM3U` playlist string.
pub fn export_m3u_string(tracks: &[Track]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for track in tracks {
        let secs = track
            .metadata
            .duration
            .map(|d| d.as_secs() as i64)
            .unwrap_or(-1);
        let artist = track.display_artist();
        let title = track.display_title();
        out.push_str(&format!("#EXTINF:{secs},{artist} - {title}\n"));
        out.push_str(&track.path.to_string_lossy());
        out.push('\n');
    }
    out
}

/// Writes tracks to an `.m3u8` playlist file on disk.
pub fn save_m3u_file(path: &Path, tracks: &[Track]) -> CoreResult<()> {
    let content = export_m3u_string(tracks);
    fs::write(path, content)?;
    Ok(())
}

/// Returns `true` if `path` has an `.m3u` or `.m3u8` extension.
pub fn is_m3u_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "m3u" | "m3u8"))
}
