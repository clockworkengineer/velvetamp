use eframe::egui::{self, Button, Color32, RichText, TextEdit};
use velvetamp_core::{Track, TrackTagEdit, format_file_size};

use crate::theme::ThemePalette;
use crate::ui::info_row;

/// Actions emitted by the Track Info Inspector & Inline Tag Editor modal.
#[derive(Default)]
pub struct TrackInspectorAction {
    pub saved_edit: Option<TrackTagEdit>,
    pub scan_replaygain: bool,
    pub fetch_cover_art: bool,
}

/// Track Info Inspector & Inline Tag Editor modal (ISP).
pub fn render_track_inspector_modal(
    ctx: &egui::Context,
    track: Option<&Track>,
    is_open: &mut bool,
    editing_tags: &mut Option<TrackTagEdit>,
    scanning_rg: bool,
    fetching_cover: bool,
    p: ThemePalette,
) -> TrackInspectorAction {
    let Some(track) = track else {
        *is_open = false;
        *editing_tags = None;
        return TrackInspectorAction::default();
    };

    let mut action = TrackInspectorAction::default();

    egui::Window::new("Track Technical Info & Tag Editor")
        .open(is_open)
        .resizable(false)
        .collapsible(false)
        .default_width(440.0)
        .show(ctx, |ui| {
            if let Some(edit) = editing_tags.as_mut() {
                ui.label(
                    RichText::new("Edit Audio File Tags (saved directly to disk via lofty)")
                        .strong()
                        .size(12.0)
                        .color(p.accent_secondary),
                );
                ui.add_space(6.0);

                egui::Grid::new("tag_editor_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        edit_row(ui, "Title", &mut edit.title, p);
                        edit_row(ui, "Artist", &mut edit.artist, p);
                        edit_row(ui, "Album", &mut edit.album, p);
                        edit_row(ui, "Genre", &mut edit.genre, p);
                        edit_row(ui, "Year", &mut edit.year, p);
                        edit_row(ui, "Track #", &mut edit.track_number, p);
                        edit_row(ui, "Comment", &mut edit.comment, p);
                    });

                ui.add_space(10.0);
                let mut cancel = false;
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("Save Tags").strong().color(Color32::WHITE))
                                .fill(p.accent_primary),
                        )
                        .clicked()
                    {
                        action.saved_edit = Some(edit.clone());
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                if cancel || action.saved_edit.is_some() {
                    *editing_tags = None;
                }
            } else {
                egui::Grid::new("track_info_grid")
                    .num_columns(2)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        info_row(ui, "Title", &track.display_title(), p);
                        info_row(ui, "Artist", track.display_artist(), p);
                        info_row(ui, "Album", track.display_album(), p);
                        info_row(ui, "Genre", track.display_genre(), p);
                        if let Some(y) = track.metadata.year {
                            info_row(ui, "Year", &y.to_string(), p);
                        }
                        if let Some(n) = track.metadata.track_number {
                            info_row(ui, "Track #", &n.to_string(), p);
                        }
                        info_row(ui, "Format", track.format.label(), p);
                        info_row(ui, "Duration", &track.formatted_duration(), p);
                        if let Some(br) = track.metadata.bitrate_kbps {
                            info_row(ui, "Bitrate", &format!("{br} kbps"), p);
                        }
                        if let Some(sr) = track.metadata.sample_rate_hz {
                            info_row(
                                ui,
                                "Sample Rate",
                                &format!("{sr} Hz ({:.1} kHz)", sr as f32 / 1000.0),
                                p,
                            );
                        }
                        if let Some(ch) = track.metadata.channels {
                            info_row(ui, "Channels", &ch.to_string(), p);
                        }
                        if let Some(rg_t) = track.metadata.replaygain_track_db {
                            info_row(ui, "ReplayGain (Track)", &format!("{rg_t:+.2} dB"), p);
                        }
                        if let Some(rg_a) = track.metadata.replaygain_album_db {
                            info_row(ui, "ReplayGain (Album)", &format!("{rg_a:+.2} dB"), p);
                        }
                        if let Some(sz) = track.metadata.file_size_bytes {
                            info_row(ui, "File Size", &format_file_size(sz), p);
                        }
                        info_row(
                            ui,
                            "Embedded Art",
                            if track.metadata.has_cover_art {
                                "Yes"
                            } else {
                                "None"
                            },
                            p,
                        );
                        if let Some(comment) = track.metadata.comment.as_deref()
                            && !comment.trim().is_empty()
                        {
                            info_row(ui, "Comment", comment.trim(), p);
                        }
                        info_row(ui, "File Path", &track.path.to_string_lossy(), p);
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("✏ Edit Tags").clicked() {
                        *editing_tags = Some(TrackTagEdit::from_metadata(&track.metadata));
                    }
                    let rg_label = if scanning_rg {
                        "⏳ Scanning ReplayGain..."
                    } else {
                        "📊 Scan ReplayGain"
                    };
                    if ui
                        .add_enabled(!scanning_rg, Button::new(rg_label))
                        .on_hover_text(
                            "Analyze track loudness (ReplayGain 2.0 gated RMS) and write REPLAYGAIN_TRACK_GAIN tag to disk",
                        )
                        .clicked()
                    {
                        action.scan_replaygain = true;
                    }
                    let cover_label = if fetching_cover {
                        "⏳ Fetching Art..."
                    } else {
                        "🖼 Fetch Cover Art"
                    };
                    if ui
                        .add_enabled(!fetching_cover, Button::new(cover_label))
                        .on_hover_text(
                            "Download album cover art from MusicBrainz / Cover Art Archive into the track folder as cover.jpg",
                        )
                        .clicked()
                    {
                        action.fetch_cover_art = true;
                    }
                });
            }
        });

    if !*is_open {
        *editing_tags = None;
    }

    action
}

