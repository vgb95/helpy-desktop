use std::collections::VecDeque;
use std::f32::consts::PI;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tract_onnx::prelude::*;

use crate::audio::{compute_rms, AudioFrame, TARGET_SAMPLE_RATE_HZ};
use crate::domain::Speaker;
use crate::error::{HelpyError, HelpyResult};

/// Voice activity detection interface operating on 16 kHz mono PCM frames.
pub trait VadEngine: Send + Sync {
    /// Classifies whether the given 16 kHz mono audio frame contains speech.
    fn is_speech(&mut self, frame_16khz: &[f32]) -> HelpyResult<bool>;

    /// Resets any recurrent or adaptive internal state between sessions.
    fn reset(&mut self);
}

/// Calibrated pure-Rust frame energy, zero-crossing rate, and speech-band detector.
///
/// Used as an offline deterministic fallback when no external Silero `.onnx` binary
/// is provisioned on disk.
#[derive(Debug, Clone)]
pub struct AdaptiveFrameVad {
    sample_rate: u32,
    min_rms_threshold: f32,
    initial_noise_floor_rms: f32,
    noise_floor_rms: f32,
    noise_margin_multiplier: f32,
    min_speech_band_ratio: f32,
    min_zcr: f32,
    max_zcr: f32,
}

impl Default for AdaptiveFrameVad {
    fn default() -> Self {
        Self::new(TARGET_SAMPLE_RATE_HZ)
    }
}

impl AdaptiveFrameVad {
    /// Creates a calibrated speech detector for the given sample rate (16 kHz default).
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000),
            min_rms_threshold: 0.008,
            initial_noise_floor_rms: 0.002,
            noise_floor_rms: 0.002,
            noise_margin_multiplier: 2.5,
            min_speech_band_ratio: 0.45,
            min_zcr: 0.004,
            max_zcr: 0.38,
        }
    }

    /// Creates a responsive detector tuned for real-world laptop microphones and solo voice notes.
    pub fn new_live_mic(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000),
            min_rms_threshold: 0.0025,
            initial_noise_floor_rms: 0.0008,
            noise_floor_rms: 0.0008,
            noise_margin_multiplier: 1.65,
            min_speech_band_ratio: 0.22,
            min_zcr: 0.001,
            max_zcr: 0.50,
        }
    }

    fn zero_crossing_rate(samples: &[f32]) -> f32 {
        if samples.len() < 2 {
            return 0.0;
        }
        let mut crossings = 0usize;
        let mut prev = samples[0];
        for &cur in &samples[1..] {
            if (prev >= 0.0 && cur < 0.0) || (prev < 0.0 && cur >= 0.0) {
                crossings += 1;
            }
            prev = cur;
        }
        crossings as f32 / (samples.len() - 1) as f32
    }

    fn speech_band_rms(&self, samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sr = self.sample_rate as f32;
        // First-order high-pass at 90 Hz removes DC offset and low-frequency rumble.
        let dt = 1.0 / sr;
        let rc_hp = 1.0 / (2.0 * PI * 90.0);
        let alpha_hp = rc_hp / (rc_hp + dt);

        // First-order low-pass at 3400 Hz attenuates out-of-band hiss.
        let rc_lp = 1.0 / (2.0 * PI * 3400.0);
        let alpha_lp = dt / (rc_lp + dt);

        let mut prev_x = samples[0];
        let mut prev_hp = 0.0f32;
        let mut prev_lp = 0.0f32;
        let mut sum_sq = 0.0f64;

        for &x in samples {
            let hp = alpha_hp * (prev_hp + x - prev_x);
            prev_x = x;
            prev_hp = hp;

            let lp = prev_lp + alpha_lp * (hp - prev_lp);
            prev_lp = lp;
            sum_sq += f64::from(lp) * f64::from(lp);
        }

        (sum_sq / samples.len() as f64).sqrt() as f32
    }
}

