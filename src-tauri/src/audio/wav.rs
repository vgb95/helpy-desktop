use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

use crate::audio::{
    compute_rms, AudioCapturer, AudioFrame, AudioLevels, FRAME_DURATION_MS, SAMPLES_PER_FRAME,
    TARGET_SAMPLE_RATE_HZ,
};
use crate::domain::Speaker;
use crate::error::{HelpyError, HelpyResult};

/// Downmixes interleaved multi-channel PCM samples into a mono slice by averaging channels.
pub fn downmix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    let mut mono = Vec::new();
    downmix_to_mono_into(interleaved, channels, &mut mono);
    mono
}

/// Same as [`downmix_to_mono`] but writes into a caller-owned buffer so realtime
/// callbacks can reuse their scratch allocation instead of allocating per buffer.
pub fn downmix_to_mono_into(interleaved: &[f32], channels: usize, mono: &mut Vec<f32>) {
    mono.clear();
    if channels <= 1 {
        mono.extend_from_slice(interleaved);
        return;
    }
    let scale = 1.0 / channels as f32;
    mono.reserve(interleaved.len() / channels);
    for chunk in interleaved.chunks_exact(channels) {
        let sum: f32 = chunk.iter().copied().sum();
        mono.push(sum * scale);
    }
}

/// Resamples mono PCM audio from `from_rate` to `to_rate`.
///
/// When downsampling (`from_rate > to_rate`), applies a Hann-windowed sinc low-pass
/// anti-aliasing filter so high-frequency content (e.g. Spanish sibilants) does not
/// alias into the speech band. When upsampling, uses linear interpolation.
pub fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    let mut out = Vec::new();
    resample_linear_into(samples, from_rate, to_rate, &mut out);
    out
}

/// Same as [`resample_linear`] but writes into a caller-owned buffer so realtime
/// callbacks can reuse their scratch allocation instead of allocating per buffer.
pub fn resample_linear_into(
    samples: &[f32],
    from_rate: u32,
    to_rate: u32,
    out: &mut Vec<f32>,
) {
    out.clear();
    if samples.is_empty() || from_rate == 0 || to_rate == 0 {
        return;
    }
    if from_rate == to_rate {
        out.extend_from_slice(samples);
        return;
    }
    let out_len = ((samples.len() as u64) * u64::from(to_rate) / u64::from(from_rate)).max(1) as usize;
    out.reserve(out_len);
    let ratio = f64::from(from_rate) / f64::from(to_rate);
    let last_idx = samples.len() - 1;

    if from_rate > to_rate {
        let fc = 0.45 / ratio;
        let radius = (4.0 * ratio).ceil().clamp(4.0, 24.0) as isize;
        let pi = std::f64::consts::PI;
        let max_idx = last_idx as isize;

        for i in 0..out_len {
            let src_pos = (i as f64) * ratio;
            let center = src_pos.round() as isize;
            let mut acc = 0.0f64;
            let mut w_sum = 0.0f64;

            for k in (center - radius)..=(center + radius) {
                let x = k as f64 - src_pos;
                let u = x / radius as f64;
                if u.abs() >= 1.0 {
                    continue;
                }
                let window = 0.5 * (1.0 + (pi * u).cos());
                let sinc = if x.abs() < 1e-9 {
                    2.0 * fc
                } else {
                    (2.0 * pi * fc * x).sin() / (pi * x)
                };
                let weight = window * sinc;
                let clamped_k = k.clamp(0, max_idx) as usize;
                acc += weight * f64::from(samples[clamped_k]);
                w_sum += weight;
            }

            if w_sum.abs() > 1e-9 {
                out.push((acc / w_sum) as f32);
            } else {
                let idx = (src_pos.floor() as usize).min(last_idx);
                out.push(samples[idx]);
            }
        }
        return;
    }

    for i in 0..out_len {
        let src_pos = (i as f64) * ratio;
        let idx = (src_pos.floor() as usize).min(last_idx);
        let frac = (src_pos - idx as f64) as f32;
        let s0 = samples[idx];
        let s1 = if idx < last_idx { samples[idx + 1] } else { s0 };
        out.push(s0 + (s1 - s0) * frac);
    }
}

