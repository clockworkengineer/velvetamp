use std::path::Path;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use velvetamp_audio::extract_cover_art;
use velvetamp_core::TrackId;

/// Lazily extracts and caches the current track's GPU album-art texture (SRP).
#[derive(Default)]
pub struct CoverArtCache {
    cached_track_id: Option<TrackId>,
    texture: Option<TextureHandle>,
}

impl CoverArtCache {
    pub fn texture(&self) -> Option<&TextureHandle> {
        self.texture.as_ref()
    }

    /// Forces the current track's cover art to reload on the next frame (e.g. after online fetch).
    pub fn invalidate(&mut self) {
        self.cached_track_id = None;
        self.texture = None;
    }

    pub fn sync_for_track(&mut self, ctx: &egui::Context, current: Option<(TrackId, &Path)>) {
        match current {
            None => {
                self.cached_track_id = None;
                self.texture = None;
            }
            Some((id, path)) if self.cached_track_id != Some(id) => {
                self.cached_track_id = Some(id);
                self.texture = extract_cover_art(path, 256).map(|art| {
                    let img = ColorImage::from_rgba_unmultiplied(
                        [art.width, art.height],
                        &art.rgba,
                    );
                    ctx.load_texture("velvetamp_cover_art", img, TextureOptions::LINEAR)
                });
            }
            _ => {}
        }
    }
}
