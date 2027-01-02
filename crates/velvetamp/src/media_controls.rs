use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use velvetamp_core::{PlaybackState, PlayerCommand, Track, TrackId};

/// Fault-tolerant wrapper around OS media keys & system Now Playing overlays
/// (Windows SMTC, macOS Now Playing, Linux MPRIS via `souvlaki`).
pub struct OsMediaControls {
    #[cfg(not(target_os = "android"))]
    controls: Option<souvlaki::MediaControls>,
    rx: Receiver<PlayerCommand>,
    last_track_id: Option<TrackId>,
    last_state: Option<PlaybackState>,
}

impl OsMediaControls {
    #[cfg(not(target_os = "android"))]
    pub fn new(cc: Option<&eframe::CreationContext<'_>>) -> Self {
        use std::ffi::c_void;

        use souvlaki::{MediaControlEvent, MediaControls, PlatformConfig, SeekDirection};

        let (tx, rx) = mpsc::channel();

        #[cfg(target_os = "windows")]
        let hwnd: Option<*mut c_void> = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            cc.and_then(|c| {
                c.window_handle().ok().and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(win) => Some(win.hwnd.get() as *mut c_void),
                    _ => None,
                })
            })
        };
        #[cfg(not(target_os = "windows"))]
        let hwnd: Option<*mut c_void> = {
            let _ = cc;
            None
        };

        let config = PlatformConfig {
            dbus_name: "velvetamp",
            display_name: "VelvetAmp",
            hwnd,
        };

        let controls = MediaControls::new(config).ok().and_then(|mut ctrl| {
            let attached = ctrl.attach(move |event: MediaControlEvent| {
                let cmd = match event {
                    MediaControlEvent::Play => Some(PlayerCommand::Play),
                    MediaControlEvent::Pause => Some(PlayerCommand::Pause),
                    MediaControlEvent::Toggle => Some(PlayerCommand::TogglePlayPause),
                    MediaControlEvent::Next => Some(PlayerCommand::Next),
                    MediaControlEvent::Previous => Some(PlayerCommand::Previous),
                    MediaControlEvent::Stop => Some(PlayerCommand::Stop),
                    MediaControlEvent::SetPosition(pos) => Some(PlayerCommand::Seek(pos.0)),
                    MediaControlEvent::SeekBy(dir, dur) => {
                        let secs = dur.as_secs() as i64;
                        let delta = match dir {
                            SeekDirection::Forward => secs,
                            SeekDirection::Backward => -secs,
                        };
                        Some(PlayerCommand::SeekRelativeSecs(delta))
                    }
                    _ => None,
                };
                if let Some(c) = cmd {
                    let _ = tx.send(c);
                }
            });
            attached.ok().map(|()| ctrl)
        });

        Self {
            controls,
            rx,
            last_track_id: None,
            last_state: None,
        }
    }

    #[cfg(target_os = "android")]
    pub fn new(_cc: Option<&eframe::CreationContext<'_>>) -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            rx,
            last_track_id: None,
            last_state: None,
        }
    }

    /// Drains any hardware media-key commands received since the last UI frame.
    pub fn poll_commands(&self) -> Vec<PlayerCommand> {
        let mut cmds = Vec::new();
        while let Ok(cmd) = self.rx.try_recv() {
            cmds.push(cmd);
        }
        cmds
    }

    /// Synchronizes current track metadata and playback state with the OS media overlay.
    pub fn sync(&mut self, track: Option<&Track>, state: PlaybackState, position: Duration) {
        #[cfg(not(target_os = "android"))]
        if let Some(ctrl) = &mut self.controls {
            let track_id = track.map(|t| t.id);
            if track_id != self.last_track_id {
                self.last_track_id = track_id;
                if let Some(t) = track {
                    let title = t.display_title();
                    let meta = souvlaki::MediaMetadata {
                        title: Some(&title),
                        artist: Some(t.display_artist()),
                        album: Some(t.display_album()),
                        duration: t.metadata.duration,
                        cover_url: None,
                    };
                    let _ = ctrl.set_metadata(meta);
                } else {
                    let _ = ctrl.set_metadata(souvlaki::MediaMetadata::default());
                }
            }

            if self.last_state != Some(state) {
                self.last_state = Some(state);
                let playback = match state {
                    PlaybackState::Playing => souvlaki::MediaPlayback::Playing {
                        progress: Some(souvlaki::MediaPosition(position)),
                    },
                    PlaybackState::Paused => souvlaki::MediaPlayback::Paused {
                        progress: Some(souvlaki::MediaPosition(position)),
                    },
                    PlaybackState::Stopped => souvlaki::MediaPlayback::Stopped,
                };
                let _ = ctrl.set_playback(playback);
            }
        }
        #[cfg(target_os = "android")]
        {
            let _ = (track, state, position);
            let _ = (&self.last_track_id, &self.last_state);
        }
    }
}