/// Reads a WAV file from disk, normalizes samples to `f32`, downmixes to mono, and resamples to 16 kHz.
pub fn read_wav_as_16khz_mono(path: &Path) -> HelpyResult<Vec<f32>> {
    let mut reader = WavReader::open(path).map_err(|e| {
        HelpyError::Audio(format!("failed to open WAV file {}: {e}", path.display()))
    })?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        return Err(HelpyError::Audio(format!(
            "invalid WAV header in {}: channels={}, sample_rate={}",
            path.display(),
            spec.channels,
            spec.sample_rate
        )));
    }

    let interleaved: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| HelpyError::Audio(format!("failed reading float WAV samples: {e}")))?,
        (SampleFormat::Int, bits) if bits <= 16 => {
            let max_val = (1_i32 << (bits.saturating_sub(1).max(1))) as f32;
            reader
                .samples::<i16>()
                .map(|s| s.map(|v| f32::from(v) / max_val))
                .collect::<Result<Vec<f32>, _>>()
                .map_err(|e| HelpyError::Audio(format!("failed reading 16-bit WAV samples: {e}")))?
        }
        (SampleFormat::Int, bits) if bits <= 32 => {
            let max_val = (1_i64 << (bits - 1)) as f64;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| (f64::from(v) / max_val) as f32))
                .collect::<Result<Vec<f32>, _>>()
                .map_err(|e| HelpyError::Audio(format!("failed reading 32-bit WAV samples: {e}")))?
        }
        (fmt, bits) => {
            return Err(HelpyError::Audio(format!(
                "unsupported WAV sample format {:?} ({} bits) in {}",
                fmt,
                bits,
                path.display()
            )));
        }
    };

    let mono = downmix_to_mono(&interleaved, usize::from(spec.channels));
    Ok(resample_linear(&mono, spec.sample_rate, TARGET_SAMPLE_RATE_HZ))
}

/// Writes 16 kHz mono float samples as a 16-bit PCM WAV file.
pub fn write_16khz_mono_wav(path: &Path, samples: &[f32]) -> HelpyResult<()> {
    let spec = WavSpec {
        channels: 1,
        sample_rate: TARGET_SAMPLE_RATE_HZ,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).map_err(|e| {
        HelpyError::Audio(format!("failed to create WAV file {}: {e}", path.display()))
    })?;
    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let pcm = (clamped * f32::from(i16::MAX)).round() as i16;
        writer.write_sample(pcm).map_err(|e| {
            HelpyError::Audio(format!("failed to write WAV sample to {}: {e}", path.display()))
        })?;
    }
    writer.finalize().map_err(|e| {
        HelpyError::Audio(format!("failed to finalize WAV file {}: {e}", path.display()))
    })?;
    Ok(())
}

