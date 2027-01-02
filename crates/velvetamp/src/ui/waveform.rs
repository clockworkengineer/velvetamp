use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, Vec2, pos2, vec2};
use velvetamp_audio::compute_waveform_peaks;
use velvetamp_core::{AbLoop, TrackId, format_duration};

use crate::theme::ThemePalette;

const WAVEFORM_BARS: usize = 112;

/// Asynchronously computes and caches a track's amplitude waveform peaks off the UI thread.
#[derive(Default)]
pub struct WaveformCache {
    track_id: Option<TrackId>,
    peaks: Option<Vec<f32>>,
    pending_rx: Option<Receiver<(TrackId, Option<Vec<f32>>)>>,
}

impl WaveformCache {
    pub fn peaks(&self) -> Option<&[f32]> {
        self.peaks.as_deref()
    }

    pub fn sync_for_track(&mut self, current: Option<(TrackId, &Path)>) {
        // Drain completed background waveform calculation if ready.
        if let Some(rx) = &self.pending_rx
            && let Ok((id, peaks)) = rx.try_recv()
        {
            if self.track_id == Some(id) {
                self.peaks = peaks;
            }
            self.pending_rx = None;
        }

        match current {
            None => {
                self.track_id = None;
                self.peaks = None;
                self.pending_rx = None;
            }
            Some((id, path)) if self.track_id != Some(id) => {
                self.track_id = Some(id);
                self.peaks = None;
                let path_owned = path.to_path_buf();
                let (tx, rx) = mpsc::channel();
                self.pending_rx = Some(rx);
                thread::spawn(move || {
                    let result = compute_waveform_peaks(&path_owned, WAVEFORM_BARS);
                    let _ = tx.send((id, result));
                });
            }
            _ => {}
        }
    }
}

/// Interactive SoundCloud-style amplitude waveform seek bar with A-B loop overlay.
/// Returns `Some(seek_secs)` when the user clicks or drags on the waveform.
pub fn draw_waveform_scrubber(
    ui: &mut egui::Ui,
    peaks: &[f32],
    pos_secs: f64,
    total_secs: f64,
    ab_loop: AbLoop,
    p: ThemePalette,
) -> Option<f64> {
    let desired = Vec2::new(ui.available_width(), 34.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(6), p.bg_vis);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, p.border_subtle),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(vec2(6.0, 4.0));
    let n = peaks.len().max(1);
    let gap = 1.5_f32;
    let bar_w = ((inner.width() - gap * (n as f32 - 1.0)) / n as f32).max(1.5);
    let progress = if total_secs > 0.0 {
        (pos_secs / total_secs).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let mid_y = inner.center().y;
    let max_half_h = inner.height() * 0.48;

    for (i, &amp) in peaks.iter().enumerate() {
        let frac = (i as f32 + 0.5) / n as f32;
        let x = inner.left() + i as f32 * (bar_w + gap);
        let h = (amp.clamp(0.05, 1.0) * max_half_h).max(1.5);
        let bar_rect = Rect::from_min_max(pos2(x, mid_y - h), pos2(x + bar_w, mid_y + h));
        let col = if frac <= progress {
            p.spectrum_color((0.45 + amp * 0.55).clamp(0.0, 1.0))
        } else {
            p.bg_elevated
        };
        painter.rect_filled(bar_rect, CornerRadius::same(1), col);
    }

    // A-B loop range highlight
    if total_secs > 0.0
        && let Some(a) = ab_loop.point_a
    {
        let xa = inner.left() + inner.width() * (a.as_secs_f64() / total_secs).clamp(0.0, 1.0) as f32;
        painter.line_segment(
            [pos2(xa, rect.top()), pos2(xa, rect.bottom())],
            Stroke::new(2.0_f32, p.accent_secondary),
        );
        if let Some(b) = ab_loop.point_b {
            let xb = inner.left()
                + inner.width() * (b.as_secs_f64() / total_secs).clamp(0.0, 1.0) as f32;
            painter.rect_filled(
                Rect::from_min_max(pos2(xa, rect.top() + 2.0), pos2(xb, rect.bottom() - 2.0)),
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(
                    p.accent_secondary.r(),
                    p.accent_secondary.g(),
                    p.accent_secondary.b(),
                    45,
                ),
            );
            painter.line_segment(
                [pos2(xb, rect.top()), pos2(xb, rect.bottom())],
                Stroke::new(2.0_f32, p.accent_secondary),
            );
        }
    }

    // Playhead cursor line
    let play_x = inner.left() + inner.width() * progress;
    painter.line_segment(
        [pos2(play_x, rect.top() + 2.0), pos2(play_x, rect.bottom() - 2.0)],
        Stroke::new(1.5_f32, p.accent_secondary),
    );

    // Hover timestamp preview + click/drag seek
    let mut seek_secs = None;
    if total_secs > 0.0
        && let Some(pointer) = resp.hover_pos()
    {
        let hover_frac = ((pointer.x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64;
        let hover_secs = hover_frac * total_secs;
        let hx = pointer.x.clamp(inner.left(), inner.right());
        painter.line_segment(
            [pos2(hx, rect.top() + 2.0), pos2(hx, rect.bottom() - 2.0)],
            Stroke::new(1.0_f32, p.text_muted),
        );
        if resp.clicked() || resp.dragged() {
            seek_secs = Some(hover_secs);
        }
        resp.on_hover_text(format!(
            "Seek to {}",
            format_duration(Duration::from_secs_f64(hover_secs))
        ));
    }

    seek_secs
}