impl VadEngine for AdaptiveFrameVad {
    fn is_speech(&mut self, frame_16khz: &[f32]) -> HelpyResult<bool> {
        if frame_16khz.is_empty() {
            return Err(HelpyError::Validation(
                "VAD frame must not be empty".to_string(),
            ));
        }

        let rms = compute_rms(frame_16khz);
        let dynamic_threshold =
            (self.noise_floor_rms * self.noise_margin_multiplier).max(self.min_rms_threshold);
        if rms < dynamic_threshold {
            self.noise_floor_rms =
                (0.98 * self.noise_floor_rms + 0.02 * rms).clamp(0.0005, 0.02);
            return Ok(false);
        }

        let zcr = Self::zero_crossing_rate(frame_16khz);
        if zcr < self.min_zcr || zcr > self.max_zcr {
            return Ok(false);
        }

        let band_rms = self.speech_band_rms(frame_16khz);
        let band_ratio = band_rms / rms.max(1e-6);
        let is_voiced = band_ratio >= self.min_speech_band_ratio;
        if !is_voiced {
            self.noise_floor_rms =
                (0.98 * self.noise_floor_rms + 0.02 * rms).clamp(0.0005, 0.02);
        }
        Ok(is_voiced)
    }

    fn reset(&mut self) {
        self.noise_floor_rms = self.initial_noise_floor_rms;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SileroInputLayout {
    V5UnifiedState,
    V4SplitHc,
}

struct LoadedSileroOnnx {
    plan: TypedRunnableModel<TypedModel>,
    layout: SileroInputLayout,
    state_v5: Vec<f32>,
    h_v4: Vec<f32>,
    c_v4: Vec<f32>,
}

/// Silero VAD engine backed by `tract-onnx` CPU execution when a valid `.onnx`
/// model is available, with calibrated `AdaptiveFrameVad` offline fallback.
pub struct SileroOnnxVad {
    onnx: Option<LoadedSileroOnnx>,
    fallback: AdaptiveFrameVad,
    threshold: f32,
}

impl SileroOnnxVad {
    /// Creates an instance running directly in calibrated pure-Rust fallback mode.
    pub fn new_fallback() -> Self {
        Self {
            onnx: None,
            fallback: AdaptiveFrameVad::default(),
            threshold: 0.5,
        }
    }

    /// Creates a live microphone fallback VAD sensitive enough for soft speech and laptop mics.
    pub fn new_live_fallback() -> Self {
        Self {
            onnx: None,
            fallback: AdaptiveFrameVad::new_live_mic(TARGET_SAMPLE_RATE_HZ),
            threshold: 0.4,
        }
    }

    /// Loads a Silero VAD `.onnx` model from disk, validating its ONNX graph and inputs.
    pub fn from_onnx_path(path: &Path) -> HelpyResult<Self> {
        if !path.exists() {
            return Err(HelpyError::NotFound(format!(
                "Silero VAD ONNX model not found at {}",
                path.display()
            )));
        }
        if !path.is_file() {
            return Err(HelpyError::Validation(format!(
                "Silero VAD path is not a file: {}",
                path.display()
            )));
        }

        let model = tract_onnx::onnx()
            .model_for_path(path)
            .map_err(|e| {
                HelpyError::Inference(format!(
                    "failed to parse Silero ONNX model {}: {e}",
                    path.display()
                ))
            })?;

        let input_count = model.inputs.len();
        let layout = match input_count {
            3 => SileroInputLayout::V5UnifiedState,
            4 => SileroInputLayout::V4SplitHc,
            other => {
                return Err(HelpyError::Inference(format!(
                    "unexpected Silero ONNX input arity {other} in {} (expected 3 or 4)",
                    path.display()
                )));
            }
        };

        let runnable = model
            .into_optimized()
            .and_then(|typed| typed.into_runnable())
            .map_err(|e| {
                HelpyError::Inference(format!(
                    "failed to compile Silero ONNX model {}: {e}",
                    path.display()
                ))
            })?;

        Ok(Self {
            onnx: Some(LoadedSileroOnnx {
                plan: runnable,
                layout,
                state_v5: vec![0.0f32; 2 * 1 * 128],
                h_v4: vec![0.0f32; 2 * 1 * 64],
                c_v4: vec![0.0f32; 2 * 1 * 64],
            }),
            fallback: AdaptiveFrameVad::default(),
            threshold: 0.5,
        })
    }

    /// Loads the `.onnx` model when present on disk; falls back cleanly to `AdaptiveFrameVad`
    /// if `path` is `None` or does not exist. Invalid/corrupt existing files still return an error.
    pub fn load_or_fallback(path: Option<&Path>) -> HelpyResult<Self> {
        match path {
            Some(p) if p.exists() => Self::from_onnx_path(p),
            _ => Ok(Self::new_fallback()),
        }
    }

    /// Same as `load_or_fallback`, tuned for live microphone solo dictation and meetings.
    pub fn load_or_live_fallback(path: Option<&Path>) -> HelpyResult<Self> {
        match path {
            Some(p) if p.exists() => Self::from_onnx_path(p),
            _ => Ok(Self::new_live_fallback()),
        }
    }

    /// Returns `true` when operating in calibrated pure-Rust fallback mode.
    pub fn is_using_fallback(&self) -> bool {
        self.onnx.is_none()
    }

    /// Updates the Silero speech probability threshold (clamped to `[0.05, 0.95]`).
    pub fn set_threshold(&mut self, threshold: f32) {
        self.threshold = threshold.clamp(0.05, 0.95);
    }

    fn run_onnx_frame(
        loaded: &mut LoadedSileroOnnx,
        frame_16khz: &[f32],
        threshold: f32,
    ) -> HelpyResult<bool> {
        let mut padded = Vec::with_capacity(512);
        if frame_16khz.len() >= 512 {
            padded.extend_from_slice(&frame_16khz[..512]);
        } else {
            padded.extend_from_slice(frame_16khz);
            padded.resize(512, 0.0);
        }

        let audio_tensor: Tensor =
            tract_ndarray::Array2::from_shape_vec((1, padded.len()), padded)
                .map_err(|e| HelpyError::Inference(format!("failed to build VAD audio tensor: {e}")))?
                .into();
        let sr_tensor: Tensor =
            tract_ndarray::arr1(&[i64::from(TARGET_SAMPLE_RATE_HZ)]).into();

        let outputs = match loaded.layout {
            SileroInputLayout::V5UnifiedState => {
                let state_tensor: Tensor = tract_ndarray::Array3::from_shape_vec(
                    (2, 1, 128),
                    loaded.state_v5.clone(),
                )
                .map_err(|e| {
                    HelpyError::Inference(format!("failed to build Silero v5 state tensor: {e}"))
                })?
                .into();
                loaded
                    .plan
                    .run(tvec!(
                        audio_tensor.into(),
                        state_tensor.into(),
                        sr_tensor.into()
                    ))
                    .map_err(|e| {
                        HelpyError::Inference(format!("Silero v5 ONNX inference failed: {e}"))
                    })?
            }
            SileroInputLayout::V4SplitHc => {
                let h_tensor: Tensor =
                    tract_ndarray::Array3::from_shape_vec((2, 1, 64), loaded.h_v4.clone())
                        .map_err(|e| {
                            HelpyError::Inference(format!("failed to build Silero v4 h tensor: {e}"))
                        })?
                        .into();
                let c_tensor: Tensor =
                    tract_ndarray::Array3::from_shape_vec((2, 1, 64), loaded.c_v4.clone())
                        .map_err(|e| {
                            HelpyError::Inference(format!("failed to build Silero v4 c tensor: {e}"))
                        })?
                        .into();
                loaded
                    .plan
                    .run(tvec!(
                        audio_tensor.into(),
                        sr_tensor.into(),
                        h_tensor.into(),
                        c_tensor.into()
                    ))
                    .map_err(|e| {
                        HelpyError::Inference(format!("Silero v4 ONNX inference failed: {e}"))
                    })?
            }
        };

        let prob_slice = outputs[0]
            .as_slice::<f32>()
            .map_err(|e| HelpyError::Inference(format!("invalid Silero output tensor: {e}")))?;
        let prob = *prob_slice.first().ok_or_else(|| {
            HelpyError::Inference("Silero ONNX model returned empty probability tensor".to_string())
        })?;

        match loaded.layout {
            SileroInputLayout::V5UnifiedState => {
                if outputs.len() > 1 {
                    if let Ok(next_state) = outputs[1].as_slice::<f32>() {
                        if next_state.len() == loaded.state_v5.len() {
                            loaded.state_v5.copy_from_slice(next_state);
                        }
                    }
                }
            }
            SileroInputLayout::V4SplitHc => {
                if outputs.len() > 2 {
                    if let (Ok(hn), Ok(cn)) =
                        (outputs[1].as_slice::<f32>(), outputs[2].as_slice::<f32>())
                    {
                        if hn.len() == loaded.h_v4.len() {
                            loaded.h_v4.copy_from_slice(hn);
                        }
                        if cn.len() == loaded.c_v4.len() {
                            loaded.c_v4.copy_from_slice(cn);
                        }
                    }
                }
            }
        }

        Ok(prob >= threshold)
    }
}

impl VadEngine for SileroOnnxVad {
    fn is_speech(&mut self, frame_16khz: &[f32]) -> HelpyResult<bool> {
        if frame_16khz.is_empty() {
            return Err(HelpyError::Validation(
                "VAD frame must not be empty".to_string(),
            ));
        }
        if let Some(loaded) = self.onnx.as_mut() {
            Self::run_onnx_frame(loaded, frame_16khz, self.threshold)
        } else {
            self.fallback.is_speech(frame_16khz)
        }
    }

    fn reset(&mut self) {
        if let Some(loaded) = self.onnx.as_mut() {
            loaded.state_v5.fill(0.0);
            loaded.h_v4.fill(0.0);
            loaded.c_v4.fill(0.0);
        }
        self.fallback.reset();
    }
}

/// Contiguous voiced audio burst queued for STT transcription.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechBurst {
    pub speaker: Speaker,
    pub start_ms: u64,
    pub end_ms: u64,
    pub samples: Vec<f32>,
}

/// Configuration for per-speaker voiced burst chunking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechChunkerConfig {
    pub min_burst_ms: u64,
    pub max_burst_ms: u64,
    pub hangover_ms: u64,
    pub sample_rate: u32,
}

