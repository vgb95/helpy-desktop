pub mod stt;
pub mod vad;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::audio::{AudioCapturer, AudioFrame, AudioLevels};
use crate::db::repository::MeetingRepository;
use crate::domain::{Meeting, MeetingStatus, Speaker};
use crate::error::{HelpyError, HelpyResult};

pub use stt::{
    clean_whisper_output, sanitize_whisper_output, AppleSpeechStt, BundledLocalStt,
    CloudWhisperStt, DeterministicMockStt, SttEngine, WhisperBackend, WhisperLocalStt,
    WhisperModelVariant, DEFAULT_GROQ_STT_MODEL, DEFAULT_GROQ_STT_URL, DEFAULT_OPENAI_STT_MODEL,
    DEFAULT_OPENAI_STT_URL,
};
pub use vad::{
    AdaptiveFrameVad, SileroOnnxVad, SpeechBurst, SpeechChunker, SpeechChunkerConfig, VadEngine,
};

struct WorkerOutput {
    vad_me: Box<dyn VadEngine>,
    vad_others: Box<dyn VadEngine>,
    chunker: SpeechChunker,
    error: Option<HelpyError>,
}

/// Orchestrates dual-channel audio capture, per-track VAD, 15-30s burst chunking,
/// local STT transcription, non-blocking manual notes, and SQLite transcript persistence.
pub struct AudioInferencePipeline {
    repo: MeetingRepository,
    meeting_id: String,
    capturer: Box<dyn AudioCapturer>,
    vad_me: Option<Box<dyn VadEngine>>,
    vad_others: Option<Box<dyn VadEngine>>,
    stt: Arc<Mutex<Box<dyn SttEngine>>>,
    stt_loaded_flag: Arc<AtomicBool>,
    chunker_config: SpeechChunkerConfig,
    worker: Option<JoinHandle<WorkerOutput>>,
    drained_signal: Arc<(Mutex<bool>, Condvar)>,
    frames_processed: Arc<AtomicU64>,
}

