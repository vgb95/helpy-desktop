pub mod client;
pub mod prompt;
pub mod schema;

use std::sync::Arc;

use crate::db::repository::MeetingRepository;
use crate::domain::MeetingStatus;
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::{redact_secret, SecretStore};

pub use client::{
    LlmBackend, LlmConfig, LlmProvider, LlmRawResponse, OpenAiCompatibleLlmClient,
    DEFAULT_OLLAMA_BASE_URL, DEFAULT_OLLAMA_MODEL, DEFAULT_OPENROUTER_BASE_URL, GEMMA3_4B_MODEL,
    OPENROUTER_FREE_MODEL,
};
pub use prompt::{build_insights_messages, build_insights_messages_with_context, ChatMessage};
pub use schema::{
    extract_json_payload, insights_json_schema, parse_and_validate_insights, validate_insights,
    ActionItem, ActionOwner, ActionPriority, CalendarEventAction, EmailDraftAction,
    FollowUpSuggestion, MeetingInsights, MeetingLanguage, MessageDraftAction, ProposalDraftAction,
    ReminderTaskAction, SuggestionType,
};

/// Lazy LLM orchestrator that holds only configuration until post-Stop insight generation.
#[derive(Debug, Clone)]
pub struct InsightsEngine {
    config: LlmConfig,
}