impl Default for SpeechChunkerConfig {
    fn default() -> Self {
        Self {
            min_burst_ms: 15_000,
            max_burst_ms: 30_000,
            hangover_ms: 800,
            sample_rate: TARGET_SAMPLE_RATE_HZ,
        }
    }
}

impl SpeechChunkerConfig {
    /// Responsive chunking window so live captions appear every 2.5-14 seconds while speaking.
    pub fn live_interactive() -> Self {
        Self {
            min_burst_ms: 2_500,
            max_burst_ms: 14_000,
            hangover_ms: 900,
            sample_rate: TARGET_SAMPLE_RATE_HZ,
        }
    }

    /// Low-latency streaming chunking window for real-time note dictation inside the editor.
    pub fn live_dictation() -> Self {
        Self {
            min_burst_ms: 850,
            max_burst_ms: 4_500,
            hangover_ms: 480,
            sample_rate: TARGET_SAMPLE_RATE_HZ,
        }
    }
}

const PRE_ROLL_MAX_MS: u64 = 300;
const TRAILING_PAD_MS: u64 = 180;

#[derive(Debug, Default)]
struct SpeakerTrackBuffer {
    active: bool,
    start_ms: u64,
    last_voiced_end_ms: u64,
    trailing_silence_ms: u64,
    pre_roll: VecDeque<(u64, Vec<f32>)>,
    samples: Vec<f32>,
}

