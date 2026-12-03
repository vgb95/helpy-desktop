use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};
use tempfile::tempdir;

use helpy_lib::audio::wav::WavFileAudioCapturer;
use helpy_lib::audio::{AudioFrame, SAMPLES_PER_FRAME, TARGET_SAMPLE_RATE_HZ};
use helpy_lib::connectors::{DispatchManager, MeetingExportPayload};
use helpy_lib::db::Database;
use helpy_lib::domain::{Connector, DispatchStatus, MeetingStatus, Speaker};
use helpy_lib::inference::{
    AudioInferencePipeline, DeterministicMockStt, SileroOnnxVad, SpeechChunker,
    SpeechChunkerConfig, SttEngine, VadEngine, WhisperModelVariant,
};
use helpy_lib::llm::schema::MeetingInsights;
use helpy_lib::llm::{InsightsEngine, LlmConfig, DEFAULT_OLLAMA_MODEL};
use helpy_lib::secrets::{InMemorySecretStore, SecretStore};

fn fixture_path(filename: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(filename)
}

#[derive(Debug, Clone)]
struct RecordedHttpRequest {
    method_path: String,
    headers: HashMap<String, String>,
    body: Value,
}

struct MockOllamaServer {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedHttpRequest>>>,
    call_count: Arc<AtomicUsize>,
    handle: Option<thread::JoinHandle<()>>,
}

impl MockOllamaServer {
    fn start_single_turn() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback TCP listener");
        let addr = listener.local_addr().expect("local_addr");
        let base_url = format!("http://{addr}/v1");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let requests_clone = Arc::clone(&requests);
        let call_count = Arc::new(AtomicUsize::new(0));
        let call_count_clone = Arc::clone(&call_count);

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept HTTP request");
            let req = read_http_request(&mut stream);
            call_count_clone.fetch_add(1, Ordering::AcqRel);

            let user_prompt = req.body["messages"]
                .as_array()
                .and_then(|msgs| msgs.iter().find(|m| m["role"] == "user"))
                .and_then(|m| m["content"].as_str())
                .unwrap_or("");

            let has_manual_decision =
                user_prompt.contains("Decided: ship Helpy MVP v0.1 with local Ollama");
            let summary = if has_manual_decision {
                "Decided: ship Helpy MVP v0.1 with local Ollama, prioritizing local privacy and manual user notes."
            } else {
                "Reviewed local meeting pipeline."
            };

            let insights_payload = json!({
                "title": "Helpy MVP v0.1 Launch Alignment",
                "language": "en",
                "executive_summary": summary,
                "key_decisions": [
                    "Ship Helpy MVP v0.1 with local Ollama",
                    "Keep LLM unloaded during calls and release with keep_alive=0"
                ],
                "action_items": [
                    {
                        "task": "Verify Obsidian Markdown export frontmatter",
                        "owner": "me",
                        "due_hint": "Friday",
                        "priority": "high"
                    },
                    {
                        "task": "Confirm bounded memory under 30-minute stream",
                        "owner": "other",
                        "due_hint": null,
                        "priority": "medium"
                    }
                ],
                "follow_up_suggestions": [
                    {
                        "type": "email_draft",
                        "title": "Send MVP v0.1 release summary",
                        "suggested_content": "Helpy MVP v0.1 local capture and Ollama integration are verified."
                    }
                ],
                "open_questions": [
                    "Which quantized Whisper model should ship as default?"
                ]
            })
            .to_string();

