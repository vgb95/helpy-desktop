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
    if channels <= 1 {
        return interleaved.to_vec();
    }
    let frames = interleaved.len() / channels;
    let mut mono = Vec::with_capacity(frames);
    let scale = 1.0 / channels as f32;
    for chunk in interleaved.chunks_exact(channels) {
        let sum: f32 = chunk.iter().copied().sum();
        mono.push(sum * scale);
    }
    mono
}

/// Resamples mono PCM audio from `from_rate` to `to_rate` using linear interpolation.
pub fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if samples.is_empty() || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    if from_rate == to_rate {
        return samples.to_vec();
    }
    let out_len = ((samples.len() as u64) * u64::from(to_rate) / u64::from(from_rate)).max(1) as usize;
    let mut out = Vec::with_capacity(out_len);
    let ratio = f64::from(from_rate) / f64::from(to_rate);
    let last_idx = samples.len() - 1;

    for i in 0..out_len {
        let src_pos = (i as f64) * ratio;
        let idx = (src_pos.floor() as usize).min(last_idx);
        let frac = (src_pos - idx as f64) as f32;
        let s0 = samples[idx];
        let s1 = if idx < last_idx { samples[idx + 1] } else { s0 };
        out.push(s0 + (s1 - s0) * frac);
    }
    out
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