impl SpeakerTrackBuffer {
    fn take_burst(&mut self, speaker: Speaker, sample_rate: u32) -> Option<SpeechBurst> {
        if !self.active || self.samples.is_empty() {
            self.active = false;
            self.trailing_silence_ms = 0;
            self.samples.clear();
            return None;
        }
        let mut samples = std::mem::take(&mut self.samples);
        let pad_samples = ((u64::from(sample_rate) * TRAILING_PAD_MS) / 1000) as usize;
        if pad_samples > 0 {
            samples.resize(samples.len() + pad_samples, 0.0f32);
        }
        let burst = SpeechBurst {
            speaker,
            start_ms: self.start_ms,
            end_ms: self.last_voiced_end_ms,
            samples,
        };
        self.active = false;
        self.trailing_silence_ms = 0;
        Some(burst)
    }
}

/// Accumulates voiced 30 ms frames per speaker channel (`Me` / `Others`) into
/// contiguous `SpeechBurst` chunks while preserving pre-roll onsets and inter-word pauses.
#[derive(Debug)]
pub struct SpeechChunker {
    config: SpeechChunkerConfig,
    me: SpeakerTrackBuffer,
    others: SpeakerTrackBuffer,
}

impl Default for SpeechChunker {
    fn default() -> Self {
        Self::new(SpeechChunkerConfig::default())
    }
}

