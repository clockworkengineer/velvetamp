use std::time::{Duration, Instant};

use crate::dsp::{DspSettings, EqPreset, ReplayGainMode};
use crate::playlist::RepeatMode;

/// Playback transport state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Playing,
    Paused,
}

/// Real-time audio metering snapshot for UI VU, FFT spectrum, peak-hold, and oscilloscope visualizers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioLevels {
    /// Left channel normalized RMS/peak in `[0.0, 1.0]`.
    pub left: f32,
    /// Right channel normalized RMS/peak in `[0.0, 1.0]`.
    pub right: f32,
    /// Left channel peak-hold marker in `[0.0, 1.0]`.
    pub left_peak: f32,
    /// Right channel peak-hold marker in `[0.0, 1.0]`.
    pub right_peak: f32,
    /// 16-band FFT spectrum bar heights in `[0.0, 1.0]`.
    pub bands: [f32; 16],
    /// 16-band falling peak-hold caps in `[0.0, 1.0]`.
    pub peak_bands: [f32; 16],
    /// 64-point real-time oscilloscope waveform samples in `[-1.0, 1.0]`.
    pub waveform: [f32; 64],
}

impl Default for AudioLevels {
    fn default() -> Self {
        Self {
            left: 0.0,
            right: 0.0,
            left_peak: 0.0,
            right_peak: 0.0,
            bands: [0.0; 16],
            peak_bands: [0.0; 16],
            waveform: [0.0; 64],
        }
    }
}

/// A-B section loop state for repeating a chosen passage of the current track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AbLoop {
    pub point_a: Option<Duration>,
    pub point_b: Option<Duration>,
}

impl AbLoop {
    pub fn is_active(&self) -> bool {
        matches!((self.point_a, self.point_b), (Some(a), Some(b)) if b > a)
    }

    pub fn clear(&mut self) {
        self.point_a = None;
        self.point_b = None;
    }

    /// Advances the A-B state machine with the given timestamp:
    /// Off -> A set -> A & B active -> Cleared.
    pub fn cycle_with(&mut self, pos: Duration) {
        match (self.point_a, self.point_b) {
            (None, _) => {
                self.point_a = Some(pos);
                self.point_b = None;
            }
            (Some(a), None) => {
                if pos > a {
                    self.point_b = Some(pos);
                } else {
                    self.point_a = Some(pos);
                }
            }
            (Some(_), Some(_)) => {
                self.clear();
            }
        }
    }
}

/// Countdown sleep timer that stops playback when elapsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimer {
    deadline: Instant,
}

impl SleepTimer {
    pub fn new(duration: Duration) -> Self {
        Self {
            deadline: Instant::now() + duration,
        }
    }

    pub fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    pub fn is_expired(&self) -> bool {
        Instant::now() >= self.deadline
    }
}

/// High-level commands sent from a UI (GUI, TUI, CLI) to `PlayerController`.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerCommand {
    PlayIndex(usize),
    Play,
    Pause,
    TogglePlayPause,
    Stop,
    Next,
    Previous,
    Seek(Duration),
    SeekRelativeSecs(i64),
    SetVolume(f32),
    ToggleMute,
    SetRepeat(RepeatMode),
    CycleRepeat,
    ToggleShuffle,
    SetDsp(DspSettings),
    SetEqEnabled(bool),
    ApplyEqPreset(EqPreset),
    SetEqBand { band: usize, gain_db: f32 },
    SetEqPreamp(f32),
    SetBalance(f32),
    SetSpeed(f32),
    SetReplayGain(ReplayGainMode),
    SetCrossfadeSecs(f32),
    SetGapless(bool),
    CycleAbLoop,
    ClearAbLoop,
    SetSleepTimer(Option<Duration>),
    ToggleFavorite(usize),
    EnqueueNext(usize),
    ClearQueue,
    PlayStream { name: String, url: String },
    SetStereoWidth(f32),
    SetCrossfeed(bool),
}

/// Read-only snapshot of player state for rendering a UI frame.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSnapshot {
    pub state: PlaybackState,
    pub current_index: Option<usize>,
    pub active_stream_name: Option<String>,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub volume: f32,
    pub muted: bool,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    pub dsp: DspSettings,
    pub ab_loop: AbLoop,
    pub sleep_remaining: Option<Duration>,
    pub queue_len: usize,
    pub levels: AudioLevels,
    pub last_error: Option<String>,
}