impl AudioInferencePipeline {
    /// Creates a new audio inference pipeline for an existing `IDLE` meeting.
    pub fn new(
        repo: MeetingRepository,
        meeting_id: impl Into<String>,
        capturer: Box<dyn AudioCapturer>,
        vad_me: Box<dyn VadEngine>,
        vad_others: Box<dyn VadEngine>,
        stt: Box<dyn SttEngine>,
        chunker_config: SpeechChunkerConfig,
    ) -> Self {
        let initial_loaded = stt.is_loaded();
        Self {
            repo,
            meeting_id: meeting_id.into(),
            capturer,
            vad_me: Some(vad_me),
            vad_others: Some(vad_others),
            stt: Arc::new(Mutex::new(stt)),
            stt_loaded_flag: Arc::new(AtomicBool::new(initial_loaded)),
            chunker_config,
            worker: None,
            drained_signal: Arc::new((Mutex::new(false), Condvar::new())),
            frames_processed: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Transitions the meeting to `RECORDING`, loads the STT engine, and starts capture.
    pub fn start(&mut self) -> HelpyResult<()> {
        if self.worker.is_some() {
            return Err(HelpyError::Inference(
                "AudioInferencePipeline is already running".to_string(),
            ));
        }

        let mut vad_me = self.vad_me.take().ok_or_else(|| {
            HelpyError::Inference("missing VAD engine for Speaker::Me".to_string())
        })?;
        let mut vad_others = self.vad_others.take().ok_or_else(|| {
            HelpyError::Inference("missing VAD engine for Speaker::Others".to_string())
        })?;
        vad_me.reset();
        vad_others.reset();

        self.repo
            .transition_meeting_status(&self.meeting_id, MeetingStatus::Recording)?;

        {
            let mut stt_guard = self.stt.lock().map_err(|_| {
                HelpyError::Inference("STT engine mutex poisoned during start".to_string())
            })?;
            if let Err(err) = stt_guard.load() {
                self.vad_me = Some(vad_me);
                self.vad_others = Some(vad_others);
                let _ = self
                    .repo
                    .fail_meeting(&self.meeting_id, &err.to_string());
                return Err(err);
            }
            self.stt_loaded_flag
                .store(stt_guard.is_loaded(), Ordering::Release);
        }

        if let Ok(mut drained) = self.drained_signal.0.lock() {
            *drained = false;
        }
        self.frames_processed.store(0, Ordering::Release);

        let (frame_tx, frame_rx) = mpsc::channel::<AudioFrame>();
        if let Err(err) = self.capturer.start(frame_tx) {
            if let Ok(mut stt_guard) = self.stt.lock() {
                stt_guard.unload();
                self.stt_loaded_flag.store(false, Ordering::Release);
            }
            self.vad_me = Some(vad_me);
            self.vad_others = Some(vad_others);
            let _ = self
                .repo
                .fail_meeting(&self.meeting_id, &err.to_string());
            return Err(err);
        }

        let stt = Arc::clone(&self.stt);
        let repo = self.repo.clone();
        let meeting_id = self.meeting_id.clone();
        let chunker_config = self.chunker_config;
        let drained_signal = Arc::clone(&self.drained_signal);
        let frames_processed = Arc::clone(&self.frames_processed);

        let handle = thread::Builder::new()
            .name("helpy-audio-inference".to_string())
            .spawn(move || {
                let mut chunker = SpeechChunker::new(chunker_config);
                let mut first_error: Option<HelpyError> = None;
                let (burst_tx, burst_rx) = mpsc::sync_channel::<SpeechBurst>(16);

                let stt_handle = thread::Builder::new()
                    .name("helpy-stt-worker".to_string())
                    .spawn(move || {
                        let mut stt_err: Option<HelpyError> = None;
                        while let Ok(burst) = burst_rx.recv() {
                            if stt_err.is_some() {
                                continue;
                            }
                            if let Err(err) =
                                transcribe_and_persist(&stt, &repo, &meeting_id, &burst)
                            {
                                stt_err = Some(err);
                            }
                        }
                        stt_err
                    })
                    .ok();

                while let Ok(frame) = frame_rx.recv() {
                    frames_processed.fetch_add(1, Ordering::AcqRel);
                    if first_error.is_some() {
                        continue;
                    }

                    let vad_res = match frame.speaker {
                        Speaker::Me => vad_me.is_speech(&frame.samples),
                        Speaker::Others => vad_others.is_speech(&frame.samples),
                    };

                    let is_speech = match vad_res {
                        Ok(val) => val,
                        Err(err) => {
                            first_error = Some(err);
                            continue;
                        }
                    };

                    if let Some(burst) = chunker.push_frame(&frame, is_speech) {
                        if burst_tx.send(burst).is_err() && first_error.is_none() {
                            first_error = Some(HelpyError::Inference(
                                "STT worker channel disconnected".to_string(),
                            ));
                        }
                    }
                }

                drop(burst_tx);
                if let Some(stt_worker) = stt_handle {
                    if let Ok(Some(stt_err)) = stt_worker.join() {
                        if first_error.is_none() {
                            first_error = Some(stt_err);
                        }
                    }
                }

                if let Ok(mut drained) = drained_signal.0.lock() {
                    *drained = true;
                    drained_signal.1.notify_all();
                }

                WorkerOutput {
                    vad_me,
                    vad_others,
                    chunker,
                    error: first_error,
                }
            })
            .map_err(|e| {
                HelpyError::Inference(format!("failed to spawn inference worker thread: {e}"))
            })?;

        self.worker = Some(handle);
        Ok(())
    }

    /// Updates manual Markdown notes concurrently during `RECORDING` without blocking capture.
    pub fn update_manual_notes(&self, markdown_notes: &str) -> HelpyResult<Meeting> {
        self.repo.update_manual_notes(&self.meeting_id, markdown_notes)
    }

    /// Returns the instantaneous mic and system RMS levels from the active capturer.
    pub fn levels(&self) -> AudioLevels {
        self.capturer.levels()
    }

    /// Returns `true` if the local STT model is currently loaded.
    pub fn stt_loaded(&self) -> bool {
        self.stt_loaded_flag.load(Ordering::Acquire)
    }

    /// Returns the number of audio frames processed by the inference worker so far.
    pub fn frames_processed(&self) -> u64 {
        self.frames_processed.load(Ordering::Acquire)
    }

    /// Waits until a finite audio source (such as `WavFileAudioCapturer`) finishes
    /// and the inference worker has processed all queued frames.
    pub fn wait_until_drained(&self, timeout: Duration) -> bool {
        let Ok(mut drained) = self.drained_signal.0.lock() else {
            return false;
        };
        let deadline = Instant::now() + timeout;
        while !*drained {
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let remaining = deadline.saturating_duration_since(now);
            let (guard, wait_res) = match self.drained_signal.1.wait_timeout(drained, remaining) {
                Ok(pair) => pair,
                Err(_) => return false,
            };
            drained = guard;
            if wait_res.timed_out() && !*drained {
                return false;
            }
        }
        true
    }

    /// Stops capture, transitions `RECORDING -> FINALIZING_TRANSCRIPT`, flushes remaining
    /// voiced buffers, persists final segments, and unloads the STT model before returning.
    pub fn stop(&mut self) -> HelpyResult<Meeting> {
        let stop_capturer_res = self.capturer.stop();

        let worker_out = if let Some(handle) = self.worker.take() {
            Some(handle.join().map_err(|_| {
                HelpyError::Inference("audio inference worker thread panicked".to_string())
            })?)
        } else {
            None
        };

        let mut pending_bursts = Vec::new();
        let mut worker_err = None;
        if let Some(mut out) = worker_out {
            pending_bursts = out.chunker.flush_all();
            worker_err = out.error;
            self.vad_me = Some(out.vad_me);
            self.vad_others = Some(out.vad_others);
        }

        let finalize_res = (|| -> HelpyResult<Meeting> {
            stop_capturer_res?;
            if let Some(err) = worker_err {
                return Err(err);
            }

            self.repo
                .transition_meeting_status(&self.meeting_id, MeetingStatus::FinalizingTranscript)?;

            for burst in &pending_bursts {
                transcribe_and_persist(&self.stt, &self.repo, &self.meeting_id, burst)?;
            }

            self.repo.get_meeting(&self.meeting_id)
        })();

        // Always unload STT on Stop so no STT model remains in RAM.
        if let Ok(mut stt_guard) = self.stt.lock() {
            stt_guard.unload();
            self.stt_loaded_flag
                .store(stt_guard.is_loaded(), Ordering::Release);
        } else {
            self.stt_loaded_flag.store(false, Ordering::Release);
        }

        if let Err(ref err) = finalize_res {
            let _ = self.repo.fail_meeting(&self.meeting_id, &err.to_string());
        }

        finalize_res
    }
}

impl Drop for AudioInferencePipeline {
    fn drop(&mut self) {
        let _ = self.capturer.stop();
        if let Some(handle) = self.worker.take() {
            if let Ok(out) = handle.join() {
                self.vad_me = Some(out.vad_me);
                self.vad_others = Some(out.vad_others);
            }
        }
        if let Ok(mut stt_guard) = self.stt.lock() {
            stt_guard.unload();
        }
        self.stt_loaded_flag.store(false, Ordering::Release);
    }
}

fn transcribe_and_persist(
    stt: &Arc<Mutex<Box<dyn SttEngine>>>,
    repo: &MeetingRepository,
    meeting_id: &str,
    burst: &SpeechBurst,
) -> HelpyResult<()> {
    if burst.samples.is_empty() {
        return Ok(());
    }
    let transcript = {
        let mut guard = stt
            .lock()
            .map_err(|_| HelpyError::Inference("STT engine mutex poisoned".to_string()))?;
        guard.transcribe(burst)?
    };
    let trimmed = transcript.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    repo.append_transcript_segment(
        meeting_id,
        burst.speaker,
        burst.start_ms as i64,
        burst.end_ms as i64,
        trimmed,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    use tempfile::tempdir;

    use crate::audio::wav::WavFileAudioCapturer;
    use crate::audio::{
        compute_rms, AudioCapturer, AudioFrame, SAMPLES_PER_FRAME, TARGET_SAMPLE_RATE_HZ,
    };
    use crate::db::Database;
    use crate::domain::{MeetingStatus, Speaker};
    use crate::error::HelpyError;

    use super::*;

    fn fixture_path(filename: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join(filename)
    }

    fn synth_speech_frame(frame_idx: u64, f0: f32) -> Vec<f32> {
        let sr = TARGET_SAMPLE_RATE_HZ as f32;
        let offset = frame_idx as usize * SAMPLES_PER_FRAME;
        (0..SAMPLES_PER_FRAME)
            .map(|i| {
                let t = (offset + i) as f32 / sr;
                0.18 * (2.0 * PI * f0 * t).sin()
                    + 0.10 * (2.0 * PI * 2.0 * f0 * t).sin()
                    + 0.06 * (2.0 * PI * 3.0 * f0 * t).sin()
            })
            .collect()
    }

    #[test]
    fn phase2_wav_capturer_streams_dual_channels_at_16khz_mono() {
        let me_wav = fixture_path("sample_meeting_me.wav");
        let others_wav = fixture_path("sample_meeting_others.wav");
        assert!(me_wav.exists(), "missing {}", me_wav.display());
        assert!(others_wav.exists(), "missing {}", others_wav.display());

        let mut capturer = WavFileAudioCapturer::new(&me_wav, &others_wav, false);
        let (tx, rx) = mpsc::channel::<AudioFrame>();

        capturer.start(tx).unwrap();
        assert!(capturer.is_running());

        let mut me_frames = Vec::new();
        let mut others_frames = Vec::new();
        while let Ok(frame) = rx.recv_timeout(Duration::from_secs(5)) {
            assert_eq!(frame.samples.len(), SAMPLES_PER_FRAME);
            match frame.speaker {
                Speaker::Me => me_frames.push(frame),
                Speaker::Others => others_frames.push(frame),
            }
        }

        capturer.stop().unwrap();
        assert!(!capturer.is_running());

        // 22.0 seconds @ 30 ms/frame = 734 frames (733 full + 1 padded tail frame)
        assert!(
            me_frames.len() >= 730,
            "expected >= 730 Me frames, got {}",
            me_frames.len()
        );
        assert!(
            others_frames.len() >= 730,
            "expected >= 730 Others frames, got {}",
            others_frames.len()
        );

        // Verify timestamps advance monotonically in 30 ms steps
        assert_eq!(me_frames[0].timestamp_ms, 0);
        assert_eq!(me_frames[1].timestamp_ms, 30);
        assert_eq!(others_frames[0].timestamp_ms, 0);
        assert_eq!(others_frames[1].timestamp_ms, 30);

        // Verify initial silence window is near zero and voiced burst window has measurable RMS
        assert!(compute_rms(&me_frames[0].samples) < 0.001);
        assert!(compute_rms(&me_frames[100].samples) > 0.05);
        assert!(compute_rms(&others_frames[0].samples) < 0.001);
        assert!(compute_rms(&others_frames[120].samples) > 0.05);
    }

    #[test]
    fn phase2_vad_discards_silence_and_chunks_15_to_30s_bursts() {
        let mut vad = SileroOnnxVad::load_or_fallback(None).unwrap();
        assert!(vad.is_using_fallback());

        let mut chunker = SpeechChunker::new(SpeechChunkerConfig::default());
        let silence = vec![0.0f32; SAMPLES_PER_FRAME];

        // 1. Pure silence frames must be discarded and accumulate zero samples
        for idx in 0..100 {
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: silence.clone(),
                timestamp_ms: idx * 30,
            };
            let speech = vad.is_speech(&frame.samples).unwrap();
            assert!(!speech, "silence frame {idx} should not trigger speech");
            assert!(chunker.push_frame(&frame, speech).is_none());
        }
        assert_eq!(chunker.pending_samples(Speaker::Me), 0);

        // 2. Feed 16 seconds (534 frames) of voiced speech followed by 900 ms (30 frames) of silence
        let mut emitted = Vec::new();
        let base_idx = 100u64;
        for offset in 0..534u64 {
            let idx = base_idx + offset;
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: synth_speech_frame(idx, 140.0),
                timestamp_ms: idx * 30,
            };
            let speech = vad.is_speech(&frame.samples).unwrap();
            assert!(speech, "voiced frame {idx} should be detected as speech");
            if let Some(burst) = chunker.push_frame(&frame, speech) {
                emitted.push(burst);
            }
        }
        assert!(emitted.is_empty(), "burst should wait for hangover or max_burst_ms");

        for sil_offset in 0..30u64 {
            let idx = base_idx + 534 + sil_offset;
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: silence.clone(),
                timestamp_ms: idx * 30,
            };
            let speech = vad.is_speech(&frame.samples).unwrap();
            assert!(!speech);
            if let Some(burst) = chunker.push_frame(&frame, speech) {
                emitted.push(burst);
            }
        }

        assert_eq!(emitted.len(), 1);
        let duration_ms = emitted[0].end_ms - emitted[0].start_ms;
        assert!(
            (15_000..=30_000).contains(&duration_ms),
            "expected burst duration in 15..=30s, got {duration_ms}ms"
        );
        assert_eq!(chunker.pending_samples(Speaker::Me), 0);

        // 3. Continuous speech exceeding 30s must auto-emit at max_burst_ms (30_000 ms)
        let cont_start = 1000u64;
        let mut max_burst_emitted = Vec::new();
        for offset in 0..1010u64 {
            let idx = cont_start + offset;
            let frame = AudioFrame {
                speaker: Speaker::Others,
                samples: synth_speech_frame(idx, 195.0),
                timestamp_ms: idx * 30,
            };
            let speech = vad.is_speech(&frame.samples).unwrap();
            assert!(speech);
            if let Some(burst) = chunker.push_frame(&frame, speech) {
                max_burst_emitted.push(burst);
            }
        }
        assert_eq!(max_burst_emitted.len(), 1);
        assert_eq!(
            max_burst_emitted[0].end_ms - max_burst_emitted[0].start_ms,
            30_000
        );
        assert_eq!(max_burst_emitted[0].speaker, Speaker::Others);
    }

