use std::fs;
use std::path::Path;

use image::imageops::FilterType;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::prelude::Accessor;
use lofty::tag::Tag;
use velvetamp_core::{MetadataReader, Track, TrackMetadata};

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

/// Reads tag and stream metadata from an audio file, falling back gracefully to filename-only
/// metadata if the file has no tags or cannot be inspected by `lofty`.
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
        }
    }

    Track::with_metadata(path.to_path_buf(), metadata)
}

/// Extracts embedded album art from an audio file's tags, or falls back to a sidecar
/// cover image (`cover.jpg`, `folder.jpg`, etc.) in the track's directory.
///
/// Images larger than `max_dim` pixels are smoothly downscaled to save memory and upload time.
pub fn extract_cover_art(path: &Path, max_dim: u32) -> Option<CoverArt> {
    // 1. Try embedded tag picture via lofty.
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

    // 2. Fallback to sidecar cover image in the same directory.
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
