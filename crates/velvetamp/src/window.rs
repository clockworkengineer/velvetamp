use eframe::egui::{self, ViewportBuilder, ViewportCommand, vec2};
use velvetamp_core::{PlaybackState, SessionState, Track};

pub const DEFAULT_FULL_WINDOW_SIZE: [f32; 2] = [860.0, 680.0];
pub const MIN_FULL_WINDOW_SIZE: [f32; 2] = [640.0, 320.0];
pub const MINI_WINDOW_WIDTH: f32 = 680.0;
pub const MINI_WINDOW_HEIGHT: f32 = 272.0;
pub const MINI_WINDOW_EQ_HEIGHT: f32 = 468.0;

pub fn mini_window_size(eq_open: bool) -> [f32; 2] {
    [
        MINI_WINDOW_WIDTH,
        if eq_open {
            MINI_WINDOW_EQ_HEIGHT
        } else {
            MINI_WINDOW_HEIGHT
        },
    ]
}

pub fn is_valid_window_pos([x, y]: [f32; 2]) -> bool {
    x.is_finite() && y.is_finite() && x > -4000.0 && y > -4000.0
}

/// Manages window size, position, maximized state, fixed-size Mini mode, and OS title (SRP).
pub struct WindowManager {
    pub compact_mode: bool,
    pub saved_full_size: [f32; 2],
    pub saved_pos: Option<[f32; 2]>,
    pub saved_full_maximized: bool,
    applied_mode: Option<(bool, bool)>,
    last_title: String,
}

impl WindowManager {
    pub fn from_session(session: &SessionState) -> Self {
        let saved_full_size = session
            .window_size
            .map(|[w, h]| {
                [
                    w.max(MIN_FULL_WINDOW_SIZE[0]),
                    h.max(MIN_FULL_WINDOW_SIZE[1]),
                ]
            })
            .unwrap_or(DEFAULT_FULL_WINDOW_SIZE);

        Self {
            compact_mode: session.compact_mode,
            saved_full_size,
            saved_pos: session.window_pos,
            saved_full_maximized: session.window_maximized,
            applied_mode: Some((session.compact_mode, session.show_eq_drawer)),
            last_title: String::from("VelvetAmp"),
        }
    }

    /// Configures the initial OS viewport from persisted `SessionState`.
    pub fn build_startup_viewport(session: &SessionState) -> ViewportBuilder {
        let mut viewport = ViewportBuilder::default()
            .with_title("VelvetAmp")
            .with_drag_and_drop(true);

        if let Some(pos) = session.window_pos
            && is_valid_window_pos(pos)
        {
            viewport = viewport.with_position(pos);
        }

        if session.compact_mode {
            let mini = mini_window_size(session.show_eq_drawer);
            viewport
                .with_inner_size(mini)
                .with_min_inner_size(mini)
                .with_max_inner_size(mini)
                .with_resizable(false)
        } else {
            let size = session
                .window_size
                .map(|[w, h]| {
                    [
                        w.max(MIN_FULL_WINDOW_SIZE[0]),
                        h.max(MIN_FULL_WINDOW_SIZE[1]),
                    ]
                })
                .unwrap_or(DEFAULT_FULL_WINDOW_SIZE);
            viewport
                .with_inner_size(size)
                .with_min_inner_size(MIN_FULL_WINDOW_SIZE)
                .with_resizable(true)
                .with_maximized(session.window_maximized)
        }
    }

    pub fn toggle_compact(&mut self) {
        self.compact_mode = !self.compact_mode;
    }

    pub fn track_geometry(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            let vp = i.viewport();
            if vp.minimized == Some(true) {
                return;
            }
            if let Some(outer) = vp.outer_rect {
                let pos = [outer.min.x, outer.min.y];
                if is_valid_window_pos(pos) {
                    self.saved_pos = Some(pos);
                }
            }
            if !self.compact_mode {
                let maximized = vp.maximized.unwrap_or(false);
                self.saved_full_maximized = maximized;
                if !maximized
                    && let Some(inner) = vp.inner_rect
                {
                    let w = inner.width();
                    let h = inner.height();
                    if w >= MIN_FULL_WINDOW_SIZE[0] && h >= MIN_FULL_WINDOW_SIZE[1] {
                        self.saved_full_size = [w, h];
                    }
                }
            }
        });
    }

    pub fn sync_viewport_mode(&mut self, ctx: &egui::Context, eq_open: bool) {
        let desired = (self.compact_mode, eq_open);
        if self.applied_mode == Some(desired) {
            return;
        }
        let was_compact = self.applied_mode.is_some_and(|(c, _)| c);
        self.applied_mode = Some(desired);

        if self.compact_mode {
            let mini = mini_window_size(eq_open);
            let mini_vec = vec2(mini[0], mini[1]);
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::Resizable(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(mini_vec));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(mini_vec));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(mini_vec));
        } else if was_compact {
            ctx.send_viewport_cmd(ViewportCommand::Resizable(true));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(
                MIN_FULL_WINDOW_SIZE[0],
                MIN_FULL_WINDOW_SIZE[1],
            )));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(vec2(10_000.0, 10_000.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                self.saved_full_size[0],
                self.saved_full_size[1],
            )));
            if self.saved_full_maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
        }
    }

    pub fn update_title(&mut self, ctx: &egui::Context, track: Option<&Track>, state: PlaybackState) {
        let desired = if let Some(track) = track {
            let prefix = match state {
                PlaybackState::Playing => "▶ ",
                PlaybackState::Paused => "❚❚ ",
                PlaybackState::Stopped => "",
            };
            format!(
                "{prefix}{} — {}  |  VelvetAmp",
                track.display_title(),
                track.display_artist()
            )
        } else {
            "VelvetAmp".to_string()
        };

        if desired != self.last_title {
            self.last_title = desired.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(desired));
        }
    }
}