impl InsightsEngine {
    /// Creates an `InsightsEngine` without initializing any HTTP client or loading any model.
    pub fn new(config: LlmConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &LlmConfig {
        &self.config
    }

    /// Generates and validates structured insights for a finalized meeting using an explicit `LlmProvider`.
    ///
    /// Enforces the sequential memory invariant: local STT must be unloaded (`stt_is_loaded == false`)
    /// before invoking the LLM. Retries up to `config.max_retries` times on malformed JSON or schema
    /// violations, passing validation feedback back to the model. On exhausted retries, transitions
    /// the meeting to `FAILED` with `last_valid_status = GENERATING_INSIGHTS` so the user can retry.
    pub fn generate_for_meeting(
        &self,
        repo: &MeetingRepository,
        meeting_id: &str,
        provider: &dyn LlmProvider,
        stt_is_loaded: bool,
    ) -> HelpyResult<MeetingInsights> {
        let known_contacts = repo.list_known_contact_names(25).unwrap_or_default();
        self.generate_for_meeting_with_context(
            repo,
            meeting_id,
            provider,
            stt_is_loaded,
            "auto",
            &known_contacts,
        )
    }

    /// Generates and validates structured insights with explicit UI language and known contact
    /// hints, grounding relative date expressions against `chrono::Local::now()`.
    pub fn generate_for_meeting_with_context(
        &self,
        repo: &MeetingRepository,
        meeting_id: &str,
        provider: &dyn LlmProvider,
        stt_is_loaded: bool,
        ui_language: &str,
        known_contacts: &[String],
    ) -> HelpyResult<MeetingInsights> {
        if stt_is_loaded {
            return Err(HelpyError::Inference(
                "cannot invoke LLM while local STT model is still loaded in memory".to_string(),
            ));
        }

        let meeting = repo.get_meeting(meeting_id)?;
        match meeting.status {
            MeetingStatus::FinalizingTranscript => {
                repo.transition_meeting_status(meeting_id, MeetingStatus::GeneratingInsights)?;
            }
            MeetingStatus::GeneratingInsights => {
                // Retry flow: `retry_meeting` already restored status to GENERATING_INSIGHTS.
            }
            other => {
                return Err(HelpyError::InvalidTransition {
                    from: other.to_string(),
                    to: MeetingStatus::GeneratingInsights.to_string(),
                });
            }
        }

        let segments = repo.list_transcript_segments(meeting_id)?;
        let schema = insights_json_schema();
        let now = chrono::Local::now();
        let now_local_iso = now.format("%Y-%m-%dT%H:%M:%S%:z").to_string();
        let weekday = now.format("%A").to_string();

        let mut repair_feedback: Option<String> = None;
        let mut last_error: Option<HelpyError> = None;

        for attempt in 0..=self.config.max_retries {
            let messages = build_insights_messages_with_context(
                &meeting.manual_notes,
                &segments,
                &now_local_iso,
                &weekday,
                ui_language,
                known_contacts,
                repair_feedback.as_deref(),
            );

            match provider.generate_raw(&messages, &schema) {
                Ok(raw) => match parse_and_validate_insights(&raw.content) {
                    Ok(mut insights) => {
                        insights.generation_source = Some(format!(
                            "{}:{}",
                            self.config.provider_label(),
                            self.config.model
                        ));
                        let insights_json = serde_json::to_string(&insights).map_err(|err| {
                            HelpyError::Llm(format!("failed to serialize validated insights: {err}"))
                        })?;

                        repo.set_insights_json(meeting_id, &insights_json)?;
                        if should_populate_title(meeting.title.as_deref()) {
                            repo.update_meeting_title(meeting_id, Some(&insights.title))?;
                        }
                        repo.sync_meeting_fts(meeting_id)?;
                        repo.transition_meeting_status(meeting_id, MeetingStatus::ReadyForReview)?;
                        return Ok(insights);
                    }
                    Err(validation_err) => {
                        let safe_msg = redact_secret(&validation_err.to_string());
                        tracing::warn!(
                            meeting_id = %meeting_id,
                            attempt = attempt + 1,
                            max_attempts = self.config.max_retries + 1,
                            "insights JSON validation failed: {safe_msg}"
                        );
                        repair_feedback = Some(safe_msg);
                        last_error = Some(validation_err);
                    }
                },
                Err(provider_err) => {
                    let safe_msg = redact_secret(&provider_err.to_string());
                    tracing::warn!(
                        meeting_id = %meeting_id,
                        attempt = attempt + 1,
                        max_attempts = self.config.max_retries + 1,
                        "LLM provider invocation failed: {safe_msg}"
                    );
                    last_error = Some(provider_err);
                }
            }
        }

        let final_err = last_error.unwrap_or_else(|| {
            HelpyError::Llm("insights generation failed with unknown error".to_string())
        });
        let safe_err_msg = redact_secret(&final_err.to_string());
        repo.fail_meeting(meeting_id, &safe_err_msg)?;
        Err(final_err)
    }

    /// Lazily constructs `OpenAiCompatibleLlmClient` with `secret_store` only after verifying
    /// STT is unloaded, then runs `generate_for_meeting`.
    pub fn generate_for_meeting_with_store(
        &self,
        repo: &MeetingRepository,
        meeting_id: &str,
        secret_store: Arc<dyn SecretStore>,
        stt_is_loaded: bool,
    ) -> HelpyResult<MeetingInsights> {
        if stt_is_loaded {
            return Err(HelpyError::Inference(
                "cannot invoke LLM while local STT model is still loaded in memory".to_string(),
            ));
        }
        let client = OpenAiCompatibleLlmClient::new(self.config.clone(), secret_store);
        self.generate_for_meeting(repo, meeting_id, &client, stt_is_loaded)
    }
}

fn should_populate_title(existing_title: Option<&str>) -> bool {
    match existing_title {
        None => true,
        Some(title) => {
            let trimmed = title.trim();
            trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("untitled")
                || trimmed.eq_ignore_ascii_case("untitled meeting")
                || trimmed.eq_ignore_ascii_case("new meeting")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{self, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use serde_json::{json, Value};

    use super::*;
    use crate::db::Database;
    use crate::domain::{MeetingStatus, Speaker, TranscriptSegment};
    use crate::error::HelpyError;
    use crate::secrets::InMemorySecretStore;

    #[derive(Debug, Clone)]
    struct RecordedHttpRequest {
        method_path: String,
        headers: HashMap<String, String>,
        body: Value,
    }

    struct MockHttpResponse {
        status_line: &'static str,
        body: String,
    }

    struct MockHttpServer {
        base_url: String,
        requests: Arc<Mutex<Vec<RecordedHttpRequest>>>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockHttpServer {
        fn start(responses: Vec<MockHttpResponse>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
            let addr = listener.local_addr().expect("local_addr");
            let base_url = format!("http://{addr}/v1");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let requests_clone = Arc::clone(&requests);

            let handle = thread::spawn(move || {
                for reply in responses {
                    let (mut stream, _) = listener.accept().expect("accept http connection");
                    let req = read_http_request(&mut stream);
                    requests_clone.lock().unwrap().push(req);

                    let response_bytes = format!(
                        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        reply.status_line,
                        reply.body.len(),
                        reply.body
                    );
                    stream
                        .write_all(response_bytes.as_bytes())
                        .expect("write mock http response");
                    stream.flush().expect("flush mock http response");
                }
            });

            Self {
                base_url,
                requests,
                handle: Some(handle),
            }
        }

        fn recorded_requests(&self) -> Vec<RecordedHttpRequest> {
            self.requests.lock().unwrap().clone()
        }

        fn join(mut self) {
            if let Some(h) = self.handle.take() {
                h.join().expect("mock http server thread panicked");
            }
        }
    }

    impl Drop for MockHttpServer {
        fn drop(&mut self) {
            if let Some(h) = self.handle.take() {
                // Only join if already finished; avoid hanging if a test errored early.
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
        let request_line = lines.next().unwrap_or_default().to_string();
        let mut headers = HashMap::new();
        let mut content_length = 0usize;

        for line in lines {
            if let Some((name, val)) = line.split_once(':') {
                let lower = name.trim().to_ascii_lowercase();
                let value = val.trim().to_string();
                if lower == "content-length" {
                    content_length = value.parse::<usize>().unwrap_or(0);
                }
                headers.insert(lower, value);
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
            method_path: request_line,
            headers,
            body,
        }
    }

    fn valid_insights_json_string() -> String {
        json!({
            "title": "Q4 Architecture Review",
            "language": "en",
            "executive_summary": "Aligned on local-first capture and strict JSON insight generation.",
            "key_decisions": [
                "Use keep_alive=0 for Ollama to release RAM immediately after inference",
                "Prioritize manual user notes over raw transcript"
            ],
            "action_items": [
                {
                    "task": "Publish release checklist",
                    "owner": "me",
                    "due_hint": "Friday",
                    "priority": "high"
                },
                {
                    "task": "Verify ScreenCaptureKit permissions",
                    "owner": "other",
                    "due_hint": null,
                    "priority": "medium"
                },
                {
                    "task": "Benchmark gemma3:4b latency",
                    "owner": "unassigned",
                    "due_hint": "Next sprint",
                    "priority": "low"
                }
            ],
            "follow_up_suggestions": [
                {
                    "type": "email_draft",
                    "title": "Summary for engineering leadership",
                    "suggested_content": "Here is the Q4 architecture summary and owner breakdown."
                },
                {
                    "type": "chat_message",
                    "title": "Quick ping in #platform",
                    "suggested_content": "Checklist is ready for review."
                },
                {
                    "type": "question_unresolved",
                    "title": "Confirm Linux PipeWire scope",
                    "suggested_content": "Should PipeWire loopback land in v0.2?"
                },
                {
                    "type": "risk_alert",
                    "title": "Memory budget regression guard",
                    "suggested_content": "Ensure Whisper unloads before loading Ollama."
                }
            ],
            "open_questions": [
                "Do we default to qwen2.5:7b-instruct-q4_K_M or gemma3:4b on 8 GB hosts?"
            ]
        })
        .to_string()
    }

    fn openai_envelope(content: &str) -> String {
        json!({
            "id": "chatcmpl-test-1",
            "object": "chat.completion",
            "model": DEFAULT_OLLAMA_MODEL,
            "choices": [
                {
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": content
                    },
                    "finish_reason": "stop"
                }
            ]
        })
        .to_string()
    }

    fn setup_finalizing_meeting(title: Option<&str>) -> (Database, MeetingRepository, String) {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let meeting_id = "mtg-p3-1".to_string();
        repo.create_meeting(&meeting_id, title, 1_700_000_000)
            .unwrap();
        repo.transition_meeting_status(&meeting_id, MeetingStatus::Recording)
            .unwrap();
        repo.update_manual_notes(
            &meeting_id,
            "- Priority: Keep LLM lazy and unload immediately.\n- Decision: Target Q4 launch.",
        )
        .unwrap();
        repo.append_transcript_segment(
            &meeting_id,
            Speaker::Me,
            1000,
            4000,
            "Let us review the Q4 launch milestones.",
        )
        .unwrap();
        repo.append_transcript_segment(
            &meeting_id,
            Speaker::Others,
            4500,
            8500,
            "Agreed, and remember to keep memory bounded.",
        )
        .unwrap();
        repo.transition_meeting_status(&meeting_id, MeetingStatus::FinalizingTranscript)
            .unwrap();
        (db, repo, meeting_id)
    }

    #[derive(Clone, Default)]
    struct SharedLogBuffer(Arc<Mutex<Vec<u8>>>);

    impl io::Write for SharedLogBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn phase3_schema_validates_insights_tolerates_unknown_fields_and_extracts_prose_json() {
        let valid_json = valid_insights_json_string();
        let parsed = parse_and_validate_insights(&valid_json).unwrap();
        assert_eq!(parsed.title, "Q4 Architecture Review");
        assert_eq!(parsed.language, MeetingLanguage::En);
        assert_eq!(parsed.action_items.len(), 3);
        assert_eq!(parsed.action_items[0].owner, ActionOwner::Me);
        assert_eq!(parsed.action_items[0].priority, ActionPriority::High);
        assert_eq!(parsed.follow_up_suggestions.len(), 4);
        assert_eq!(
            parsed.follow_up_suggestions[0].kind,
            SuggestionType::EmailDraft
        );
        assert!(parsed.email_drafts.is_empty());
        assert!(parsed.calendar_events.is_empty());
        assert_eq!(parsed.generation_source, None);

        // Markdown code fences around JSON must be stripped cleanly
        let fenced = format!("```json\n{valid_json}\n```");
        assert_eq!(parse_and_validate_insights(&fenced).unwrap(), parsed);

        // Natural language prose before/after fenced or bare JSON must still extract cleanly
        let prose_wrapped = format!(
            "Sure! Here is the structured JSON summary for your meeting:\n```json\n{valid_json}\n```\nLet me know if you need anything else."
        );
        assert_eq!(parse_and_validate_insights(&prose_wrapped).unwrap(), parsed);

        // Verify `"es"` and `"auto"` wire values for MeetingLanguage
        let es_val: Value = {
            let mut v: Value = serde_json::from_str(&valid_json).unwrap();
            v["language"] = json!("es");
            v
        };
        assert_eq!(
            parse_and_validate_insights(&es_val.to_string())
                .unwrap()
                .language,
            MeetingLanguage::Es
        );

        // Harmless extra fields from local models are tolerated instead of failing validation
        let mut unknown_top: Value = serde_json::from_str(&valid_json).unwrap();
        unknown_top["unexpected_extra"] = json!("harmless");
        unknown_top["action_items"][0]["extra_flag"] = json!(true);
        unknown_top["follow_up_suggestions"][0]["extra"] = json!(1);
        assert_eq!(
            parse_and_validate_insights(&unknown_top.to_string()).unwrap(),
            parsed
        );

        // New email_drafts and calendar_events fields parse cleanly with defaults
        let with_actions = json!({
            "title": "Follow-up with Noelia",
            "language": "es",
            "executive_summary": "Coordinated next steps and tomorrow's call with Noelia.",
            "key_decisions": [],
            "action_items": [],
            "follow_up_suggestions": [],
            "open_questions": [],
            "email_drafts": [
                {
                    "recipient_name": "Noelia",
                    "subject": "Status update",
                    "body": "Hi Noelia, sharing the requested update."
                }
            ],
            "calendar_events": [
                {
                    "title": "Sync with Noelia",
                    "start_iso": "2026-10-10T12:00:00",
                    "end_iso": "2026-10-10T12:30:00",
                    "attendees": ["Noelia"]
                }
            ]
        })
        .to_string();
        let parsed_actions = parse_and_validate_insights(&with_actions).unwrap();
        assert_eq!(parsed_actions.email_drafts.len(), 1);
        assert_eq!(parsed_actions.email_drafts[0].recipient_name, "Noelia");
        assert_eq!(parsed_actions.email_drafts[0].recipient_email, None);
        assert_eq!(parsed_actions.calendar_events.len(), 1);
        assert_eq!(parsed_actions.calendar_events[0].duration_minutes, 30);

        // Empty required semantic fields must fail validation
        let mut empty_title: Value = serde_json::from_str(&valid_json).unwrap();
        empty_title["title"] = json!("   ");
        assert!(parse_and_validate_insights(&empty_title.to_string()).is_err());

        let mut empty_summary: Value = serde_json::from_str(&valid_json).unwrap();
        empty_summary["executive_summary"] = json!("");
        assert!(parse_and_validate_insights(&empty_summary.to_string()).is_err());

        let mut empty_task: Value = serde_json::from_str(&valid_json).unwrap();
        empty_task["action_items"][0]["task"] = json!("  ");
        assert!(parse_and_validate_insights(&empty_task.to_string()).is_err());

        let mut empty_suggestion_content: Value = serde_json::from_str(&valid_json).unwrap();
        empty_suggestion_content["follow_up_suggestions"][0]["suggested_content"] = json!("");
        assert!(parse_and_validate_insights(&empty_suggestion_content.to_string()).is_err());

        // Strict JSON Schema helper verification (guidance for OpenAI/Ollama endpoints)
        let schema = insights_json_schema();
        assert_eq!(schema["additionalProperties"], json!(false));
        assert_eq!(
            schema["properties"]["language"]["enum"],
            json!(["es", "en", "auto"])
        );
        assert_eq!(
            schema["properties"]["action_items"]["items"]["additionalProperties"],
            json!(false)
        );
        assert_eq!(
            schema["properties"]["follow_up_suggestions"]["items"]["additionalProperties"],
            json!(false)
        );
        assert!(schema["properties"]["email_drafts"].is_object());
        assert!(schema["properties"]["calendar_events"].is_object());
    }

    #[test]
    fn phase3_prompt_prioritizes_manual_notes_over_raw_transcript() {
        let segments = vec![
            TranscriptSegment {
                id: 2,
                meeting_id: "m1".to_string(),
                speaker: Speaker::Others,
                start_ms: 5000,
                end_ms: 8200,
                text: "Let us ship on Tuesday.".to_string(),
            },
            TranscriptSegment {
                id: 1,
                meeting_id: "m1".to_string(),
                speaker: Speaker::Me,
                start_ms: 1000,
                end_ms: 4200,
                text: "Welcome everyone to planning.".to_string(),
            },
        ];

        let manual_notes = "- Override: Launch moved to Thursday morning.";
        let base_messages = build_insights_messages(manual_notes, &segments, None);
        assert_eq!(base_messages.len(), 2);
        assert_eq!(base_messages[0].role, "system");
        assert!(base_messages[0].content.contains("HIGHEST PRIORITY"));
        assert!(base_messages[0].content.contains("manual_notes"));

        assert_eq!(base_messages[1].role, "user");
        assert!(base_messages[1].content.contains("HIGHEST PRIORITY"));
        assert!(base_messages[1].content.contains(manual_notes));

        // Segments must be formatted chronologically despite out-of-order input
        let pos_me = base_messages[1]
            .content
            .find("[1000-4200] me: Welcome everyone to planning.")
            .expect("first chronological segment missing");
        let pos_others = base_messages[1]
            .content
            .find("[5000-8200] others: Let us ship on Tuesday.")
            .expect("second chronological segment missing");
        assert!(pos_me < pos_others);

        // Repair feedback appends strict repair instruction
        let repaired_messages =
            build_insights_messages(manual_notes, &segments, Some("unknown field `bogus`"));
        assert_eq!(repaired_messages.len(), 3);
        assert_eq!(repaired_messages[2].role, "user");
        assert!(repaired_messages[2].content.contains("REPAIR REQUIRED"));
        assert!(repaired_messages[2]
            .content
            .contains("unknown field `bogus`"));

        let context_messages = build_insights_messages_with_context(
            manual_notes,
            &segments,
            "2026-10-09T10:30:00+02:00",
            "Friday",
            "es",
            &["Noelia Garcia".to_string(), "Carlos Ruiz".to_string()],
            None,
        );
        assert_eq!(context_messages.len(), 2);
        assert!(context_messages[0].content.contains("email_drafts"));
        assert!(context_messages[0].content.contains("calendar_events"));
        assert!(context_messages[0].content.contains("NEVER copy-paste raw transcript"));
        assert!(context_messages[1]
            .content
            .contains("Current local date/time: 2026-10-09T10:30:00+02:00 (Friday)"));
        assert!(context_messages[1]
            .content
            .contains("Known contacts: Noelia Garcia, Carlos Ruiz"));
    }

    #[test]
    fn phase3_lazy_llm_refuses_to_run_while_stt_loaded_and_sends_keep_alive_zero() {
        let (_db, repo, meeting_id) = setup_finalizing_meeting(None);
        let server = MockHttpServer::start(vec![MockHttpResponse {
            status_line: "200 OK",
            body: openai_envelope(&valid_insights_json_string()),
        }]);

        let config = LlmConfig {
            base_url: server.base_url.clone(),
            ..LlmConfig::default()
        };
        assert_eq!(config.backend, LlmBackend::Ollama);
        assert_eq!(config.model, DEFAULT_OLLAMA_MODEL);

        let engine = InsightsEngine::new(config.clone());
        let client = OpenAiCompatibleLlmClient::without_secrets(config);

        // 1. Refuse to invoke LLM while STT is still loaded (`stt_is_loaded == true`)
        let blocked = engine
            .generate_for_meeting(&repo, &meeting_id, &client, true)
            .unwrap_err();
        assert!(matches!(blocked, HelpyError::Inference(_)));
        assert!(server.recorded_requests().is_empty());
        assert_eq!(
            repo.get_meeting(&meeting_id).unwrap().status,
            MeetingStatus::FinalizingTranscript
        );

        // 2. After STT unloads (`stt_is_loaded == false`), LLM runs over HTTP with keep_alive: "0"
        let insights = engine
            .generate_for_meeting(&repo, &meeting_id, &client, false)
            .unwrap();
        assert_eq!(insights.title, "Q4 Architecture Review");

        let recorded = server.recorded_requests();
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0]
            .method_path
            .starts_with("POST /v1/chat/completions"));
        assert_eq!(recorded[0].body["keep_alive"], json!("0"));
        assert_eq!(recorded[0].body["model"], json!(DEFAULT_OLLAMA_MODEL));
        assert_eq!(
            recorded[0].body["response_format"]["type"],
            json!("json_schema")
        );

        let updated = repo.get_meeting(&meeting_id).unwrap();
        assert_eq!(updated.status, MeetingStatus::ReadyForReview);
        assert_eq!(updated.title.as_deref(), Some("Q4 Architecture Review"));
        assert!(updated.insights_json.is_some());

        // Verify FTS5 indexed the newly stored insights and title
        let hits = repo.search_meetings_fts("checklist").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].meeting.id, meeting_id);

        server.join();
    }

    #[test]
    fn phase3_invalid_json_auto_retries_and_succeeds_with_repaired_output() {
        let (_db, repo, meeting_id) = setup_finalizing_meeting(Some("Existing Title"));
        let bad_payload = json!({
            "title": "   ",
            "language": "en",
            "executive_summary": "Summary",
            "key_decisions": [],
            "action_items": [],
            "follow_up_suggestions": [],
            "open_questions": []
        })
        .to_string();

        let server = MockHttpServer::start(vec![
            MockHttpResponse {
                status_line: "200 OK",
                body: openai_envelope(&bad_payload),
            },
            MockHttpResponse {
                status_line: "200 OK",
                body: openai_envelope(&valid_insights_json_string()),
            },
        ]);

        let config = LlmConfig {
            base_url: server.base_url.clone(),
            model: GEMMA3_4B_MODEL.to_string(),
            max_retries: 2,
            ..LlmConfig::default()
        };
        let engine = InsightsEngine::new(config.clone());
        let client = OpenAiCompatibleLlmClient::without_secrets(config);

        let insights = engine
            .generate_for_meeting(&repo, &meeting_id, &client, false)
            .unwrap();
        assert_eq!(insights.title, "Q4 Architecture Review");

        let recorded = server.recorded_requests();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0].body["model"], json!(GEMMA3_4B_MODEL));
        assert_eq!(recorded[0].body["keep_alive"], json!("0"));

        // Second request must carry REPAIR REQUIRED feedback in messages
        let second_messages = recorded[1].body["messages"].as_array().unwrap();
        assert_eq!(second_messages.len(), 3);
        let repair_text = second_messages[2]["content"].as_str().unwrap();
        assert!(repair_text.contains("REPAIR REQUIRED"));
        assert!(repair_text.contains("title"));

        let meeting = repo.get_meeting(&meeting_id).unwrap();
        assert_eq!(meeting.status, MeetingStatus::ReadyForReview);
        // Existing non-empty user title must be preserved
        assert_eq!(meeting.title.as_deref(), Some("Existing Title"));

        server.join();
    }

    #[test]
    fn phase3_exhausted_retries_marks_meeting_failed_with_retry_recovery() {
        let (_db, repo, meeting_id) = setup_finalizing_meeting(None);
        let bad_body = openai_envelope("not valid json at all");

        // max_retries = 2 => 3 total attempts fail
        let fail_server = MockHttpServer::start(vec![
            MockHttpResponse {
                status_line: "200 OK",
                body: bad_body.clone(),
            },
            MockHttpResponse {
                status_line: "200 OK",
                body: bad_body.clone(),
            },
            MockHttpResponse {
                status_line: "200 OK",
                body: bad_body,
            },
        ]);

        let fail_config = LlmConfig {
            base_url: fail_server.base_url.clone(),
            max_retries: 2,
            ..LlmConfig::default()
        };
        let fail_engine = InsightsEngine::new(fail_config.clone());
        let fail_client = OpenAiCompatibleLlmClient::without_secrets(fail_config);

        let err = fail_engine
            .generate_for_meeting(&repo, &meeting_id, &fail_client, false)
            .unwrap_err();
        assert!(matches!(err, HelpyError::Validation(_)));
        assert_eq!(fail_server.recorded_requests().len(), 3);
        fail_server.join();

        let failed = repo.get_meeting(&meeting_id).unwrap();
        assert_eq!(failed.status, MeetingStatus::Failed);
        assert_eq!(
            failed.last_valid_status,
            Some(MeetingStatus::GeneratingInsights)
        );
        assert!(failed.last_error.is_some());

        // Retry restores GENERATING_INSIGHTS and clears failure metadata
        let retried = repo.retry_meeting(&meeting_id).unwrap();
        assert_eq!(retried.status, MeetingStatus::GeneratingInsights);
        assert_eq!(retried.last_valid_status, None);
        assert_eq!(retried.last_error, None);

        // Recovery run succeeds directly from GENERATING_INSIGHTS -> READY_FOR_REVIEW
        let recovery_server = MockHttpServer::start(vec![MockHttpResponse {
            status_line: "200 OK",
            body: openai_envelope(&valid_insights_json_string()),
        }]);
        let recovery_config = LlmConfig {
            base_url: recovery_server.base_url.clone(),
            ..LlmConfig::default()
        };
        let recovery_engine = InsightsEngine::new(recovery_config.clone());
        let recovery_client = OpenAiCompatibleLlmClient::without_secrets(recovery_config);

        let recovered = recovery_engine
            .generate_for_meeting(&repo, &meeting_id, &recovery_client, false)
            .unwrap();
        assert_eq!(recovered.title, "Q4 Architecture Review");
        assert_eq!(
            repo.get_meeting(&meeting_id).unwrap().status,
            MeetingStatus::ReadyForReview
        );
        recovery_server.join();
    }

    #[test]
    fn phase3_byok_reads_secret_from_store_and_never_leaks_to_db_or_logs() {
        let (_db, repo, meeting_id) = setup_finalizing_meeting(None);
        let secret_store = Arc::new(InMemorySecretStore::new());
        let byok_secret = "helpy-byok-test-token-alpha-9876";
        secret_store
            .set_secret("openai_remote_key", byok_secret)
            .unwrap();

        let log_buffer = SharedLogBuffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer({
                let buf = log_buffer.clone();
                move || buf.clone()
            })
            .finish();

        // 1. Remote endpoint error echoing the bearer token must be redacted from logs and DB
        let err_server = MockHttpServer::start(vec![MockHttpResponse {
            status_line: "401 Unauthorized",
            body: format!(
                "{{\"error\":\"Authorization: Bearer {byok_secret} is rejected\"}}"
            ),
        }]);

        let err_config = LlmConfig {
            max_retries: 0,
            ..LlmConfig::openai_compatible_remote(
                err_server.base_url.clone(),
                "gpt-4o-mini",
                "openai_remote_key",
            )
        };
        let err_engine = InsightsEngine::new(err_config.clone());
        let err_client = OpenAiCompatibleLlmClient::new(err_config, secret_store.clone());

        let returned_err = tracing::subscriber::with_default(subscriber, || {
            err_engine
                .generate_for_meeting(&repo, &meeting_id, &err_client, false)
                .unwrap_err()
        });

        let err_text = returned_err.to_string();
        assert!(!err_text.contains(byok_secret));
        assert!(err_text.contains("[REDACTED]"));

        let err_requests = err_server.recorded_requests();
        assert_eq!(err_requests.len(), 1);
        assert_eq!(
            err_requests[0].headers.get("authorization").map(String::as_str),
            Some("Bearer helpy-byok-test-token-alpha-9876")
        );
        // Remote OpenAI-compatible backend must not inject Ollama-only keep_alive
        assert!(err_requests[0].body.get("keep_alive").is_none());
        err_server.join();

        let failed_meeting = repo.get_meeting(&meeting_id).unwrap();
        assert_eq!(failed_meeting.status, MeetingStatus::Failed);
        let stored_err = failed_meeting.last_error.as_deref().unwrap();
        assert!(!stored_err.contains(byok_secret));
        assert!(stored_err.contains("[REDACTED]"));

        // 2. Retry succeeds cleanly and captured logs never contain the secret
        repo.retry_meeting(&meeting_id).unwrap();

        let ok_server = MockHttpServer::start(vec![MockHttpResponse {
            status_line: "200 OK",
            body: openai_envelope(&valid_insights_json_string()),
        }]);
        let ok_config = LlmConfig::openai_compatible_remote(
            ok_server.base_url.clone(),
            "gpt-4o-mini",
            "openai_remote_key",
        );
        let ok_engine = InsightsEngine::new(ok_config.clone());

        let log_buffer_2 = SharedLogBuffer::default();
        let subscriber_2 = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer({
                let buf = log_buffer_2.clone();
                move || buf.clone()
            })
            .finish();

        let insights = tracing::subscriber::with_default(subscriber_2, || {
            ok_engine
                .generate_for_meeting_with_store(&repo, &meeting_id, secret_store.clone(), false)
                .unwrap()
        });
        assert_eq!(insights.title, "Q4 Architecture Review");

        let ok_requests = ok_server.recorded_requests();
        assert_eq!(ok_requests.len(), 1);
        assert_eq!(
            ok_requests[0].headers.get("authorization").map(String::as_str),
            Some("Bearer helpy-byok-test-token-alpha-9876")
        );
        ok_server.join();

        let logs_1 = String::from_utf8(log_buffer.0.lock().unwrap().clone()).unwrap();
        let logs_2 = String::from_utf8(log_buffer_2.0.lock().unwrap().clone()).unwrap();
        assert!(!logs_1.contains(byok_secret));
        assert!(!logs_2.contains(byok_secret));

        let final_meeting = repo.get_meeting(&meeting_id).unwrap();
        let serialized_meeting = serde_json::to_string(&final_meeting).unwrap();
        assert!(!serialized_meeting.contains(byok_secret));
    }

    #[test]
    fn v02_p1_openrouter_headers_and_json_schema_fallback_succeeds() {
        let (_db, repo, meeting_id) = setup_finalizing_meeting(None);
        let secret_store: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let openrouter_secret = "helpy-openrouter-test-token-alpha-1234";
        secret_store
            .set_secret("openrouter_api_key", openrouter_secret)
            .unwrap();

        let server = MockHttpServer::start(vec![
            MockHttpResponse {
                status_line: "400 Bad Request",
                body: json!({
                    "error": {
                        "message": "json_schema is not supported on this free provider"
                    }
                })
                .to_string(),
            },
            MockHttpResponse {
                status_line: "422 Unprocessable Entity",
                body: json!({
                    "error": {
                        "message": "response_format json_object is unsupported"
                    }
                })
                .to_string(),
            },
            MockHttpResponse {
                status_line: "200 OK",
                body: openai_envelope(&valid_insights_json_string()),
            },
            MockHttpResponse {
                status_line: "200 OK",
                body: json!({
                    "data": [
                        { "id": OPENROUTER_FREE_MODEL }
                    ]
                })
                .to_string(),
            },
        ]);

        let default_or = LlmConfig::openrouter_free("openrouter_api_key");
        assert_eq!(default_or.backend, LlmBackend::OpenRouter);
        assert_eq!(default_or.base_url, DEFAULT_OPENROUTER_BASE_URL);
        assert_eq!(default_or.model, OPENROUTER_FREE_MODEL);

        let config = LlmConfig {
            base_url: server.base_url.clone(),
            ..default_or
        };
        let engine = InsightsEngine::new(config.clone());
        let insights = engine
            .generate_for_meeting_with_store(&repo, &meeting_id, Arc::clone(&secret_store), false)
            .unwrap();
        assert_eq!(insights.title, "Q4 Architecture Review");
        assert_eq!(
            insights.generation_source.as_deref(),
            Some("openrouter:openrouter/free")
        );

        let client = OpenAiCompatibleLlmClient::new(config, Arc::clone(&secret_store));
        let conn_status = client.test_connection().unwrap();
        assert!(conn_status.contains("200"));
        assert!(conn_status.contains("1 models available"));

        let recorded = server.recorded_requests();
        assert_eq!(recorded.len(), 4);

        // 1. First request sends OpenRouter attribution headers, Bearer token, and json_schema
        assert!(recorded[0].method_path.starts_with("POST /v1/chat/completions"));
        assert_eq!(
            recorded[0].headers.get("http-referer").map(String::as_str),
            Some("https://helpy.ai")
        );
        assert_eq!(
            recorded[0].headers.get("x-title").map(String::as_str),
            Some("Helpy Desktop")
        );
        assert_eq!(
            recorded[0].headers.get("authorization").map(String::as_str),
            Some("Bearer helpy-openrouter-test-token-alpha-1234")
        );
        assert_eq!(
            recorded[0].body["response_format"]["type"],
            json!("json_schema")
        );

        // 2. First fallback tries response_format: { "type": "json_object" }
        assert!(recorded[1].method_path.starts_with("POST /v1/chat/completions"));
        assert_eq!(
            recorded[1].body["response_format"]["type"],
            json!("json_object")
        );

        // 3. Second fallback omits response_format while retaining OpenRouter headers and auth
        assert!(recorded[2].method_path.starts_with("POST /v1/chat/completions"));
        assert!(recorded[2].body.get("response_format").is_none());
        assert_eq!(
            recorded[2].headers.get("http-referer").map(String::as_str),
            Some("https://helpy.ai")
        );
        assert_eq!(
            recorded[2].headers.get("x-title").map(String::as_str),
            Some("Helpy Desktop")
        );
        assert_eq!(
            recorded[2].headers.get("authorization").map(String::as_str),
            Some("Bearer helpy-openrouter-test-token-alpha-1234")
        );

        // 4. test_connection hits GET /v1/models with OpenRouter attribution headers and Bearer auth
        assert!(recorded[3].method_path.starts_with("GET /v1/models"));
        assert_eq!(
            recorded[3].headers.get("http-referer").map(String::as_str),
            Some("https://helpy.ai")
        );
        assert_eq!(
            recorded[3].headers.get("x-title").map(String::as_str),
            Some("Helpy Desktop")
        );
        assert_eq!(
            recorded[3].headers.get("authorization").map(String::as_str),
            Some("Bearer helpy-openrouter-test-token-alpha-1234")
        );

        server.join();
    }
}