    #[test]
    fn phase2_silero_onnx_loader_handles_missing_and_invalid_model_cleanly() {
        let dir = tempdir().unwrap();
        let missing_path = dir.path().join("nonexistent_silero_vad.onnx");

        // Explicit ONNX load of missing file returns clean NotFound error
        let missing_err = SileroOnnxVad::from_onnx_path(&missing_path)
            .err()
            .expect("expected NotFound error for missing model");
        assert!(matches!(missing_err, HelpyError::NotFound(_)));

        // load_or_fallback cleanly switches to calibrated fallback when model file is absent
        let mut fallback_vad = SileroOnnxVad::load_or_fallback(Some(&missing_path)).unwrap();
        assert!(fallback_vad.is_using_fallback());
        assert!(!fallback_vad.is_speech(&vec![0.0; SAMPLES_PER_FRAME]).unwrap());
        assert!(fallback_vad.is_speech(&synth_speech_frame(0, 150.0)).unwrap());

        // Corrupt / invalid ONNX bytes return clean Inference error without panicking
        let invalid_path = dir.path().join("corrupt_silero_vad.onnx");
        std::fs::write(&invalid_path, b"not-a-valid-onnx-protobuf").unwrap();
        let corrupt_err = SileroOnnxVad::from_onnx_path(&invalid_path)
            .err()
            .expect("expected Inference error for corrupt model");
        assert!(matches!(corrupt_err, HelpyError::Inference(_)));

        let fallback_err = SileroOnnxVad::load_or_fallback(Some(&invalid_path))
            .err()
            .expect("expected Inference error when invalid model file exists");
        assert!(matches!(fallback_err, HelpyError::Inference(_)));
    }

