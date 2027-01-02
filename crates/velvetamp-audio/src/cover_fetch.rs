use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use velvetamp_core::{CoreError, CoreResult};

const USER_AGENT: &str = "VelvetAmp/0.3.0 (https://github.com/clockworkengineer/velvetamp)";

#[derive(Deserialize)]
struct MbSearchResponse {
    #[serde(default)]
    releases: Vec<MbRelease>,
}

#[derive(Deserialize)]
struct MbRelease {
    id: String,
}

/// Looks up album cover art via MusicBrainz + Cover Art Archive and saves it as `cover.jpg`
/// inside `dest_dir` so VelvetAmp's sidecar cover loader displays it immediately.
pub fn fetch_cover_art_online(artist: &str, album: &str, dest_dir: &Path) -> CoreResult<PathBuf> {
    let artist_q = artist.trim();
    let album_q = album.trim();
    if album_q.is_empty() {
        return Err(CoreError::AudioBackend(
            "Album name is required to fetch cover art".into(),
        ));
    }

    let query = if artist_q.is_empty() || artist_q.eq_ignore_ascii_case("Unknown Artist") {
        format!("release:\"{album_q}\"")
    } else {
        format!("artist:\"{artist_q}\" AND release:\"{album_q}\"")
    };

    let mb_resp = ureq::get("https://musicbrainz.org/ws/2/release/")
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        .query("query", &query)
        .query("fmt", "json")
        .query("limit", "1")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| CoreError::AudioBackend(format!("MusicBrainz lookup failed: {e}")))?;

    let parsed: MbSearchResponse = mb_resp
        .into_json()
        .map_err(|e| CoreError::AudioBackend(format!("MusicBrainz JSON parse failed: {e}")))?;

    let mbid = parsed
        .releases
        .into_iter()
        .next()
        .map(|r| r.id)
        .ok_or_else(|| {
            CoreError::AudioBackend(format!("No MusicBrainz release found for \"{album_q}\""))
        })?;

    let art_url = format!("https://coverartarchive.org/release/{mbid}/front-500");
    let art_resp = ureq::get(&art_url)
        .set("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| CoreError::AudioBackend(format!("Cover Art Archive fetch failed: {e}")))?;

    let mut bytes = Vec::new();
    art_resp
        .into_reader()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)?;

    if bytes.is_empty() {
        return Err(CoreError::AudioBackend(
            "Cover Art Archive returned empty image".into(),
        ));
    }

    let out_path = dest_dir.join("cover.jpg");
    fs::write(&out_path, &bytes)?;
    Ok(out_path)
}
