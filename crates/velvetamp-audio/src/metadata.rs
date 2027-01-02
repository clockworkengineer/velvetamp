use std::fs;
use std::path::Path;

use image::imageops::FilterType;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::prelude::{Accessor, TagExt};
use lofty::tag::{ItemKey, Tag};
use velvetamp_core::{
    CoreError, CoreResult, Lyrics, MetadataReader, Track, TrackMetadata, TrackTagEdit,
    parse_lyrics, parse_replaygain_db,
};

/// Concrete `MetadataReader` backed by `lofty`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoftyMetadataReader;

impl MetadataReader for LoftyMetadataReader {
    fn read_track(&self, path: &Path) -> Track {
        read_track_from_path(path)
    }
}

/// Decoded RGBA album cover artwork ready for GPU texture upload.
#[derive(Debug, Clone)]
pub struct CoverArt {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Sidecar cover image filenames checked when a track has no embedded picture.
const SIDECAR_COVERS: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "folder.jpg",
    "folder.png",
    "album.jpg",
    "album.png",
    "front.jpg",
    "front.png",
];

/// Reads tag, stream, and ReplayGain metadata from an audio file, falling back gracefully
/// to filename-only metadata if the file has no tags or cannot be inspected by `lofty`.
pub fn read_track_from_path(path: &Path) -> Track {
    let mut metadata = TrackMetadata::default();

    if let Ok(fs_meta) = fs::metadata(path) {
        metadata.file_size_bytes = Some(fs_meta.len());
    }

    if let Ok(tagged_file) = lofty::read_from_path(path) {
        let props = tagged_file.properties();
        let dur = props.duration();
        if !dur.is_zero() {
            metadata.duration = Some(dur);
        }
        metadata.bitrate_kbps = props.audio_bitrate();
        metadata.sample_rate_hz = props.sample_rate();
        metadata.channels = props.channels();

        if let Some(tag) = primary_or_first_tag(&tagged_file) {
            metadata.title = tag.title().map(|s| s.into_owned());
            metadata.artist = tag.artist().map(|s| s.into_owned());
            metadata.album = tag.album().map(|s| s.into_owned());
            metadata.genre = tag.genre().map(|s| s.into_owned());
            metadata.comment = tag.comment().map(|s| s.into_owned());
            metadata.year = tag.year();
            metadata.track_number = tag.track();
            metadata.has_cover_art = !tag.pictures().is_empty();
            metadata.replaygain_track_db = tag
                .get_string(&ItemKey::ReplayGainTrackGain)
                .and_then(parse_replaygain_db);
            metadata.replaygain_album_db = tag
                .get_string(&ItemKey::ReplayGainAlbumGain)
                .and_then(parse_replaygain_db);
        }
    }

    Track::with_metadata(path.to_path_buf(), metadata)
}

/// Writes edited tag metadata back to the audio file on disk using `lofty`.
pub fn write_track_tags(path: &Path, edit: &TrackTagEdit) -> CoreResult<()> {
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

    let set_or_remove = |t: &mut Tag, val: &str, setter: fn(&mut Tag, String), remover: fn(&mut Tag)| {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            remover(t);
        } else {
            setter(t, trimmed.to_string());
        }
    };

    set_or_remove(tag, &edit.title, Tag::set_title, Tag::remove_title);
    set_or_remove(tag, &edit.artist, Tag::set_artist, Tag::remove_artist);
    set_or_remove(tag, &edit.album, Tag::set_album, Tag::remove_album);
    set_or_remove(tag, &edit.genre, Tag::set_genre, Tag::remove_genre);
    set_or_remove(tag, &edit.comment, Tag::set_comment, Tag::remove_comment);

    if let Ok(year) = edit.year.trim().parse::<u32>() {
        tag.set_year(year);
    } else {
        tag.remove_year();
    }

    if let Ok(track_num) = edit.track_number.trim().parse::<u32>() {
        tag.set_track(track_num);
    } else {
        tag.remove_track();
    }

    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| CoreError::AudioBackend(format!("failed to save tags: {e}")))?;
    Ok(())
}

/// Loads synchronized (`.lrc`) or unsynced lyrics for `path`:
/// 1. Sidecar `<stem>.lrc` in the same directory
/// 2. Embedded `Lyrics` tag via `lofty`
pub fn load_lyrics_for_track(path: &Path) -> Option<Lyrics> {
    let lrc_path = path.with_extension("lrc");
    if lrc_path.is_file()
        && let Ok(text) = fs::read_to_string(&lrc_path)
    {
        let parsed = parse_lyrics(&text);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }

    if let Ok(tagged) = lofty::read_from_path(path)
        && let Some(tag) = primary_or_first_tag(&tagged)
        && let Some(raw) = tag.get_string(&ItemKey::Lyrics)
    {
        let parsed = parse_lyrics(raw);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }

    None
}

/// Extracts embedded album art from an audio file's tags, or falls back to a sidecar
/// cover image (`cover.jpg`, `folder.jpg`, etc.) in the track's directory.
pub fn extract_cover_art(path: &Path, max_dim: u32) -> Option<CoverArt> {
    if let Ok(tagged_file) = lofty::read_from_path(path)
        && let Some(tag) = primary_or_first_tag(&tagged_file)
    {
        let pic = tag
            .pictures()
            .iter()
            .find(|p| p.pic_type() == PictureType::CoverFront)
            .or_else(|| tag.pictures().first());

        if let Some(pic) = pic
            && let Some(art) = decode_cover_bytes(pic.data(), max_dim)
        {
            return Some(art);
        }
    }

    if let Some(dir) = path.parent() {
        for name in SIDECAR_COVERS {
            let candidate = dir.join(name);
            if candidate.is_file()
                && let Ok(bytes) = fs::read(&candidate)
                && let Some(art) = decode_cover_bytes(&bytes, max_dim)
            {
                return Some(art);
            }
        }
    }

    None
}

fn primary_or_first_tag(tagged: &TaggedFile) -> Option<&Tag> {
    tagged.primary_tag().or_else(|| tagged.first_tag())
}

fn decode_cover_bytes(bytes: &[u8], max_dim: u32) -> Option<CoverArt> {
    let mut img = image::load_from_memory(bytes).ok()?;
    if img.width() > max_dim || img.height() > max_dim {
        img = img.resize(max_dim, max_dim, FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(CoverArt {
        width: w as usize,
        height: h as usize,
        rgba: rgba.into_raw(),
    })
}
