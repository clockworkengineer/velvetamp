use eframe::egui::{self, Align, ComboBox, CornerRadius, Frame, Layout, Margin, RichText, Slider, Stroke};
use velvetamp_core::{EQ_BAND_LABELS, EQ_MAX_DB, EQ_MIN_DB, EqPreset, PlayerCommand, PlayerSnapshot};

use crate::app::VelvetAmpApp;
use crate::theme::ThemePalette;

impl VelvetAmpApp {
    pub(crate) fn render_eq_drawer(
        &mut self,
        ui: &mut egui::Ui,
        snap: &PlayerSnapshot,
        p: ThemePalette,
    ) {
        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_subtle))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("10-BAND GRAPHIC EQUALIZER & DSP")
                            .strong()
                            .size(12.0)
                            .color(p.accent_secondary),
                    );
                    ui.add_space(8.0);

                    let mut eq_enabled = snap.dsp.eq.enabled;
                    if ui.checkbox(&mut eq_enabled, "Enable EQ").changed() {
                        let _ = self
                            .controller
                            .execute(PlayerCommand::SetEqEnabled(eq_enabled));
                    }

                    ui.add_space(8.0);

                    ComboBox::from_id_salt("velvetamp_eq_preset")
                        .selected_text(snap.dsp.eq.preset.label())
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for &preset in EqPreset::ALL_BUILTINS {
                                if ui
                                    .selectable_label(snap.dsp.eq.preset == preset, preset.label())
                                    .clicked()
                                {
                                    let _ = self
                                        .controller
                                        .execute(PlayerCommand::ApplyEqPreset(preset));
                                }
                            }
                        });

                    if ui.small_button("Reset Flat").clicked() {
                        let _ = self
                            .controller
                            .execute(PlayerCommand::ApplyEqPreset(EqPreset::Flat));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            self.show_eq_drawer = false;
                        }
                    });
                });

                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = 82.0;

                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(format!("{:+.0}", snap.dsp.eq.preamp_db))
                                .monospace()
                                .size(10.0)
                                .color(p.accent_secondary),
                        );
                        let mut preamp = snap.dsp.eq.preamp_db;
                        if ui
                            .add_enabled(
                                snap.dsp.eq.enabled,
                                Slider::new(&mut preamp, EQ_MIN_DB..=EQ_MAX_DB)
                                    .vertical()
                                    .show_value(false),
                            )
                            .changed()
                        {
                            let _ = self.controller.execute(PlayerCommand::SetEqPreamp(preamp));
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
                            let val = snap.dsp.eq.bands_db[i];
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
                                    snap.dsp.eq.enabled,
                                    Slider::new(&mut gain, EQ_MIN_DB..=EQ_MAX_DB)
                                        .vertical()
                                        .show_value(false),
                                )
                                .changed()
                            {
                                let _ = self.controller.execute(PlayerCommand::SetEqBand {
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
                            let mut bal = snap.dsp.balance;
                            ui.scope(|ui| {
                                ui.spacing_mut().slider_width = 96.0;
                                if ui
                                    .add(Slider::new(&mut bal, -1.0..=1.0).show_value(false))
                                    .changed()
                                {
                                    let _ =
                                        self.controller.execute(PlayerCommand::SetBalance(bal));
                                }
                            });
                            ui.label(RichText::new("R").monospace().size(10.5).color(p.text_muted));
                            if ui
                                .small_button("C")
                                .on_hover_text("Center balance")
                                .clicked()
                            {
                                let _ = self.controller.execute(PlayerCommand::SetBalance(0.0));
                            }
                        });

                        ui.add_space(6.0);

                        ui.label(
                            RichText::new(format!("PLAYBACK SPEED ({:.2}x)", snap.dsp.speed))
                                .strong()
                                .size(10.5)
                                .color(p.text_muted),
                        );
                        let mut speed = snap.dsp.speed;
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
                                let _ = self.controller.execute(PlayerCommand::SetSpeed(speed));
                            }
                        });
                        ui.horizontal(|ui| {
                            for preset_spd in [0.75_f32, 1.0, 1.25, 1.5] {
                                if ui.small_button(format!("{preset_spd}x")).clicked() {
                                    let _ = self
                                        .controller
                                        .execute(PlayerCommand::SetSpeed(preset_spd));
                                }
                            }
                        });
                    });
                });
            });
    }
}