fn edit_row(ui: &mut egui::Ui, label: &str, value: &mut String, p: ThemePalette) {
    ui.label(RichText::new(label).strong().color(p.text_muted));
    ui.add(TextEdit::singleline(value).desired_width(300.0));
    ui.end_row();
}

/// Pure Keyboard Shortcuts modal (ISP).
pub fn render_shortcuts_modal(ctx: &egui::Context, is_open: &mut bool, p: ThemePalette) {
    if !*is_open {
        return;
    }
    egui::Window::new("VelvetAmp Keyboard Shortcuts")
        .open(is_open)
        .resizable(false)
        .collapsible(false)
        .default_width(350.0)
        .show(ctx, |ui| {
            egui::Grid::new("shortcuts_grid")
                .num_columns(2)
                .spacing([18.0, 5.0])
                .show(ui, |ui| {
                    for (key, desc) in [
                        ("Space", "Play / Pause"),
                        ("Left / Right", "Seek -5s / +5s (Shift: ±15s)"),
                        ("Up / Down", "Volume +5% / -5%"),
                        ("N / P", "Next / Previous Track"),
                        ("M", "Mute / Unmute"),
                        ("S", "Toggle Shuffle"),
                        ("R", "Cycle Repeat (Off / All / One)"),
                        ("A", "Cycle A-B Section Loop"),
                        ("E", "Toggle 10-Band EQ & FX Drawer"),
                        ("Y", "Toggle Synchronized Lyrics Panel"),
                        ("V", "Cycle Visualizer Mode"),
                        ("T", "Cycle Color Theme"),
                        ("C", "Toggle Mini / Full Window"),
                        ("L", "Toggle Persistent Music Library"),
                        ("Backspace / Alt+Left", "Go Back in Library"),
                        ("F", "Focus Search Filter"),
                        ("I", "Inspect / Edit Track Tags"),
                        ("?", "Toggle This Help Window"),
                    ] {
                        ui.label(
                            RichText::new(key)
                                .monospace()
                                .strong()
                                .color(p.accent_secondary),
                        );
                        ui.label(RichText::new(desc).color(p.text_primary));
                        ui.end_row();
                    }
                });
        });
}