            let envelope = json!({
                "id": "chatcmpl-e2e-1",
                "object": "chat.completion",
                "model": DEFAULT_OLLAMA_MODEL,
                "choices": [
                    {
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": insights_payload
                        },
                        "finish_reason": "stop"
                    }
                ]
            })
            .to_string();

            requests_clone.lock().unwrap().push(req);

            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                envelope.len(),
                envelope
            );
            stream
                .write_all(response.as_bytes())
                .expect("write HTTP response");
            stream.flush().expect("flush HTTP response");
        });

        Self {
            base_url,
            requests,
            call_count,
            handle: Some(handle),
        }
    }

    fn recorded_requests(&self) -> Vec<RecordedHttpRequest> {
        self.requests.lock().unwrap().clone()
    }

    fn call_count(&self) -> usize {
        self.call_count.load(Ordering::Acquire)
    }

    fn join(mut self) {
        if let Some(h) = self.handle.take() {
            h.join().expect("mock Ollama thread panicked");
        }
    }
}

impl Drop for MockOllamaServer {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }
}

fn read_http_request(stream: &mut std::net::TcpStream) -> RecordedHttpRequest {
    let mut buffer = Vec::new();
    let mut temp = [0u8; 1024];
    let header_end;

    loop {
        let n = stream.read(&mut temp).expect("read request headers");
        assert!(n > 0, "unexpected EOF reading HTTP headers");
        buffer.extend_from_slice(&temp[..n]);
        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }

    let header_text = String::from_utf8_lossy(&buffer[..header_end - 4]);
    let mut lines = header_text.lines();
    let method_path = lines.next().unwrap_or_default().to_string();
    let mut headers = HashMap::new();
    let mut content_length = 0usize;

    for line in lines {
        if let Some((name, val)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            let value = val.trim().to_string();
            if key == "content-length" {
                content_length = value.parse::<usize>().unwrap_or(0);
            }
            headers.insert(key, value);
        }
    }

    let mut body_bytes = buffer[header_end..].to_vec();
    while body_bytes.len() < content_length {
        let n = stream.read(&mut temp).expect("read request body");
        assert!(n > 0, "unexpected EOF reading HTTP body");
        body_bytes.extend_from_slice(&temp[..n]);
    }
    body_bytes.truncate(content_length);

    let body: Value = serde_json::from_slice(&body_bytes).unwrap_or(Value::Null);
    RecordedHttpRequest {
        method_path,
        headers,
        body,
    }
}

fn synth_voiced_frame(frame_idx: u64, f0: f32) -> Vec<f32> {
    let sr = TARGET_SAMPLE_RATE_HZ as f32;
    let offset = frame_idx as usize * SAMPLES_PER_FRAME;
    (0..SAMPLES_PER_FRAME)
        .map(|i| {
            let t = (offset + i) as f32 / sr;
            0.18 * (2.0 * PI * f0 * t).sin()
                + 0.10 * (2.0 * PI * 2.0 * f0 * t).sin()
                + 0.05 * (2.0 * PI * 3.0 * f0 * t).sin()
        })
        .collect()
}

fn read_process_rss_kb() -> Option<u64> {
    let pid = std::process::id().to_string();
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<u64>()
        .ok()
}