/// Deterministic dual-track `.wav` capturer for CI and offline integration testing.
pub struct WavFileAudioCapturer {
    me_wav_path: PathBuf,
    others_wav_path: PathBuf,
    realtime_pacing: bool,
    running: Arc<AtomicBool>,
    stop_signal: Arc<AtomicBool>,
    remaining_tracks: Arc<AtomicUsize>,
    mic_rms_bits: Arc<AtomicU32>,
    system_rms_bits: Arc<AtomicU32>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl WavFileAudioCapturer {
    /// Creates a new dual-track WAV capturer for `Speaker::Me` and `Speaker::Others`.
    pub fn new(
        me_wav_path: impl Into<PathBuf>,
        others_wav_path: impl Into<PathBuf>,
        realtime_pacing: bool,
    ) -> Self {
        Self {
            me_wav_path: me_wav_path.into(),
            others_wav_path: others_wav_path.into(),
            realtime_pacing,
            running: Arc::new(AtomicBool::new(false)),
            stop_signal: Arc::new(AtomicBool::new(false)),
            remaining_tracks: Arc::new(AtomicUsize::new(0)),
            mic_rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            system_rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            workers: Mutex::new(Vec::new()),
        }
    }

    fn spawn_track_worker(
        speaker: Speaker,
        samples: Vec<f32>,
        realtime_pacing: bool,
        tx: Sender<AudioFrame>,
        stop_signal: Arc<AtomicBool>,
        remaining_tracks: Arc<AtomicUsize>,
        rms_bits: Arc<AtomicU32>,
    ) -> HelpyResult<JoinHandle<()>> {
        thread::Builder::new()
            .name(format!("helpy-wav-{}", speaker.as_str()))
            .spawn(move || {
                let mut frame_index: u64 = 0;
                for chunk in samples.chunks(SAMPLES_PER_FRAME) {
                    if stop_signal.load(Ordering::Acquire) {
                        break;
                    }
                    let mut frame_samples = Vec::with_capacity(SAMPLES_PER_FRAME);
                    frame_samples.extend_from_slice(chunk);
                    if frame_samples.len() < SAMPLES_PER_FRAME {
                        frame_samples.resize(SAMPLES_PER_FRAME, 0.0);
                    }
                    let rms = compute_rms(&frame_samples);
                    rms_bits.store(rms.to_bits(), Ordering::Release);

                    let frame = AudioFrame {
                        speaker,
                        samples: frame_samples,
                        timestamp_ms: frame_index * FRAME_DURATION_MS,
                    };
                    if tx.send(frame).is_err() {
                        break;
                    }
                    frame_index += 1;

                    if realtime_pacing {
                        thread::sleep(Duration::from_millis(FRAME_DURATION_MS));
                    }
                }
                rms_bits.store(0.0f32.to_bits(), Ordering::Release);
                remaining_tracks.fetch_sub(1, Ordering::AcqRel);
            })
            .map_err(|e| HelpyError::Audio(format!("failed to spawn WAV worker thread: {e}")))
    }
}

impl AudioCapturer for WavFileAudioCapturer {
    fn start(&mut self, frame_tx: Sender<AudioFrame>) -> HelpyResult<()> {
        if self.running.load(Ordering::Acquire) {
            return Err(HelpyError::Audio(
                "WavFileAudioCapturer is already running".to_string(),
            ));
        }

        let me_samples = read_wav_as_16khz_mono(&self.me_wav_path)?;
        let others_samples = read_wav_as_16khz_mono(&self.others_wav_path)?;

        self.stop_signal.store(false, Ordering::Release);
        self.remaining_tracks.store(2, Ordering::Release);
        self.mic_rms_bits.store(0.0f32.to_bits(), Ordering::Release);
        self.system_rms_bits
            .store(0.0f32.to_bits(), Ordering::Release);

        let me_handle = Self::spawn_track_worker(
            Speaker::Me,
            me_samples,
            self.realtime_pacing,
            frame_tx.clone(),
            Arc::clone(&self.stop_signal),
            Arc::clone(&self.remaining_tracks),
            Arc::clone(&self.mic_rms_bits),
        )?;

        let others_handle = Self::spawn_track_worker(
            Speaker::Others,
            others_samples,
            self.realtime_pacing,
            frame_tx,
            Arc::clone(&self.stop_signal),
            Arc::clone(&self.remaining_tracks),
            Arc::clone(&self.system_rms_bits),
        )?;

        let mut workers = self
            .workers
            .lock()
            .map_err(|_| HelpyError::Audio("WAV capturer worker mutex poisoned".to_string()))?;
        workers.push(me_handle);
        workers.push(others_handle);
        self.running.store(true, Ordering::Release);
        Ok(())
    }

    fn stop(&mut self) -> HelpyResult<()> {
        self.stop_signal.store(true, Ordering::Release);
        let handles = {
            let mut workers = self
                .workers
                .lock()
                .map_err(|_| HelpyError::Audio("WAV capturer worker mutex poisoned".to_string()))?;
            std::mem::take(&mut *workers)
        };
        for handle in handles {
            let _ = handle.join();
        }
        self.running.store(false, Ordering::Release);
        self.mic_rms_bits.store(0.0f32.to_bits(), Ordering::Release);
        self.system_rms_bits
            .store(0.0f32.to_bits(), Ordering::Release);
        Ok(())
    }

