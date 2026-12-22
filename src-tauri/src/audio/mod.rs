pub mod platform;
pub mod wav;

use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};

use crate::domain::Speaker;
use crate::error::HelpyResult;

/// Canonical sample rate for all Helpy VAD and STT audio pipelines (16 kHz).
pub const TARGET_SAMPLE_RATE_HZ: u32 = 16_000;

/// Canonical frame duration in milliseconds (30 ms).
pub const FRAME_DURATION_MS: u64 = 30;

/// Number of 16 kHz mono samples in one 30 ms frame (`16000 * 30 / 1000 = 480`).
pub const SAMPLES_PER_FRAME: usize = 480;

/// A single 16 kHz mono PCM frame attributed to a speaker channel.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFrame {
    pub speaker: Speaker,
    pub samples: Vec<f32>,
    pub timestamp_ms: u64,
}

/// Instantaneous RMS audio levels for microphone (`me`) and system audio (`others`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AudioLevels {
    pub mic_rms: f32,
    pub system_rms: f32,
    /// `true` while the system/call audio channel is actually being captured.
    #[serde(default)]
    pub system_audio_active: bool,
}

/// Platform-agnostic dual-stream audio capture interface.
pub trait AudioCapturer: Send + Sync {
    /// Starts capturing microphone (`Speaker::Me`) and system (`Speaker::Others`) audio.
    fn start(&mut self, frame_tx: Sender<AudioFrame>) -> HelpyResult<()>;

    /// Stops audio capture and joins/releases any active capture streams.
    fn stop(&mut self) -> HelpyResult<()>;

    /// Returns the latest RMS audio levels for mic and system channels.
    fn levels(&self) -> AudioLevels;

    /// Returns `true` if capture is currently active.
    fn is_running(&self) -> bool;

    /// Returns `true` when a finite source (e.g. WAV file capturer) has emitted all frames.
    fn is_exhausted(&self) -> bool {
        false
    }
}

/// Computes the root-mean-square amplitude of a slice of PCM float samples.
pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

pub use platform::PlatformAudioCapturer;
pub use wav::{downmix_to_mono, read_wav_as_16khz_mono, resample_linear, write_16khz_mono_wav, WavFileAudioCapturer};