    #[test]
    fn phase2_pipeline_persists_dual_speaker_segments_and_allows_concurrent_notes() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        repo.create_meeting("mtg-p2-pipeline", Some("Architecture Sync"), 1_700_000_100)
            .unwrap();

        let capturer = Box::new(WavFileAudioCapturer::new(
            fixture_path("sample_meeting_me.wav"),
            fixture_path("sample_meeting_others.wav"),
            false,
        ));
        let vad_me = Box::new(SileroOnnxVad::load_or_fallback(None).unwrap());
        let vad_others = Box::new(SileroOnnxVad::load_or_fallback(None).unwrap());
        let stt = Box::new(DeterministicMockStt::new(WhisperModelVariant::LargeV3TurboQ5));

        let mut pipeline = AudioInferencePipeline::new(
            repo.clone(),
            "mtg-p2-pipeline",
            capturer,
            vad_me,
            vad_others,
            stt,
            SpeechChunkerConfig::default(),
        );

        pipeline.start().unwrap();
        assert!(pipeline.stt_loaded());
        assert_eq!(
            repo.get_meeting("mtg-p2-pipeline").unwrap().status,
            MeetingStatus::Recording
        );

        // Concurrent non-blocking manual note update while recording
        let updated = pipeline
            .update_manual_notes("## Key Notes\n- Prioritize zero-bot local capture")
            .unwrap();
        assert!(updated.manual_notes.contains("Prioritize zero-bot local capture"));