impl SpeechChunker {
    pub fn new(config: SpeechChunkerConfig) -> Self {
        Self {
            config,
            me: SpeakerTrackBuffer::default(),
            others: SpeakerTrackBuffer::default(),
        }
    }

    fn track_mut(&mut self, speaker: Speaker) -> &mut SpeakerTrackBuffer {
        match speaker {
            Speaker::Me => &mut self.me,
            Speaker::Others => &mut self.others,
        }
    }

    fn samples_to_ms(&self, sample_count: usize) -> u64 {
        let sr = u64::from(self.config.sample_rate.max(1));
        (sample_count as u64 * 1000) / sr
    }

    /// Processes a single frame and emits a `SpeechBurst` when the target window
    /// (`min_burst_ms..=max_burst_ms`) or max duration cap is reached.
    pub fn push_frame(&mut self, frame: &AudioFrame, is_speech: bool) -> Option<SpeechBurst> {
        let frame_ms = self.samples_to_ms(frame.samples.len());
        let min_burst_ms = self.config.min_burst_ms;
        let max_burst_ms = self.config.max_burst_ms.max(min_burst_ms);
        let hangover_ms = self.config.hangover_ms;
        let sample_rate = self.config.sample_rate.max(1);
        let sr = u64::from(sample_rate);
        let max_pre_roll_frames = (PRE_ROLL_MAX_MS / frame_ms.max(1)).clamp(1, 20) as usize;

        let track = self.track_mut(frame.speaker);
        if is_speech {
            if !track.active {
                track.active = true;
                track.samples.clear();
                track.trailing_silence_ms = 0;
                if let Some((first_ts, _)) = track.pre_roll.front() {
                    track.start_ms = *first_ts;
                    while let Some((_, pre_samples)) = track.pre_roll.pop_front() {
                        track.samples.extend_from_slice(&pre_samples);
                    }
                } else {
                    track.start_ms = frame.timestamp_ms;
                }
            }
            track.samples.extend_from_slice(&frame.samples);
            track.last_voiced_end_ms = frame.timestamp_ms + frame_ms;
            track.trailing_silence_ms = 0;

            let accumulated_ms = (track.samples.len() as u64 * 1000) / sr;
            if accumulated_ms >= max_burst_ms {
                return track.take_burst(frame.speaker, sample_rate);
            }
            None
        } else if track.active {
            // Preserve inter-word micro-pauses and hangover frames inside the active burst
            // so Whisper does not receive destructively spliced words.
            track.samples.extend_from_slice(&frame.samples);
            track.trailing_silence_ms += frame_ms;
            let accumulated_ms = (track.samples.len() as u64 * 1000) / sr;
            if (accumulated_ms >= min_burst_ms && track.trailing_silence_ms >= hangover_ms)
                || accumulated_ms >= max_burst_ms
            {
                return track.take_burst(frame.speaker, sample_rate);
            }
            None
        } else {
            track
                .pre_roll
                .push_back((frame.timestamp_ms, frame.samples.clone()));
            while track.pre_roll.len() > max_pre_roll_frames {
                track.pre_roll.pop_front();
            }
            None
        }
    }

    /// Returns the number of currently buffered voiced samples for the given speaker.
    pub fn pending_samples(&self, speaker: Speaker) -> usize {
        match speaker {
            Speaker::Me => self.me.samples.len(),
            Speaker::Others => self.others.samples.len(),
        }
    }