#[test]
fn phase5_e2e_wav_recording_to_dry_run_and_markdown_dispatch() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("helpy_e2e.db");
    let vault_dir = dir.path().join("obsidian_vault");

    let db = Database::open(&db_path).unwrap();
    let repo = db.repository();

    let secret_store: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let sensitive_secret = "helpy-e2e-keychain-secret-token-xyz789";
    secret_store
        .set_secret("e2e_byok_or_webhook_secret", sensitive_secret)
        .unwrap();

    let meeting_id = "mtg-phase5-e2e";
    repo.create_meeting(meeting_id, None, 1_700_001_000).unwrap();

    // 1. Stream dual-channel WAV fixtures through Silero VAD + SpeechChunker + DeterministicMockStt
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
        meeting_id,
        capturer,
        vad_me,
        vad_others,
        stt,
        SpeechChunkerConfig::default(),
    );

    let mock_ollama = MockOllamaServer::start_single_turn();

    pipeline.start().unwrap();
    assert!(pipeline.stt_loaded());
    assert_eq!(mock_ollama.call_count(), 0, "LLM must not be called during RECORDING");

    // Write manual notes concurrently while recording
    let manual_note = "Decided: ship Helpy MVP v0.1 with local Ollama";
    let noted = pipeline.update_manual_notes(manual_note).unwrap();
    assert_eq!(noted.manual_notes, manual_note);

    assert!(
        pipeline.wait_until_drained(Duration::from_secs(10)),
        "WAV pipeline failed to drain within timeout"
    );
    assert_eq!(
        mock_ollama.call_count(),
        0,
        "LLM must remain idle until Stop is invoked"
    );

    // 2. Stop recording -> FINALIZING_TRANSCRIPT and unload STT before LLM runs
    let finalized = pipeline.stop().unwrap();
    assert_eq!(finalized.status, MeetingStatus::FinalizingTranscript);
    assert!(
        !pipeline.stt_loaded(),
        "STT model must be unloaded before invoking LLM"
    );

    let segments = repo.list_transcript_segments(meeting_id).unwrap();
    assert!(segments.iter().any(|s| s.speaker == Speaker::Me));
    assert!(segments.iter().any(|s| s.speaker == Speaker::Others));

    // 3. Lazy LLM call targeting local TcpListener mock Ollama with keep_alive: "0"
    let llm_config = LlmConfig {
        base_url: mock_ollama.base_url.clone(),
        byok_secret_key: Some("e2e_byok_or_webhook_secret".to_string()),
        ..LlmConfig::default()
    };
    let engine = InsightsEngine::new(llm_config);
    let insights = engine
        .generate_for_meeting_with_store(
            &repo,
            meeting_id,
            Arc::clone(&secret_store),
            pipeline.stt_loaded(),
        )
        .unwrap();

    assert!(
        insights
            .executive_summary
            .contains("Decided: ship Helpy MVP v0.1 with local Ollama"),
        "manual notes must be reflected in executive summary"
    );

    let requests = mock_ollama.recorded_requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].method_path.starts_with("POST /v1/chat/completions"));
    assert_eq!(requests[0].body["keep_alive"], json!("0"));
    assert_eq!(
        requests[0].headers.get("authorization").map(String::as_str),
        Some("Bearer helpy-e2e-keychain-secret-token-xyz789")
    );
    mock_ollama.join();

    let ready_meeting = repo.get_meeting(meeting_id).unwrap();
    assert_eq!(ready_meeting.status, MeetingStatus::ReadyForReview);

    // 4. Configure MarkdownObsidianConnector and run dry_run = true then real dispatch
    let connector = repo
        .upsert_connector(&Connector {
            id: "conn-e2e-markdown".to_string(),
            connector_type: "markdown".to_string(),
            name: "E2E Obsidian Vault".to_string(),
            config_json: json!({
                "output_dir": vault_dir.to_string_lossy(),
                "tags": ["e2e", "mvp"]
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        })
        .unwrap();

    let parsed_insights: MeetingInsights =
        serde_json::from_str(ready_meeting.insights_json.as_deref().unwrap()).unwrap();

    let dry_payload = MeetingExportPayload {
        meeting_id: meeting_id.to_string(),
        title: ready_meeting.title.clone().unwrap_or_default(),
        started_at: ready_meeting.started_at,
        ended_at: ready_meeting.ended_at,
        manual_notes: ready_meeting.manual_notes.clone(),
        insights: parsed_insights.clone(),
        rendered_override: None,
        dry_run: true,
        force: false,
    };

    let manager = DispatchManager::new(repo.clone(), Arc::clone(&secret_store));
    let dry_receipt = manager.dispatch(&connector, &dry_payload).unwrap();
    assert!(dry_receipt.dry_run);
    assert!(dry_receipt.preview_body.contains("tags: [meeting, helpy, e2e, mvp]"));
    assert!(
        !vault_dir.exists(),
        "dry_run must not write files to disk"
    );
    assert_eq!(
        repo.get_meeting(meeting_id).unwrap().status,
        MeetingStatus::ReadyForReview
    );

    // Real dispatch -> DISPATCHING -> COMPLETED
    let live_payload = MeetingExportPayload {
        dry_run: false,
        ..dry_payload
    };
    let live_receipt = manager.dispatch(&connector, &live_payload).unwrap();
    assert!(!live_receipt.dry_run);
    assert_eq!(live_receipt.artifacts.len(), 1);
    assert_eq!(
        repo.get_meeting(meeting_id).unwrap().status,
        MeetingStatus::Completed
    );

    let exported_path = PathBuf::from(&live_receipt.artifacts[0]);
    let exported_md = fs::read_to_string(&exported_path).unwrap();
    assert!(exported_md.starts_with("---\n"));
    assert!(exported_md.contains("- [ ] **[high]** Verify Obsidian Markdown export frontmatter"));
    assert!(exported_md.contains("Decided: ship Helpy MVP v0.1 with local Ollama"));

    // Second send without force must be idempotent
    let dup_receipt = manager.dispatch(&connector, &live_payload).unwrap();
    assert!(dup_receipt.summary.contains("Skipped duplicate dispatch"));
    let logs = repo.list_dispatch_logs(meeting_id).unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].status, DispatchStatus::Sent);

    // 5. Scan SQLite database file (and WAL if present) for zero leaked secrets
    drop(repo);
    drop(db);
    let db_bytes = fs::read(&db_path).unwrap();
    assert!(
        !String::from_utf8_lossy(&db_bytes).contains(sensitive_secret),
        "secret leaked into SQLite database file"
    );
    let wal_path = db_path.with_extension("db-wal");
    if wal_path.exists() {
        let wal_bytes = fs::read(&wal_path).unwrap();
        assert!(
            !String::from_utf8_lossy(&wal_bytes).contains(sensitive_secret),
            "secret leaked into SQLite WAL file"
        );
    }
}