pub const BUY_ME_A_COFFEE_URL: &str = "https://buymeacoffee.com/roberttizz1";
pub const REPOSITORY_URL: &str = "https://github.com/clockworkengineer/velvetamp";
pub const CRATES_IO_URL: &str = "https://crates.io/crates/velvetamp";

/// Pure About VelvetAmp dialog with version info, links, and Buy Me a Coffee button.
pub fn render_about_modal(ctx: &egui::Context, is_open: &mut bool, p: ThemePalette) {
    if !*is_open {
        return;
    }
    let mut close_clicked = false;
    egui::Window::new("About VelvetAmp")
        .open(is_open)
        .resizable(false)
        .collapsible(false)
        .default_width(360.0)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("VELVETAMP")
                        .strong()
                        .size(22.0)
                        .color(p.accent_secondary),
                );
                ui.label(
                    RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                        .monospace()
                        .size(12.0)
                        .color(p.text_muted),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "A sleek, native Rust MPEG & audio player with stutter-free buffered playback, 10-band biquad EQ, 512-point FFT visualizer, persistent Music Library, synced .lrc lyrics, and built-in tag editor.",
                    )
                    .size(12.5)
                    .color(p.text_primary),
                );
                ui.add_space(10.0);

                // Prominent Buy Me a Coffee button
                let coffee_btn = Button::new(
                    RichText::new("☕  Buy Me a Coffee")
                        .strong()
                        .size(13.5)
                        .color(Color32::from_rgb(24, 18, 12)),
                )
                .fill(Color32::from_rgb(255, 221, 0))
                .min_size(egui::vec2(200.0, 32.0));
                if ui
                    .add(coffee_btn)
                    .on_hover_text(BUY_ME_A_COFFEE_URL)
                    .clicked()
                {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(BUY_ME_A_COFFEE_URL));
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.hyperlink_to("GitHub", REPOSITORY_URL);
                    ui.label(RichText::new("•").color(p.text_muted));
                    ui.hyperlink_to("crates.io", CRATES_IO_URL);
                    ui.label(RichText::new("•").color(p.text_muted));
                    ui.label(
                        RichText::new("License: MIT OR Apache-2.0")
                            .size(11.5)
                            .color(p.text_muted),
                    );
                });

                ui.add_space(8.0);
                if ui.button("Close").clicked() {
                    close_clicked = true;
                }
            });
        });

    if close_clicked {
        *is_open = false;
    }
}

/// Integrations & Global Hotkeys settings modal (ISP).
pub fn render_integrations_modal(
    ctx: &egui::Context,
    is_open: &mut bool,
    global_hotkeys: &mut bool,
    discord_rpc: &mut bool,
    listenbrainz_token: &mut String,
    p: ThemePalette,
) {
    if !*is_open {
        return;
    }
    egui::Window::new("Integrations & Global Hotkeys")
        .open(is_open)
        .resizable(false)
        .collapsible(false)
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new("GLOBAL BACKGROUND HOTKEYS")
                    .strong()
                    .size(11.0)
                    .color(p.accent_secondary),
            );
            ui.checkbox(
                global_hotkeys,
                "Enable Global Hotkeys (Ctrl+Alt+Space / Left / Right)",
            );
            ui.label(
                RichText::new("Control Play/Pause, Previous, and Next even when minimized to tray.")
                    .size(11.0)
                    .color(p.text_muted),
            );

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            ui.label(
                RichText::new("DISCORD RICH PRESENCE")
                    .strong()
                    .size(11.0)
                    .color(p.accent_secondary),
            );
            ui.checkbox(discord_rpc, "Show Now Playing status in Discord");

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            ui.label(
                RichText::new("LISTENBRAINZ SCROBBLING")
                    .strong()
                    .size(11.0)
                    .color(p.accent_secondary),
            );
            ui.label(
                RichText::new("Paste your ListenBrainz User Token (leave blank to disable):")
                    .size(11.5)
                    .color(p.text_muted),
            );
            ui.add(
                TextEdit::singleline(listenbrainz_token)
                    .password(true)
                    .hint_text("ListenBrainz user token...")
                    .desired_width(340.0),
            );
        });
}