        assert!(
            pipeline.wait_until_drained(Duration::from_secs(5)),
            "pipeline failed to drain WAV fixtures within timeout"
        );

        // Both speakers should already have their 15-30s burst segments persisted during RECORDING
        let mid_segments = repo.list_transcript_segments("mtg-p2-pipeline").unwrap();
        assert!(
            mid_segments.iter().any(|s| s.speaker == Speaker::Me),
            "expected at least one Speaker::Me segment before stop"
        );
        assert!(
            mid_segments.iter().any(|s| s.speaker == Speaker::Others),
            "expected at least one Speaker::Others segment before stop"
        );

        // Stop finalizes and flushes remaining segments
        let final_meeting = pipeline.stop().unwrap();
        assert_eq!(final_meeting.status, MeetingStatus::FinalizingTranscript);
        assert!(!pipeline.stt_loaded());
        assert!(final_meeting
            .manual_notes
            .contains("Prioritize zero-bot local capture"));

        let all_segments = repo.list_transcript_segments("mtg-p2-pipeline").unwrap();
        assert!(all_segments.len() > mid_segments.len());

        // Verify FTS5 indexes both manual notes and persisted transcript segments
        let fts_hits = repo.search_meetings_fts("quarterly budget").unwrap();
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].meeting.id, "mtg-p2-pipeline");
    }

    #[test]
    fn phase2_stop_flushes_pending_audio_and_unloads_stt_model() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        repo.create_meeting("mtg-p2-flush", Some("Flush Verification"), 1_700_000_200)
            .unwrap();

        let capturer = Box::new(WavFileAudioCapturer::new(
            fixture_path("sample_meeting_me.wav"),
            fixture_path("sample_meeting_others.wav"),
            false,
        ));
        let vad_me = Box::new(SileroOnnxVad::new_fallback());
        let vad_others = Box::new(SileroOnnxVad::new_fallback());
        let stt = Box::new(DeterministicMockStt::new(WhisperModelVariant::SmallQ5));

        let mut pipeline = AudioInferencePipeline::new(
            repo.clone(),
            "mtg-p2-flush",
            capturer,
            vad_me,
            vad_others,
            stt,
            SpeechChunkerConfig::default(),
        );

        pipeline.start().unwrap();
        assert!(pipeline.stt_loaded());
        assert!(pipeline.wait_until_drained(Duration::from_secs(5)));

        let before_stop = repo.list_transcript_segments("mtg-p2-flush").unwrap();
        // Primary 16s burst per speaker is persisted (2 segments); trailing <15s bursts stay pending
        assert_eq!(before_stop.len(), 2);

        let after_stop_meeting = pipeline.stop().unwrap();
        assert_eq!(
            after_stop_meeting.status,
            MeetingStatus::FinalizingTranscript
        );
        assert!(
            !pipeline.stt_loaded(),
            "STT model must be unloaded before stop() returns"
        );

        let after_stop = repo.list_transcript_segments("mtg-p2-flush").unwrap();
        // Trailing voiced bursts from both tracks must be flushed on Stop (2 + 2 = 4 segments)
        assert_eq!(
            after_stop.len(),
            4,
            "expected Stop to flush remaining voiced bursts from both speakers"
        );
        assert_eq!(
            after_stop.iter().filter(|s| s.speaker == Speaker::Me).count(),
            2
        );
        assert_eq!(
            after_stop
                .iter()
                .filter(|s| s.speaker == Speaker::Others)
                .count(),
            2
        );
    }

    #[test]
    fn v07_live_interactive_chunker_and_vad_emit_responsive_chunks() {
        let mut vad = SileroOnnxVad::load_or_live_fallback(None).unwrap();
        let mut chunker = SpeechChunker::new(SpeechChunkerConfig::live_interactive());
        let silence = vec![0.0f32; SAMPLES_PER_FRAME];

        let mut emitted = Vec::new();
        // 3.0s (100 frames) of soft speech followed by 960ms (32 frames) of silence
        for idx in 0..100u64 {
            let mut soft = synth_speech_frame(idx, 150.0);
            for sample in &mut soft {
                *sample *= 0.15;
            }
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: soft,
                timestamp_ms: idx * 30,
            };
            let is_speech = vad.is_speech(&frame.samples).unwrap();
            assert!(is_speech, "soft live speech frame {idx} should pass live VAD");
            if let Some(burst) = chunker.push_frame(&frame, is_speech) {
                emitted.push(burst);
            }
        }
        for sil in 0..32u64 {
            let idx = 100 + sil;
            let frame = AudioFrame {
                speaker: Speaker::Me,
                samples: silence.clone(),
                timestamp_ms: idx * 30,
            };
            let is_speech = vad.is_speech(&frame.samples).unwrap();
            if let Some(burst) = chunker.push_frame(&frame, is_speech) {
                emitted.push(burst);
            }
        }
        assert_eq!(emitted.len(), 1);
        let dur = emitted[0].end_ms - emitted[0].start_ms;
        assert!(
            (2_500..=14_000).contains(&dur),
            "expected responsive burst 2.5s..14s, got {dur}ms"
        );
    }
}