    /// Flushes any remaining buffered voiced audio across both speaker channels on Stop.
    pub fn flush_all(&mut self) -> Vec<SpeechBurst> {
        let mut bursts = Vec::new();
        let sample_rate = self.config.sample_rate.max(1);
        if let Some(b) = self.me.take_burst(Speaker::Me, sample_rate) {
            bursts.push(b);
        }
        if let Some(b) = self.others.take_burst(Speaker::Others, sample_rate) {
            bursts.push(b);
        }
        bursts.sort_by_key(|b| (b.start_ms, b.speaker.as_str()));
        bursts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SAMPLES_PER_FRAME;

    #[test]
    fn adaptive_vad_reset_restores_initial_noise_floor() {
        let mut live = AdaptiveFrameVad::new_live_mic(TARGET_SAMPLE_RATE_HZ);
        assert!((live.initial_noise_floor_rms - 0.0008).abs() < 1e-6);

        // Feed louder sub-threshold noise to adapt noise_floor_rms upward.
        let loud_noise = vec![0.0022f32; SAMPLES_PER_FRAME];
        for _ in 0..20 {
            let _ = live.is_speech(&loud_noise).unwrap();
        }
        assert!(live.noise_floor_rms > 0.0008);

        live.reset();
        assert!((live.noise_floor_rms - 0.0008).abs() < 1e-6);
    }

    #[test]
    fn speech_chunker_captures_pre_roll_and_preserves_inter_word_silence() {
        let mut chunker = SpeechChunker::new(SpeechChunkerConfig::live_interactive());
        assert_eq!(chunker.config.min_burst_ms, 2_500);
        assert_eq!(chunker.config.max_burst_ms, 14_000);
        assert_eq!(chunker.config.hangover_ms, 900);

        // Feed 12 silence frames (360 ms) with distinct sentinel values so we can verify 300 ms pre-roll.
        for idx in 0..12u64 {
            let val = (idx + 1) as f32 * 0.0001;
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: vec![val; SAMPLES_PER_FRAME],
                timestamp_ms: idx * 30,
            };
            assert!(chunker.push_frame(&frame, false).is_none());
        }

        // Feed 50 speech frames (1500 ms).
        for idx in 12..62u64 {
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: vec![0.15f32; SAMPLES_PER_FRAME],
                timestamp_ms: idx * 30,
            };
            assert!(chunker.push_frame(&frame, true).is_none());
        }

        // Feed a 300 ms inter-word micro-pause (10 silence frames, well below 900 ms hangover).
        // These frames MUST be preserved inside the burst rather than spliced out.
        for idx in 62..72u64 {
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: vec![0.0005f32; SAMPLES_PER_FRAME],
                timestamp_ms: idx * 30,
            };
            assert!(chunker.push_frame(&frame, false).is_none());
        }

        // Feed 40 more speech frames (1200 ms) so active duration exceeds min_burst_ms (2500 ms).
        for idx in 72..112u64 {
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: vec![0.20f32; SAMPLES_PER_FRAME],
                timestamp_ms: idx * 30,
            };
            assert!(chunker.push_frame(&frame, true).is_none());
        }

        // Feed 30 silence frames (900 ms) to trigger hangover emission.
        let mut emitted = None;
        for idx in 112..142u64 {
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: vec![0.0f32; SAMPLES_PER_FRAME],
                timestamp_ms: idx * 30,
            };
            if let Some(burst) = chunker.push_frame(&frame, false) {
                emitted = Some(burst);
                break;
            }
        }

        let burst = emitted.expect("expected burst emission after 900 ms hangover");
        // Pre-roll kept last 10 of 12 silence frames -> starts at frame 2 (ts = 60 ms).
        assert_eq!(burst.start_ms, 60);
        assert_eq!(burst.end_ms, 112 * 30);
        // Total frames = 10 (pre-roll) + 50 (speech) + 10 (inter-word pause) + 40 (speech) + 30 (hangover) = 140 frames
        // plus 180 ms trailing zero padding (2880 samples).
        let expected_samples = 140 * SAMPLES_PER_FRAME + (16_000 * 180) / 1000;
        assert_eq!(burst.samples.len(), expected_samples);
        // Verify first pre-roll sample came from frame 2 (val = 0.0003).
        assert!((burst.samples[0] - 0.0003).abs() < 1e-6);
        // Verify inter-word micro-pause at frame offset 60 (10 pre-roll + 50 speech) was preserved.
        let pause_offset = 60 * SAMPLES_PER_FRAME;
        assert!((burst.samples[pause_offset] - 0.0005).abs() < 1e-6);
        // Verify trailing 180 ms padding is zero.
        assert!(burst.samples[burst.samples.len() - 2880..]
            .iter()
            .all(|&s| s == 0.0));
    }
}
