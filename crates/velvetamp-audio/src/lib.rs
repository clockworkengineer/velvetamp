pub mod dsp;
pub mod engine;
pub mod metadata;
pub mod meter;

pub use dsp::{DspSource, SharedDspState};
pub use engine::RodioBackend;
pub use metadata::{CoverArt, LoftyMetadataReader, extract_cover_art, read_track_from_path};

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use rodio::Source;
    use velvetamp_core::{AudioLevels, DspSettings};

    use crate::dsp::{DspSource, SharedDspState};
    use crate::meter::MeteringSource;

    /// Simple stereo sine-wave `rodio::Source` for deterministic DSP/FFT unit tests.
    struct SineSource {
        freq: f32,
        sample_rate: u32,
        total_frames: usize,
        frame: usize,
        ch: usize,
    }

    impl SineSource {
        fn new(freq: f32, sample_rate: u32, total_frames: usize) -> Self {
            Self {
                freq,
                sample_rate,
                total_frames,
                frame: 0,
                ch: 0,
            }
        }
    }

    impl Iterator for SineSource {
        type Item = f32;

        fn next(&mut self) -> Option<Self::Item> {
            if self.frame >= self.total_frames {
                return None;
            }
            let t = self.frame as f32 / self.sample_rate as f32;
            let sample = 0.25 * (2.0 * PI * self.freq * t).sin();
            if self.ch == 1 {
                self.ch = 0;
                self.frame += 1;
            } else {
                self.ch = 1;
            }
            Some(sample)
        }
    }

    impl Source for SineSource {
        fn current_frame_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> u16 {
            2
        }
        fn sample_rate(&self) -> u32 {
            self.sample_rate
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    #[test]
    fn dsp_eq_boost_and_stereo_balance_affect_signal() {
        // 1 kHz sine wave -> boosting 1 kHz (band 5) should increase RMS significantly.
        let flat_state = Arc::new(Mutex::new(SharedDspState::default()));
        let flat_samples: Vec<f32> = DspSource::new(SineSource::new(1000.0, 44_100, 1024), flat_state)
            .collect();
        let flat_rms = (flat_samples.iter().map(|s| s * s).sum::<f32>() / flat_samples.len() as f32).sqrt();

        let mut boosted_settings = DspSettings::default();
        boosted_settings.eq.set_band(5, 9.0); // 1 kHz +9 dB
        let boost_state = Arc::new(Mutex::new(SharedDspState {
            settings: boosted_settings,
            version: 1,
        }));
        let boost_samples: Vec<f32> = DspSource::new(SineSource::new(1000.0, 44_100, 1024), boost_state)
            .collect();
        let boost_rms = (boost_samples.iter().map(|s| s * s).sum::<f32>() / boost_samples.len() as f32).sqrt();

        assert!(
            boost_rms > flat_rms * 1.8,
            "expected 1kHz EQ boost to raise RMS (flat={flat_rms}, boost={boost_rms})"
        );

        // Full left balance (-1.0) should silence the right channel (odd indices).
        let left_only = DspSettings {
            balance: -1.0,
            ..Default::default()
        };
        let bal_state = Arc::new(Mutex::new(SharedDspState {
            settings: left_only,
            version: 1,
        }));
        let bal_samples: Vec<f32> = DspSource::new(SineSource::new(440.0, 44_100, 256), bal_state)
            .collect();
        let right_max = bal_samples
            .iter()
            .skip(1)
            .step_by(2)
            .map(|s| s.abs())
            .fold(0.0_f32, f32::max);
        assert!(right_max < 1e-5, "expected right channel muted, got {right_max}");
    }

    #[test]
    fn fft_metering_detects_frequency_energy_and_waveform() {
        let levels = Arc::new(Mutex::new(AudioLevels::default()));
        let metered = MeteringSource::new(SineSource::new(1000.0, 44_100, 1024), Arc::clone(&levels));
        let count = metered.count();
        assert_eq!(count, 2048);

        let snap = *levels.lock().unwrap();
        assert!(snap.left > 0.1);
        assert!(snap.right > 0.1);
        // 1 kHz falls in mid bands (around indices 7..10); should be clearly active.
        let peak_band = snap.bands.iter().copied().fold(0.0_f32, f32::max);
        assert!(peak_band > 0.3, "expected strong FFT peak, got {peak_band}");
        let wave_max = snap.waveform.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(wave_max > 0.1, "expected non-zero oscilloscope waveform");
    }
}