    fn levels(&self) -> AudioLevels {
        AudioLevels {
            mic_rms: f32::from_bits(self.mic_rms_bits.load(Ordering::Acquire)),
            system_rms: f32::from_bits(self.system_rms_bits.load(Ordering::Acquire)),
            system_audio_active: true,
        }
    }

    fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    fn is_exhausted(&self) -> bool {
        self.running.load(Ordering::Acquire) && self.remaining_tracks.load(Ordering::Acquire) == 0
    }
}

impl Drop for WavFileAudioCapturer {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn anti_aliased_downsampling_preserves_speech_and_attenuates_aliasing() {
        // 1. 1 kHz tone at 48 kHz -> 16 kHz must preserve amplitude accurately.
        let sr_in = 48_000usize;
        let duration_samples = sr_in / 2; // 0.5 s
        let speech_tone: Vec<f32> = (0..duration_samples)
            .map(|i| 0.5 * (2.0 * PI * 1_000.0 * (i as f32) / sr_in as f32).sin())
            .collect();
        let down_speech = resample_linear(&speech_tone, 48_000, 16_000);
        assert_eq!(down_speech.len(), 8_000);
        // Trim edges to measure steady-state RMS.
        let in_rms = compute_rms(&speech_tone[1200..speech_tone.len() - 1200]);
        let out_rms = compute_rms(&down_speech[400..down_speech.len() - 400]);
        assert!(
            (out_rms - in_rms).abs() < 0.03,
            "1 kHz tone RMS distorted: in={in_rms}, out={out_rms}"
        );

        // 2. 14 kHz tone at 48 kHz (above 8 kHz Nyquist for 16 kHz output) must be strongly attenuated.
        let alias_tone: Vec<f32> = (0..duration_samples)
            .map(|i| 0.5 * (2.0 * PI * 14_000.0 * (i as f32) / sr_in as f32).sin())
            .collect();
        let down_alias = resample_linear(&alias_tone, 48_000, 16_000);
        let alias_out_rms = compute_rms(&down_alias[400..down_alias.len() - 400]);
        assert!(
            alias_out_rms < 0.02,
            "expected >= 25 dB attenuation for 14 kHz tone, got rms={alias_out_rms}"
        );
    }

    #[test]
    fn downmix_to_mono_averages_stereo_channels_cleanly() {
        let stereo = vec![0.4f32, -0.2f32, 0.8f32, 0.2f32];
        let mono = downmix_to_mono(&stereo, 2);
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 0.1).abs() < 1e-6);
        assert!((mono[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn reusable_downmix_buffer_matches_allocating_variant_and_drops_stale_tail() {
        let stereo: Vec<f32> = (0..64).map(|i| (i as f32) * 0.01 - 0.3).collect();
        let mut scratch = vec![9.0f32; 128];
        downmix_to_mono_into(&stereo, 2, &mut scratch);
        assert_eq!(scratch, downmix_to_mono(&stereo, 2));

        // A shorter second call must fully replace the previous contents.
        downmix_to_mono_into(&stereo[..8], 2, &mut scratch);
        assert_eq!(scratch, downmix_to_mono(&stereo[..8], 2));
    }

    #[test]
    fn reusable_resample_buffer_matches_allocating_variant_for_up_and_down_sampling() {
        let signal: Vec<f32> = (0..480)
            .map(|i| 0.5 * (2.0 * PI * 440.0 * (i as f32) / 48_000.0).sin())
            .collect();
        let mut scratch = Vec::new();
        for (from, to) in [(48_000u32, 16_000u32), (16_000, 48_000), (44_100, 16_000)] {
            resample_linear_into(&signal, from, to, &mut scratch);
            assert_eq!(scratch, resample_linear(&signal, from, to));
        }

        // Empty input clears the reused buffer instead of keeping stale samples.
        resample_linear_into(&[], 48_000, 16_000, &mut scratch);
        assert!(scratch.is_empty());
    }
}
