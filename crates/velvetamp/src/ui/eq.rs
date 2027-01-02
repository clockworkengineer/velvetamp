use eframe::egui::{self, Align, ComboBox, Layout, RichText, Slider};
use velvetamp_core::{
    DspSettings, EQ_BAND_LABELS, EQ_MAX_DB, EQ_MIN_DB, EqPreset, PlayerCommand, ReplayGainMode,
};

use crate::theme::ThemePalette;
use crate::ui::card_frame;

/// Actions emitted by the EQ & DSP drawer.
#[derive(Default)]
pub struct EqDrawerAction {
    pub commands: Vec<PlayerCommand>,
    /// `Some(None)` = OS default device, `Some(Some(name))` = named device.
    pub select_device: Option<Option<String>>,
    pub refresh_devices: bool,
}

/// Pure EQ & DSP drawer renderer taking only the narrow DSP slice it needs (ISP).
pub fn render_eq_drawer(
    ui: &mut egui::Ui,
    dsp: &DspSettings,
    output_devices: &[String],
    selected_device: Option<&str>,
    show_eq_drawer: &mut bool,
    p: ThemePalette,
) -> EqDrawerAction {
    let mut action = EqDrawerAction::default();
    let commands = &mut action.commands;

    card_frame(p, 12).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("10-BAND GRAPHIC EQUALIZER & DSP")
                    .strong()
                    .size(12.0)
                    .color(p.accent_secondary),
            );
            ui.add_space(8.0);

            let mut eq_enabled = dsp.eq.enabled;
            if ui.checkbox(&mut eq_enabled, "Enable EQ").changed() {
                commands.push(PlayerCommand::SetEqEnabled(eq_enabled));
            }

            ui.add_space(8.0);

            ComboBox::from_id_salt("velvetamp_eq_preset")
                .selected_text(dsp.eq.preset.label())
                .width(120.0)
                .show_ui(ui, |ui| {
                    for &preset in EqPreset::ALL_BUILTINS {
                        if ui
                            .selectable_label(dsp.eq.preset == preset, preset.label())
                            .clicked()
                        {
                            commands.push(PlayerCommand::ApplyEqPreset(preset));
                        }
                    }
                });

            if ui.small_button("Reset Flat").clicked() {
                commands.push(PlayerCommand::ApplyEqPreset(EqPreset::Flat));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("✕").clicked() {
                    *show_eq_drawer = false;
                }
            });
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 82.0;

            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(format!("{:+.0}", dsp.eq.preamp_db))
                        .monospace()
                        .size(10.0)
                        .color(p.accent_secondary),
                );
                let mut preamp = dsp.eq.preamp_db;
                if ui
                    .add_enabled(
                        dsp.eq.enabled,
                        Slider::new(&mut preamp, EQ_MIN_DB..=EQ_MAX_DB)
                            .vertical()
                            .show_value(false),
                    )
                    .changed()
                {
                    commands.push(PlayerCommand::SetEqPreamp(preamp));
                }
                ui.label(
                    RichText::new("PRE")
                        .monospace()
                        .strong()
                        .size(10.0)
                        .color(p.accent_secondary),
                );
            });

            ui.separator();

            for (i, &label) in EQ_BAND_LABELS.iter().enumerate() {
                ui.vertical_centered(|ui| {
                    let val = dsp.eq.bands_db[i];
                    ui.label(
                        RichText::new(format!("{val:+.0}"))
                            .monospace()
                            .size(10.0)
                            .color(if val.abs() > 0.2 {
                                p.accent_primary
                            } else {
                                p.text_muted
                            }),
                    );
                    let mut gain = val;
                    if ui
                        .add_enabled(
                            dsp.eq.enabled,
                            Slider::new(&mut gain, EQ_MIN_DB..=EQ_MAX_DB)
                                .vertical()
                                .show_value(false),
                        )
                        .changed()
                    {
                        commands.push(PlayerCommand::SetEqBand {
                            band: i,
                            gain_db: gain,
                        });
                    }
                    ui.label(
                        RichText::new(label)
                            .monospace()
                            .size(10.0)
                            .color(p.text_muted),
                    );
                });
            }

            ui.separator();

            ui.vertical(|ui| {
                ui.label(
                    RichText::new("STEREO BALANCE")
                        .strong()
                        .size(10.5)
                        .color(p.text_muted),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("L").monospace().size(10.5).color(p.text_muted));
                    let mut bal = dsp.balance;
                    ui.scope(|ui| {
                        ui.spacing_mut().slider_width = 96.0;
                        if ui
                            .add(Slider::new(&mut bal, -1.0..=1.0).show_value(false))
                            .changed()
                        {
                            commands.push(PlayerCommand::SetBalance(bal));
                        }
                    });
                    ui.label(RichText::new("R").monospace().size(10.5).color(p.text_muted));
                    if ui
                        .small_button("C")
                        .on_hover_text("Center balance")
                        .clicked()
                    {
                        commands.push(PlayerCommand::SetBalance(0.0));
                    }
                });

                ui.add_space(6.0);

                ui.label(
                    RichText::new(format!("PLAYBACK SPEED ({:.2}x)", dsp.speed))
                        .strong()
                        .size(10.5)
                        .color(p.text_muted),
                );
                let mut speed = dsp.speed;
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = 136.0;
                    if ui
                        .add(
                            Slider::new(&mut speed, 0.5..=2.0)
                                .step_by(0.05)
                                .show_value(false),
                        )
                        .changed()
                    {
                        commands.push(PlayerCommand::SetSpeed(speed));
                    }
                });
                ui.horizontal(|ui| {
                    for preset_spd in [0.75_f32, 1.0, 1.25, 1.5] {
                        if ui.small_button(format!("{preset_spd}x")).clicked() {
                            commands.push(PlayerCommand::SetSpeed(preset_spd));
                        }
                    }
                });
            });
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Playback FX row: ReplayGain + Gapless + Crossfade
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("REPLAYGAIN")
                    .strong()
                    .size(10.5)
                    .color(p.text_muted),
            );
            for &mode in ReplayGainMode::ALL {
                if ui
                    .selectable_label(dsp.replaygain == mode, mode.label())
                    .clicked()
                {
                    commands.push(PlayerCommand::SetReplayGain(mode));
                }
            }

            ui.separator();

            let mut gapless = dsp.gapless;
            if ui
                .checkbox(&mut gapless, "Gapless")
                .on_hover_text("Seamless transitions between consecutive tracks")
                .changed()
            {
                commands.push(PlayerCommand::SetGapless(gapless));
            }

            ui.separator();

            ui.label(
                RichText::new(format!("CROSSFADE ({:.1}s)", dsp.crossfade_secs))
                    .strong()
                    .size(10.5)
                    .color(p.text_muted),
            );
            let mut cf = dsp.crossfade_secs;
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = 96.0;
                if ui
                    .add(
                        Slider::new(&mut cf, 0.0..=10.0)
                            .step_by(0.5)
                            .show_value(false),
                    )
                    .changed()
                {
                    commands.push(PlayerCommand::SetCrossfadeSecs(cf));
                }
            });

            ui.separator();

            ui.label(
                RichText::new(format!("WIDTH ({:.0}%)", dsp.stereo_width * 100.0))
                    .strong()
                    .size(10.5)
                    .color(p.text_muted),
            );
            let mut width = dsp.stereo_width;
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = 80.0;
                if ui
                    .add(
                        Slider::new(&mut width, 0.0..=2.0)
                            .step_by(0.05)
                            .show_value(false),
                    )
                    .changed()
                {
                    commands.push(PlayerCommand::SetStereoWidth(width));
                }
            });

            let mut crossfeed = dsp.crossfeed;
            if ui
                .checkbox(&mut crossfeed, "🎧 Crossfeed")
                .on_hover_text("Meier-style headphone crossfeed for natural speaker-like imaging")
                .changed()
            {
                commands.push(PlayerCommand::SetCrossfeed(crossfeed));
            }
        });

        ui.add_space(6.0);

        // Output device selector row
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("OUTPUT DEVICE")
                    .strong()
                    .size(10.5)
                    .color(p.text_muted),
            );
            let current_label = selected_device.unwrap_or("System Default");
            ComboBox::from_id_salt("velvetamp_output_device")
                .selected_text(current_label)
                .width(260.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(selected_device.is_none(), "System Default")
                        .clicked()
                    {
                        action.select_device = Some(None);
                    }
                    for dev in output_devices {
                        let is_sel = selected_device == Some(dev.as_str());
                        if ui.selectable_label(is_sel, dev).clicked() {
                            action.select_device = Some(Some(dev.clone()));
                        }
                    }
                });
            if ui
                .small_button("↻")
                .on_hover_text("Refresh audio output devices")
                .clicked()
            {
                action.refresh_devices = true;
            }
        });
    });

    action
}
