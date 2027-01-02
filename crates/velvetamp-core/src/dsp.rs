use serde::{Deserialize, Serialize};

/// Center frequencies (Hz) for the 10-band graphic equalizer.
pub const EQ_BAND_FREQS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];

/// Compact UI labels for each EQ band.
pub const EQ_BAND_LABELS: [&str; 10] = [
    "32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K",
];

/// Minimum and maximum EQ band/preamp gain in decibels.
pub const EQ_MIN_DB: f32 = -12.0;
pub const EQ_MAX_DB: f32 = 12.0;

/// Built-in graphic equalizer presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EqPreset {
    #[default]
    Flat,
    BassBoost,
    Vocal,
    Rock,
    Electronic,
    Jazz,
    Classical,
    Acoustic,
    LateNight,
    Club,
    Custom,
}

impl EqPreset {
    pub const ALL_BUILTINS: &'static [Self] = &[
        Self::Flat,
        Self::BassBoost,
        Self::Vocal,
        Self::Rock,
        Self::Electronic,
        Self::Jazz,
        Self::Classical,
        Self::Acoustic,
        Self::LateNight,
        Self::Club,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::BassBoost => "Bass Boost",
            Self::Vocal => "Vocal",
            Self::Rock => "Rock",
            Self::Electronic => "Electronic",
            Self::Jazz => "Jazz",
            Self::Classical => "Classical",
            Self::Acoustic => "Acoustic",
            Self::LateNight => "Late Night",
            Self::Club => "Club",
            Self::Custom => "Custom",
        }
    }

    /// Returns `(preamp_db, band_gains_db)` for this preset.
    pub fn gains(self) -> (f32, [f32; 10]) {
        match self {
            Self::Flat | Self::Custom => (0.0, [0.0; 10]),
            Self::BassBoost => (-2.0, [6.5, 5.5, 4.0, 2.0, 0.5, 0.0, 0.0, 0.5, 1.0, 1.0]),
            Self::Vocal => (-1.0, [-2.0, -1.5, -0.5, 1.5, 3.5, 4.5, 4.0, 2.5, 1.0, 0.0]),
            Self::Rock => (-1.5, [4.5, 3.5, 1.5, -1.0, -2.0, -1.0, 1.5, 3.5, 4.5, 5.0]),
            Self::Electronic => (-2.0, [5.5, 4.5, 2.0, 0.0, -1.5, 0.5, 2.0, 3.5, 5.0, 5.5]),
            Self::Jazz => (-0.5, [3.0, 2.0, 1.0, 1.5, -1.0, -1.0, 0.0, 1.5, 2.5, 3.5]),
            Self::Classical => (0.0, [3.5, 2.5, 1.5, 0.5, -0.5, -0.5, 0.0, 1.5, 2.5, 3.5]),
            Self::Acoustic => (-0.5, [3.5, 2.5, 1.5, 1.0, 2.0, 1.5, 2.0, 2.5, 3.0, 2.0]),
            Self::LateNight => (-1.5, [2.5, 1.5, 0.5, 0.0, 1.5, 2.0, 1.0, -1.0, -2.5, -3.5]),
            Self::Club => (-2.0, [1.0, 2.5, 4.0, 4.5, 3.5, 2.5, 1.5, 1.0, 0.5, 0.0]),
        }
    }
}

/// 10-band graphic equalizer configuration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqualizerSettings {
    pub enabled: bool,
    pub preset: EqPreset,
    /// Preamp gain in dB (`-12.0..=12.0`).
    pub preamp_db: f32,
    /// Gain in dB (`-12.0..=12.0`) for each of the 10 bands.
    pub bands_db: [f32; 10],
}

impl Default for EqualizerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            preset: EqPreset::Flat,
            preamp_db: 0.0,
            bands_db: [0.0; 10],
        }
    }
}

impl EqualizerSettings {
    pub fn apply_preset(&mut self, preset: EqPreset) {
        self.preset = preset;
        if preset != EqPreset::Custom {
            let (preamp, bands) = preset.gains();
            self.preamp_db = preamp;
            self.bands_db = bands;
        }
    }

    pub fn set_band(&mut self, index: usize, gain_db: f32) {
        if let Some(slot) = self.bands_db.get_mut(index) {
            *slot = gain_db.clamp(EQ_MIN_DB, EQ_MAX_DB);
            self.preset = EqPreset::Custom;
        }
    }

    pub fn set_preamp(&mut self, preamp_db: f32) {
        self.preamp_db = preamp_db.clamp(EQ_MIN_DB, EQ_MAX_DB);
        self.preset = EqPreset::Custom;
    }

    pub fn is_flat(&self) -> bool {
        self.preamp_db.abs() < 0.05 && self.bands_db.iter().all(|g| g.abs() < 0.05)
    }
}

/// ReplayGain loudness normalization mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplayGainMode {
    #[default]
    Off,
    Track,
    Album,
}

impl ReplayGainMode {
    pub const ALL: &'static [Self] = &[Self::Off, Self::Track, Self::Album];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Track => "Track",
            Self::Album => "Album",
        }
    }
}

/// Full real-time DSP configuration applied to audio output.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DspSettings {
    pub eq: EqualizerSettings,
    /// Stereo balance in `[-1.0, 1.0]` (`-1.0` full left, `0.0` center, `+1.0` full right).
    pub balance: f32,
    /// Playback speed multiplier (`0.5..=2.0`, default `1.0`).
    pub speed: f32,
    /// ReplayGain loudness normalization mode.
    pub replaygain: ReplayGainMode,
    /// Smooth crossfade duration in seconds (`0.0..=10.0`, `0.0` = disabled).
    pub crossfade_secs: f32,
    /// Enable gapless transitions when crossfade is off.
    pub gapless: bool,
    /// Stereo M/S width (`0.0` = mono, `1.0` = natural stereo, `2.0` = expanded wide).
    pub stereo_width: f32,
    /// Enable Meier-style headphone crossfeed for natural speaker-like imaging on headphones.
    pub crossfeed: bool,
}

impl Default for DspSettings {
    fn default() -> Self {
        Self {
            eq: EqualizerSettings::default(),
            balance: 0.0,
            speed: 1.0,
            replaygain: ReplayGainMode::Off,
            crossfade_secs: 0.0,
            gapless: true,
            stereo_width: 1.0,
            crossfeed: false,
        }
    }
}
