//! Real-time audio decoding, lock-free ring-buffer pre-decoding, 10-band biquad EQ DSP,
//! UI-offloaded FFT metering, and tag/cover-art extraction for VelvetAmp.

pub mod buffer;
pub mod cover_fetch;
pub mod dsp;
pub mod engine;
pub mod metadata;
pub mod meter;
pub mod replaygain;
pub mod waveform;

pub use buffer::BufferedSource;
pub use cover_fetch::fetch_cover_art_online;
pub use dsp::{DspSource, SharedDspState};
pub use engine::RodioBackend;
pub use metadata::{
    CoverArt, LoftyMetadataReader, extract_cover_art, load_lyrics_for_track, read_track_from_path,
    write_track_tags,
};
pub use meter::{MeterAnalyzer, MeteringSource, RawMeterTap};
pub use replaygain::{
    compute_track_replaygain_db, scan_and_write_album_replaygain, scan_and_write_replaygain,
    write_replaygain_tag, write_replaygain_tags,
};
pub use waveform::compute_waveform_peaks;

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use rodio::Source;
    use velvetamp_core::DspSettings;

    use crate::buffer::BufferedSource;
    use crate::dsp::{DspSource, SharedDspState};
    use crate::meter::{MeterAnalyzer, MeteringSource, RawMeterTap};

    /// Simple stereo sine-wave `rodio::Source` for deterministic DSP/FFT/buffer unit tests.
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
        fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
            self.frame = ((pos.as_secs_f64() * self.sample_rate as f64) as usize)
                .min(self.total_frames);
            self.ch = 0;
            Ok(())
        }
    }

    #[test]
    fn dsp_eq_boost_and_stereo_balance_affect_signal() {
        let flat_state = Arc::new(Mutex::new(SharedDspState::default()));
        let flat_samples: Vec<f32> =
            DspSource::new(SineSource::new(1000.0, 44_100, 1024), flat_state).collect();
        let flat_rms =
            (flat_samples.iter().map(|s| s * s).sum::<f32>() / flat_samples.len() as f32).sqrt();

        let mut boosted_settings = DspSettings::default();
        boosted_settings.eq.set_band(5, 9.0); // 1 kHz +9 dB
        let boost_state = Arc::new(Mutex::new(SharedDspState {
            settings: boosted_settings,
            version: 1,
            ..Default::default()
        }));
        let boost_samples: Vec<f32> =
            DspSource::new(SineSource::new(1000.0, 44_100, 1024), boost_state).collect();
        let boost_rms =
            (boost_samples.iter().map(|s| s * s).sum::<f32>() / boost_samples.len() as f32).sqrt();

        assert!(
            boost_rms > flat_rms * 1.8,
            "expected 1kHz EQ boost to raise RMS (flat={flat_rms}, boost={boost_rms})"
        );

        let left_only = DspSettings {
            balance: -1.0,
            ..Default::default()
        };
        let bal_state = Arc::new(Mutex::new(SharedDspState {
            settings: left_only,
            version: 1,
            ..Default::default()
        }));
        let bal_samples: Vec<f32> =
            DspSource::new(SineSource::new(440.0, 44_100, 256), bal_state).collect();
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
        let tap = Arc::new(Mutex::new(RawMeterTap::default()));
        let metered = MeteringSource::new(SineSource::new(1000.0, 44_100, 1024), Arc::clone(&tap));
        let count = metered.count();
        assert_eq!(count, 2048);

        let mut analyzer = MeterAnalyzer::new();
        let snap = analyzer.analyze(&tap);
        assert!(snap.left > 0.1);
        assert!(snap.right > 0.1);
        let peak_band = snap.bands.iter().copied().fold(0.0_f32, f32::max);
        assert!(peak_band > 0.3, "expected strong FFT peak, got {peak_band}");
        let wave_max = snap.waveform.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(wave_max > 0.1, "expected non-zero oscilloscope waveform");
    }

    #[test]
    fn buffered_source_preserves_samples_and_supports_seek() {
        let expected: Vec<f32> = SineSource::new(440.0, 44_100, 2048).collect();
        let buffered = BufferedSource::new(SineSource::new(440.0, 44_100, 2048), 1.0);
        let actual: Vec<f32> = buffered.collect();
        assert_eq!(actual.len(), expected.len());
        for (a, b) in actual.iter().zip(expected.iter()) {
            assert!((a - b).abs() < 1e-6);
        }

        // Verify try_seek flushes ring buffer and repositions cleanly
        let mut seekable = BufferedSource::new(SineSource::new(440.0, 44_100, 44_100), 1.0);
        seekable.try_seek(Duration::from_millis(500)).unwrap();
        // Allow background producer thread to finish decoding the remaining 0.5s into the ring buffer
        std::thread::sleep(Duration::from_millis(40));
        let remaining = seekable.count();
        // Exactly 0.5s remaining at 44100 Hz stereo = 44100 samples
        assert_eq!(
            remaining, 44_100,
            "expected 44100 remaining samples after 500ms seek, got {remaining}"
        );
    }

    #[test]
    fn waveform_peaks_and_replaygain_analyze_wav_file() {
        // Generate a 0.5s 440Hz stereo 16-bit PCM WAV file in temp_dir.
        let sample_rate: u32 = 44_100;
        let channels: u16 = 2;
        let num_frames: u32 = sample_rate / 2;
        let data_bytes: u32 = num_frames * channels as u32 * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
        wav.extend_from_slice(&(channels * 2).to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_frames {
            let t = i as f32 / sample_rate as f32;
            let s = (0.5 * (2.0 * PI * 440.0 * t).sin() * i16::MAX as f32) as i16;
            wav.extend_from_slice(&s.to_le_bytes());
            wav.extend_from_slice(&s.to_le_bytes());
        }

        let tmp_path = std::env::temp_dir().join("velvetamp_test_tone.wav");
        std::fs::write(&tmp_path, &wav).unwrap();

        let peaks = crate::compute_waveform_peaks(&tmp_path, 32).expect("waveform peaks");
        assert_eq!(peaks.len(), 32);
        assert!(peaks.iter().all(|&v| (0.0..=1.0).contains(&v)));
        assert!(peaks.iter().copied().fold(0.0_f32, f32::max) > 0.8);

        let gain_db = crate::compute_track_replaygain_db(&tmp_path).expect("replaygain db");
        // 0.5 amplitude sine has RMS ~ 0.3535 (~ -9.03 dBFS); target -18 dBFS => ~ -8.97 dB
        assert!(
            (-11.0..=-7.0).contains(&gain_db),
            "expected ReplayGain around -9 dB for 0.5 sine, got {gain_db}"
        );

        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn dsp_stereo_width_mono_and_crossfeed_process_frames() {
        // Mono width (0.0) should keep L == R on stereo frames.
        let mono_settings = DspSettings {
            stereo_width: 0.0,
            balance: -0.5, // create L/R difference before width collapse
            ..Default::default()
        };
        let state = Arc::new(Mutex::new(SharedDspState {
            settings: mono_settings,
            version: 1,
            ..Default::default()
        }));
        let out: Vec<f32> = DspSource::new(SineSource::new(440.0, 44_100, 128), state).collect();
        assert_eq!(out.len(), 256);
        for pair in out.as_chunks::<2>().0 {
            assert!(
                (pair[0] - pair[1]).abs() < 1e-5,
                "expected mono collapse L==R, got L={} R={}",
                pair[0],
                pair[1]
            );
        }

        // Crossfeed should produce finite non-zero stereo output.
        let cf_settings = DspSettings {
            crossfeed: true,
            ..Default::default()
        };
        let cf_state = Arc::new(Mutex::new(SharedDspState {
            settings: cf_settings,
            version: 1,
            ..Default::default()
        }));
        let cf_out: Vec<f32> =
            DspSource::new(SineSource::new(300.0, 44_100, 256), cf_state).collect();
        assert_eq!(cf_out.len(), 512);
        assert!(cf_out.iter().all(|s| s.is_finite()));
        assert!(cf_out.iter().map(|s| s.abs()).fold(0.0_f32, f32::max) > 0.1);
    }
}
