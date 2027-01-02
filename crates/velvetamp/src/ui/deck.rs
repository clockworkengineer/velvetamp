use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Layout, Rect, RichText, Sense, Slider, Stroke,
    TextEdit, pos2, vec2,
};
use velvetamp_core::{PlaybackState, PlayerCommand, PlayerSnapshot, RepeatMode, format_duration};

use crate::app::VelvetAmpApp;
use crate::theme::{THEME_SPECS, ThemePalette};
use crate::ui::waveform::draw_waveform_scrubber;
use crate::ui::{badge, card_frame, channel_label, draw_cover_art, toggle_fill};
use crate::visualizer::draw_visualizer;

impl VelvetAmpApp {
    pub(crate) fn render_now_playing_deck(
        &mut self,
        ui: &mut egui::Ui,
        snap: &PlayerSnapshot,
        p: ThemePalette,
    ) {
        card_frame(p, 14).show(ui, |ui| {
                // Header row: Brand + stream badges + utility buttons
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("VELVETAMP")
                            .strong()
                            .size(14.5)
                            .color(p.accent_secondary),
                    );

                    if snap.active_stream_name.is_some() {
                        badge(ui, "LIVE RADIO", Color32::from_rgb(200, 45, 65));
                    } else if let Some(track) = self.controller.playlist().current_track() {
                        badge(ui, track.format.label(), p.accent_primary);
                        if let Some(br) = track.metadata.bitrate_kbps {
                            badge(ui, &format!("{br} kbps"), p.bg_elevated);
                        }
                        if let Some(sr) = track.metadata.sample_rate_hz {
                            badge(ui, &format!("{:.1} kHz", sr as f32 / 1000.0), p.bg_elevated);
                        }
                        if let Some(ch) = track.metadata.channels {
                            badge(ui, channel_label(ch), p.bg_elevated);
                        }
                    } else {
                        ui.label(RichText::new("MPEG / AUDIO").size(10.5).color(p.text_muted));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new("ℹ").min_size(vec2(24.0, 24.0)))
                            .on_hover_text("About VelvetAmp & Support")
                            .clicked()
                        {
                            self.show_about_modal = !self.show_about_modal;
                        }

                        if ui
                            .add(Button::new("⚙").min_size(vec2(24.0, 24.0)))
                            .on_hover_text("Integrations (Discord, ListenBrainz) & Global Hotkeys")
                            .clicked()
                        {
                            self.show_integrations_modal = !self.show_integrations_modal;
                        }

                        if ui
                            .add(Button::new("?").min_size(vec2(24.0, 24.0)))
                            .on_hover_text("Keyboard Shortcuts (?)")
                            .clicked()
                        {
                            self.show_shortcuts_modal = !self.show_shortcuts_modal;
                        }

                        let mini_fill = toggle_fill(self.window.compact_mode, p);
                        let mini_label = if self.window.compact_mode { "Full" } else { "Mini" };
                        if ui
                            .add(
                                Button::new(mini_label)
                                    .fill(mini_fill)
                                    .min_size(vec2(40.0, 24.0)),
                            )
                            .on_hover_text("Toggle Fixed-Size Mini Window / Full Window (C)")
                            .clicked()
                        {
                            self.window.toggle_compact();
                        }

                        // Bookmarks & Resume menu button (for podcasts / audiobooks / long mixes)
                        if snap.active_stream_name.is_none()
                            && let Some(track_path) = self
                                .controller
                                .playlist()
                                .current_track()
                                .map(|t| t.path.clone())
                        {
                            let bm_count = self.library_ui.library.bookmarks_for(&track_path).len();
                            let bm_label = if bm_count > 0 {
                                format!("🔖 {bm_count}")
                            } else {
                                "🔖".to_string()
                            };
                            ui.menu_button(
                                RichText::new(bm_label).color(if bm_count > 0 {
                                    p.accent_secondary
                                } else {
                                    p.text_primary
                                }),
                                |ui| {
                                    ui.label(RichText::new("Bookmarks & Resume").strong());
                                    ui.separator();
                                    if let Some(resume_pos) =
                                        self.library_ui.library.resume_position(&track_path)
                                    {
                                        if ui
                                            .button(format!(
                                                "▶ Resume at {}",
                                                format_duration(resume_pos)
                                            ))
                                            .clicked()
                                        {
                                            let _ = self
                                                .controller
                                                .execute(PlayerCommand::Seek(resume_pos));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                    }

                                    ui.horizontal(|ui| {
                                        ui.add(
                                            TextEdit::singleline(&mut self.bookmark_label)
                                                .hint_text("Bookmark label...")
                                                .desired_width(130.0),
                                        );
                                        if ui
                                            .button(format!(
                                                "+ {}",
                                                format_duration(snap.position)
                                            ))
                                            .clicked()
                                        {
                                            let label = if self.bookmark_label.trim().is_empty() {
                                                format!(
                                                    "Bookmark @ {}",
                                                    format_duration(snap.position)
                                                )
                                            } else {
                                                self.bookmark_label.trim().to_string()
                                            };
                                            if let Some(t) =
                                                self.controller.playlist().current_track()
                                            {
                                                self.library_ui.library.upsert_track(t);
                                            }
                                            self.library_ui.library.add_bookmark(
                                                &track_path,
                                                snap.position,
                                                label,
                                            );
                                            self.save_library_async();
                                            self.bookmark_label.clear();
                                        }
                                    });

                                    let bookmarks: Vec<(usize, String, Duration)> = self
                                        .library_ui
                                        .library
                                        .bookmarks_for(&track_path)
                                        .iter()
                                        .enumerate()
                                        .map(|(i, b)| {
                                            (i, b.label.clone(), Duration::from_millis(b.position_ms))
                                        })
                                        .collect();

                                    if bookmarks.is_empty() {
                                        ui.label(
                                            RichText::new("No bookmarks saved for this track.")
                                                .size(11.5)
                                                .color(p.text_muted),
                                        );
                                    } else {
                                        ui.separator();
                                        let mut remove_idx = None;
                                        for (idx, label, pos) in bookmarks {
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .button(format!(
                                                        "{}  {}",
                                                        format_duration(pos),
                                                        label
                                                    ))
                                                    .clicked()
                                                {
                                                    let _ = self
                                                        .controller
                                                        .execute(PlayerCommand::Seek(pos));
                                                    ui.close_menu();
                                                }
                                                if ui.small_button("✕").clicked() {
                                                    remove_idx = Some(idx);
                                                }
                                            });
                                        }
                                        if let Some(idx) = remove_idx {
                                            self.library_ui
                                                .library
                                                .remove_bookmark(&track_path, idx);
                                            self.save_library_async();
                                        }
                                    }
                                },
                            );
                        }

                        // Sleep timer menu button
                        let sleep_label = if let Some(rem) = snap.sleep_remaining {
                            format!("💤 {}", format_duration(rem))
                        } else {
                            "💤".to_string()
                        };
                        ui.menu_button(
                            RichText::new(sleep_label).color(if snap.sleep_remaining.is_some() {
                                p.accent_secondary
                            } else {
                                p.text_primary
                            }),
                            |ui| {
                                ui.label(RichText::new("Sleep Timer").strong());
                                ui.separator();
                                for mins in [15_u64, 30, 45, 60, 90] {
                                    if ui.button(format!("{mins} minutes")).clicked() {
                                        let _ = self.controller.execute(
                                            PlayerCommand::SetSleepTimer(Some(Duration::from_secs(
                                                mins * 60,
                                            ))),
                                        );
                                        ui.close_menu();
                                    }
                                }
                                if snap.sleep_remaining.is_some() {
                                    ui.separator();
                                    if ui.button("Cancel Timer").clicked() {
                                        let _ = self
                                            .controller
                                            .execute(PlayerCommand::SetSleepTimer(None));
                                        ui.close_menu();
                                    }
                                }
                            },
                        );

                        // Theme menu button
                        ui.menu_button("🎨", |ui| {
                            ui.label(RichText::new("Theme").strong());
                            ui.separator();
                            for spec in THEME_SPECS {
                                if ui
                                    .selectable_label(self.theme_id == spec.id, spec.label)
                                    .clicked()
                                {
                                    self.theme_id = spec.id;
                                    ui.close_menu();
                                }
                            }
                        });

                        let lyrics_fill = toggle_fill(self.show_lyrics, p);
                        if ui
                            .add(
                                Button::new(RichText::new("🎤").color(if self.show_lyrics {
                                    Color32::WHITE
                                } else {
                                    p.text_primary
                                }))
                                .fill(lyrics_fill)
                                .min_size(vec2(28.0, 24.0)),
                            )
                            .on_hover_text("Toggle Synchronized Lyrics Panel (Y)")
                            .clicked()
                        {
                            self.show_lyrics = !self.show_lyrics;
                        }

                        let eq_active = self.show_eq_drawer
                            || (snap.dsp.eq.enabled && !snap.dsp.eq.is_flat());
                        let eq_fill = toggle_fill(self.show_eq_drawer, p);
                        if ui
                            .add(
                                Button::new(RichText::new("EQ").strong().color(if eq_active {
                                    Color32::WHITE
                                } else {
                                    p.text_muted
                                }))
                                .fill(eq_fill)
                                .min_size(vec2(36.0, 24.0)),
                            )
                            .on_hover_text("Toggle 10-Band Graphic Equalizer & FX (E)")
                            .clicked()
                        {
                            self.show_eq_drawer = !self.show_eq_drawer;
                        }

                        let (status_text, status_color) = match snap.state {
                            PlaybackState::Playing => ("● PLAY", p.accent_secondary),
                            PlaybackState::Paused => ("❚❚ PAUSE", p.accent_primary),
                            PlaybackState::Stopped => ("■ STOP", p.text_muted),
                        };
                        ui.label(
                            RichText::new(status_text)
                                .monospace()
                                .strong()
                                .size(10.5)
                                .color(status_color),
                        );
                    });
                });

                ui.add_space(10.0);

                // Main deck: Album Art + Track Metadata (left) + FFT/Scope Visualizer (right)
                ui.columns(2, |cols| {
                    cols[0].horizontal(|ui| {
                        draw_cover_art(ui, self.cover_cache.texture(), snap.state, p);
                        ui.add_space(10.0);

                        ui.vertical(|ui| {
                            if let Some(stream_name) = &snap.active_stream_name {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("📻  {stream_name}"))
                                            .strong()
                                            .size(18.0)
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("Internet Radio  •  Live Audio Stream")
                                        .size(12.5)
                                        .color(p.accent_secondary),
                                );
                            } else if let Some(track) = self.controller.playlist().current_track() {
                                let title_resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(track.display_title())
                                            .strong()
                                            .size(18.0)
                                            .color(p.text_primary),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                if title_resp
                                    .on_hover_text("Click to inspect track info (I)")
                                    .clicked()
                                {
                                    self.inspector_track_idx = snap.current_index;
                                }

                                ui.add_space(2.0);
                                let year_suffix = track
                                    .metadata
                                    .year
                                    .map(|y| format!(" ({y})"))
                                    .unwrap_or_default();
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}  •  {}{year_suffix}",
                                            track.display_artist(),
                                            track.display_album()
                                        ))
                                        .size(12.5)
                                        .color(p.text_muted),
                                    )
                                    .truncate(),
                                );
                            } else {
                                ui.label(
                                    RichText::new("No Track Loaded")
                                        .strong()
                                        .size(18.0)
                                        .color(p.text_muted),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("Drop MP3, FLAC, WAV, OGG, M4A, or M3U here")
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                            }

                            ui.add_space(8.0);

                            let elapsed = self
                                .seeking_secs
                                .map(Duration::from_secs_f64)
                                .unwrap_or(snap.position);
                            let total_str = snap
                                .duration
                                .map(format_duration)
                                .unwrap_or_else(|| "--:--".to_string());
                            let time_str = if self.show_remaining_time
                                && let Some(dur) = snap.duration
                            {
                                let rem = dur.saturating_sub(elapsed);
                                format!("-{} / {total_str}", format_duration(rem))
                            } else {
                                format!("{} / {total_str}", format_duration(elapsed))
                            };

                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(time_str)
                                            .monospace()
                                            .strong()
                                            .size(17.0)
                                            .color(p.accent_secondary),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text("Click to toggle elapsed / remaining time")
                                .clicked()
                            {
                                self.show_remaining_time = !self.show_remaining_time;
                            }
                        });
                    });

                    cols[1].vertical(|ui| {
                        if draw_visualizer(ui, &snap.levels, self.visualizer_mode, p) {
                            self.visualizer_mode = self.visualizer_mode.cycle();
                        }
                    });
                });

                ui.add_space(8.0);

                // Seek scrubber: interactive SoundCloud-style waveform when ready, standard slider otherwise
                let total_secs = snap
                    .duration
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0)
                    .max(0.0);
                let mut pos_secs = self
                    .seeking_secs
                    .unwrap_or(snap.position.as_secs_f64())
                    .clamp(0.0, total_secs.max(1.0));

                if snap.active_stream_name.is_none()
                    && total_secs > 0.0
                    && let Some(peaks) = self.waveform_cache.peaks()
                {
                    if let Some(seek_to) =
                        draw_waveform_scrubber(ui, peaks, pos_secs, total_secs, snap.ab_loop, p)
                    {
                        self.seeking_secs = None;
                        let _ = self
                            .controller
                            .execute(PlayerCommand::Seek(Duration::from_secs_f64(seek_to)));
                    }
                } else {
                    let slider_rect = ui
                        .scope(|ui| {
                            ui.spacing_mut().slider_width = ui.available_width();
                            let slider = Slider::new(&mut pos_secs, 0.0..=total_secs.max(1.0))
                                .show_value(false)
                                .trailing_fill(true);
                            let resp = ui.add_enabled(total_secs > 0.0, slider);
                            if resp.dragged() {
                                self.seeking_secs = Some(pos_secs);
                            }
                            if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                                self.seeking_secs = None;
                                let _ = self.controller.execute(PlayerCommand::Seek(
                                    Duration::from_secs_f64(pos_secs),
                                ));
                            }
                            resp.rect
                        })
                        .inner;

                    if total_secs > 0.0
                        && let Some(a) = snap.ab_loop.point_a
                    {
                        let painter = ui.painter();
                        let frac_a = (a.as_secs_f64() / total_secs).clamp(0.0, 1.0) as f32;
                        let x_a = slider_rect.left() + slider_rect.width() * frac_a;
                        painter.line_segment(
                            [
                                pos2(x_a, slider_rect.top()),
                                pos2(x_a, slider_rect.bottom()),
                            ],
                            Stroke::new(2.0_f32, p.accent_secondary),
                        );
                        if let Some(b) = snap.ab_loop.point_b {
                            let frac_b = (b.as_secs_f64() / total_secs).clamp(0.0, 1.0) as f32;
                            let x_b = slider_rect.left() + slider_rect.width() * frac_b;
                            let range_rect = Rect::from_min_max(
                                pos2(x_a, slider_rect.top() + 3.0),
                                pos2(x_b, slider_rect.bottom() - 3.0),
                            );
                            painter.rect_filled(
                                range_rect,
                                CornerRadius::same(2),
                                Color32::from_rgba_unmultiplied(
                                    p.accent_secondary.r(),
                                    p.accent_secondary.g(),
                                    p.accent_secondary.b(),
                                    55,
                                ),
                            );
                            painter.line_segment(
                                [
                                    pos2(x_b, slider_rect.top()),
                                    pos2(x_b, slider_rect.bottom()),
                                ],
                                Stroke::new(2.0_f32, p.accent_secondary),
                            );
                        }
                    }
                }

                ui.add_space(8.0);

                // Transport controls + A-B loop + speed + volume
                ui.horizontal(|ui| {
                    if ui
                        .add(Button::new("⏮").min_size(vec2(34.0, 32.0)))
                        .on_hover_text("Previous (P)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::Previous);
                    }

                    let play_label = if snap.state == PlaybackState::Playing {
                        "⏸  Pause"
                    } else {
                        "▶  Play"
                    };
                    let play_btn =
                        Button::new(RichText::new(play_label).strong().color(Color32::WHITE))
                            .fill(p.accent_primary)
                            .min_size(vec2(92.0, 32.0));
                    if ui
                        .add(play_btn)
                        .on_hover_text("Play / Pause (Space)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::TogglePlayPause);
                    }

                    if ui
                        .add(Button::new("⏹").min_size(vec2(34.0, 32.0)))
                        .on_hover_text("Stop")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::Stop);
                    }

                    if ui
                        .add(Button::new("⏭").min_size(vec2(34.0, 32.0)))
                        .on_hover_text("Next (N)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::Next);
                    }

                    ui.separator();

                    let shuffle_fill = toggle_fill(snap.shuffle, p);
                    if ui
                        .add(Button::new("🔀").fill(shuffle_fill).min_size(vec2(34.0, 30.0)))
                        .on_hover_text("Toggle Shuffle (S)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::ToggleShuffle);
                    }

                    let repeat_fill = toggle_fill(snap.repeat != RepeatMode::Off, p);
                    if ui
                        .add(
                            Button::new(format!("🔁 {}", snap.repeat.label()))
                                .fill(repeat_fill)
                                .min_size(vec2(64.0, 30.0)),
                        )
                        .on_hover_text("Cycle Repeat Mode (R)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::CycleRepeat);
                    }

                    let (ab_label, ab_fill) = match (snap.ab_loop.point_a, snap.ab_loop.point_b) {
                        (None, _) => ("A-B".to_string(), p.bg_elevated),
                        (Some(a), None) => (format!("A {}", format_duration(a)), p.accent_low),
                        (Some(_), Some(_)) => ("A↔B".to_string(), p.accent_primary),
                    };
                    if ui
                        .add(Button::new(ab_label).fill(ab_fill).min_size(vec2(48.0, 30.0)))
                        .on_hover_text("Set / Cycle A-B Section Loop (A)")
                        .clicked()
                    {
                        let _ = self.controller.execute(PlayerCommand::CycleAbLoop);
                    }

                    let speed_str = format!("{:.2}x", snap.dsp.speed);
                    let speed_fill = toggle_fill((snap.dsp.speed - 1.0).abs() > 0.01, p);
                    if ui
                        .add(Button::new(speed_str).fill(speed_fill).min_size(vec2(46.0, 30.0)))
                        .on_hover_text("Click to reset speed to 1.0x (open EQ for fine control)")
                        .clicked()
                    {
                        if (snap.dsp.speed - 1.0).abs() > 0.01 {
                            let _ = self.controller.execute(PlayerCommand::SetSpeed(1.0));
                        } else {
                            self.show_eq_drawer = true;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut vol_pct = (snap.volume * 100.0).round();
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = 90.0;
                            let resp = ui.add(
                                Slider::new(&mut vol_pct, 0.0..=100.0)
                                    .suffix("%")
                                    .trailing_fill(true),
                            );
                            if resp.changed() {
                                let _ = self
                                    .controller
                                    .execute(PlayerCommand::SetVolume(vol_pct / 100.0));
                            }
                        });

                        let mute_icon = if snap.muted || snap.volume == 0.0 {
                            "🔇"
                        } else {
                            "🔊"
                        };
                        if ui
                            .add(Button::new(mute_icon).min_size(vec2(30.0, 28.0)))
                            .on_hover_text("Toggle Mute (M)")
                            .clicked()
                        {
                            let _ = self.controller.execute(PlayerCommand::ToggleMute);
                        }
                    });
                });
            });
    }
}