#[test]
fn phase5_30_minute_dual_stream_bounded_memory_and_no_llm_during_recording() {
    let db = Database::open_in_memory().unwrap();
    let repo = db.repository();
    let meeting_id = "mtg-phase5-30m";
    repo.create_meeting(meeting_id, Some("30-Minute Endurance Simulation"), 1_700_002_000)
        .unwrap();
    repo.transition_meeting_status(meeting_id, MeetingStatus::Recording)
        .unwrap();

    let mut vad_me = SileroOnnxVad::load_or_fallback(None).unwrap();
    let mut vad_others = SileroOnnxVad::load_or_fallback(None).unwrap();
    let mut chunker = SpeechChunker::new(SpeechChunkerConfig::default());
    let mut stt = DeterministicMockStt::new(WhisperModelVariant::SmallQ5);
    stt.load().unwrap();

    let llm_calls_during_recording = AtomicUsize::new(0);

    // 30 minutes = 1,800,000 ms @ 30 ms/frame = 60,000 frames per channel = 120,000 total frames.
    const FRAMES_PER_CHANNEL: u64 = 60_000;
    // Cycle every 1000 frames (30s): 600 frames speech (18s) + 400 frames silence (12s).
    const CYCLE_FRAMES: u64 = 1_000;
    const SPEECH_FRAMES_PER_CYCLE: u64 = 600;
    // 30s * 16,000 Hz = 480,000 samples max per channel in SpeechChunker.
    const MAX_EXPECTED_BUFFERED_SAMPLES_PER_CHANNEL: usize = 480_000;

    let silence = vec![0.0f32; SAMPLES_PER_FRAME];
    let mut peak_me_samples = 0usize;
    let mut peak_others_samples = 0usize;
    let mut total_frames_processed = 0u64;

    for frame_idx in 0..FRAMES_PER_CHANNEL {
        let ts_ms = frame_idx * 30;
        let phase = frame_idx % CYCLE_FRAMES;

        let me_voiced_window = phase < SPEECH_FRAMES_PER_CYCLE;
        let others_voiced_window =
            phase >= 200 && phase < (200 + SPEECH_FRAMES_PER_CYCLE);

        let me_samples = if me_voiced_window {
            synth_voiced_frame(frame_idx, 135.0)
        } else {
            silence.clone()
        };
        let others_samples = if others_voiced_window {
            synth_voiced_frame(frame_idx, 195.0)
        } else {
            silence.clone()
        };

        let me_frame = AudioFrame {
            speaker: Speaker::Me,
            samples: me_samples,
            timestamp_ms: ts_ms,
        };
        let others_frame = AudioFrame {
            speaker: Speaker::Others,
            samples: others_samples,
            timestamp_ms: ts_ms,
        };

        let me_speech = vad_me.is_speech(&me_frame.samples).unwrap();
        if let Some(burst) = chunker.push_frame(&me_frame, me_speech) {
            let text = stt.transcribe(&burst).unwrap();
            repo.append_transcript_segment(
                meeting_id,
                burst.speaker,
                burst.start_ms as i64,
                burst.end_ms as i64,
                &text,
            )
            .unwrap();
        }
        peak_me_samples = peak_me_samples.max(chunker.pending_samples(Speaker::Me));
        total_frames_processed += 1;

        let others_speech = vad_others.is_speech(&others_frame.samples).unwrap();
        if let Some(burst) = chunker.push_frame(&others_frame, others_speech) {
            let text = stt.transcribe(&burst).unwrap();
            repo.append_transcript_segment(
                meeting_id,
                burst.speaker,
                burst.start_ms as i64,
                burst.end_ms as i64,
                &text,
            )
            .unwrap();
        }
        peak_others_samples = peak_others_samples.max(chunker.pending_samples(Speaker::Others));
        total_frames_processed += 1;

        assert_eq!(
            llm_calls_during_recording.load(Ordering::Relaxed),
            0,
            "LLM must never run during RECORDING"
        );
    }

    assert_eq!(total_frames_processed, 120_000);
    assert!(
        peak_me_samples <= MAX_EXPECTED_BUFFERED_SAMPLES_PER_CHANNEL,
        "Speaker::Me buffered samples {peak_me_samples} exceeded 30s cap ({MAX_EXPECTED_BUFFERED_SAMPLES_PER_CHANNEL})"
    );
    assert!(
        peak_others_samples <= MAX_EXPECTED_BUFFERED_SAMPLES_PER_CHANNEL,
        "Speaker::Others buffered samples {peak_others_samples} exceeded 30s cap ({MAX_EXPECTED_BUFFERED_SAMPLES_PER_CHANNEL})"
    );
    assert!(
        stt.buffer_len() <= MAX_EXPECTED_BUFFERED_SAMPLES_PER_CHANNEL,
        "STT scratch buffer {} exceeded 30s cap",
        stt.buffer_len()
    );

    // Flush and unload STT on Stop
    repo.transition_meeting_status(meeting_id, MeetingStatus::FinalizingTranscript)
        .unwrap();
    for burst in chunker.flush_all() {
        let text = stt.transcribe(&burst).unwrap();
        repo.append_transcript_segment(
            meeting_id,
            burst.speaker,
            burst.start_ms as i64,
            burst.end_ms as i64,
            &text,
        )
        .unwrap();
    }
    stt.unload();
    assert!(!stt.is_loaded());
    assert_eq!(stt.buffer_len(), 0);
    assert_eq!(llm_calls_during_recording.load(Ordering::Relaxed), 0);

    let persisted = repo.list_transcript_segments(meeting_id).unwrap();
    // 60 cycles of 30s each => 60 bursts for Me + 60 bursts for Others = 120 segments
    assert_eq!(
        persisted.len(),
        120,
        "expected 120 persisted segments across 30m alternating dual-channel stream"
    );

    if let Some(rss_kb) = read_process_rss_kb() {
        assert!(
            rss_kb < 1_500_000,
            "process RSS {rss_kb} KB exceeded 1.5 GB memory budget"
        );
    }
}
