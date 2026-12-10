use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, Utc};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

use crate::analytics::{
    compute_workspace_analytics, export_privacy_safe_telemetry_json, infer_meeting_project,
    record_smart_followup_timestamp, set_meeting_project_setting, WorkspaceAnalytics,
};
use crate::audio::wav::{read_wav_as_16khz_mono, WavFileAudioCapturer};
use crate::audio::{compute_rms, AudioCapturer, AudioFrame, AudioLevels, PlatformAudioCapturer};
use crate::auth::{
    derive_display_name_from_email, derive_organization_from_email, validate_email_input,
    AccountPlan, AccountRole, AuthProvider, AuthSession, LocalAuthProvider, SignInRequest,
    SubscriptionStatus, AUTH_TOKEN_SECRET_KEY, LICENSE_KEY_SECRET_KEY,
};
use crate::calendar::{
    build_google_calendar_url, build_outlook_calendar_url, build_pre_meeting_brief,
    create_apple_calendar_event, write_ics_file, CalendarEvent, CalendarProvider,
    CalendarQueryResponse, MacOsEventKitProvider, PreMeetingBrief,
};
use crate::connectors::email::{
    build_mailto_uri, write_unsent_eml_draft, EmailConnector, SmtpConfig,
};
use crate::connectors::{
    ConnectorFactory, DispatchManager, DispatchReceipt, MeetingExportPayload,
};
use crate::contacts::{
    enrich_insights_with_contacts, search_contacts as search_contacts_core, ResolvedContact,
};
use crate::db::repository::MeetingRepository;
use crate::db::Database;
use crate::detector::{CallDetector, DetectedCallEvent, ProcessProbe, SystemProcessProbe};
use crate::domain::{
    Connector, DispatchLog, Meeting, MeetingSearchResult, MeetingStatus, Speaker,
    TranscriptSegment,
};
use crate::error::{HelpyError, HelpyResult};
use crate::inference::{
    AudioInferencePipeline, BundledLocalStt, CloudWhisperStt, DeterministicMockStt, SileroOnnxVad,
    SpeechChunkerConfig, SttEngine, WhisperBackend, WhisperLocalStt, WhisperModelVariant,
    DEFAULT_GROQ_STT_MODEL, DEFAULT_GROQ_STT_URL, DEFAULT_OPENAI_STT_MODEL, DEFAULT_OPENAI_STT_URL,
};
use crate::llm::schema::{
    validate_insights, ActionItem, ActionOwner, ActionPriority, CalendarEventAction,
    EmailDraftAction, FollowUpSuggestion, MeetingInsights, MeetingLanguage, MessageDraftAction,
    ProposalDraftAction, ReminderTaskAction, SuggestionType,
};
use crate::llm::{
    ChatMessage, InsightsEngine, LlmBackend, LlmConfig, LlmProvider, OpenAiCompatibleLlmClient,
    DEFAULT_OLLAMA_BASE_URL, DEFAULT_OLLAMA_MODEL, DEFAULT_OPENROUTER_BASE_URL, GEMMA3_4B_MODEL,
    OPENROUTER_FREE_MODEL,
};
use crate::memory::{recall_related_memories, MemoryRecallResponse};
use crate::runtime::llama_server::{
    download_file_resumable_with_range, ensure_llama_server_binary, resolve_gguf_model_path,
    resolve_llama_server_binary, resolve_whisper_cli_binary, resolve_whisper_model_path,
    select_whisper_spec_for_hardware, spec_for_pack_id, ManagedLlamaServer, MANAGED_LLAMA_BASE_URL,
};
use crate::runtime::{
    compute_resource_guard, detect_hardware_profile, remove_local_runtime_artifacts,
    LocalRuntimeManager, LocalRuntimeStatus, UninstallRuntimeReceipt,
};
use crate::secrets::{redact_known_secrets, SecretStore};
use crate::simulator::{
    build_team_admin_overview, build_team_admin_overview_with_analytics, parse_scenario,
    run_instant_simulation, start_live_simulation, TeamAdminOverview,
};

pub const APP_SETTINGS_KEY: &str = "app_settings";
const ACTION_CHECKS_KEY_PREFIX: &str = "meeting_action_checks:";

pub const EVENT_MEETING_STATE_CHANGED: &str = "meeting:state_changed";
pub const EVENT_AUDIO_LEVELS: &str = "audio:levels";
pub const EVENT_TRANSCRIPT_SEGMENT: &str = "transcript:segment";
pub const EVENT_DISPATCH_UPDATED: &str = "dispatch:updated";
pub const EVENT_CALL_DETECTED: &str = "call:detected";
pub const EVENT_RUNTIME_PROGRESS: &str = "runtime:progress";

/// Supported quantized Whisper model choices in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SttModelOption {
    #[default]
    #[serde(rename = "large-v3-turbo-q5")]
    LargeV3TurboQ5,
    #[serde(rename = "small-q5")]
    SmallQ5,
}

impl From<SttModelOption> for WhisperModelVariant {
    fn from(value: SttModelOption) -> Self {
        match value {
            SttModelOption::LargeV3TurboQ5 => WhisperModelVariant::LargeV3TurboQ5,
            SttModelOption::SmallQ5 => WhisperModelVariant::SmallQ5,
        }
    }
}

/// Supported local/mock/cloud STT backend choices in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SttBackendOption {
    #[default]
    BundledLocal,
    WhisperCpp,
    MlxWhisper,
    Mock,
    GroqWhisper,
    #[serde(rename = "openai_whisper")]
    OpenAiWhisper,
}

/// Supported LLM provider backend choices in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LlmBackendOption {
    #[default]
    Ollama,
    LlamaServer,
    Remote,
    #[serde(rename = "openrouter")]
    OpenRouter,
}

/// High-level execution mode controlling local vs cloud inference defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    #[default]
    Local,
    Cloud,
    Hybrid,
}

/// Desktop UI color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeOption {
    #[default]
    Dark,
    Light,
    System,
}

/// Desktop UI localization preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    En,
    Es,
}

/// Ready-to-use model and provider preset returned to Settings and Onboarding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPreset {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub execution_mode: ExecutionMode,
    pub backend: String,
    pub base_url: String,
    pub model: String,
    pub secret_key: Option<String>,
    pub description: String,
    pub is_free: bool,
}

/// Non-sensitive application settings persisted in SQLite `app_settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub stt_model: SttModelOption,
    pub stt_backend: SttBackendOption,
    pub llm_backend: LlmBackendOption,
    pub llm_base_url: String,
    pub llm_model: String,
    pub byok_secret_key: Option<String>,
    pub vad_model_path: Option<String>,
    pub whisper_binary_path: Option<String>,
    pub whisper_model_path: Option<String>,
    pub auto_dispatch_enabled: bool,
    pub execution_mode: ExecutionMode,
    pub onboarding_completed: bool,
    pub stt_cloud_base_url: String,
    pub stt_cloud_model: String,
    pub stt_secret_key: Option<String>,
    pub call_detector_enabled: bool,
    pub calendar_sync_enabled: bool,
    pub theme: ThemeOption,
    pub custom_vocabulary: Option<String>,
    #[serde(default)]
    pub stt_language: Option<String>,
    pub ui_language: UiLanguage,
    pub local_runtime_pack: String,
    pub sync_api_url: Option<String>,
    pub low_impact_mode: bool,
    pub tour_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            stt_model: SttModelOption::LargeV3TurboQ5,
            stt_backend: SttBackendOption::BundledLocal,
            llm_backend: LlmBackendOption::Ollama,
            llm_base_url: DEFAULT_OLLAMA_BASE_URL.to_string(),
            llm_model: DEFAULT_OLLAMA_MODEL.to_string(),
            byok_secret_key: None,
            vad_model_path: None,
            whisper_binary_path: None,
            whisper_model_path: None,
            auto_dispatch_enabled: true,
            execution_mode: ExecutionMode::Local,
            onboarding_completed: false,
            stt_cloud_base_url: DEFAULT_GROQ_STT_URL.to_string(),
            stt_cloud_model: DEFAULT_GROQ_STT_MODEL.to_string(),
            stt_secret_key: Some("groq_api_key".to_string()),
            call_detector_enabled: true,
            calendar_sync_enabled: true,
            theme: ThemeOption::Dark,
            custom_vocabulary: None,
            stt_language: None,
            ui_language: UiLanguage::En,
            local_runtime_pack: "auto".to_string(),
            sync_api_url: Some("http://127.0.0.1:8787".to_string()),
            low_impact_mode: true,
            tour_completed: false,
        }
    }
}

impl AppSettings {
    /// Converts non-sensitive UI settings into an `LlmConfig` (secret key name only).
    pub fn to_llm_config(&self) -> LlmConfig {
        let base_url = if self.llm_base_url.trim().is_empty() {
            match self.llm_backend {
                LlmBackendOption::OpenRouter => DEFAULT_OPENROUTER_BASE_URL.to_string(),
                _ => DEFAULT_OLLAMA_BASE_URL.to_string(),
            }
        } else {
            self.llm_base_url.trim().to_string()
        };
        let model = if self.llm_model.trim().is_empty() {
            match self.llm_backend {
                LlmBackendOption::OpenRouter => OPENROUTER_FREE_MODEL.to_string(),
                _ => DEFAULT_OLLAMA_MODEL.to_string(),
            }
        } else {
            self.llm_model.trim().to_string()
        };
        let backend = match self.llm_backend {
            LlmBackendOption::Ollama => LlmBackend::Ollama,
            LlmBackendOption::LlamaServer => LlmBackend::LlamaServer,
            LlmBackendOption::Remote => LlmBackend::OpenAiCompatibleRemote,
            LlmBackendOption::OpenRouter => LlmBackend::OpenRouter,
        };
        let byok_secret_key = self
            .byok_secret_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        LlmConfig {
            backend,
            base_url,
            model,
            byok_secret_key,
            max_retries: 2,
            timeout_secs: 120,
        }
    }
}

/// Builds an `LlmConfig` from persisted non-sensitive `AppSettings`.
pub fn build_llm_config(settings: &AppSettings) -> LlmConfig {
    settings.to_llm_config()
}

/// Resolves the effective Whisper/Apple Speech language (`"es"`, `"en"`, or `"auto"`).
pub fn effective_stt_language(settings: &AppSettings) -> String {
    if let Some(raw) = settings.stt_language.as_deref() {
        let trimmed = raw.trim().to_ascii_lowercase();
        if matches!(trimmed.as_str(), "es" | "en" | "auto") {
            return trimmed;
        }
    }
    if settings.ui_language == UiLanguage::Es {
        "es".to_string()
    } else {
        "auto".to_string()
    }
}

/// Structured request payload for executing a targeted email action card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailActionRequest {
    pub meeting_id: Option<String>,
    pub target: String,
    pub to_name: String,
    pub to_email: String,
    pub subject: String,
    pub body: String,
}

/// Structured request payload for executing a calendar event action card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarActionRequest {
    pub meeting_id: Option<String>,
    pub target: String,
    pub title: String,
    pub start_iso: String,
    pub end_iso: String,
    pub duration_minutes: Option<u32>,
    pub attendees: Option<Vec<String>>,
    pub attendee_emails: Option<Vec<String>>,
    pub location: Option<String>,
    pub notes: Option<String>,
}

/// Structured request payload for executing a reminder or tracker ticket action card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderActionRequest {
    pub meeting_id: Option<String>,
    pub target: String,
    pub title: String,
    pub due_iso: Option<String>,
    pub priority: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacOsPermissionsStatus {
    pub microphone: String,
    pub screen_recording: String,
    pub speech_recognition: String,
    pub calendar: String,
    pub contacts: String,
}

/// Complete meeting view returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeetingDetail {
    pub meeting: Meeting,
    pub segments: Vec<TranscriptSegment>,
    pub dispatch_logs: Vec<DispatchLog>,
    pub action_checks: Vec<bool>,
    #[serde(default)]
    pub project_name: Option<String>,
}

/// Initial state snapshot hydrated on frontend boot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub meetings: Vec<Meeting>,
    pub active_meeting: Option<MeetingDetail>,
    pub connectors: Vec<Connector>,
    pub settings: AppSettings,
    pub audio_levels: AudioLevels,
    pub is_recording: bool,
    #[serde(default)]
    pub auth_session: Option<AuthSession>,
}

/// Diagnostic payload returned by `test_audio_capture`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDiagnosticReport {
    pub mic_available: bool,
    pub mic_device_name: Option<String>,
    pub system_audio_supported: bool,
    pub fixture_available: bool,
    pub levels: AudioLevels,
    pub message: String,
}

/// Event payload emitted on `dispatch:updated`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DispatchUpdatedEvent {
    pub meeting_id: String,
    pub dispatch_logs: Vec<DispatchLog>,
    pub receipt: Option<DispatchReceipt>,
}

/// Progress event emitted on `runtime:progress` while staging local runtime packs and models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeProgressEvent {
    pub stage: String,
    pub percent: u8,
    #[serde(default)]
    pub downloaded_mb: Option<u64>,
    #[serde(default)]
    pub total_mb: Option<u64>,
    #[serde(default)]
    pub detail: Option<String>,
}

/// Receipt returned after syncing Tier 1 privacy-safe telemetry to the workspace web API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReceipt {
    pub synced: bool,
    pub endpoint: String,
    pub org_name: String,
    pub synced_at: i64,
    pub total_team_meetings: usize,
    pub message: String,
}

/// Receipt returned after publishing a structured meeting summary for web sharing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareLinkReceipt {
    pub share_id: String,
    pub share_url: String,
    pub title: String,
    pub created_at: i64,
}

/// Interactive shortcut returned by the Helpy Companion assistant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionAction {
    pub id: String,
    pub label: String,
    pub action_type: String,
}

/// Grounded response returned by `ask_helpy_companion`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionReply {
    pub answer: String,
    pub mood: String,
    pub source_mode: String,
    pub cited_meeting_ids: Vec<String>,
    pub suggested_actions: Vec<CompanionAction>,
}

/// Receipt returned by 1-click Action Card execution (Gmail, Outlook, WhatsApp, Linear, Jira, Markdown).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionCardExecutionReceipt {
    pub target: String,
    pub mode: String,
    pub summary: String,
    pub launch_url: Option<String>,
    pub clipboard_text: String,
    pub external_id: Option<String>,
}

/// Handle to a currently running recording pipeline and its background event monitor.
pub struct ActiveRecordingHandle {
    pub meeting_id: String,
    pub pipeline: Arc<Mutex<Option<AudioInferencePipeline>>>,
    pub monitor_stop: Arc<AtomicBool>,
    pub monitor_thread: Option<JoinHandle<()>>,
    pub baseline_segment_id: Option<i64>,
    pub last_merged_segment_id: Arc<Mutex<Option<i64>>>,
}

/// Shared Tauri application state managed across commands and tray handlers.
pub struct AppState {
    pub db_path: PathBuf,
    pub db: Mutex<Database>,
    pub secrets: Arc<dyn SecretStore>,
    pub active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>>,
    pub active_simulation: Arc<AtomicBool>,
    pub app_handle: AppHandle,
    pub call_detector: Arc<Mutex<CallDetector>>,
    pub calendar_provider: Arc<dyn CalendarProvider>,
    pub managed_llm: Arc<ManagedLlamaServer>,
    pub resource_dir: Option<PathBuf>,
}

impl AppState {
    pub fn new(
        db_path: PathBuf,
        db: Database,
        secrets: Arc<dyn SecretStore>,
        app_handle: AppHandle,
    ) -> Self {
        Self {
            db_path,
            db: Mutex::new(db),
            secrets,
            active_recording: Arc::new(Mutex::new(None)),
            active_simulation: Arc::new(AtomicBool::new(false)),
            app_handle,
            call_detector: Arc::new(Mutex::new(CallDetector::new())),
            calendar_provider: Arc::new(MacOsEventKitProvider::new()),
            managed_llm: Arc::new(ManagedLlamaServer::new()),
            resource_dir: None,
        }
    }

    pub fn with_resource_dir(mut self, resource_dir: Option<PathBuf>) -> Self {
        self.resource_dir = resource_dir;
        self
    }

    /// Clones a `MeetingRepository` handle without holding the outer `Mutex<Database>` lock.
    pub fn repo(&self) -> HelpyResult<MeetingRepository> {
        let guard = self
            .db
            .lock()
            .map_err(|_| HelpyError::Validation("database state lock poisoned".to_string()))?;
        Ok(guard.repository())
    }
}

/// Returns the current workspace snapshot (meetings, active meeting detail, connectors, settings, levels, auth session).
#[tauri::command]
pub async fn get_app_snapshot(state: State<'_, AppState>) -> HelpyResult<AppSnapshot> {
    let repo = state.repo()?;
    let active_arc = Arc::clone(&state.active_recording);
    tauri::async_runtime::spawn_blocking(move || build_app_snapshot_sync(&repo, &active_arc))
        .await
        .map_err(|e| HelpyError::Validation(format!("get_app_snapshot worker failed: {e}")))?
}

pub fn build_app_snapshot_sync(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
) -> HelpyResult<AppSnapshot> {
    let (active_id, audio_levels, is_recording) = {
        let guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        match guard.as_ref() {
            Some(handle) => {
                let levels = handle
                    .pipeline
                    .lock()
                    .ok()
                    .and_then(|p| p.as_ref().map(AudioInferencePipeline::levels))
                    .unwrap_or_default();
                (Some(handle.meeting_id.clone()), levels, true)
            }
            None => (None, AudioLevels::default(), false),
        }
    };

    let meetings = repo.list_meetings()?;
    let target_id = active_id.or_else(|| meetings.first().map(|m| m.id.clone()));
    let active_meeting = match target_id {
        Some(ref id) => Some(load_meeting_detail(repo, id)?),
        None => None,
    };
    let connectors = repo.list_connectors()?;
    let settings = load_settings_from_repo(repo)?;
    let auth_session = LocalAuthProvider::new().current_session(repo)?;

    Ok(AppSnapshot {
        meetings,
        active_meeting,
        connectors,
        settings,
        audio_levels,
        is_recording,
        auth_session,
    })
}

/// Starts a new meeting capture session (`IDLE -> RECORDING`).
#[tauri::command]
pub async fn start_meeting(
    state: State<'_, AppState>,
    title: Option<String>,
    use_fixture_audio: Option<bool>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let active_arc = Arc::clone(&state.active_recording);
    let managed_llm = Arc::clone(&state.managed_llm);
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        // Ensure 0 MB LLM RAM during active call capture.
        managed_llm.stop();
        start_meeting_sync_with_runtime(
            &repo,
            &secrets,
            &active_arc,
            Some(&app_handle),
            title,
            use_fixture_audio.unwrap_or(false),
            Some((&db_path, resource_dir.as_deref())),
        )
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("start_meeting worker failed: {e}")))?
}

/// Stops active recording (`RECORDING -> FINALIZING_TRANSCRIPT -> GENERATING_INSIGHTS -> READY_FOR_REVIEW`),
/// unloads STT, runs lazy LLM, and optionally auto-dispatches enabled `auto_dispatch` connectors.
#[tauri::command]
pub async fn stop_meeting(
    state: State<'_, AppState>,
    meeting_id: Option<String>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let active_arc = Arc::clone(&state.active_recording);
    let managed_llm = Arc::clone(&state.managed_llm);
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        stop_meeting_sync_with_runtime(
            &repo,
            &secrets,
            &active_arc,
            Some(&app_handle),
            meeting_id,
            Some((&managed_llm, &db_path, resource_dir.as_deref())),
        )
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("stop_meeting worker failed: {e}")))?
}

/// Recovers a `FAILED` meeting from its `last_valid_status` and resumes processing.
#[tauri::command]
pub async fn retry_meeting(
    state: State<'_, AppState>,
    meeting_id: String,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let managed_llm = Arc::clone(&state.managed_llm);
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        retry_meeting_sync_with_runtime(
            &repo,
            &secrets,
            Some(&app_handle),
            &meeting_id,
            Some((&managed_llm, &db_path, resource_dir.as_deref())),
        )
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("retry_meeting worker failed: {e}")))?
}

/// Updates manual Markdown notes concurrently during `RECORDING` or `READY_FOR_REVIEW`.
#[tauri::command]
pub async fn update_manual_notes(
    state: State<'_, AppState>,
    meeting_id: String,
    manual_notes: String,
) -> HelpyResult<Meeting> {
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || {
        repo.update_manual_notes(&meeting_id, &manual_notes)
    })
    .await
    .map_err(|e| HelpyError::Validation(format!("update_manual_notes worker failed: {e}")))?
}

/// Updates a meeting's title, refreshes FTS5, and emits `meeting:state_changed`.
#[tauri::command]
pub async fn update_meeting_title(
    state: State<'_, AppState>,
    meeting_id: String,
    title: String,
) -> HelpyResult<Meeting> {
    let repo = state.repo()?;
    update_meeting_title_sync(&repo, Some(&state.app_handle), &meeting_id, &title)
}

/// Deletes a meeting and its related records, refusing if the meeting is actively recording.
#[tauri::command]
pub async fn delete_meeting(state: State<'_, AppState>, meeting_id: String) -> HelpyResult<()> {
    let repo = state.repo()?;
    let active_arc = Arc::clone(&state.active_recording);
    delete_meeting_sync(&repo, &active_arc, &meeting_id)
}

/// Deletes a single transcript segment from a note/meeting and updates FTS5.
#[tauri::command]
pub async fn delete_transcript_segment(
    state: State<'_, AppState>,
    meeting_id: String,
    segment_id: i64,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let active_arc = Arc::clone(&state.active_recording);
    delete_transcript_segment_sync(
        &repo,
        &active_arc,
        Some(&state.app_handle),
        &meeting_id,
        segment_id,
    )
}

/// Deletes all transcript segments belonging to a note/meeting.
#[tauri::command]
pub async fn clear_transcript(
    state: State<'_, AppState>,
    meeting_id: String,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let active_arc = Arc::clone(&state.active_recording);
    clear_transcript_sync(&repo, &active_arc, Some(&state.app_handle), &meeting_id)
}

/// Clears AI-generated summary and smart actions for a note/meeting.
#[tauri::command]
pub async fn clear_meeting_insights(
    state: State<'_, AppState>,
    meeting_id: String,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let active_arc = Arc::clone(&state.active_recording);
    clear_meeting_insights_sync(&repo, &active_arc, Some(&state.app_handle), &meeting_id)
}

/// Explicitly imports Apple Contacts into Helpy's SQLite contact directory on user request.
#[tauri::command]
pub async fn sync_macos_contacts(
    state: State<'_, AppState>,
) -> HelpyResult<Vec<crate::contacts::ResolvedContact>> {
    let repo = state.repo()?;
    tokio::task::spawn_blocking(move || crate::contacts::sync_macos_contacts(&repo))
        .await
        .map_err(|e| HelpyError::Connector(format!("contacts sync worker failed: {e}")))?
}

/// Queries macOS permission states non-intrusively without triggering OS prompts.
#[tauri::command]
pub async fn get_macos_permissions_status(
    state: State<'_, AppState>,
) -> HelpyResult<MacOsPermissionsStatus> {
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || get_macos_permissions_status_sync(&repo))
        .await
        .map_err(|e| HelpyError::Audio(format!("permissions status worker failed: {e}")))
}

/// Requests a specific macOS TCC permission once on explicit user interaction.
#[tauri::command]
pub async fn request_macos_permission(
    state: State<'_, AppState>,
    kind: String,
) -> HelpyResult<MacOsPermissionsStatus> {
    let repo = state.repo()?;
    tokio::task::spawn_blocking(move || request_macos_permission_sync(&repo, &kind))
        .await
        .map_err(|e| HelpyError::Audio(format!("permission request worker failed: {e}")))?
}

/// Saves edited structured insights and optional action-item checkbox states.
#[tauri::command]
pub async fn update_insights(
    state: State<'_, AppState>,
    meeting_id: String,
    insights: MeetingInsights,
    action_checks: Option<Vec<bool>>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    update_insights_sync(&repo, &meeting_id, insights, action_checks)
}

/// Lists all persisted meetings ordered newest-first.
#[tauri::command]
pub async fn list_meetings(state: State<'_, AppState>) -> HelpyResult<Vec<Meeting>> {
    let repo = state.repo()?;
    repo.list_meetings()
}

/// Searches meetings across titles, manual notes, insights, and transcripts via SQLite FTS5.
#[tauri::command]
pub async fn search_meetings(
    state: State<'_, AppState>,
    query: String,
) -> HelpyResult<Vec<MeetingSearchResult>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || repo.search_meetings_fts(&query))
        .await
        .map_err(|e| HelpyError::Validation(format!("search_meetings worker failed: {e}")))?
}

/// Loads full meeting metadata, diarized transcript segments, dispatch logs, and action checks.
#[tauri::command]
pub async fn get_meeting_detail(
    state: State<'_, AppState>,
    meeting_id: String,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    load_meeting_detail(&repo, &meeting_id)
}

/// Inserts or updates a non-sensitive connector configuration.
#[tauri::command]
pub async fn save_connector(
    state: State<'_, AppState>,
    connector: Connector,
) -> HelpyResult<Connector> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    save_connector_sync(&repo, &secrets, connector)
}

/// Deletes a persisted connector configuration.
#[tauri::command]
pub async fn delete_connector(
    state: State<'_, AppState>,
    connector_id: String,
) -> HelpyResult<()> {
    let repo = state.repo()?;
    repo.delete_connector(&connector_id)
}

/// Validates a connector and generates a dry-run preview without mutating delivery logs or external sinks.
#[tauri::command]
pub async fn test_connector(
    state: State<'_, AppState>,
    connector_id: String,
    meeting_id: Option<String>,
) -> HelpyResult<DispatchReceipt> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);

    tauri::async_runtime::spawn_blocking(move || {
        test_connector_sync(&repo, &secrets, &connector_id, meeting_id.as_deref())
    })
    .await
    .map_err(|e| HelpyError::Connector(format!("test_connector worker failed: {e}")))?
}

/// Dispatches a meeting export to a configured connector (supporting `rendered_override`, `dry_run`, and `force`).
#[tauri::command]
pub async fn dispatch_meeting(
    state: State<'_, AppState>,
    meeting_id: String,
    connector_id: String,
    rendered_override: Option<String>,
    dry_run: bool,
    force: bool,
) -> HelpyResult<DispatchReceipt> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        dispatch_meeting_sync(
            &repo,
            &secrets,
            Some(&app_handle),
            &meeting_id,
            &connector_id,
            rendered_override,
            dry_run,
            force,
        )
    })
    .await
    .map_err(|e| HelpyError::Connector(format!("dispatch_meeting worker failed: {e}")))?
}

/// Returns the non-sensitive application settings stored in SQLite.
#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> HelpyResult<AppSettings> {
    let repo = state.repo()?;
    load_settings_from_repo(&repo)
}

/// Persists non-sensitive application settings in SQLite `app_settings`.
#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> HelpyResult<AppSettings> {
    let repo = state.repo()?;
    save_settings_to_repo(&repo, &settings)
}

/// Stores a credential directly in the OS Keychain / `SecretStore` (never in SQLite or logs).
#[tauri::command]
pub async fn save_secret(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> HelpyResult<()> {
    save_secret_sync(&state.secrets, &key, &value)
}

/// Checks platform audio devices and offline WAV fixture availability, returning diagnostic levels.
#[tauri::command]
pub async fn test_audio_capture(state: State<'_, AppState>) -> HelpyResult<AudioDiagnosticReport> {
    let _repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(probe_audio_capture)
        .await
        .map_err(|e| HelpyError::Audio(format!("test_audio_capture worker failed: {e}")))?
}

/// Returns built-in local and free cloud model presets for Settings and Onboarding.
#[tauri::command]
pub fn get_model_presets() -> Vec<ModelPreset> {
    get_model_presets_sync()
}

/// Tests connectivity to the configured LLM endpoint using credentials stored in Keychain.
#[tauri::command]
pub async fn test_llm_connection(state: State<'_, AppState>) -> HelpyResult<String> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let managed_llm = Arc::clone(&state.managed_llm);
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(cfg) = resolve_and_start_managed_local_llm_with_secrets(
            &repo,
            &db_path,
            resource_dir.as_deref(),
            &managed_llm,
            Some(&secrets),
        ) {
            let client = OpenAiCompatibleLlmClient::new(cfg, Arc::clone(&secrets));
            return client.test_connection();
        }
        test_llm_connection_with_repo(&repo, &secrets)
    })
    .await
    .map_err(|e| HelpyError::Llm(format!("test_llm_connection worker failed: {e}")))?
}

/// Queries upcoming native calendar events via macOS EventKit (or non-macOS fallback).
#[tauri::command]
pub async fn get_upcoming_calendar_events(
    state: State<'_, AppState>,
) -> HelpyResult<CalendarQueryResponse> {
    let repo = state.repo()?;
    let settings = load_settings_from_repo(&repo)?;
    if !settings.calendar_sync_enabled {
        return Ok(CalendarQueryResponse {
            status: "disabled".to_string(),
            events: Vec::new(),
        });
    }
    let provider = Arc::clone(&state.calendar_provider);
    tauri::async_runtime::spawn_blocking(move || provider.upcoming_events(3600, 86_400))
        .await
        .map_err(|e| HelpyError::Inference(format!("calendar query worker failed: {e}")))?
}

/// Builds a pre-meeting context brief from local FTS5 meeting history for a calendar event.
#[tauri::command]
pub async fn get_pre_meeting_brief(
    state: State<'_, AppState>,
    event: CalendarEvent,
) -> HelpyResult<PreMeetingBrief> {
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || build_pre_meeting_brief(&repo, &event))
        .await
        .map_err(|e| HelpyError::Validation(format!("pre_meeting_brief worker failed: {e}")))?
}

/// Polls running processes once for an active video/audio call when not currently recording.
#[tauri::command]
pub async fn check_active_call(
    state: State<'_, AppState>,
) -> HelpyResult<Option<DetectedCallEvent>> {
    let repo = state.repo()?;
    let active_recording = Arc::clone(&state.active_recording);
    let call_detector = Arc::clone(&state.call_detector);
    tauri::async_runtime::spawn_blocking(move || {
        let probe = SystemProcessProbe::new();
        check_active_call_with_probe(
            &repo,
            &active_recording,
            &call_detector,
            &probe,
            Utc::now().timestamp(),
        )
    })
    .await
    .map_err(|e| HelpyError::Audio(format!("check_active_call worker failed: {e}")))?
}

/// Suppresses repeat call-detected notifications for `app_name` during the cooldown window.
#[tauri::command]
pub async fn dismiss_detected_call(
    state: State<'_, AppState>,
    app_name: String,
) -> HelpyResult<()> {
    dismiss_detected_call_sync(&state.call_detector, &app_name, Utc::now().timestamp())
}

/// Computes workspace conversation, action completion, and keyword tracker analytics.
#[tauri::command]
pub async fn get_workspace_analytics(
    state: State<'_, AppState>,
    tracker_keywords: Option<Vec<String>>,
) -> HelpyResult<WorkspaceAnalytics> {
    let repo = state.repo()?;
    let keywords = tracker_keywords.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || compute_workspace_analytics(&repo, &keywords))
        .await
        .map_err(|e| HelpyError::Validation(format!("workspace_analytics worker failed: {e}")))?
}

/// Exports strictly aggregate, PII-free telemetry summary JSON.
#[tauri::command]
pub async fn export_telemetry_summary(
    state: State<'_, AppState>,
    tracker_keywords: Option<Vec<String>>,
) -> HelpyResult<String> {
    let repo = state.repo()?;
    let keywords = tracker_keywords.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || export_telemetry_summary_sync(&repo, &keywords))
        .await
        .map_err(|e| HelpyError::Validation(format!("export_telemetry worker failed: {e}")))?
}

/// Returns the active persisted authentication session if signed in.
#[tauri::command]
pub async fn get_auth_session(state: State<'_, AppState>) -> HelpyResult<Option<AuthSession>> {
    let repo = state.repo()?;
    get_auth_session_sync(&repo)
}

/// Signs in using remote server validation (email/license) or local demo/SSO modes.
#[tauri::command]
pub async fn sign_in(
    state: State<'_, AppState>,
    request: SignInRequest,
) -> HelpyResult<AuthSession> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let mode = request.mode.trim().to_ascii_lowercase();
    let session = match mode.as_str() {
        "email" | "license" => {
            tauri::async_runtime::spawn_blocking(move || {
                let s = verify_and_sign_in_remote(&repo, &secrets, &request)?;
                let _ = ensure_default_starter_connectors(&repo);
                Ok::<AuthSession, HelpyError>(s)
            })
            .await
            .map_err(|e| HelpyError::Validation(format!("sign_in worker failed: {e}")))??
        }
        _ => {
            let s = sign_in_sync(&repo, &secrets, &request)?;
            let _ = ensure_default_starter_connectors(&repo);
            s
        }
    };
    Ok(session)
}

/// Refreshes the active authentication session and subscription status from the account server.
#[tauri::command]
pub async fn refresh_auth_session(state: State<'_, AppState>) -> HelpyResult<Option<AuthSession>> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    tauri::async_runtime::spawn_blocking(move || refresh_auth_session_sync(&repo, &secrets))
        .await
        .map_err(|e| HelpyError::Validation(format!("refresh_auth_session worker failed: {e}")))?
}

/// Signs out by clearing session metadata from SQLite and secrets from `SecretStore`.
#[tauri::command]
pub async fn sign_out(state: State<'_, AppState>) -> HelpyResult<()> {
    let repo = state.repo()?;
    sign_out_sync(&repo, &state.secrets)
}

/// Runs a realistic 2-minute dual-channel simulated meeting (instant or ~5.5s live replay)
/// and auto-seeds a local Markdown vault connector if the workspace has none.
#[tauri::command]
pub async fn run_simulated_meeting(
    state: State<'_, AppState>,
    scenario: Option<String>,
    instant: Option<bool>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    let active_recording = Arc::clone(&state.active_recording);
    let active_simulation = Arc::clone(&state.active_simulation);
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        run_simulated_meeting_sync(
            &repo,
            &db_path,
            &active_recording,
            &active_simulation,
            Some(app_handle),
            scenario.as_deref(),
            instant.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("run_simulated_meeting worker failed: {e}")))?
}

/// Returns a PII-free Team Admin Edge Telemetry overview combining Seat 1's live workspace
/// metrics with 3 anonymized peer benchmarks.
#[tauri::command]
pub async fn get_team_admin_overview(
    state: State<'_, AppState>,
    tracker_keywords: Option<Vec<String>>,
) -> HelpyResult<TeamAdminOverview> {
    let repo = state.repo()?;
    let keywords = tracker_keywords.unwrap_or_else(default_team_tracker_keywords);
    tauri::async_runtime::spawn_blocking(move || get_team_admin_overview_sync(&repo, &keywords))
        .await
        .map_err(|e| HelpyError::Validation(format!("team_admin_overview worker failed: {e}")))?
}

/// Returns hardware profile, privacy guardrails, and local runtime status.
#[tauri::command]
pub async fn get_local_runtime_status(
    state: State<'_, AppState>,
) -> HelpyResult<LocalRuntimeStatus> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let managed_llm = Arc::clone(&state.managed_llm);
    tauri::async_runtime::spawn_blocking(move || {
        get_local_runtime_status_with_runtime(&repo, &db_path, resource_dir.as_deref(), &managed_llm)
    })
    .await
    .map_err(|e| HelpyError::Validation(format!("local_runtime_status worker failed: {e}")))?
}

/// Provisions, downloads if missing, starts, and verifies the local runtime pack + `llama-server` GGUF LLM.
#[tauri::command]
pub async fn provision_local_runtime(
    state: State<'_, AppState>,
    pack_id: Option<String>,
) -> HelpyResult<LocalRuntimeStatus> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let managed_llm = Arc::clone(&state.managed_llm);
    let app_handle = state.app_handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        install_real_local_bundle_sync(
            &repo,
            &db_path,
            resource_dir.as_deref(),
            &managed_llm,
            Some(&app_handle),
            pack_id.as_deref(),
        )
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("provision_local_runtime worker failed: {e}")))?
}

/// Stops any managed Local AI runtime and removes downloaded Whisper/GGUF/llama-server files
/// without touching the user's SQLite meetings, notes, or contacts.
#[tauri::command]
pub async fn uninstall_local_ai_runtime(
    state: State<'_, AppState>,
) -> HelpyResult<UninstallRuntimeReceipt> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let managed_llm = Arc::clone(&state.managed_llm);
    tauri::async_runtime::spawn_blocking(move || {
        uninstall_local_ai_runtime_sync(&repo, &db_path, resource_dir.as_deref(), &managed_llm)
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("uninstall_local_ai_runtime worker failed: {e}")))?
}

/// Syncs strictly aggregate Tier 1 Edge Telemetry (never audio/transcripts) to the configured web API.
#[tauri::command]
pub async fn sync_telemetry_to_webapp(
    state: State<'_, AppState>,
    tracker_keywords: Option<Vec<String>>,
) -> HelpyResult<SyncReceipt> {
    let repo = state.repo()?;
    let keywords = tracker_keywords.unwrap_or_else(default_team_tracker_keywords);
    tauri::async_runtime::spawn_blocking(move || sync_telemetry_to_webapp_sync(&repo, &keywords))
        .await
        .map_err(|e| HelpyError::Connector(format!("sync_telemetry_to_webapp worker failed: {e}")))?
}

/// Publishes strictly structured meeting insights (never audio/transcripts) to generate a share link.
#[tauri::command]
pub async fn publish_shareable_summary(
    state: State<'_, AppState>,
    meeting_id: String,
) -> HelpyResult<ShareLinkReceipt> {
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || publish_shareable_summary_sync(&repo, &meeting_id))
        .await
        .map_err(|e| {
            HelpyError::Connector(format!("publish_shareable_summary worker failed: {e}"))
        })?
}

/// Answers a natural-language question grounded in SQLite meetings, manual notes, action items,
/// and local runtime status for the interactive Helpy Companion drawer.
#[tauri::command]
pub async fn ask_helpy_companion(
    state: State<'_, AppState>,
    question: String,
    meeting_id: Option<String>,
) -> HelpyResult<CompanionReply> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let managed_llm = Arc::clone(&state.managed_llm);
    let secrets = Arc::clone(&state.secrets);
    tauri::async_runtime::spawn_blocking(move || {
        ask_helpy_companion_with_runtime(
            &repo,
            &db_path,
            resource_dir.as_deref(),
            Some(&managed_llm),
            &secrets,
            &question,
            meeting_id.as_deref(),
        )
    })
    .await
    .map_err(|e| HelpyError::Llm(format!("ask_helpy_companion worker failed: {e}")))?
}

/// Creates a standalone Solo Note / personal memo ready for immediate Markdown typing and AI structuring.
#[tauri::command]
pub async fn create_solo_note(
    state: State<'_, AppState>,
    title: Option<String>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let app_handle = state.app_handle.clone();
    create_solo_note_sync(&repo, Some(&app_handle), title)
}

/// Starts live voice dictation directly into an existing Solo Note without forcing tab change.
#[tauri::command]
pub async fn start_note_dictation(
    state: State<'_, AppState>,
    meeting_id: String,
    use_fixture_audio: Option<bool>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let active_arc = Arc::clone(&state.active_recording);
    let managed_llm = Arc::clone(&state.managed_llm);
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        managed_llm.stop();
        start_note_dictation_sync_with_runtime(
            &repo,
            &secrets,
            &active_arc,
            Some(&app_handle),
            &meeting_id,
            use_fixture_audio.unwrap_or(false),
            Some((&db_path, resource_dir.as_deref())),
        )
    })
    .await
    .map_err(|e| HelpyError::Audio(format!("start_note_dictation worker failed: {e}")))?
}

/// Stops active voice dictation on a Solo Note, appends dictated speech to notes, and unloads STT.
#[tauri::command]
pub async fn stop_note_dictation(
    state: State<'_, AppState>,
    meeting_id: Option<String>,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let active_arc = Arc::clone(&state.active_recording);
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        stop_note_dictation_sync(&repo, &active_arc, Some(&app_handle), meeting_id)
    })
    .await
    .map_err(|e| HelpyError::Audio(format!("stop_note_dictation worker failed: {e}")))?
}

/// Generates or refreshes structured AI insights directly from manual notes and/or spoken segments.
#[tauri::command]
pub async fn generate_note_insights(
    state: State<'_, AppState>,
    meeting_id: String,
) -> HelpyResult<MeetingDetail> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let managed_llm = Arc::clone(&state.managed_llm);
    let db_path = state.db_path.clone();
    let resource_dir = state.resource_dir.clone();
    let app_handle = state.app_handle.clone();

    tauri::async_runtime::spawn_blocking(move || {
        generate_note_insights_sync_with_runtime(
            &repo,
            &secrets,
            Some(&app_handle),
            &meeting_id,
            Some((&managed_llm, &db_path, resource_dir.as_deref())),
        )
    })
    .await
    .map_err(|e| HelpyError::Llm(format!("generate_note_insights worker failed: {e}")))?
}

/// Performs a clean Factory Reset wiping local SQLite data, downloaded models, Keychain keys, and temp files.
#[tauri::command]
pub async fn factory_reset_workspace(state: State<'_, AppState>) -> HelpyResult<AppSnapshot> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    let secrets = Arc::clone(&state.secrets);
    let active_arc = Arc::clone(&state.active_recording);
    let managed_llm = Arc::clone(&state.managed_llm);
    state.active_simulation.store(false, Ordering::Release);
    tauri::async_runtime::spawn_blocking(move || {
        managed_llm.stop();
        factory_reset_workspace_sync(&repo, &db_path, &secrets, &active_arc)
    })
    .await
    .map_err(|e| HelpyError::Validation(format!("factory_reset_workspace worker failed: {e}")))?
}

/// Recalls semantically related prior meetings, agreements, and unresolved action items from local SQLite.
#[tauri::command]
pub async fn get_meeting_memory(
    state: State<'_, AppState>,
    meeting_id: Option<String>,
    query: Option<String>,
    limit: Option<usize>,
) -> HelpyResult<MemoryRecallResponse> {
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || {
        recall_related_memories(&repo, meeting_id.as_deref(), query.as_deref(), limit.unwrap_or(4))
    })
    .await
    .map_err(|e| HelpyError::Inference(format!("get_meeting_memory worker failed: {e}")))?
}

/// Executes a 1-click Action Card against Gmail, Outlook, WhatsApp, Linear, Jira, Telegram, Teams, or Markdown.
#[tauri::command]
pub async fn execute_action_card(
    state: State<'_, AppState>,
    meeting_id: String,
    target: String,
    title: String,
    body: String,
    priority: Option<String>,
    open_in_browser: Option<bool>,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    tauri::async_runtime::spawn_blocking(move || {
        execute_action_card_sync(
            &repo,
            &secrets,
            &meeting_id,
            &target,
            &title,
            &body,
            priority.as_deref(),
            open_in_browser.unwrap_or(true),
        )
    })
    .await
    .map_err(|e| HelpyError::Connector(format!("execute_action_card worker failed: {e}")))?
}

/// Assigns or updates the B2B project/client label for a meeting or solo note.
#[tauri::command]
pub async fn set_meeting_project(
    state: State<'_, AppState>,
    meeting_id: String,
    project_name: String,
) -> HelpyResult<String> {
    let repo = state.repo()?;
    set_meeting_project_setting(&repo, &meeting_id, &project_name)
}

/// Searches contacts across local SQLite, Apple Contacts, and Calendar attendees.
#[tauri::command]
pub async fn search_contacts(
    state: State<'_, AppState>,
    query: String,
) -> HelpyResult<Vec<ResolvedContact>> {
    let repo = state.repo()?;
    tauri::async_runtime::spawn_blocking(move || search_contacts_core(&query, &repo))
        .await
        .map_err(|e| HelpyError::Inference(format!("search_contacts worker failed: {e}")))
}

/// Validates and persists a contact into Helpy's local SQLite directory.
#[tauri::command]
pub async fn save_contact(
    state: State<'_, AppState>,
    display_name: String,
    email: String,
    organization: Option<String>,
) -> HelpyResult<ResolvedContact> {
    let repo = state.repo()?;
    save_contact_sync(&repo, &display_name, &email, organization.as_deref())
}

/// Executes a structured email action card (Apple Mail .eml, Gmail, Outlook, SMTP, or Copy).
#[tauri::command]
pub async fn execute_email_action(
    state: State<'_, AppState>,
    request: EmailActionRequest,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let db_path = state.db_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        execute_email_action_sync(&repo, &secrets, &db_path, request, true)
    })
    .await
    .map_err(|e| HelpyError::Connector(format!("execute_email_action worker failed: {e}")))?
}

/// Executes a structured calendar action card (Apple Calendar, Google Calendar, Outlook, or .ics export).
#[tauri::command]
pub async fn execute_calendar_action(
    state: State<'_, AppState>,
    request: CalendarActionRequest,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let repo = state.repo()?;
    let db_path = state.db_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        execute_calendar_action_sync(&repo, &db_path, request, true)
    })
    .await
    .map_err(|e| HelpyError::Connector(format!("execute_calendar_action worker failed: {e}")))?
}

/// Executes a reminder or task action card (Apple Reminders, Linear, Jira, or Notion).
#[tauri::command]
pub async fn execute_reminder_action(
    state: State<'_, AppState>,
    request: ReminderActionRequest,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    tauri::async_runtime::spawn_blocking(move || {
        execute_reminder_action_sync(&repo, &secrets, request, true)
    })
    .await
    .map_err(|e| HelpyError::Connector(format!("execute_reminder_action worker failed: {e}")))?
}

/// Helper invoked by the system tray `Start Meeting` menu item.
pub fn trigger_start_from_tray(app_handle: &AppHandle) -> HelpyResult<MeetingDetail> {
    let state = app_handle.state::<AppState>();
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let active_arc = Arc::clone(&state.active_recording);
    state.managed_llm.stop();
    start_meeting_sync_with_runtime(
        &repo,
        &secrets,
        &active_arc,
        Some(app_handle),
        None,
        false,
        Some((&state.db_path, state.resource_dir.as_deref())),
    )
}

/// Helper invoked by the system tray `Stop Meeting` menu item.
pub fn trigger_stop_from_tray(app_handle: &AppHandle) -> HelpyResult<MeetingDetail> {
    let state = app_handle.state::<AppState>();
    let repo = state.repo()?;
    let secrets = Arc::clone(&state.secrets);
    let active_arc = Arc::clone(&state.active_recording);
    stop_meeting_sync_with_runtime(
        &repo,
        &secrets,
        &active_arc,
        Some(app_handle),
        None,
        Some((&state.managed_llm, &state.db_path, state.resource_dir.as_deref())),
    )
}

pub fn load_settings_from_repo(repo: &MeetingRepository) -> HelpyResult<AppSettings> {
    match repo.get_setting(APP_SETTINGS_KEY)? {
        Some(json_str) => serde_json::from_str::<AppSettings>(&json_str)
            .map_err(|e| HelpyError::Validation(format!("corrupt app_settings JSON: {e}"))),
        None => Ok(AppSettings::default()),
    }
}

pub fn save_settings_to_repo(
    repo: &MeetingRepository,
    settings: &AppSettings,
) -> HelpyResult<AppSettings> {
    if settings.llm_base_url.trim().is_empty() {
        return Err(HelpyError::Validation(
            "llm_base_url cannot be empty".to_string(),
        ));
    }
    if settings.llm_model.trim().is_empty() {
        return Err(HelpyError::Validation(
            "llm_model cannot be empty".to_string(),
        ));
    }

    let mut normalized = settings.clone();
    normalized.llm_base_url = normalized.llm_base_url.trim().to_string();
    normalized.llm_model = normalized.llm_model.trim().to_string();
    normalized.byok_secret_key = normalized
        .byok_secret_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    normalized.vad_model_path = normalized
        .vad_model_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    normalized.whisper_binary_path = normalized
        .whisper_binary_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    normalized.whisper_model_path = normalized
        .whisper_model_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    normalized.stt_cloud_base_url = {
        let trimmed = normalized.stt_cloud_base_url.trim();
        if trimmed.is_empty() {
            match normalized.stt_backend {
                SttBackendOption::OpenAiWhisper => DEFAULT_OPENAI_STT_URL.to_string(),
                _ => DEFAULT_GROQ_STT_URL.to_string(),
            }
        } else {
            trimmed.to_string()
        }
    };
    normalized.stt_cloud_model = {
        let trimmed = normalized.stt_cloud_model.trim();
        if trimmed.is_empty() {
            match normalized.stt_backend {
                SttBackendOption::OpenAiWhisper => DEFAULT_OPENAI_STT_MODEL.to_string(),
                _ => DEFAULT_GROQ_STT_MODEL.to_string(),
            }
        } else {
            trimmed.to_string()
        }
    };
    normalized.stt_secret_key = normalized
        .stt_secret_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    normalized.custom_vocabulary = normalized
        .custom_vocabulary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    normalized.local_runtime_pack = {
        let trimmed = normalized.local_runtime_pack.trim();
        if trimmed.is_empty() {
            "auto".to_string()
        } else {
            trimmed.to_string()
        }
    };
    normalized.sync_api_url = normalized
        .sync_api_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string());

    let json_str = serde_json::to_string(&normalized)
        .map_err(|e| HelpyError::Validation(format!("failed to serialize app_settings: {e}")))?;
    repo.set_setting(APP_SETTINGS_KEY, &json_str)?;
    Ok(normalized)
}

pub fn save_secret_sync(
    secrets: &Arc<dyn SecretStore>,
    key: &str,
    value: &str,
) -> HelpyResult<()> {
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() {
        return Err(HelpyError::Validation(
            "secret key cannot be empty".to_string(),
        ));
    }
    if value.trim().is_empty() {
        return Err(HelpyError::Validation(
            "secret value cannot be empty".to_string(),
        ));
    }
    secrets.set_secret(trimmed_key, value)
}

pub fn load_meeting_detail(
    repo: &MeetingRepository,
    meeting_id: &str,
) -> HelpyResult<MeetingDetail> {
    let meeting = repo.get_meeting(meeting_id)?;
    let segments = repo.list_transcript_segments(meeting_id)?;
    let dispatch_logs = repo.list_dispatch_logs(meeting_id)?;
    let action_checks = load_action_checks(repo, &meeting)?;
    let display_title = meeting.title.as_deref().unwrap_or("");
    let project_name = Some(infer_meeting_project(
        repo,
        meeting_id,
        display_title,
        &meeting.manual_notes,
    ));
    Ok(MeetingDetail {
        meeting,
        segments,
        dispatch_logs,
        action_checks,
        project_name,
    })
}

fn load_action_checks(repo: &MeetingRepository, meeting: &Meeting) -> HelpyResult<Vec<bool>> {
    let item_count = meeting
        .insights_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<MeetingInsights>(raw).ok())
        .map(|ins| ins.action_items.len())
        .unwrap_or(0);

    let key = format!("{ACTION_CHECKS_KEY_PREFIX}{}", meeting.id);
    let mut checks = match repo.get_setting(&key)? {
        Some(raw) => serde_json::from_str::<Vec<bool>>(&raw).unwrap_or_default(),
        None => Vec::new(),
    };
    checks.resize(item_count, false);
    Ok(checks)
}

pub fn update_insights_sync(
    repo: &MeetingRepository,
    meeting_id: &str,
    insights: MeetingInsights,
    action_checks: Option<Vec<bool>>,
) -> HelpyResult<MeetingDetail> {
    validate_insights(&insights)?;
    let insights_json = serde_json::to_string(&insights)
        .map_err(|e| HelpyError::Validation(format!("failed to serialize insights: {e}")))?;

    repo.set_insights_json(meeting_id, &insights_json)?;
    if !insights.title.trim().is_empty() {
        repo.update_meeting_title(meeting_id, Some(insights.title.trim()))?;
    }

    if let Some(mut checks) = action_checks {
        checks.resize(insights.action_items.len(), false);
        let key = format!("{ACTION_CHECKS_KEY_PREFIX}{meeting_id}");
        let checks_json = serde_json::to_string(&checks).map_err(|e| {
            HelpyError::Validation(format!("failed to serialize action checks: {e}"))
        })?;
        repo.set_setting(&key, &checks_json)?;
    }

    load_meeting_detail(repo, meeting_id)
}

pub fn save_connector_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    connector: Connector,
) -> HelpyResult<Connector> {
    // Validate connector type and config JSON structure before persisting.
    let _driver = ConnectorFactory::build(&connector, secrets)?;
    repo.upsert_connector(&connector)
}

pub fn test_connector_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    connector_id: &str,
    meeting_id: Option<&str>,
) -> HelpyResult<DispatchReceipt> {
    let connector = repo.get_connector(connector_id)?;
    let payload = match meeting_id {
        Some(id) => build_export_payload_for_meeting(repo, id, None, true, false)?,
        None => sample_preview_payload(),
    };
    DispatchManager::new(repo.clone(), Arc::clone(secrets)).dispatch(&connector, &payload)
}

#[allow(clippy::too_many_arguments)]
pub fn dispatch_meeting_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    connector_id: &str,
    rendered_override: Option<String>,
    dry_run: bool,
    force: bool,
) -> HelpyResult<DispatchReceipt> {
    let payload = build_export_payload_for_meeting(
        repo,
        meeting_id,
        rendered_override.filter(|s| !s.trim().is_empty()),
        dry_run,
        force,
    )?;

    let manager = DispatchManager::new(repo.clone(), Arc::clone(secrets));
    let result = manager.dispatch_by_id(connector_id, &payload);

    if !dry_run {
        if let Ok(updated_meeting) = repo.get_meeting(meeting_id) {
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated_meeting);
        }
        let logs = repo.list_dispatch_logs(meeting_id).unwrap_or_default();
        emit_event(
            app_handle,
            EVENT_DISPATCH_UPDATED,
            &DispatchUpdatedEvent {
                meeting_id: meeting_id.to_string(),
                dispatch_logs: logs,
                receipt: result.as_ref().ok().cloned(),
            },
        );
    }

    result
}

pub fn start_meeting_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    title: Option<String>,
    use_fixture_audio: bool,
) -> HelpyResult<MeetingDetail> {
    start_meeting_sync_with_runtime(
        repo,
        secrets,
        active_recording,
        app_handle,
        title,
        use_fixture_audio,
        None,
    )
}

pub fn start_meeting_sync_with_runtime(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    title: Option<String>,
    use_fixture_audio: bool,
    runtime_ctx: Option<(&Path, Option<&Path>)>,
) -> HelpyResult<MeetingDetail> {
    {
        let guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        if let Some(existing) = guard.as_ref() {
            return Err(HelpyError::Validation(format!(
                "meeting '{}' is already recording",
                existing.meeting_id
            )));
        }
    }

    let settings = load_settings_from_repo(repo)?;
    let meeting_id = format!("mtg-{}", Uuid::new_v4());
    let cleaned_title = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let started_at = Utc::now().timestamp();
    repo.create_meeting(&meeting_id, cleaned_title.as_deref(), started_at)?;

    let vad_path = settings
        .vad_model_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists());
    let (vad_me, vad_others, chunker_config) = if use_fixture_audio {
        (
            Box::new(SileroOnnxVad::load_or_fallback(vad_path.as_deref())?),
            Box::new(SileroOnnxVad::load_or_fallback(vad_path.as_deref())?),
            SpeechChunkerConfig::default(),
        )
    } else {
        (
            Box::new(SileroOnnxVad::load_or_live_fallback(vad_path.as_deref())?),
            Box::new(SileroOnnxVad::load_or_live_fallback(vad_path.as_deref())?),
            SpeechChunkerConfig::live_interactive(),
        )
    };

    let (runtime_root_opt, resource_dir_opt) = match runtime_ctx {
        Some((db_path, res_dir)) => {
            let base_dir = resolve_runtime_base_dir(db_path);
            let (rt_root, _) = LocalRuntimeManager::resolve_runtime_root(base_dir);
            (Some(rt_root), res_dir)
        }
        None => (None, None),
    };

    let stt = build_stt_engine_with_runtime(
        &settings,
        secrets,
        resource_dir_opt,
        runtime_root_opt.as_deref(),
    )?;
    let capturer = build_audio_capturer(use_fixture_audio)?;

    let mut pipeline = AudioInferencePipeline::new(
        repo.clone(),
        &meeting_id,
        capturer,
        vad_me,
        vad_others,
        stt,
        chunker_config,
    );

    if let Err(err) = pipeline.start() {
        if let Ok(failed_meeting) = repo.get_meeting(&meeting_id) {
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &failed_meeting);
        }
        return Err(err);
    }

    let recording_meeting = repo.get_meeting(&meeting_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &recording_meeting);

    let pipeline_arc = Arc::new(Mutex::new(Some(pipeline)));
    let monitor_stop = Arc::new(AtomicBool::new(false));
    let last_merged_segment_id = Arc::new(Mutex::new(None));
    let monitor_thread = spawn_recording_monitor(
        repo.clone(),
        meeting_id.clone(),
        Arc::clone(&pipeline_arc),
        Arc::clone(&monitor_stop),
        app_handle.cloned(),
        0,
        false,
        Arc::clone(&last_merged_segment_id),
    );

    {
        let mut guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        *guard = Some(ActiveRecordingHandle {
            meeting_id: meeting_id.clone(),
            pipeline: pipeline_arc,
            monitor_stop,
            monitor_thread,
            baseline_segment_id: None,
            last_merged_segment_id,
        });
    }

    load_meeting_detail(repo, &meeting_id)
}

pub fn stop_meeting_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: Option<String>,
) -> HelpyResult<MeetingDetail> {
    stop_meeting_sync_with_runtime(repo, secrets, active_recording, app_handle, meeting_id, None)
}

pub fn stop_meeting_sync_with_runtime(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: Option<String>,
    managed_llm_ctx: Option<(&Arc<ManagedLlamaServer>, &Path, Option<&Path>)>,
) -> HelpyResult<MeetingDetail> {
    let handle_opt = {
        let mut guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        guard.take()
    };

    let Some(mut handle) = handle_opt else {
        return Err(HelpyError::Validation(
            "no active recording session to stop".to_string(),
        ));
    };

    if let Some(ref requested_id) = meeting_id {
        if requested_id != &handle.meeting_id {
            let mut guard = active_recording
                .lock()
                .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
            *guard = Some(handle);
            return Err(HelpyError::Validation(format!(
                "requested meeting '{requested_id}' does not match active recording"
            )));
        }
    }

    let target_id = handle.meeting_id.clone();
    handle.monitor_stop.store(true, Ordering::Release);
    if let Some(thread_handle) = handle.monitor_thread.take() {
        let _ = thread_handle.join();
    }

    let existing_segments = repo.list_transcript_segments(&target_id)?;
    let last_seen_id = existing_segments.iter().map(|s| s.id).max().unwrap_or(0);

    let mut pipeline = {
        let mut p_guard = handle
            .pipeline
            .lock()
            .map_err(|_| HelpyError::Inference("pipeline lock poisoned".to_string()))?;
        p_guard.take().ok_or_else(|| {
            HelpyError::Inference("active pipeline already consumed".to_string())
        })?
    };

    let stop_result = pipeline.stop();
    let stt_still_loaded = pipeline.stt_loaded();
    drop(pipeline);

    let all_segments = repo.list_transcript_segments(&target_id)?;
    for seg in all_segments.iter().filter(|s| s.id > last_seen_id) {
        emit_event(app_handle, EVENT_TRANSCRIPT_SEGMENT, seg);
    }

    if let Err(err) = stop_result {
        if let Ok(failed) = repo.get_meeting(&target_id) {
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &failed);
        }
        return Err(err);
    }

    let finalized_meeting = repo.get_meeting(&target_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &finalized_meeting);

    run_post_stop_insights_and_auto_dispatch_with_runtime(
        repo,
        secrets,
        app_handle,
        &target_id,
        stt_still_loaded,
        managed_llm_ctx,
    )?;

    load_meeting_detail(repo, &target_id)
}

pub fn retry_meeting_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
) -> HelpyResult<MeetingDetail> {
    retry_meeting_sync_with_runtime(repo, secrets, app_handle, meeting_id, None)
}

pub fn retry_meeting_sync_with_runtime(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    managed_llm_ctx: Option<(&Arc<ManagedLlamaServer>, &Path, Option<&Path>)>,
) -> HelpyResult<MeetingDetail> {
    let restored = repo.retry_meeting(meeting_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &restored);

    match restored.status {
        MeetingStatus::Recording => {
            repo.transition_meeting_status(meeting_id, MeetingStatus::FinalizingTranscript)?;
            let finalizing = repo.get_meeting(meeting_id)?;
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &finalizing);
            run_post_stop_insights_and_auto_dispatch_with_runtime(
                repo,
                secrets,
                app_handle,
                meeting_id,
                false,
                managed_llm_ctx,
            )?;
        }
        MeetingStatus::FinalizingTranscript | MeetingStatus::GeneratingInsights => {
            run_post_stop_insights_and_auto_dispatch_with_runtime(
                repo,
                secrets,
                app_handle,
                meeting_id,
                false,
                managed_llm_ctx,
            )?;
        }
        MeetingStatus::Dispatching => {
            let settings = load_settings_from_repo(repo)?;
            if settings.auto_dispatch_enabled {
                run_auto_dispatch(repo, secrets, app_handle, meeting_id)?;
            }
        }
        _ => {}
    }

    load_meeting_detail(repo, meeting_id)
}

#[cfg_attr(not(test), allow(dead_code))]
fn run_post_stop_insights_and_auto_dispatch(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    stt_is_loaded: bool,
) -> HelpyResult<()> {
    run_post_stop_insights_and_auto_dispatch_with_runtime(
        repo,
        secrets,
        app_handle,
        meeting_id,
        stt_is_loaded,
        None,
    )
}

fn run_post_stop_insights_and_auto_dispatch_with_runtime(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    stt_is_loaded: bool,
    managed_llm_ctx: Option<(&Arc<ManagedLlamaServer>, &Path, Option<&Path>)>,
) -> HelpyResult<()> {
    let settings = load_settings_from_repo(repo)?;
    let llm_config = managed_llm_ctx
        .and_then(|(managed, db_path, res_dir)| {
            resolve_and_start_managed_local_llm_with_secrets(
                repo,
                db_path,
                res_dir,
                managed,
                Some(secrets),
            )
        })
        .unwrap_or_else(|| build_llm_config(&settings));

    if repo.get_meeting(meeting_id)?.status == MeetingStatus::FinalizingTranscript {
        repo.transition_meeting_status(meeting_id, MeetingStatus::GeneratingInsights)?;
        let generating = repo.get_meeting(meeting_id)?;
        emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &generating);
    }

    let engine = InsightsEngine::new(llm_config.clone());
    let client = OpenAiCompatibleLlmClient::new(llm_config, Arc::clone(secrets));
    let ui_lang = match settings.ui_language {
        UiLanguage::Es => "es",
        UiLanguage::En => "en",
    };
    let known_contacts = repo.list_known_contact_names(25).unwrap_or_default();

    match engine.generate_for_meeting_with_context(
        repo,
        meeting_id,
        &client,
        stt_is_loaded,
        ui_lang,
        &known_contacts,
    ) {
        Ok(mut insights) => {
            enrich_insights_with_contacts(&mut insights, repo);
            if let Ok(enriched_json) = serde_json::to_string(&insights) {
                let _ = repo.set_insights_json(meeting_id, &enriched_json);
            }
            let ready = repo.get_meeting(meeting_id)?;
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &ready);

            if ready.status == MeetingStatus::ReadyForReview && settings.auto_dispatch_enabled {
                run_auto_dispatch(repo, secrets, app_handle, meeting_id)?;
            }
        }
        Err(err) => {
            tracing::warn!(meeting_id = %meeting_id, "insights generation failed: {err}");
            if settings.execution_mode != ExecutionMode::Cloud
                && matches!(err, HelpyError::Llm(_) | HelpyError::Validation(_))
            {
                if let Ok(mut current) = repo.get_meeting(meeting_id) {
                    if current.status == MeetingStatus::Failed {
                        if let Ok(restored) = repo.retry_meeting(meeting_id) {
                            current = restored;
                        }
                    }
                    if current.status == MeetingStatus::GeneratingInsights {
                        let segments = repo
                            .list_transcript_segments(meeting_id)
                            .unwrap_or_default();
                        let mut fallback = build_local_extractive_insights(
                            &current,
                            &segments,
                            settings.ui_language,
                        );
                        enrich_insights_with_contacts(&mut fallback, repo);
                        if validate_insights(&fallback).is_ok() {
                            if let Ok(insights_json) = serde_json::to_string(&fallback) {
                                let _ = repo.set_insights_json(meeting_id, &insights_json);
                                if current
                                    .title
                                    .as_deref()
                                    .map(str::trim)
                                    .unwrap_or("")
                                    .is_empty()
                                {
                                    let _ = repo.update_meeting_title(meeting_id, Some(&fallback.title));
                                }
                                let _ = repo.sync_meeting_fts(meeting_id);
                                if let Ok(ready) = repo.transition_meeting_status(
                                    meeting_id,
                                    MeetingStatus::ReadyForReview,
                                ) {
                                    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &ready);
                                    if settings.auto_dispatch_enabled {
                                        run_auto_dispatch(repo, secrets, app_handle, meeting_id)?;
                                    }
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
            if let Ok(failed) = repo.get_meeting(meeting_id) {
                emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &failed);
            }
        }
    }

    Ok(())
}

fn run_auto_dispatch(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
) -> HelpyResult<()> {
    let connectors = repo.list_connectors()?;
    let auto_connectors: Vec<Connector> = connectors
        .into_iter()
        .filter(|c| c.enabled && c.auto_dispatch)
        .collect();
    if auto_connectors.is_empty() {
        return Ok(());
    }

    let payload = build_export_payload_for_meeting(repo, meeting_id, None, false, false)?;
    let manager = DispatchManager::new(repo.clone(), Arc::clone(secrets));

    for connector in auto_connectors {
        let receipt = match manager.dispatch(&connector, &payload) {
            Ok(receipt) => Some(receipt),
            Err(err) => {
                tracing::warn!(
                    meeting_id = %meeting_id,
                    connector_id = %connector.id,
                    "auto-dispatch failed: {err}"
                );
                None
            }
        };

        if let Ok(updated) = repo.get_meeting(meeting_id) {
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated);
        }
        let logs = repo.list_dispatch_logs(meeting_id).unwrap_or_default();
        emit_event(
            app_handle,
            EVENT_DISPATCH_UPDATED,
            &DispatchUpdatedEvent {
                meeting_id: meeting_id.to_string(),
                dispatch_logs: logs,
                receipt,
            },
        );

        if repo.get_meeting(meeting_id)?.status == MeetingStatus::Failed {
            break;
        }
    }

    Ok(())
}

fn build_export_payload_for_meeting(
    repo: &MeetingRepository,
    meeting_id: &str,
    rendered_override: Option<String>,
    dry_run: bool,
    force: bool,
) -> HelpyResult<MeetingExportPayload> {
    let meeting = repo.get_meeting(meeting_id)?;
    let insights_json = meeting.insights_json.as_deref().ok_or_else(|| {
        HelpyError::Validation(format!(
            "meeting '{meeting_id}' has no structured insights ready for dispatch"
        ))
    })?;
    let insights: MeetingInsights = serde_json::from_str(insights_json)
        .map_err(|e| HelpyError::Validation(format!("invalid stored insights JSON: {e}")))?;

    let title = meeting
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| insights.title.clone());

    Ok(MeetingExportPayload {
        meeting_id: meeting.id,
        title,
        started_at: meeting.started_at,
        ended_at: meeting.ended_at,
        manual_notes: meeting.manual_notes,
        insights,
        rendered_override,
        dry_run,
        force,
    })
}

fn sample_preview_payload() -> MeetingExportPayload {
    MeetingExportPayload {
        meeting_id: "mtg-preview".to_string(),
        title: "Connector Dry-Run Verification".to_string(),
        started_at: Utc::now().timestamp(),
        ended_at: None,
        manual_notes: "Manual note verification item.".to_string(),
        insights: MeetingInsights {
            title: "Connector Dry-Run Verification".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Dry-run payload rendered to verify connector configuration."
                .to_string(),
            key_decisions: vec!["Validate connector credentials via Keychain".to_string()],
            action_items: vec![],
            follow_up_suggestions: vec![],
            open_questions: vec![],
            ..Default::default()
        },
        rendered_override: None,
        dry_run: true,
        force: false,
    }
}

/// Returns ready-to-use local and free cloud model presets for Settings and Onboarding.
pub fn get_model_presets_sync() -> Vec<ModelPreset> {
    vec![
        ModelPreset {
            id: "bundled-local".to_string(),
            name: "Bundled Local (Zero-Setup)".to_string(),
            kind: "stt".to_string(),
            execution_mode: ExecutionMode::Local,
            backend: "bundled_local".to_string(),
            base_url: String::new(),
            model: "apple-speech-on-device".to_string(),
            secret_key: None,
            description: "Zero-setup on-device transcription using Whisper when provisioned or native Apple Speech recognition.".to_string(),
            is_free: true,
        },
        ModelPreset {
            id: "openrouter-free".to_string(),
            name: "OpenRouter Free".to_string(),
            kind: "llm".to_string(),
            execution_mode: ExecutionMode::Cloud,
            backend: "openrouter".to_string(),
            base_url: DEFAULT_OPENROUTER_BASE_URL.to_string(),
            model: OPENROUTER_FREE_MODEL.to_string(),
            secret_key: Some("openrouter_api_key".to_string()),
            description: "Zero-cost cloud insights via OpenRouter free router with automatic schema fallback.".to_string(),
            is_free: true,
        },
        ModelPreset {
            id: "ollama-qwen25-7b".to_string(),
            name: "Ollama Qwen 2.5 7B".to_string(),
            kind: "llm".to_string(),
            execution_mode: ExecutionMode::Local,
            backend: "ollama".to_string(),
            base_url: DEFAULT_OLLAMA_BASE_URL.to_string(),
            model: DEFAULT_OLLAMA_MODEL.to_string(),
            secret_key: None,
            description: "High-accuracy local quantized 7B model with keep_alive=0 memory release.".to_string(),
            is_free: true,
        },
        ModelPreset {
            id: "ollama-gemma3-4b".to_string(),
            name: "Ollama Gemma 3 4B".to_string(),
            kind: "llm".to_string(),
            execution_mode: ExecutionMode::Local,
            backend: "ollama".to_string(),
            base_url: DEFAULT_OLLAMA_BASE_URL.to_string(),
            model: GEMMA3_4B_MODEL.to_string(),
            secret_key: None,
            description: "Lightweight local 4B model for 8 GB laptops and fast post-call summaries.".to_string(),
            is_free: true,
        },
        ModelPreset {
            id: "groq-whisper-turbo".to_string(),
            name: "Groq Whisper Turbo".to_string(),
            kind: "stt".to_string(),
            execution_mode: ExecutionMode::Cloud,
            backend: "groq_whisper".to_string(),
            base_url: DEFAULT_GROQ_STT_URL.to_string(),
            model: DEFAULT_GROQ_STT_MODEL.to_string(),
            secret_key: Some("groq_api_key".to_string()),
            description: "Ultra-fast cloud Whisper Large v3 Turbo transcription via Groq free tier.".to_string(),
            is_free: true,
        },
        ModelPreset {
            id: "local-whisper-cpp".to_string(),
            name: "Local Whisper.cpp".to_string(),
            kind: "stt".to_string(),
            execution_mode: ExecutionMode::Local,
            backend: "whisper_cpp".to_string(),
            base_url: String::new(),
            model: "large-v3-turbo-q5".to_string(),
            secret_key: None,
            description: "100% offline quantized whisper.cpp speech-to-text on your machine.".to_string(),
            is_free: true,
        },
    ]
}

pub fn poll_call_detector_tick(state: &AppState) -> HelpyResult<Option<DetectedCallEvent>> {
    let repo = state.repo()?;
    let probe = SystemProcessProbe::new();
    check_active_call_with_probe(
        &repo,
        &state.active_recording,
        &state.call_detector,
        &probe,
        Utc::now().timestamp(),
    )
}

pub fn check_active_call_with_probe(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    call_detector: &Arc<Mutex<CallDetector>>,
    probe: &dyn ProcessProbe,
    now_epoch: i64,
) -> HelpyResult<Option<DetectedCallEvent>> {
    {
        let rec_guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        if rec_guard.is_some() {
            return Ok(None);
        }
    }

    let settings = load_settings_from_repo(repo)?;
    if !settings.call_detector_enabled {
        return Ok(None);
    }

    let mut detector = call_detector
        .lock()
        .map_err(|_| HelpyError::Audio("call detector lock poisoned".to_string()))?;
    detector.poll_at(probe, now_epoch)
}

pub fn dismiss_detected_call_sync(
    call_detector: &Arc<Mutex<CallDetector>>,
    app_name: &str,
    now_epoch: i64,
) -> HelpyResult<()> {
    let trimmed = app_name.trim();
    if trimmed.is_empty() {
        return Err(HelpyError::Validation(
            "app_name cannot be empty".to_string(),
        ));
    }
    let mut detector = call_detector
        .lock()
        .map_err(|_| HelpyError::Audio("call detector lock poisoned".to_string()))?;
    detector.dismiss(trimmed, now_epoch);
    Ok(())
}

pub fn export_telemetry_summary_sync(
    repo: &MeetingRepository,
    tracker_keywords: &[String],
) -> HelpyResult<String> {
    let analytics = compute_workspace_analytics(repo, tracker_keywords)?;
    export_privacy_safe_telemetry_json(&analytics)
}

pub fn update_meeting_title_sync(
    repo: &MeetingRepository,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    title: &str,
) -> HelpyResult<Meeting> {
    let trimmed = title.trim();
    let title_opt = if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    };
    let updated = repo.update_meeting_title(meeting_id, title_opt)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated);
    Ok(updated)
}

pub fn delete_meeting_sync(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    meeting_id: &str,
) -> HelpyResult<()> {
    let guard = active_recording
        .lock()
        .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
    if let Some(handle) = guard.as_ref() {
        if handle.meeting_id == meeting_id {
            return Err(HelpyError::Validation(
                "cannot delete a meeting while it is actively recording".to_string(),
            ));
        }
    }
    drop(guard);

    repo.delete_meeting(meeting_id)?;
    let _ = repo.delete_setting(&format!("{ACTION_CHECKS_KEY_PREFIX}{meeting_id}"));
    Ok(())
}

fn ensure_not_actively_recording(
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    meeting_id: &str,
    action_label: &str,
) -> HelpyResult<()> {
    let guard = active_recording
        .lock()
        .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
    if let Some(handle) = guard.as_ref() {
        if handle.meeting_id == meeting_id {
            return Err(HelpyError::Validation(format!(
                "cannot {action_label} while meeting '{meeting_id}' is actively recording"
            )));
        }
    }
    Ok(())
}

pub fn delete_transcript_segment_sync(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    segment_id: i64,
) -> HelpyResult<MeetingDetail> {
    ensure_not_actively_recording(active_recording, meeting_id, "delete transcript segment")?;
    let updated = repo.delete_transcript_segment(meeting_id, segment_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated);
    load_meeting_detail(repo, meeting_id)
}

pub fn clear_transcript_sync(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
) -> HelpyResult<MeetingDetail> {
    ensure_not_actively_recording(active_recording, meeting_id, "clear transcript")?;
    let updated = repo.clear_transcript(meeting_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated);
    load_meeting_detail(repo, meeting_id)
}

pub fn clear_meeting_insights_sync(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
) -> HelpyResult<MeetingDetail> {
    ensure_not_actively_recording(active_recording, meeting_id, "clear meeting insights")?;
    let updated = repo.clear_meeting_insights(meeting_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated);
    load_meeting_detail(repo, meeting_id)
}

fn permission_code_to_state(code: i32) -> String {
    match code {
        1 => "granted".to_string(),
        0 => "not_determined".to_string(),
        _ => "denied".to_string(),
    }
}

pub fn get_macos_permissions_status_sync(repo: &MeetingRepository) -> MacOsPermissionsStatus {
    let has_synced_contacts = repo
        .search_saved_contacts("")
        .map(|rows| rows.iter().any(|r| r.source == "macos_contacts"))
        .unwrap_or(false);
    let contacts_state = if has_synced_contacts {
        "granted".to_string()
    } else {
        "not_determined".to_string()
    };

    #[cfg(target_os = "macos")]
    {
        let microphone = permission_code_to_state(crate::audio::platform::macos_mic_auth_status());
        let screen_recording = if crate::audio::platform::macos_sck_preflight_access() {
            "granted".to_string()
        } else {
            "not_determined".to_string()
        };
        let speech_recognition =
            permission_code_to_state(crate::inference::stt::apple_speech_auth_status());
        let calendar =
            permission_code_to_state(crate::calendar::MacOsEventKitProvider::new().auth_status());
        MacOsPermissionsStatus {
            microphone,
            screen_recording,
            speech_recognition,
            calendar,
            contacts: contacts_state,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = permission_code_to_state(1);
        MacOsPermissionsStatus {
            microphone: "granted".to_string(),
            screen_recording: "granted".to_string(),
            speech_recognition: "granted".to_string(),
            calendar: "granted".to_string(),
            contacts: contacts_state,
        }
    }
}

pub fn request_macos_permission_sync(
    repo: &MeetingRepository,
    kind: &str,
) -> HelpyResult<MacOsPermissionsStatus> {
    let normalized = kind.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "microphone" => {
            #[cfg(target_os = "macos")]
            {
                let _ = crate::audio::platform::macos_mic_request_auth();
            }
        }
        "screen_recording" => {
            #[cfg(target_os = "macos")]
            {
                let _ = crate::audio::platform::macos_sck_request_access_once();
            }
        }
        "speech_recognition" => {
            #[cfg(target_os = "macos")]
            {
                let _ = crate::inference::stt::apple_speech_request_auth();
            }
        }
        "calendar" => {
            let _ = crate::calendar::MacOsEventKitProvider::new().request_access();
        }
        "contacts" => {
            let _ = crate::contacts::sync_macos_contacts(repo)?;
        }
        other => {
            return Err(HelpyError::Validation(format!(
                "unsupported macOS permission kind: {other}"
            )));
        }
    }
    Ok(get_macos_permissions_status_sync(repo))
}

pub fn get_auth_session_sync(repo: &MeetingRepository) -> HelpyResult<Option<AuthSession>> {
    LocalAuthProvider::new().current_session(repo)
}

pub fn sign_in_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    request: &SignInRequest,
) -> HelpyResult<AuthSession> {
    LocalAuthProvider::new().sign_in(request, repo, secrets.as_ref())
}

#[derive(Debug, Deserialize)]
struct RemoteAuthSessionFields {
    #[serde(default, alias = "id")]
    user_id: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default, alias = "name")]
    display_name: Option<String>,
    #[serde(default, alias = "org_name")]
    organization: Option<String>,
    #[serde(default)]
    plan: Option<AccountPlan>,
    #[serde(default)]
    role: Option<AccountRole>,
    #[serde(default)]
    auth_method: Option<String>,
    #[serde(default)]
    signed_in_at: Option<i64>,
    #[serde(default)]
    subscription_status: Option<SubscriptionStatus>,
    #[serde(default)]
    trial_days_remaining: Option<u32>,
    #[serde(default)]
    seats_licensed: Option<u32>,
}

fn resolve_sync_api_base(repo: &MeetingRepository) -> HelpyResult<String> {
    let settings = load_settings_from_repo(repo)?;
    let base = settings
        .sync_api_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http://127.0.0.1:8787")
        .trim_end_matches('/')
        .to_string();
    Ok(base)
}

fn extract_remote_error_message(body: &str, status_code: u16, secret_refs: &[&str]) -> String {
    let extracted = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|val| {
            val.get("error")
                .or_else(|| val.get("message"))
                .or_else(|| val.get("detail"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| {
            let trimmed = body.trim();
            if trimmed.is_empty() {
                format!("Account server returned HTTP {status_code}.")
            } else {
                trimmed.to_string()
            }
        });
    redact_known_secrets(&extracted, secret_refs)
}

fn parse_remote_session_fields(
    value: &serde_json::Value,
    secret_refs: &[&str],
) -> HelpyResult<RemoteAuthSessionFields> {
    let session_val = value.get("session").unwrap_or(value);
    serde_json::from_value::<RemoteSessionPayloadProxy>(session_val.clone())
        .map(|proxy| proxy.0)
        .map_err(|e| {
            HelpyError::Validation(format!(
                "invalid session payload from account server: {}",
                redact_known_secrets(&e.to_string(), secret_refs)
            ))
        })
}

#[derive(Debug, Deserialize)]
struct RemoteSessionPayloadProxy(RemoteAuthSessionFields);

fn build_verified_auth_session(
    fields: RemoteAuthSessionFields,
    fallback_email: &str,
    default_auth_method: &str,
) -> AuthSession {
    let email = fields
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_email)
        .to_ascii_lowercase();
    let display_name = fields
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| derive_display_name_from_email(&email));
    let organization = fields
        .organization
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| derive_organization_from_email(&email));
    let user_id = fields
        .user_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("usr-{}", Uuid::new_v4()));
    let auth_method = fields
        .auth_method
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_auth_method)
        .to_string();

    AuthSession {
        user_id,
        email,
        display_name,
        organization,
        plan: fields.plan.unwrap_or(AccountPlan::Starter),
        role: fields.role.unwrap_or(AccountRole::Member),
        auth_method,
        signed_in_at: fields
            .signed_in_at
            .unwrap_or_else(|| Utc::now().timestamp()),
        session_secret_key: AUTH_TOKEN_SECRET_KEY.to_string(),
        subscription_status: fields
            .subscription_status
            .unwrap_or(SubscriptionStatus::Active),
        trial_days_remaining: fields.trial_days_remaining,
        seats_licensed: fields.seats_licensed.unwrap_or(1),
    }
}

/// Authenticates email or license sign-in against the Helpy account server, storing JWT/keys
/// exclusively in `SecretStore` and persisting verified `AuthSession` metadata in SQLite.
pub fn verify_and_sign_in_remote(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    request: &SignInRequest,
) -> HelpyResult<AuthSession> {
    let mode = request.mode.trim().to_ascii_lowercase();
    if mode != "email" && mode != "license" {
        return sign_in_sync(repo, secrets, request);
    }

    let base = resolve_sync_api_base(repo)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| HelpyError::Connector(format!("failed to build HTTP client: {e}")))?;

    if mode == "license" {
        if let Some(session) = try_external_license_provider(repo, secrets, &client, request)? {
            return Ok(session);
        }
    }

    let (endpoint, payload, fallback_email, license_to_store, secret_refs_owned): (
        String,
        serde_json::Value,
        String,
        Option<String>,
        Vec<String>,
    ) = if mode == "email" {
        let valid_email = validate_email_input(request.email.as_deref())?;
        let password = request
            .password
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .ok_or_else(|| HelpyError::Validation("password cannot be empty".to_string()))?;
        (
            format!("{base}/api/v1/auth/login"),
            serde_json::json!({
                "email": valid_email,
                "password": password,
            }),
            valid_email,
            None,
            vec![password.to_string()],
        )
    } else {
        let raw_key = request
            .license_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| HelpyError::Validation("license key cannot be empty".to_string()))?;
        let clean_email = request
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| validate_email_input(Some(s)))
            .transpose()?;
        let fallback = clean_email
            .clone()
            .unwrap_or_else(|| "licensed@helpy.ai".to_string());
        (
            format!("{base}/api/v1/licenses/validate"),
            serde_json::json!({
                "license_key": raw_key,
                "email": clean_email,
            }),
            fallback,
            Some(raw_key.to_string()),
            vec![raw_key.to_string()],
        )
    };

    let secret_refs: Vec<&str> = secret_refs_owned.iter().map(String::as_str).collect();
    let resp = client.post(&endpoint).json(&payload).send().map_err(|_| {
        HelpyError::Connector(format!(
            "Could not reach the Helpy account server at {base}. Make sure your connection or local portal is running."
        ))
    })?;

    let status = resp.status();
    let body_text = resp.text().unwrap_or_default();

    if !status.is_success() {
        let err_msg = extract_remote_error_message(&body_text, status.as_u16(), &secret_refs);
        return Err(HelpyError::Validation(err_msg));
    }

    let json_val: serde_json::Value = serde_json::from_str(&body_text).map_err(|e| {
        HelpyError::Validation(format!(
            "invalid JSON response from account server: {}",
            redact_known_secrets(&e.to_string(), &secret_refs)
        ))
    })?;

    if json_val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let err_msg = extract_remote_error_message(&body_text, status.as_u16(), &secret_refs);
        return Err(HelpyError::Validation(err_msg));
    }

    let token = json_val
        .get("token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            HelpyError::Validation(
                "account server response did not include an auth token".to_string(),
            )
        })?
        .to_string();

    let mut all_secret_refs = secret_refs;
    all_secret_refs.push(token.as_str());

    if json_val.get("session").is_none() {
        return Err(HelpyError::Validation(
            "account server response did not include session metadata".to_string(),
        ));
    }

    let fields = parse_remote_session_fields(&json_val, &all_secret_refs)?;
    let session = build_verified_auth_session(fields, &fallback_email, &mode);

    secrets.set_secret(AUTH_TOKEN_SECRET_KEY, &token)?;
    if let Some(ref license_key) = license_to_store {
        secrets.set_secret(LICENSE_KEY_SECRET_KEY, license_key)?;
    }

    repo.save_auth_session(&session)?;
    Ok(session)
}

fn try_external_license_provider(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    client: &Client,
    request: &SignInRequest,
) -> HelpyResult<Option<AuthSession>> {
    let provider = std::env::var("HELPY_LICENSE_PROVIDER")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if provider != "lemonsqueezy" && provider != "polar" {
        return Ok(None);
    }

    let raw_key = request
        .license_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .ok_or_else(|| HelpyError::Validation("License key cannot be empty.".to_string()))?;
    let email_opt = request
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| validate_email_input(Some(s)))
        .transpose()?;

    if provider == "lemonsqueezy" {
        let resp = client
            .post("https://api.lemonsqueezy.com/v1/licenses/activate")
            .header("Accept", "application/json")
            .form(&[
                ("license_key", raw_key),
                ("instance_name", "Helpy for macOS"),
            ])
            .send()
            .map_err(|_| {
                HelpyError::Connector(
                    "Could not reach Lemon Squeezy license service. Check your connection."
                        .to_string(),
                )
            })?;
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        let val: serde_json::Value = serde_json::from_str(&body).map_err(|_| {
            HelpyError::Validation("Invalid response from license service.".to_string())
        })?;
        let activated = val.get("activated").and_then(|v| v.as_bool()).unwrap_or(false);
        let key_status = val
            .get("license_key")
            .and_then(|lk| lk.get("status"))
            .and_then(|s| s.as_str())
            .unwrap_or("");
        if !status.is_success() || (!activated && key_status != "active") {
            let err = val
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("License key could not be activated.");
            return Err(HelpyError::Validation(redact_known_secrets(err, &[raw_key])));
        }
        let customer_email = val
            .get("meta")
            .and_then(|m| m.get("customer_email"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .or(email_opt)
            .unwrap_or_else(|| "licensed@helpy.app".to_string());
        let customer_name = val
            .get("meta")
            .and_then(|m| m.get("customer_name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| derive_display_name_from_email(&customer_email));
        let token = format!(
            "ls-{}",
            val.get("instance")
                .and_then(|i| i.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("active")
        );
        let session = AuthSession {
            user_id: format!("usr-ls-{}", Uuid::new_v4()),
            email: customer_email.clone(),
            display_name: customer_name,
            organization: derive_organization_from_email(&customer_email),
            plan: AccountPlan::Pro,
            role: AccountRole::Member,
            auth_method: "license".to_string(),
            signed_in_at: Utc::now().timestamp(),
            session_secret_key: AUTH_TOKEN_SECRET_KEY.to_string(),
            subscription_status: SubscriptionStatus::Active,
            trial_days_remaining: None,
            seats_licensed: 1,
        };
        secrets.set_secret(AUTH_TOKEN_SECRET_KEY, &token)?;
        secrets.set_secret(LICENSE_KEY_SECRET_KEY, raw_key)?;
        repo.save_auth_session(&session)?;
        return Ok(Some(session));
    }

    let org_id = std::env::var("HELPY_POLAR_ORG_ID")
        .unwrap_or_default()
        .trim()
        .to_string();
    if org_id.is_empty() {
        return Err(HelpyError::Validation(
            "HELPY_POLAR_ORG_ID must be set to validate Polar.sh keys directly.".to_string(),
        ));
    }
    let resp = client
        .post("https://api.polar.sh/v1/customer-portal/license-keys/validate")
        .json(&serde_json::json!({
            "key": raw_key,
            "organization_id": org_id,
        }))
        .send()
        .map_err(|_| {
            HelpyError::Connector(
                "Could not reach Polar.sh license service. Check your connection.".to_string(),
            )
        })?;
    let status = resp.status();
    let body = resp.text().unwrap_or_default();
    let val: serde_json::Value = serde_json::from_str(&body).map_err(|_| {
        HelpyError::Validation("Invalid response from Polar.sh license service.".to_string())
    })?;
    let key_status = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if !status.is_success() || key_status != "granted" {
        return Err(HelpyError::Validation(
            "Invalid or inactive Polar.sh license key.".to_string(),
        ));
    }
    let email = email_opt.unwrap_or_else(|| "licensed@helpy.app".to_string());
    let session = AuthSession {
        user_id: format!("usr-polar-{}", Uuid::new_v4()),
        email: email.clone(),
        display_name: derive_display_name_from_email(&email),
        organization: derive_organization_from_email(&email),
        plan: AccountPlan::Pro,
        role: AccountRole::Member,
        auth_method: "license".to_string(),
        signed_in_at: Utc::now().timestamp(),
        session_secret_key: AUTH_TOKEN_SECRET_KEY.to_string(),
        subscription_status: SubscriptionStatus::Active,
        trial_days_remaining: None,
        seats_licensed: 1,
    };
    secrets.set_secret(AUTH_TOKEN_SECRET_KEY, "polar-active")?;
    secrets.set_secret(LICENSE_KEY_SECRET_KEY, raw_key)?;
    repo.save_auth_session(&session)?;
    Ok(Some(session))
}

/// Refreshes the persisted `AuthSession` from `{base}/api/v1/auth/me` using the stored JWT.
/// Signs out on HTTP 401; preserves the persisted session cleanly if offline or local-only.
pub fn refresh_auth_session_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
) -> HelpyResult<Option<AuthSession>> {
    let Some(mut persisted) = LocalAuthProvider::new().current_session(repo)? else {
        return Ok(None);
    };

    let Some(token) = secrets.get_secret(AUTH_TOKEN_SECRET_KEY)? else {
        return Ok(Some(persisted));
    };

    if persisted.auth_method.eq_ignore_ascii_case("license")
        && (token.starts_with("ls-") || token.starts_with("polar-"))
    {
        if persisted.subscription_status != SubscriptionStatus::Active {
            persisted.subscription_status = SubscriptionStatus::Active;
            persisted.trial_days_remaining = None;
            let _ = repo.save_auth_session(&persisted);
        }
        return Ok(Some(persisted));
    }

    let base = resolve_sync_api_base(repo)?;
    let endpoint = format!("{base}/api/v1/auth/me");
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| HelpyError::Connector(format!("failed to build HTTP client: {e}")))?;

    let Ok(resp) = client.get(&endpoint).bearer_auth(&token).send() else {
        return Ok(Some(persisted));
    };

    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        sign_out_sync(repo, secrets)?;
        return Ok(None);
    }

    if !status.is_success() {
        return Ok(Some(persisted));
    }

    let body_text = resp.text().unwrap_or_default();
    let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&body_text) else {
        return Ok(Some(persisted));
    };

    if json_val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        return Ok(Some(persisted));
    }

    let Ok(fields) = parse_remote_session_fields(&json_val, &[&token]) else {
        return Ok(Some(persisted));
    };

    if let Some(uid) = fields.user_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        persisted.user_id = uid.to_string();
    }
    if let Some(em) = fields.email.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        persisted.email = em.to_ascii_lowercase();
    }
    if let Some(dn) = fields.display_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        persisted.display_name = dn.to_string();
    }
    if let Some(org) = fields.organization.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        persisted.organization = org.to_string();
    }
    if let Some(plan) = fields.plan {
        persisted.plan = plan;
    }
    if let Some(role) = fields.role {
        persisted.role = role;
    }
    if let Some(sub_status) = fields.subscription_status {
        persisted.subscription_status = sub_status;
    }
    persisted.trial_days_remaining = fields.trial_days_remaining;
    if let Some(seats) = fields.seats_licensed {
        persisted.seats_licensed = seats;
    }

    repo.save_auth_session(&persisted)?;
    Ok(Some(persisted))
}

/// Ensures every freshly signed-in workspace starts with 2 zero-key delivery connectors
/// (Local Markdown Vault + Email Follow-Up Draft) ready immediately after recording Stop.
pub fn ensure_default_starter_connectors(repo: &MeetingRepository) -> HelpyResult<()> {
    if !repo.list_connectors()?.is_empty() {
        return Ok(());
    }
    let starter_markdown = Connector {
        id: "conn-markdown-vault".to_string(),
        connector_type: "markdown".to_string(),
        name: "Local Markdown Vault".to_string(),
        config_json: serde_json::json!({ "output_dir": "~/Documents/HelpyNotes" }).to_string(),
        enabled: true,
        auto_dispatch: false,
    };
    let starter_email = Connector {
        id: "conn-email-draft".to_string(),
        connector_type: "email_draft".to_string(),
        name: "Email Follow-Up Draft".to_string(),
        config_json: serde_json::json!({ "to": [] }).to_string(),
        enabled: true,
        auto_dispatch: false,
    };
    let _ = repo.upsert_connector(&starter_markdown)?;
    let _ = repo.upsert_connector(&starter_email)?;
    Ok(())
}

pub fn sign_out_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
) -> HelpyResult<()> {
    LocalAuthProvider::new().sign_out(repo, secrets.as_ref())
}

/// Seeds a local Markdown export connector when the workspace currently has zero connectors.
pub fn ensure_demo_markdown_connector(
    repo: &MeetingRepository,
    db_path: &Path,
) -> HelpyResult<Option<Connector>> {
    if !repo.list_connectors()?.is_empty() {
        return Ok(None);
    }
    let db_parent = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let exports_dir = db_parent.join("exports");

    let connector = Connector {
        id: "conn-demo-markdown".to_string(),
        connector_type: "markdown".to_string(),
        name: "Local Demo Markdown Vault".to_string(),
        config_json: serde_json::json!({
            "output_dir": exports_dir.to_string_lossy()
        })
        .to_string(),
        enabled: true,
        auto_dispatch: false,
    };
    let saved = repo.upsert_connector(&connector)?;
    Ok(Some(saved))
}

pub fn run_simulated_meeting_sync(
    repo: &MeetingRepository,
    db_path: &Path,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    active_simulation: &Arc<AtomicBool>,
    app_handle: Option<AppHandle>,
    scenario: Option<&str>,
    instant: bool,
) -> HelpyResult<MeetingDetail> {
    let parsed_scenario = parse_scenario(scenario)?;
    ensure_demo_markdown_connector(repo, db_path)?;

    if instant {
        {
            let guard = active_recording
                .lock()
                .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
            if let Some(existing) = guard.as_ref() {
                return Err(HelpyError::Validation(format!(
                    "meeting '{}' is already recording",
                    existing.meeting_id
                )));
            }
        }
        if active_simulation.load(Ordering::Acquire) {
            return Err(HelpyError::Validation(
                "a simulated meeting replay is already running".to_string(),
            ));
        }

        let detail = run_instant_simulation(repo, parsed_scenario, None)?;
        emit_event(app_handle.as_ref(), EVENT_MEETING_STATE_CHANGED, &detail.meeting);
        Ok(detail)
    } else {
        start_live_simulation(
            repo,
            active_recording,
            active_simulation,
            app_handle,
            parsed_scenario,
            None,
        )
    }
}

pub fn default_team_tracker_keywords() -> Vec<String> {
    vec![
        "pricing".to_string(),
        "budget".to_string(),
        "timeline".to_string(),
        "proposal".to_string(),
        "next steps".to_string(),
    ]
}

pub fn get_team_admin_overview_sync(
    repo: &MeetingRepository,
    tracker_keywords: &[String],
) -> HelpyResult<TeamAdminOverview> {
    let session = LocalAuthProvider::new().current_session(repo)?;
    build_team_admin_overview(repo, session.as_ref(), tracker_keywords)
}

fn resolve_runtime_base_dir(db_path: &Path) -> &Path {
    db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn get_local_runtime_status_sync(
    repo: &MeetingRepository,
    db_path: &Path,
) -> HelpyResult<LocalRuntimeStatus> {
    let settings = load_settings_from_repo(repo)?;
    let base_dir = resolve_runtime_base_dir(db_path);
    Ok(LocalRuntimeManager::status(
        base_dir,
        Some(&settings.local_runtime_pack),
        settings.low_impact_mode,
    ))
}

pub fn get_local_runtime_status_with_runtime(
    repo: &MeetingRepository,
    db_path: &Path,
    resource_dir: Option<&Path>,
    managed_llm: &Arc<ManagedLlamaServer>,
) -> HelpyResult<LocalRuntimeStatus> {
    let settings = load_settings_from_repo(repo)?;
    let base_dir = resolve_runtime_base_dir(db_path);
    Ok(LocalRuntimeManager::status_with_runtime(
        base_dir,
        resource_dir,
        Some(&settings.local_runtime_pack),
        settings.low_impact_mode,
        managed_llm.is_healthy(),
    ))
}

#[allow(dead_code)]
fn resolve_and_start_managed_local_llm(
    repo: &MeetingRepository,
    db_path: &Path,
    resource_dir: Option<&Path>,
    managed_llm: &Arc<ManagedLlamaServer>,
) -> Option<LlmConfig> {
    resolve_and_start_managed_local_llm_with_secrets(repo, db_path, resource_dir, managed_llm, None)
}

fn resolve_and_start_managed_local_llm_with_secrets(
    repo: &MeetingRepository,
    db_path: &Path,
    resource_dir: Option<&Path>,
    managed_llm: &Arc<ManagedLlamaServer>,
    secrets: Option<&Arc<dyn SecretStore>>,
) -> Option<LlmConfig> {
    let settings = load_settings_from_repo(repo).ok()?;
    match settings.execution_mode {
        ExecutionMode::Cloud => return None,
        ExecutionMode::Hybrid => {
            let is_cloud_backend = matches!(
                settings.llm_backend,
                LlmBackendOption::OpenRouter | LlmBackendOption::Remote
            );
            let has_cloud_secret = is_cloud_backend
                && secrets
                    .and_then(|s| {
                        settings
                            .byok_secret_key
                            .as_deref()
                            .map(str::trim)
                            .filter(|k| !k.is_empty())
                            .and_then(|k| s.get_secret(k).ok().flatten())
                    })
                    .is_some_and(|v| !v.trim().is_empty());
            if has_cloud_secret {
                return None;
            }
        }
        ExecutionMode::Local => {}
    }

    let base_dir = resolve_runtime_base_dir(db_path);
    let (runtime_root, _) = LocalRuntimeManager::resolve_runtime_root(base_dir);
    let status = LocalRuntimeManager::status_with_runtime(
        base_dir,
        resource_dir,
        Some(&settings.local_runtime_pack),
        settings.low_impact_mode,
        false,
    );

    let gguf_ready = resolve_gguf_model_path(&runtime_root, &status.selected_pack.id);
    let llama_bin = resolve_llama_server_binary(resource_dir, &runtime_root);

    if settings.llm_backend != LlmBackendOption::LlamaServer {
        let prefer_llama = if gguf_ready.is_some() && llama_bin.is_some() {
            if settings.llm_backend == LlmBackendOption::Ollama {
                !ollama_has_model_fast(&settings.llm_base_url, &settings.llm_model)
            } else {
                !is_llm_endpoint_reachable_fast(&settings.llm_base_url)
            }
        } else {
            false
        };
        if !prefer_llama {
            return None;
        }
    }

    let bin = llama_bin?;
    let (spec, model_path) = gguf_ready?;
    match managed_llm.ensure_running(
        &bin,
        &model_path,
        status.policy.recommended_threads,
        &spec.model_alias,
    ) {
        Ok(endpoint) => Some(LlmConfig {
            backend: LlmBackend::LlamaServer,
            base_url: endpoint,
            model: spec.model_alias,
            byok_secret_key: None,
            max_retries: 2,
            timeout_secs: 120,
        }),
        Err(err) => {
            tracing::warn!(
                error = %err,
                model = %spec.model_alias,
                "failed to start managed llama-server"
            );
            None
        }
    }
}

fn ollama_has_model_fast(base_url: &str, requested_model: &str) -> bool {
    if !is_llm_endpoint_reachable_fast(base_url) {
        return false;
    }
    let trimmed_base = base_url.trim().trim_end_matches('/');
    let models_url = if trimmed_base.ends_with("/v1") {
        format!("{trimmed_base}/models")
    } else {
        format!("{trimmed_base}/v1/models")
    };
    let Ok(client) = Client::builder().timeout(Duration::from_millis(450)).build() else {
        return false;
    };
    let Ok(resp) = client.get(&models_url).send() else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(json) = resp.json::<serde_json::Value>() else {
        return false;
    };
    let want = requested_model.trim().to_ascii_lowercase();
    let Some(items) = json.get("data").and_then(|v| v.as_array()) else {
        return false;
    };
    if want.is_empty() {
        return !items.is_empty();
    }
    let want_base = want.split(':').next().unwrap_or(&want);
    items.iter().any(|item| {
        item.get("id")
            .and_then(|v| v.as_str())
            .map(|id| {
                let lower = id.trim().to_ascii_lowercase();
                lower == want || lower.split(':').next().unwrap_or(&lower) == want_base
            })
            .unwrap_or(false)
    })
}

pub fn provision_local_runtime_sync(
    repo: &MeetingRepository,
    db_path: &Path,
    app_handle: Option<&AppHandle>,
    pack_id: Option<&str>,
) -> HelpyResult<LocalRuntimeStatus> {
    let mut settings = load_settings_from_repo(repo)?;
    if let Some(explicit) = pack_id.map(str::trim).filter(|s| !s.is_empty()) {
        if explicit != settings.local_runtime_pack {
            settings.local_runtime_pack = explicit.to_string();
            settings = save_settings_to_repo(repo, &settings)?;
        }
    }
    let base_dir = resolve_runtime_base_dir(db_path);
    LocalRuntimeManager::provision_pack(
        base_dir,
        Some(&settings.local_runtime_pack),
        settings.low_impact_mode,
        |stage, percent| {
            emit_event(
                app_handle,
                EVENT_RUNTIME_PROGRESS,
                &RuntimeProgressEvent {
                    stage: stage.to_string(),
                    percent,
                    downloaded_mb: None,
                    total_mb: None,
                    detail: None,
                },
            );
        },
    )
}

pub fn install_real_local_bundle_sync(
    repo: &MeetingRepository,
    db_path: &Path,
    resource_dir: Option<&Path>,
    managed_llm: &Arc<ManagedLlamaServer>,
    app_handle: Option<&AppHandle>,
    pack_id: Option<&str>,
) -> HelpyResult<LocalRuntimeStatus> {
    let mut settings = load_settings_from_repo(repo)?;
    if let Some(explicit) = pack_id.map(str::trim).filter(|s| !s.is_empty()) {
        if explicit != settings.local_runtime_pack {
            settings.local_runtime_pack = explicit.to_string();
            settings = save_settings_to_repo(repo, &settings)?;
        }
    }
    let base_dir = resolve_runtime_base_dir(db_path);
    let initial = LocalRuntimeManager::provision_pack(
        base_dir,
        Some(&settings.local_runtime_pack),
        settings.low_impact_mode,
        |stage, percent| {
            let scaled = (percent / 5).min(15);
            emit_event(
                app_handle,
                EVENT_RUNTIME_PROGRESS,
                &RuntimeProgressEvent {
                    stage: stage.to_string(),
                    percent: scaled,
                    downloaded_mb: None,
                    total_mb: None,
                    detail: Some("Preparing local runtime manifest...".to_string()),
                },
            );
        },
    )?;

    let (runtime_root, _) = LocalRuntimeManager::resolve_runtime_root(base_dir);

    let stt_model_str = match settings.stt_model {
        SttModelOption::LargeV3TurboQ5 => "large-v3-turbo-q5",
        SttModelOption::SmallQ5 => "small-q5",
    };
    let whisper_spec =
        select_whisper_spec_for_hardware(initial.hardware.total_ram_gb, stt_model_str);
    let whisper_dest = runtime_root.join("models").join(&whisper_spec.filename);
    let whisper_already_valid = std::fs::metadata(&whisper_dest)
        .map(|meta| meta.is_file() && meta.len() >= whisper_spec.min_valid_bytes)
        .unwrap_or(false);
    if !whisper_already_valid {
        emit_event(
            app_handle,
            EVENT_RUNTIME_PROGRESS,
            &RuntimeProgressEvent {
                stage: "downloading_stt_model".to_string(),
                percent: 12,
                downloaded_mb: Some(0),
                total_mb: Some(whisper_spec.approx_size_mb),
                detail: Some(format!(
                    "Downloading {} (~{} MB)...",
                    whisper_spec.filename, whisper_spec.approx_size_mb
                )),
            },
        );
        download_file_resumable_with_range(
            &whisper_spec.download_url,
            &whisper_dest,
            "downloading_stt_model",
            whisper_spec.approx_size_mb,
            12,
            15,
            "Downloading local Whisper STT",
            |stage, pct, dl_mb, total_mb, detail| {
                emit_event(
                    app_handle,
                    EVENT_RUNTIME_PROGRESS,
                    &RuntimeProgressEvent {
                        stage: stage.to_string(),
                        percent: pct,
                        downloaded_mb: dl_mb,
                        total_mb: total_mb,
                        detail,
                    },
                );
            },
        )?;
    }

    let llama_bin = ensure_llama_server_binary(
        resource_dir,
        &runtime_root,
        |stage, _pct, dl_mb, total_mb, detail| {
            emit_event(
                app_handle,
                EVENT_RUNTIME_PROGRESS,
                &RuntimeProgressEvent {
                    stage: stage.to_string(),
                    percent: 28,
                    downloaded_mb: dl_mb,
                    total_mb: total_mb,
                    detail,
                },
            );
        },
    )?;

    let spec = spec_for_pack_id(&initial.selected_pack.id);
    let model_dest = runtime_root.join("models").join(&spec.filename);
    let existing_model = resolve_gguf_model_path(&runtime_root, &initial.selected_pack.id);
    let (resolved_spec, model_path) = if let Some((found_spec, found_path)) =
        existing_model.filter(|(s, _)| s.pack_id == spec.pack_id)
    {
        (found_spec, found_path)
    } else {
        emit_event(
            app_handle,
            EVENT_RUNTIME_PROGRESS,
            &RuntimeProgressEvent {
                stage: "downloading_gguf_model".to_string(),
                percent: 30,
                downloaded_mb: Some(0),
                total_mb: Some(spec.approx_size_mb),
                detail: Some(format!(
                    "Downloading {} (~{} MB)...",
                    spec.filename, spec.approx_size_mb
                )),
            },
        );
        download_file_resumable_with_range(
            &spec.download_url,
            &model_dest,
            "downloading_gguf_model",
            spec.approx_size_mb,
            30,
            62,
            "Downloading local LLM",
            |stage, pct, dl_mb, total_mb, detail| {
                emit_event(
                    app_handle,
                    EVENT_RUNTIME_PROGRESS,
                    &RuntimeProgressEvent {
                        stage: stage.to_string(),
                        percent: pct,
                        downloaded_mb: dl_mb,
                        total_mb: total_mb,
                        detail,
                    },
                );
            },
        )?;
        (spec, model_dest)
    };

    emit_event(
        app_handle,
        EVENT_RUNTIME_PROGRESS,
        &RuntimeProgressEvent {
            stage: "starting_local_llm".to_string(),
            percent: 94,
            downloaded_mb: Some(resolved_spec.approx_size_mb),
            total_mb: Some(resolved_spec.approx_size_mb),
            detail: Some(format!(
                "Starting local Metal LLM server ({})...",
                resolved_spec.model_alias
            )),
        },
    );

    managed_llm.ensure_running(
        &llama_bin,
        &model_path,
        initial.policy.recommended_threads,
        &resolved_spec.model_alias,
    )?;

    settings.execution_mode = ExecutionMode::Local;
    settings.llm_backend = LlmBackendOption::LlamaServer;
    settings.llm_base_url = MANAGED_LLAMA_BASE_URL.to_string();
    settings.llm_model = resolved_spec.model_alias.clone();
    if settings.stt_backend == SttBackendOption::WhisperCpp {
        settings.stt_backend = SttBackendOption::BundledLocal;
    }
    let _ = save_settings_to_repo(repo, &settings)?;

    emit_event(
        app_handle,
        EVENT_RUNTIME_PROGRESS,
        &RuntimeProgressEvent {
            stage: "ready".to_string(),
            percent: 100,
            downloaded_mb: Some(resolved_spec.approx_size_mb),
            total_mb: Some(resolved_spec.approx_size_mb),
            detail: Some("Local LLM ready & verified on Apple Metal.".to_string()),
        },
    );

    Ok(LocalRuntimeManager::status_with_runtime(
        base_dir,
        resource_dir,
        Some(&initial.selected_pack.id),
        settings.low_impact_mode,
        managed_llm.is_healthy(),
    ))
}

/// Stops any active `llama-server` process and deletes downloaded Local AI models and binaries
/// from `<runtime_root>` while leaving SQLite user notes and meetings intact.
pub fn uninstall_local_ai_runtime_sync(
    repo: &MeetingRepository,
    db_path: &Path,
    resource_dir: Option<&Path>,
    managed_llm: &Arc<ManagedLlamaServer>,
) -> HelpyResult<UninstallRuntimeReceipt> {
    managed_llm.stop();

    let base_dir = resolve_runtime_base_dir(db_path);
    let (runtime_root, _) = LocalRuntimeManager::resolve_runtime_root(base_dir);
    let (freed_mb, removed_files) = remove_local_runtime_artifacts(&runtime_root)?;

    let mut settings = load_settings_from_repo(repo)?;
    settings.local_runtime_pack = "auto".to_string();
    let saved = save_settings_to_repo(repo, &settings)?;

    let runtime_status = LocalRuntimeManager::status_with_runtime(
        base_dir,
        resource_dir,
        Some(&saved.local_runtime_pack),
        saved.low_impact_mode,
        managed_llm.is_healthy(),
    );

    Ok(UninstallRuntimeReceipt {
        freed_mb,
        removed_files,
        runtime_status,
    })
}

pub fn sync_telemetry_to_webapp_sync(
    repo: &MeetingRepository,
    tracker_keywords: &[String],
) -> HelpyResult<SyncReceipt> {
    let settings = load_settings_from_repo(repo)?;
    let session = LocalAuthProvider::new().current_session(repo)?;
    let analytics = compute_workspace_analytics(repo, tracker_keywords)?;
    let telemetry_json = export_privacy_safe_telemetry_json(&analytics)?;
    let telemetry_val: serde_json::Value =
        serde_json::from_str(&telemetry_json).unwrap_or_else(|_| serde_json::json!({}));
    let overview = build_team_admin_overview_with_analytics(
        &analytics,
        session.as_ref(),
        tracker_keywords,
    )?;
    let now = Utc::now().timestamp();
    let org_name = overview.organization.clone();
    let total_team_meetings = overview.team_total_meetings;

    let Some(base_url) = settings
        .sync_api_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(SyncReceipt {
            synced: false,
            endpoint: String::new(),
            org_name,
            synced_at: now,
            total_team_meetings,
            message: "Portal sync is not connected yet; stats stay saved privately on this Mac."
                .to_string(),
        });
    };

    let endpoint = format!("{}/api/v1/telemetry/ingest", base_url.trim_end_matches('/'));
    let (user_email, user_display_name, plan) = match session.as_ref() {
        Some(active) => (
            active.email.as_str(),
            active.display_name.as_str(),
            active.plan,
        ),
        None => ("local@device", "Workspace Owner", crate::auth::AccountPlan::Starter),
    };

    let payload = serde_json::json!({
        "organization": org_name,
        "plan": plan,
        "user_email": user_email,
        "user_display_name": user_display_name,
        "synced_at": now,
        "total_team_meetings": total_team_meetings,
        "telemetry": telemetry_val,
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| HelpyError::Connector(format!("failed to build HTTP client: {e}")))?;

    match client.post(&endpoint).json(&payload).send() {
        Ok(resp) if resp.status().is_success() => Ok(SyncReceipt {
            synced: true,
            endpoint,
            org_name,
            synced_at: now,
            total_team_meetings,
            message: "Team activity summary synced privately to your web portal.".to_string(),
        }),
        Ok(resp) => Ok(SyncReceipt {
            synced: false,
            endpoint,
            org_name,
            synced_at: now,
            total_team_meetings,
            message: format!(
                "Could not reach workspace portal (HTTP {}); stats remain saved on this Mac.",
                resp.status().as_u16()
            ),
        }),
        Err(_) => Ok(SyncReceipt {
            synced: false,
            endpoint,
            org_name,
            synced_at: now,
            total_team_meetings,
            message: "Workspace portal is offline right now; stats remain saved on this Mac."
                .to_string(),
        }),
    }
}

pub fn publish_shareable_summary_sync(
    repo: &MeetingRepository,
    meeting_id: &str,
) -> HelpyResult<ShareLinkReceipt> {
    let meeting = repo.get_meeting(meeting_id)?;
    let raw_insights = meeting.insights_json.as_deref().ok_or_else(|| {
        HelpyError::Validation("meeting has no structured insights to share yet".to_string())
    })?;
    let insights: MeetingInsights = serde_json::from_str(raw_insights).map_err(|e| {
        HelpyError::Validation(format!("meeting insights JSON is invalid: {e}"))
    })?;
    validate_insights(&insights)?;

    let title = if !insights.title.trim().is_empty() {
        insights.title.trim().to_string()
    } else {
        meeting
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("Untitled Meeting")
            .to_string()
    };

    let settings = load_settings_from_repo(repo)?;
    let session = LocalAuthProvider::new().current_session(repo)?;
    let now = Utc::now().timestamp();

    let mut hasher = Sha256::new();
    hasher.update(meeting.id.as_bytes());
    hasher.update(b":");
    hasher.update(title.as_bytes());
    let digest_hex = hex::encode(hasher.finalize());
    let fallback_share_id = format!("shr-{}", &digest_hex[..12]);

    let base_url = settings
        .sync_api_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string());

    if let Some(ref base) = base_url {
        let endpoint = format!("{base}/api/v1/shares");
        let payload = serde_json::json!({
            "meeting_id": meeting.id,
            "title": title,
            "language": insights.language,
            "executive_summary": insights.executive_summary,
            "key_decisions": insights.key_decisions,
            "action_items": insights.action_items,
            "open_questions": insights.open_questions,
            "shared_by": session.as_ref().map(|s| s.display_name.as_str()).unwrap_or("Helpy User"),
            "organization": session.as_ref().map(|s| s.organization.as_str()).unwrap_or("Local Workspace"),
            "created_at": now,
        });

        if let Ok(client) = Client::builder().timeout(Duration::from_secs(2)).build() {
            if let Ok(resp) = client.post(&endpoint).json(&payload).send() {
                if resp.status().is_success() {
                    if let Ok(body) = resp.json::<serde_json::Value>() {
                        let share_id = body["share_id"]
                            .as_str()
                            .or_else(|| body["id"].as_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| fallback_share_id.clone());
                        let share_url = body["share_url"]
                            .as_str()
                            .or_else(|| body["url"].as_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| format!("{base}/s/{share_id}"));
                        return Ok(ShareLinkReceipt {
                            share_id,
                            share_url,
                            title,
                            created_at: now,
                        });
                    }
                }
            }
        }
    }

    let preview_base = base_url.unwrap_or_else(|| "http://127.0.0.1:8787".to_string());
    Ok(ShareLinkReceipt {
        share_id: fallback_share_id.clone(),
        share_url: format!("{preview_base}/s/{fallback_share_id}"),
        title,
        created_at: now,
    })
}

/// Tests connectivity to the configured LLM endpoint using credentials from `AppState.secrets`.
pub fn test_llm_connection_sync(state: &AppState) -> HelpyResult<String> {
    let repo = state.repo()?;
    test_llm_connection_with_repo(&repo, &state.secrets)
}

/// Tests connectivity to the configured LLM endpoint using explicit repository and secret store handles.
pub fn test_llm_connection_with_repo(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
) -> HelpyResult<String> {
    let settings = load_settings_from_repo(repo)?;
    let config = build_llm_config(&settings);
    let client = OpenAiCompatibleLlmClient::new(config, Arc::clone(secrets));
    client.test_connection()
}

pub fn build_stt_engine(
    settings: &AppSettings,
    secrets: &Arc<dyn SecretStore>,
) -> HelpyResult<Box<dyn SttEngine>> {
    build_stt_engine_with_runtime(settings, secrets, None, None)
}

pub fn build_stt_engine_with_runtime(
    settings: &AppSettings,
    secrets: &Arc<dyn SecretStore>,
    resource_dir: Option<&Path>,
    runtime_root: Option<&Path>,
) -> HelpyResult<Box<dyn SttEngine>> {
    let variant: WhisperModelVariant = settings.stt_model.into();
    let stt_lang = effective_stt_language(settings);
    let effective_rt = runtime_root
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let whisper_threads =
        compute_resource_guard(&detect_hardware_profile(), settings.low_impact_mode)
            .recommended_threads;
    match settings.stt_backend {
        SttBackendOption::BundledLocal => {
            let locale = match stt_lang.as_str() {
                "es" => "es-ES",
                "en" => "en-US",
                _ => match settings.ui_language {
                    UiLanguage::Es => "es-ES",
                    UiLanguage::En => "en-US",
                },
            };
            let explicit_bin = resolve_binary_path(
                settings.whisper_binary_path.as_deref(),
                &["whisper-cli", "whisper-cpp", "main"],
            );
            let bin_opt = if explicit_bin.is_some() {
                explicit_bin
            } else if settings.whisper_binary_path.is_some() {
                None
            } else {
                resolve_whisper_cli_binary(resource_dir, &effective_rt)
            };

            let explicit_model = settings
                .whisper_model_path
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.exists());
            let model_opt = if explicit_model.is_some() {
                explicit_model
            } else if settings.whisper_model_path.is_some() {
                None
            } else {
                runtime_root.and_then(resolve_whisper_model_path)
            };

            let whisper = bin_opt.and_then(|bin| {
                let model = model_opt?;
                Some(
                    WhisperLocalStt::new(
                        variant,
                        WhisperBackend::WhisperCpp,
                        bin,
                        Some(model),
                    )
                    .with_language(stt_lang.clone())
                    .with_custom_vocabulary(settings.custom_vocabulary.clone())
                    .with_max_threads(whisper_threads),
                )
            });
            Ok(Box::new(
                BundledLocalStt::new(whisper, locale)
                    .with_language(stt_lang)
                    .with_custom_vocabulary(settings.custom_vocabulary.clone()),
            ))
        }
        SttBackendOption::Mock => Ok(Box::new(DeterministicMockStt::new(variant))),
        SttBackendOption::GroqWhisper => {
            let endpoint_url = if settings.stt_cloud_base_url.trim().is_empty() {
                DEFAULT_GROQ_STT_URL.to_string()
            } else {
                settings.stt_cloud_base_url.trim().to_string()
            };
            let model = if settings.stt_cloud_model.trim().is_empty() {
                DEFAULT_GROQ_STT_MODEL.to_string()
            } else {
                settings.stt_cloud_model.trim().to_string()
            };
            let secret_key = settings
                .stt_secret_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("groq_api_key")
                .to_string();
            Ok(Box::new(
                CloudWhisperStt::new(endpoint_url, model, secret_key, Arc::clone(secrets))
                    .with_prompt(settings.custom_vocabulary.clone()),
            ))
        }
        SttBackendOption::OpenAiWhisper => {
            let endpoint_url = if settings.stt_cloud_base_url.trim().is_empty() {
                DEFAULT_OPENAI_STT_URL.to_string()
            } else {
                settings.stt_cloud_base_url.trim().to_string()
            };
            let model = if settings.stt_cloud_model.trim().is_empty() {
                DEFAULT_OPENAI_STT_MODEL.to_string()
            } else {
                settings.stt_cloud_model.trim().to_string()
            };
            let secret_key = settings
                .stt_secret_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("openai_api_key")
                .to_string();
            Ok(Box::new(
                CloudWhisperStt::new(endpoint_url, model, secret_key, Arc::clone(secrets))
                    .with_prompt(settings.custom_vocabulary.clone()),
            ))
        }
        SttBackendOption::WhisperCpp => {
            let binary = resolve_binary_path(
                settings.whisper_binary_path.as_deref(),
                &["whisper-cli", "whisper-cpp", "main"],
            )
            .ok_or_else(|| {
                HelpyError::Inference(
                    "whisper.cpp binary not found; set whisper_binary_path or switch STT backend to mock in Settings"
                        .to_string(),
                )
            })?;
            let model_path = settings
                .whisper_model_path
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.exists());
            Ok(Box::new(
                WhisperLocalStt::new(
                    variant,
                    WhisperBackend::WhisperCpp,
                    binary,
                    model_path,
                )
                .with_language(stt_lang)
                .with_custom_vocabulary(settings.custom_vocabulary.clone())
                .with_max_threads(whisper_threads),
            ))
        }
        SttBackendOption::MlxWhisper => {
            let binary =
                resolve_binary_path(settings.whisper_binary_path.as_deref(), &["mlx_whisper"])
                    .ok_or_else(|| {
                        HelpyError::Inference(
                            "mlx_whisper binary not found; set whisper_binary_path or switch STT backend to mock in Settings"
                                .to_string(),
                        )
                    })?;
            let model_path = settings
                .whisper_model_path
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.exists());
            Ok(Box::new(
                WhisperLocalStt::new(
                    variant,
                    WhisperBackend::MlxWhisper,
                    binary,
                    model_path,
                )
                .with_language(stt_lang)
                .with_custom_vocabulary(settings.custom_vocabulary.clone())
                .with_max_threads(whisper_threads),
            ))
        }
    }
}

fn resolve_binary_path(explicit: Option<&str>, candidates: &[&str]) -> Option<PathBuf> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(raw);
        if path.exists() {
            return Some(path);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in candidates {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

struct MicOnlyAudioCapturer {
    inner: Box<dyn AudioCapturer>,
    forward_thread: Option<JoinHandle<()>>,
}

impl MicOnlyAudioCapturer {
    fn new(inner: Box<dyn AudioCapturer>) -> Self {
        Self {
            inner,
            forward_thread: None,
        }
    }
}

impl AudioCapturer for MicOnlyAudioCapturer {
    fn start(&mut self, frame_tx: std::sync::mpsc::Sender<AudioFrame>) -> HelpyResult<()> {
        let (raw_tx, raw_rx) = std::sync::mpsc::channel::<AudioFrame>();
        self.inner.start(raw_tx)?;
        let handle = thread::Builder::new()
            .name("helpy-mic-only-filter".to_string())
            .spawn(move || {
                while let Ok(frame) = raw_rx.recv() {
                    if frame.speaker == Speaker::Me && frame_tx.send(frame).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| {
                HelpyError::Audio(format!("failed to spawn mic-only filter thread: {e}"))
            })?;
        self.forward_thread = Some(handle);
        Ok(())
    }

    fn stop(&mut self) -> HelpyResult<()> {
        let res = self.inner.stop();
        if let Some(handle) = self.forward_thread.take() {
            let _ = handle.join();
        }
        res
    }

    fn levels(&self) -> AudioLevels {
        let mut lv = self.inner.levels();
        lv.system_rms = 0.0;
        lv
    }

    fn is_running(&self) -> bool {
        self.inner.is_running()
    }

    fn is_exhausted(&self) -> bool {
        self.inner.is_exhausted()
    }
}

fn build_audio_capturer(use_fixture_audio: bool) -> HelpyResult<Box<dyn AudioCapturer>> {
    if use_fixture_audio {
        if let Some((me_wav, others_wav)) = find_fixture_wav_pair() {
            return Ok(Box::new(WavFileAudioCapturer::new(
                me_wav, others_wav, true,
            )));
        }
    }
    Ok(Box::new(PlatformAudioCapturer::new()))
}

fn build_mic_only_audio_capturer(use_fixture_audio: bool) -> HelpyResult<Box<dyn AudioCapturer>> {
    if use_fixture_audio {
        if let Some((me_wav, others_wav)) = find_fixture_wav_pair() {
            return Ok(Box::new(MicOnlyAudioCapturer::new(Box::new(
                WavFileAudioCapturer::new(me_wav, others_wav, true),
            ))));
        }
    }
    Ok(Box::new(PlatformAudioCapturer::new_mic_only()))
}

fn find_fixture_wav_pair() -> Option<(PathBuf, PathBuf)> {
    let candidates = [
        PathBuf::from("tests/fixtures"),
        PathBuf::from("../tests/fixtures"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures"),
    ];
    for dir in candidates {
        let me = dir.join("sample_meeting_me.wav");
        let others = dir.join("sample_meeting_others.wav");
        if me.is_file() && others.is_file() {
            return Some((me, others));
        }
    }
    None
}

fn probe_audio_capture() -> HelpyResult<AudioDiagnosticReport> {
    let fixture_pair = find_fixture_wav_pair();
    let mut levels = AudioLevels::default();
    if let Some((ref me_path, ref others_path)) = fixture_pair {
        if let (Ok(me_samples), Ok(others_samples)) = (
            read_wav_as_16khz_mono(me_path),
            read_wav_as_16khz_mono(others_path),
        ) {
            levels = AudioLevels {
                mic_rms: compute_rms(&me_samples),
                system_rms: compute_rms(&others_samples),
            };
        }
    }

    let (mic_available, mic_device_name) = query_default_mic_device();
    let system_audio_supported = cfg!(target_os = "macos");
    let fixture_available = fixture_pair.is_some();

    let message = if mic_available && system_audio_supported {
        format!(
            "Microphone ready ({}); macOS ScreenCaptureKit system audio supported.",
            mic_device_name.as_deref().unwrap_or("default input")
        )
    } else if mic_available {
        format!(
            "Microphone ready ({}); system audio loopback requires macOS ScreenCaptureKit or platform adapter.",
            mic_device_name.as_deref().unwrap_or("default input")
        )
    } else if fixture_available {
        "No active microphone detected; offline WAV fixtures are available for pipeline simulation."
            .to_string()
    } else {
        "No active microphone or offline WAV fixture detected.".to_string()
    };

    Ok(AudioDiagnosticReport {
        mic_available,
        mic_device_name,
        system_audio_supported,
        fixture_available,
        levels,
        message,
    })
}

fn query_default_mic_device() -> (bool, Option<String>) {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    match host.default_input_device() {
        Some(dev) => {
            let name = dev.name().ok();
            (true, name)
        }
        None => (false, None),
    }
}

fn append_dictated_text_into_notes(existing: &str, addition: &str) -> String {
    let clean_add = addition.trim();
    if clean_add.is_empty() {
        return existing.to_string();
    }
    let trimmed_end = existing.trim_end();
    if trimmed_end.is_empty() {
        return clean_add.to_string();
    }
    if existing.ends_with('\n') {
        format!("{existing}{clean_add}")
    } else {
        format!("{trimmed_end} {clean_add}")
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_recording_monitor(
    repo: MeetingRepository,
    meeting_id: String,
    pipeline: Arc<Mutex<Option<AudioInferencePipeline>>>,
    monitor_stop: Arc<AtomicBool>,
    app_handle: Option<AppHandle>,
    baseline_segment_id: i64,
    is_dictation: bool,
    last_merged_segment_id: Arc<Mutex<Option<i64>>>,
) -> Option<JoinHandle<()>> {
    let app = app_handle?;
    thread::Builder::new()
        .name("helpy-recording-monitor".to_string())
        .spawn(move || {
            let mut last_segment_id: i64 = baseline_segment_id;
            let mut last_levels: Option<AudioLevels> = None;
            while !monitor_stop.load(Ordering::Acquire) {
                if let Ok(guard) = pipeline.try_lock() {
                    if let Some(ref active) = *guard {
                        let levels = active.levels();
                        let changed = match last_levels {
                            Some(prev) => {
                                (levels.mic_rms - prev.mic_rms).abs() >= 0.002
                                    || (levels.system_rms - prev.system_rms).abs() >= 0.002
                            }
                            None => true,
                        };
                        if changed {
                            last_levels = Some(levels.clone());
                            let _ = app.emit(EVENT_AUDIO_LEVELS, levels);
                        }
                    }
                }

                if let Ok(segments) = repo.list_transcript_segments_after(&meeting_id, last_segment_id)
                {
                    for seg in segments {
                        last_segment_id = seg.id;
                        let _ = app.emit(EVENT_TRANSCRIPT_SEGMENT, &seg);
                        if is_dictation && !seg.text.trim().is_empty() {
                            if let Ok(current) = repo.get_meeting(&meeting_id) {
                                let updated_notes = append_dictated_text_into_notes(
                                    &current.manual_notes,
                                    &seg.text,
                                );
                                if let Ok(saved_meeting) =
                                    repo.update_manual_notes(&meeting_id, &updated_notes)
                                {
                                    if let Ok(mut mg) = last_merged_segment_id.lock() {
                                        *mg = Some(seg.id);
                                    }
                                    let _ = app.emit(EVENT_MEETING_STATE_CHANGED, &saved_meeting);
                                }
                            }
                        }
                    }
                }

                thread::sleep(Duration::from_millis(160));
            }
        })
        .ok()
}

fn emit_event<T: Serialize>(app_handle: Option<&AppHandle>, event: &str, payload: &T) {
    if let Some(app) = app_handle {
        let _ = app.emit(event, payload);
    }
}

fn detect_spanish_content(text: &str, ui_language: UiLanguage) -> bool {
    if ui_language == UiLanguage::Es {
        return true;
    }
    if text.chars().any(|c| matches!(c, '\u{00e1}' | '\u{00e9}' | '\u{00ed}' | '\u{00f3}' | '\u{00fa}' | '\u{00f1}' | '\u{00bf}' | '\u{00a1}')) {
        return true;
    }
    let folded = fold_to_ascii_lower(text);
    ["reunion", "correo", "hola", "buenas", "gracias", "para ", "pero ", "prueba", "manana", "semana", "equipo", "enviar", "mandar"]
        .iter()
        .any(|kw| folded.contains(kw))
}

fn ensure_sentence_period(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.ends_with('.') || trimmed.ends_with('!') || trimmed.ends_with('?') {
        trimmed.to_string()
    } else {
        format!("{trimmed}.")
    }
}

fn push_unique_clean(dest: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return;
    }
    let norm = fold_to_ascii_lower(trimmed);
    if !dest.iter().any(|existing| fold_to_ascii_lower(existing) == norm) {
        dest.push(trimmed.to_string());
    }
}

/// Synthesizes strictly valid Section 4 `MeetingInsights` directly on-device when no local
/// LLM daemon (Ollama / llama-server) is running, filtering mic-test noise and extracting
/// structured email drafts and calendar events with `generation_source = "offline_structured"`.
pub fn build_local_extractive_insights(
    meeting: &Meeting,
    segments: &[TranscriptSegment],
    ui_language: UiLanguage,
) -> MeetingInsights {
    build_local_extractive_insights_at(meeting, segments, ui_language, Local::now())
}

fn build_local_extractive_insights_at(
    meeting: &Meeting,
    segments: &[TranscriptSegment],
    ui_language: UiLanguage,
    now: chrono::DateTime<Local>,
) -> MeetingInsights {
    let mut raw_sentences: Vec<(String, bool, bool)> = Vec::new();
    for raw_line in meeting.manual_notes.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let is_checkbox = trimmed.starts_with("- [");
        let cleaned = trimmed
            .trim_start_matches("- [ ] ")
            .trim_start_matches("- [x] ")
            .trim_start_matches("- [X] ")
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .trim();
        if !cleaned.is_empty() {
            raw_sentences.push((cleaned.to_string(), is_checkbox, true));
        }
    }

    for seg in segments {
        let seg_clean = seg.text.trim();
        if seg_clean.is_empty() {
            continue;
        }
        for sentence in split_extractive_sentences(seg_clean) {
            if !sentence.is_empty() {
                raw_sentences.push((sentence, false, false));
            }
        }
    }

    let combined_raw = format!(
        "{}\n{}\n{}",
        meeting.title.as_deref().unwrap_or(""),
        meeting.manual_notes,
        raw_sentences
            .iter()
            .map(|(s, _, _)| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let is_spanish = detect_spanish_content(&combined_raw, ui_language);
    let language = if is_spanish {
        MeetingLanguage::Es
    } else {
        MeetingLanguage::En
    };

    let mut email_drafts: Vec<EmailDraftAction> = Vec::new();
    let mut calendar_events: Vec<CalendarEventAction> = Vec::new();
    let mut message_drafts: Vec<MessageDraftAction> = Vec::new();
    let mut proposal_drafts: Vec<ProposalDraftAction> = Vec::new();
    let mut reminder_tasks: Vec<ReminderTaskAction> = Vec::new();
    let mut email_sentences: Vec<String> = Vec::new();
    let mut note_highlights = Vec::new();
    let mut spoken_highlights = Vec::new();
    let mut decisions = Vec::new();
    let mut manual_action_items = Vec::new();
    let mut spoken_action_items = Vec::new();
    let mut open_questions = Vec::new();
    let mut noise_filtered_count = 0usize;

    for (sentence, is_checkbox, from_manual) in &raw_sentences {
        for event in extract_calendar_events_from_sentence(sentence, now, is_spanish) {
            push_unique_calendar_event(&mut calendar_events, event);
        }
        for prop in extract_proposal_drafts_from_sentence(sentence, is_spanish) {
            push_unique_proposal_draft(&mut proposal_drafts, prop);
        }
        for msg in extract_message_drafts_from_sentence(sentence, is_spanish) {
            push_unique_message_draft(&mut message_drafts, msg);
        }
        for rem in extract_reminder_tasks_from_sentence(sentence, now, is_spanish) {
            push_unique_reminder_task(&mut reminder_tasks, rem);
        }

        email_sentences.push(sentence.clone());

        if !*from_manual && is_mic_test_noise(sentence) {
            noise_filtered_count += 1;
            continue;
        }

        if *from_manual {
            classify_extractive_sentence(
                sentence,
                *is_checkbox,
                &mut note_highlights,
                &mut decisions,
                &mut manual_action_items,
                &mut open_questions,
            );
        } else {
            push_unique_clean(&mut spoken_highlights, sentence);
            if sentence.len() >= 6 {
                classify_extractive_sentence(
                    sentence,
                    false,
                    &mut Vec::new(),
                    &mut decisions,
                    &mut spoken_action_items,
                    &mut open_questions,
                );
            }
        }
    }

    for sentence in &email_sentences {
        for draft in extract_email_drafts_from_sentence(
            sentence,
            is_spanish,
            &proposal_drafts,
            &calendar_events,
            &spoken_highlights,
            &note_highlights,
        ) {
            push_unique_email_draft(&mut email_drafts, draft);
        }
    }

    let mut action_items: Vec<ActionItem> = manual_action_items;
    let has_structured_intents = !email_drafts.is_empty()
        || !calendar_events.is_empty()
        || !proposal_drafts.is_empty()
        || !message_drafts.is_empty()
        || !reminder_tasks.is_empty();
    if has_structured_intents {
        for draft in &email_drafts {
            if action_items.len() >= 10 {
                break;
            }
            let task = if is_spanish {
                format!("\u{0045}nviar correo a {}: {}", draft.recipient_name, draft.subject)
            } else {
                format!("Send email to {}: {}", draft.recipient_name, draft.subject)
            };
            action_items.push(ActionItem {
                task,
                owner: ActionOwner::Me,
                due_hint: Some(if is_spanish {
                    "Hoy".to_string()
                } else {
                    "Today".to_string()
                }),
                priority: ActionPriority::High,
            });
        }
        for ev in &calendar_events {
            if action_items.len() >= 10 {
                break;
            }
            let when_label = ev.start_iso.replace('T', " ");
            let when_short = when_label.get(..16).unwrap_or(&when_label);
            let task = if is_spanish {
                format!("Agendar {} ({when_short})", ev.title)
            } else {
                format!("Schedule {} ({when_short})", ev.title)
            };
            action_items.push(ActionItem {
                task,
                owner: ActionOwner::Me,
                due_hint: ev
                    .start_iso
                    .split('T')
                    .next()
                    .map(ToString::to_string),
                priority: ActionPriority::High,
            });
        }
    } else {
        for item in spoken_action_items {
            if action_items.len() >= 10 {
                break;
            }
            action_items.push(item);
        }
    }

    let clean_title = meeting
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("Untitled Meeting")
                && !s.eq_ignore_ascii_case("Solo Note")
                && !s.eq_ignore_ascii_case("Nota personal")
                && !s.eq_ignore_ascii_case("Helpy Local Recording Summary")
        })
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            derive_extractive_title(
                is_spanish,
                &email_drafts,
                &calendar_events,
                &decisions,
                &action_items,
            )
        });

    if decisions.is_empty() && !note_highlights.is_empty() {
        decisions.push(note_highlights[0].clone());
    }

    let single_clean_utterance = noise_filtered_count == 0
        && spoken_highlights.len() == 1
        && note_highlights.is_empty()
        && proposal_drafts.is_empty()
        && calendar_events.is_empty()
        && message_drafts.is_empty()
        && reminder_tasks.is_empty();

    let executive_summary = if has_structured_intents && !single_clean_utterance {
        synthesize_structured_summary(
            is_spanish,
            &email_drafts,
            &calendar_events,
            &proposal_drafts,
            &message_drafts,
            &reminder_tasks,
            &note_highlights,
            &spoken_highlights,
        )
    } else if single_clean_utterance {
        let sentence = ensure_sentence_period(&spoken_highlights[0]);
        if is_spanish {
            format!("En esta sesi\u{00f3}n se trat\u{00f3} lo siguiente: {sentence}")
        } else {
            format!("Key discussion point: {sentence}")
        }
    } else {
        synthesize_structured_summary(
            is_spanish,
            &email_drafts,
            &calendar_events,
            &proposal_drafts,
            &message_drafts,
            &reminder_tasks,
            &note_highlights,
            &spoken_highlights,
        )
    };

    if action_items.is_empty() {
        action_items.push(ActionItem {
            task: if is_spanish {
                "Revisar los acuerdos y confirmar el siguiente paso".to_string()
            } else {
                "Review captured points and confirm the next step".to_string()
            },
            owner: ActionOwner::Me,
            due_hint: Some(if is_spanish {
                "Hoy".to_string()
            } else {
                "Today".to_string()
            }),
            priority: ActionPriority::Medium,
        });
    }

    let folded = fold_to_ascii_lower(&combined_raw);
    let wants_email = folded.contains("email")
        || folded.contains("e-mail")
        || folded.contains("correo")
        || folded.contains("mail")
        || ((folded.contains("enviar") || folded.contains("mandar") || folded.contains("send"))
            && !folded.contains("whatsapp")
            && !folded.contains("telegram")
            && !folded.contains("teams"));
    let wants_chat = folded.contains("whatsapp")
        || folded.contains("telegram")
        || folded.contains("teams")
        || folded.contains("slack")
        || folded.contains("mensaje")
        || folded.contains("avisar");
    let wants_ticket = folded.contains("linear")
        || folded.contains("jira")
        || folded.contains("ticket")
        || folded.contains("bug")
        || folded.contains("incidencia");

    let clean_action_lines: Vec<String> = action_items
        .iter()
        .take(4)
        .map(|a| format!("- {}", a.task.trim()))
        .collect();

    let mut follow_up_suggestions = Vec::new();
    if let Some(first_draft) = email_drafts.first() {
        let content = if is_spanish {
            format!("Asunto: {}\n\n{}", first_draft.subject, first_draft.body)
        } else {
            format!("Subject: {}\n\n{}", first_draft.subject, first_draft.body)
        };
        follow_up_suggestions.push(FollowUpSuggestion {
            kind: SuggestionType::EmailDraft,
            title: if is_spanish {
                format!("Correo para {}: {}", first_draft.recipient_name, first_draft.subject)
            } else {
                format!("Email to {}: {}", first_draft.recipient_name, first_draft.subject)
            },
            suggested_content: content,
        });
    } else if wants_email || (!wants_chat && !wants_ticket) {
        let email_body = if is_spanish {
            let intro = if decisions.is_empty() {
                executive_summary.clone()
            } else {
                decisions
                    .iter()
                    .take(3)
                    .map(|d| format!("- {d}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let steps_block = if clean_action_lines.is_empty() {
                String::new()
            } else {
                format!("\n\nPr\u{00f3}ximos pasos:\n{}", clean_action_lines.join("\n"))
            };
            format!(
                "Asunto: {clean_title}\n\nHola,\n\nComparto el resumen de lo comentado sobre {clean_title}:\n\n{intro}{steps_block}\n\nQuedo a tu disposici\u{00f3}n para cualquier detalle.\n\nUn saludo,"
            )
        } else {
            let intro = if decisions.is_empty() {
                executive_summary.clone()
            } else {
                decisions
                    .iter()
                    .take(3)
                    .map(|d| format!("- {d}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let steps_block = if clean_action_lines.is_empty() {
                String::new()
            } else {
                format!("\n\nNext steps:\n{}", clean_action_lines.join("\n"))
            };
            format!(
                "Subject: {clean_title}\n\nHi,\n\nHere is a quick recap from {clean_title}:\n\n{intro}{steps_block}\n\nBest regards,"
            )
        };
        follow_up_suggestions.push(FollowUpSuggestion {
            kind: SuggestionType::EmailDraft,
            title: if is_spanish {
                format!("Correo: {clean_title}")
            } else {
                format!("Email: {clean_title}")
            },
            suggested_content: email_body,
        });
    }

    if wants_chat {
        let chat_body = if is_spanish {
            format!(
                "Hola, resumen r\u{00e1}pido de {clean_title}:\n{}",
                if clean_action_lines.is_empty() {
                    executive_summary.clone()
                } else {
                    clean_action_lines.join("\n")
                }
            )
        } else {
            format!(
                "Quick update on {clean_title}:\n{}",
                if clean_action_lines.is_empty() {
                    executive_summary.clone()
                } else {
                    clean_action_lines.join("\n")
                }
            )
        };
        follow_up_suggestions.push(FollowUpSuggestion {
            kind: SuggestionType::ChatMessage,
            title: if is_spanish {
                format!("Mensaje r\u{00e1}pido: {clean_title}")
            } else {
                format!("Quick message: {clean_title}")
            },
            suggested_content: chat_body,
        });
    }

    if wants_ticket {
        let ticket_body = format!("{clean_title}\n\n{executive_summary}");
        follow_up_suggestions.push(FollowUpSuggestion {
            kind: SuggestionType::ChatMessage,
            title: if is_spanish {
                format!("Borrador de ticket: {clean_title}")
            } else {
                format!("Draft ticket: {clean_title}")
            },
            suggested_content: ticket_body,
        });
    }

    MeetingInsights {
        title: clean_title,
        language,
        executive_summary,
        key_decisions: decisions,
        action_items,
        follow_up_suggestions,
        open_questions,
        email_drafts,
        calendar_events,
        message_drafts,
        proposal_drafts,
        reminder_tasks,
        generation_source: Some("offline_structured".to_string()),
    }
}

struct ExtractiveToken<'a> {
    trimmed: &'a str,
    folded: String,
    stops_clause_after: bool,
}

fn tokenize_extractive(sentence: &str) -> Vec<ExtractiveToken<'_>> {
    sentence
        .split_whitespace()
        .filter_map(|raw| {
            let stops_clause_after = raw.ends_with(',') || raw.ends_with(';') || raw.ends_with('.');
            let trimmed = raw.trim_matches(|c: char| {
                matches!(
                    c,
                    ',' | '.' | ';' | '!' | '?' | '"' | '\'' | '(' | ')' | '[' | ']'
                )
            });
            if trimmed.is_empty() {
                return None;
            }
            let folded = fold_to_ascii_lower(trimmed.trim_end_matches(':'));
            Some(ExtractiveToken {
                trimmed,
                folded,
                stops_clause_after,
            })
        })
        .collect()
}

fn split_extractive_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if ch == '\n' || ch == ';' {
            let t = current.trim();
            if !t.is_empty() {
                sentences.push(t.to_string());
            }
            current.clear();
            continue;
        }
        if ch == '.' {
            let next_is_boundary = chars
                .get(idx + 1)
                .map(|c| c.is_whitespace())
                .unwrap_or(true);
            let prev_is_space_or_none = idx == 0 || chars[idx - 1].is_whitespace();
            if next_is_boundary && !prev_is_space_or_none {
                let t = current.trim();
                if !t.is_empty() {
                    sentences.push(t.to_string());
                }
                current.clear();
                continue;
            }
        }
        current.push(ch);
    }
    let tail = current.trim();
    if !tail.is_empty() {
        sentences.push(tail.to_string());
    }
    sentences
}

fn is_mic_test_noise(sentence: &str) -> bool {
    let folded = fold_to_ascii_lower(sentence);
    let trimmed = folded.trim();
    if trimmed.is_empty() {
        return true;
    }
    const NOISE_PHRASES: &[&str] = &[
        "123",
        "1 2 3",
        "one two three",
        "uno dos tres",
        "a ver transcribe",
        "queremos agua",
        "prueba numero",
        "prueba de audio",
        "prueba de micro",
        "prueba de voz",
        "captura de notas de voz",
        "nota personal numero",
        "nota acceso",
        "hola hola",
        "mic check",
        "check 1 2",
        "testing 1",
        "testing mic",
        "testing audio",
        "probando 1",
        "probando mic",
        "probando audio",
    ];
    if NOISE_PHRASES.iter().any(|p| trimmed.contains(p)) {
        return true;
    }
    matches!(trimmed, "testing" | "probando" | "prueba" | "hola")
}

fn capitalize_first(input: &str) -> String {
    let trimmed = input.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn is_email_verb(word: &str) -> bool {
    matches!(
        word,
        "enviar" | "mandar" | "escribir" | "redactar" | "send" | "write" | "draft"
    )
}

fn is_email_noun(word: &str) -> bool {
    matches!(word, "email" | "e-mail" | "correo" | "mail")
}

fn is_calendar_verb(word: &str) -> bool {
    matches!(
        word,
        "agendar"
            | "programar"
            | "reservar"
            | "crear"
            | "poner"
            | "anotar"
            | "schedule"
            | "book"
            | "create"
            | "add"
            | "set"
    )
}

fn is_calendar_noun(word: &str) -> bool {
    matches!(
        word,
        "cita"
            | "reunion"
            | "llamada"
            | "evento"
            | "sesion"
            | "meeting"
            | "call"
            | "appointment"
            | "event"
            | "sync"
    )
}

fn extract_email_drafts_from_sentence(
    sentence: &str,
    is_spanish: bool,
    proposal_drafts: &[ProposalDraftAction],
    calendar_events: &[CalendarEventAction],
    spoken_highlights: &[String],
    note_highlights: &[String],
) -> Vec<EmailDraftAction> {
    let tokens = tokenize_extractive(sentence);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut drafts = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        let mut noun_idx = None;
        if is_email_verb(&tokens[i].folded) {
            for offset in 1..=3 {
                if let Some(tok) = tokens.get(i + offset) {
                    if is_email_noun(&tok.folded) {
                        noun_idx = Some(i + offset);
                        break;
                    }
                    if !matches!(
                        tok.folded.as_str(),
                        "un" | "una" | "el" | "a" | "an" | "the" | "quick" | "follow-up" | "followup"
                    ) {
                        break;
                    }
                }
            }
        } else if is_email_noun(&tokens[i].folded)
            && tokens
                .get(i + 1)
                .is_some_and(|t| matches!(t.folded.as_str(), "a" | "para" | "to"))
        {
            noun_idx = Some(i);
        }

        let Some(n_idx) = noun_idx else {
            i += 1;
            continue;
        };

        let Some(prep_tok) = tokens.get(n_idx + 1) else {
            i += 1;
            continue;
        };
        if !matches!(prep_tok.folded.as_str(), "a" | "para" | "to") {
            i += 1;
            continue;
        }

        let mut cursor = n_idx + 2;
        let mut recipient_parts: Vec<String> = Vec::new();
        let mut recipient_email: Option<String> = None;

        while cursor < tokens.len() && recipient_parts.len() < 4 {
            let tok = &tokens[cursor];
            if matches!(
                tok.folded.as_str(),
                "con"
                    | "sobre"
                    | "about"
                    | "regarding"
                    | "subject"
                    | "asunto"
                    | "para"
                    | "por"
                    | "ademas"
                    | "tambien"
                    | "with"
            ) {
                break;
            }
            if tok.folded == "y"
                && tokens
                    .get(cursor + 1)
                    .is_some_and(|next| is_calendar_verb(&next.folded) || is_email_verb(&next.folded))
            {
                break;
            }
            if tok.trimmed.contains('@') {
                recipient_email = Some(tok.trimmed.trim_end_matches(':').to_string());
                cursor += 1;
                if tok.stops_clause_after {
                    break;
                }
                continue;
            }
            let clean_part = tok.trimmed.trim_end_matches(':');
            if !clean_part.is_empty() {
                recipient_parts.push(clean_part.to_string());
            }
            cursor += 1;
            if tok.stops_clause_after {
                break;
            }
        }

        let recipient_name = if recipient_parts.is_empty() {
            recipient_email
                .as_deref()
                .and_then(|e| e.split('@').next())
                .map(capitalize_first)
                .unwrap_or_default()
        } else {
            recipient_parts.join(" ")
        };

        if recipient_name.is_empty() && recipient_email.is_none() {
            i = n_idx + 1;
            continue;
        }

        let mut subject_parts: Vec<String> = Vec::new();
        if cursor < tokens.len() {
            let cur_word = tokens[cursor].folded.as_str();
            let has_explicit_intro = if matches!(cur_word, "con" | "with") {
                cursor += 1;
                if tokens
                    .get(cursor)
                    .is_some_and(|t| matches!(t.folded.as_str(), "el" | "la" | "los" | "las" | "the"))
                {
                    cursor += 1;
                }
                if tokens
                    .get(cursor)
                    .is_some_and(|t| matches!(t.folded.as_str(), "asunto" | "subject" | "tema"))
                {
                    cursor += 1;
                    if tokens
                        .get(cursor)
                        .is_some_and(|t| matches!(t.folded.as_str(), "de" | "es" | "is"))
                    {
                        cursor += 1;
                    }
                }
                true
            } else if matches!(
                cur_word,
                "asunto" | "subject" | "sobre" | "about" | "regarding"
            ) {
                cursor += 1;
                true
            } else {
                false
            };

            if has_explicit_intro {
                while cursor < tokens.len() && subject_parts.len() < 12 {
                    let tok = &tokens[cursor];
                    if matches!(tok.folded.as_str(), "ademas" | "tambien" | "also" | "luego") {
                        break;
                    }
                    if tok.folded == "y"
                        && tokens.get(cursor + 1).is_some_and(|next| {
                            is_calendar_verb(&next.folded) || is_email_verb(&next.folded)
                        })
                    {
                        break;
                    }
                    if tok.folded == "antes"
                        && tokens
                            .get(cursor + 1)
                            .is_some_and(|next| matches!(next.folded.as_str(), "de" | "del"))
                    {
                        break;
                    }
                    if tok.folded == "para"
                        && tokens.get(cursor + 1).is_some_and(|next| {
                            matches!(
                                next.folded.as_str(),
                                "el" | "la" | "hoy" | "manana" | "tomorrow"
                            ) || next.trimmed.chars().all(|c| c.is_ascii_digit())
                        })
                    {
                        break;
                    }
                    if tok.folded == "a"
                        && tokens
                            .get(cursor + 1)
                            .is_some_and(|next| next.folded == "las")
                    {
                        break;
                    }
                    subject_parts.push(tok.trimmed.to_string());
                    cursor += 1;
                    if tok.stops_clause_after {
                        break;
                    }
                }
            }
        }

        let subject_raw = subject_parts.join(" ");
        let subject = if !subject_raw.trim().is_empty() {
            capitalize_first(&subject_raw)
        } else if let Some(prop) = proposal_drafts.first() {
            prop.title.clone()
        } else if is_spanish {
            format!("Propuesta y pr\u{00f3}ximos pasos — {recipient_name}")
        } else {
            format!("Next steps & follow-up — {recipient_name}")
        };

        let body = compose_bespoke_email_body(
            &recipient_name,
            &subject,
            is_spanish,
            proposal_drafts,
            calendar_events,
            spoken_highlights,
            note_highlights,
        );

        drafts.push(EmailDraftAction {
            recipient_name,
            recipient_email,
            subject,
            body,
            context_reason: Some(if is_spanish {
                "Solicitado en la nota".to_string()
            } else {
                "Requested in note".to_string()
            }),
        });
        i = cursor.max(n_idx + 1);
    }

    drafts
}

fn extract_calendar_events_from_sentence(
    sentence: &str,
    now: chrono::DateTime<Local>,
    is_spanish: bool,
) -> Vec<CalendarEventAction> {
    let tokens = tokenize_extractive(sentence);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut events = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        let mut noun_idx = None;
        if is_calendar_verb(&tokens[i].folded) {
            for offset in 1..=3 {
                if let Some(tok) = tokens.get(i + offset) {
                    if is_calendar_noun(&tok.folded) {
                        noun_idx = Some(i + offset);
                        break;
                    }
                    if !matches!(
                        tok.folded.as_str(),
                        "un" | "una" | "el" | "la" | "a" | "an" | "the" | "up"
                    ) {
                        break;
                    }
                }
            }
        }

        let Some(n_idx) = noun_idx else {
            i += 1;
            continue;
        };

        let mut end_idx = tokens.len();
        for k in (n_idx + 1)..tokens.len() {
            if matches!(tokens[k].folded.as_str(), "ademas" | "tambien")
                && tokens.get(k + 1).is_some_and(|next| is_email_verb(&next.folded))
            {
                end_idx = k;
                break;
            }
        }
        let clause = &tokens[n_idx..end_idx];

        let base_title = match tokens[n_idx].folded.as_str() {
            "cita" => "Cita",
            "reunion" => "Reuni\u{00f3}n",
            "llamada" => "Llamada",
            "evento" => "Evento",
            "sesion" => "Sesi\u{00f3}n",
            "meeting" => "Meeting",
            "call" => "Call",
            "appointment" => "Appointment",
            "event" => "Event",
            "sync" => "Sync",
            _ => {
                if is_spanish {
                    "Reuni\u{00f3}n"
                } else {
                    "Meeting"
                }
            }
        };

        let mut attendees = Vec::new();
        let mut title = base_title.to_string();
        if clause.len() >= 3 && matches!(clause[1].folded.as_str(), "con" | "with") {
            let mut person_parts = Vec::new();
            for tok in &clause[2..] {
                if matches!(
                    tok.folded.as_str(),
                    "para" | "el" | "hoy" | "manana" | "tomorrow" | "a" | "at" | "on"
                ) || tok.trimmed.chars().any(|c| c.is_ascii_digit())
                {
                    break;
                }
                person_parts.push(tok.trimmed.to_string());
                if person_parts.len() >= 3 || tok.stops_clause_after {
                    break;
                }
            }
            if !person_parts.is_empty() {
                let person = person_parts.join(" ");
                title = if matches!(clause[1].folded.as_str(), "con") {
                    format!("{base_title} con {person}")
                } else {
                    format!("{base_title} with {person}")
                };
                attendees.push(person);
            }
        }

        let today = now.date_naive();
        let date = resolve_date_from_tokens(clause, today).unwrap_or_else(|| today + ChronoDuration::days(1));
        let (hour, minute) = resolve_time_from_tokens(clause).unwrap_or((9, 0));
        let duration_minutes = 30u32;

        let start_naive = date
            .and_hms_opt(hour, minute, 0)
            .unwrap_or_else(|| date.and_hms_opt(9, 0, 0).expect("valid fallback time"));
        let end_naive = start_naive + ChronoDuration::minutes(i64::from(duration_minutes));

        events.push(CalendarEventAction {
            title,
            start_iso: start_naive.format("%Y-%m-%dT%H:%M:%S").to_string(),
            end_iso: end_naive.format("%Y-%m-%dT%H:%M:%S").to_string(),
            duration_minutes,
            attendees,
            attendee_emails: Vec::new(),
            location: None,
            notes: None,
        });
        i = end_idx;
    }

    events
}

fn resolve_date_from_tokens(tokens: &[ExtractiveToken<'_>], today: NaiveDate) -> Option<NaiveDate> {
    for idx in 0..tokens.len() {
        let word = tokens[idx].folded.as_str();
        if word == "pasado" && tokens.get(idx + 1).is_some_and(|t| t.folded == "manana") {
            return Some(today + ChronoDuration::days(2));
        }
        if word == "hoy" || word == "today" {
            return Some(today);
        }
        if word == "tomorrow" {
            return Some(today + ChronoDuration::days(1));
        }
        if word == "manana" {
            let preceded_by_de_la = idx >= 2
                && matches!(tokens[idx - 2].folded.as_str(), "de" | "por" | "en")
                && tokens[idx - 1].folded == "la";
            if !preceded_by_de_la {
                return Some(today + ChronoDuration::days(1));
            }
        }

        if let Some(target_wd) = parse_weekday(&tokens[idx].folded) {
            let today_wd = today.weekday().num_days_from_monday();
            let target_num = target_wd.num_days_from_monday();
            let delta = if target_num > today_wd {
                target_num - today_wd
            } else {
                7 - (today_wd - target_num)
            };
            let days = if delta == 0 { 7 } else { delta };
            return Some(today + ChronoDuration::days(i64::from(days)));
        }

        // Single token DD/MM(/YYYY) or DD-MM(-YYYY)
        if tokens[idx].trimmed.contains('/') || tokens[idx].trimmed.contains('-') {
            let sep = if tokens[idx].trimmed.contains('/') { '/' } else { '-' };
            let parts: Vec<&str> = tokens[idx].trimmed.split(sep).collect();
            if parts.len() == 2 || parts.len() == 3 {
                if let (Ok(p1), Ok(p2)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                    let year = parts
                        .get(2)
                        .and_then(|y| y.parse::<i32>().ok())
                        .map(|y| if y < 100 { 2000 + y } else { y });
                    if let Some(d) = resolve_day_month_year(p1, p2, year, today) {
                        return Some(d);
                    }
                }
            }
        }

        // Adjacent numeric tokens like "10 10" (not preceded by "a las")
        if let (Ok(d_num), Some(next_tok)) = (tokens[idx].trimmed.parse::<u32>(), tokens.get(idx + 1)) {
            if let Ok(m_num) = next_tok.trimmed.parse::<u32>() {
                let preceded_by_time = idx >= 2
                    && tokens[idx - 2].folded == "a"
                    && tokens[idx - 1].folded == "las";
                if !preceded_by_time {
                    if let Some(d) = resolve_day_month_year(d_num, m_num, None, today) {
                        return Some(d);
                    }
                }
            }
        }

        // "el dia 12" / "dia 12" / "day 12"
        if matches!(tokens[idx].folded.as_str(), "dia" | "day") {
            if let Some(day_tok) = tokens.get(idx + 1) {
                if let Ok(day) = day_tok.trimmed.parse::<u32>() {
                    if let Some(d) = resolve_next_day_of_month(day, today) {
                        return Some(d);
                    }
                }
            }
        }

        // "DD de <month>"
        if let Ok(day) = tokens[idx].trimmed.parse::<u32>() {
            if tokens.get(idx + 1).is_some_and(|t| t.folded == "de") {
                if let Some(month_tok) = tokens.get(idx + 2) {
                    if let Some(month) = parse_month_name(&month_tok.folded) {
                        if let Some(d) = resolve_day_month_year(day, month, None, today) {
                            return Some(d);
                        }
                    }
                }
            }
        }
    }
    None
}

fn resolve_next_day_of_month(day: u32, today: NaiveDate) -> Option<NaiveDate> {
    if !(1..=31).contains(&day) {
        return None;
    }
    if let Some(candidate) = NaiveDate::from_ymd_opt(today.year(), today.month(), day) {
        if candidate >= today {
            return Some(candidate);
        }
    }
    let (next_year, next_month) = if today.month() == 12 {
        (today.year() + 1, 1)
    } else {
        (today.year(), today.month() + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, day)
}

fn resolve_day_month_year(
    day: u32,
    month: u32,
    explicit_year: Option<i32>,
    today: NaiveDate,
) -> Option<NaiveDate> {
    if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
        return None;
    }
    if let Some(year) = explicit_year {
        return NaiveDate::from_ymd_opt(year, month, day);
    }
    let current_year_date = NaiveDate::from_ymd_opt(today.year(), month, day);
    match current_year_date {
        Some(d) if d >= today => Some(d),
        _ => NaiveDate::from_ymd_opt(today.year() + 1, month, day),
    }
}

fn parse_weekday(word: &str) -> Option<chrono::Weekday> {
    match word {
        "lunes" | "monday" => Some(chrono::Weekday::Mon),
        "martes" | "tuesday" => Some(chrono::Weekday::Tue),
        "miercoles" | "wednesday" => Some(chrono::Weekday::Wed),
        "jueves" | "thursday" => Some(chrono::Weekday::Thu),
        "viernes" | "friday" => Some(chrono::Weekday::Fri),
        "sabado" | "saturday" => Some(chrono::Weekday::Sat),
        "domingo" | "sunday" => Some(chrono::Weekday::Sun),
        _ => None,
    }
}

fn parse_month_name(word: &str) -> Option<u32> {
    match word {
        "enero" | "january" | "jan" => Some(1),
        "febrero" | "february" | "feb" => Some(2),
        "marzo" | "march" | "mar" => Some(3),
        "abril" | "april" | "apr" => Some(4),
        "mayo" | "may" => Some(5),
        "junio" | "june" | "jun" => Some(6),
        "julio" | "july" | "jul" => Some(7),
        "agosto" | "august" | "aug" => Some(8),
        "septiembre" | "setiembre" | "september" | "sep" => Some(9),
        "octubre" | "october" | "oct" => Some(10),
        "noviembre" | "november" | "nov" => Some(11),
        "diciembre" | "december" | "dec" => Some(12),
        _ => None,
    }
}

fn resolve_time_from_tokens(tokens: &[ExtractiveToken<'_>]) -> Option<(u32, u32)> {
    for idx in 0..tokens.len() {
        let tok = &tokens[idx];
        let lower_raw = tok.trimmed.to_ascii_lowercase();
        let stripped = lower_raw
            .strip_suffix("am")
            .or_else(|| lower_raw.strip_suffix("pm"))
            .unwrap_or(&lower_raw);
        let inline_pm = lower_raw.ends_with("pm");

        if let Some((h_str, m_str)) = stripped.split_once(':') {
            if let (Ok(mut hour), Ok(minute)) = (h_str.parse::<u32>(), m_str.parse::<u32>()) {
                if hour <= 23 && minute <= 59 {
                    let is_afternoon = inline_pm || has_afternoon_modifier(tokens, idx);
                    if is_afternoon && hour < 12 {
                        hour += 12;
                    }
                    return Some((hour, minute));
                }
            }
        }
    }

    for idx in 0..tokens.len() {
        let is_time_prefix = (tokens[idx].folded == "a"
            && tokens.get(idx + 1).is_some_and(|t| t.folded == "las"))
            || tokens[idx].folded == "at";
        if is_time_prefix {
            let num_idx = if tokens[idx].folded == "at" { idx + 1 } else { idx + 2 };
            if let Some(num_tok) = tokens.get(num_idx) {
                let lower = num_tok.trimmed.to_ascii_lowercase();
                let inline_pm = lower.ends_with("pm");
                let digits = lower
                    .strip_suffix("am")
                    .or_else(|| lower.strip_suffix("pm"))
                    .unwrap_or(&lower);
                if let Ok(mut hour) = digits.parse::<u32>() {
                    if hour <= 23 {
                        if (inline_pm || has_afternoon_modifier(tokens, num_idx)) && hour < 12 {
                            hour += 12;
                        }
                        return Some((hour, 0));
                    }
                }
            }
        }
    }

    None
}

fn has_afternoon_modifier(tokens: &[ExtractiveToken<'_>], time_idx: usize) -> bool {
    for offset in 1..=3 {
        if let Some(tok) = tokens.get(time_idx + offset) {
            if matches!(tok.folded.as_str(), "pm" | "tarde" | "noche") {
                return true;
            }
        }
    }
    false
}

fn push_unique_email_draft(dest: &mut Vec<EmailDraftAction>, candidate: EmailDraftAction) {
    let key = (
        fold_to_ascii_lower(&candidate.recipient_name),
        fold_to_ascii_lower(&candidate.subject),
    );
    if !dest.iter().any(|existing| {
        (
            fold_to_ascii_lower(&existing.recipient_name),
            fold_to_ascii_lower(&existing.subject),
        ) == key
    }) {
        dest.push(candidate);
    }
}

fn push_unique_calendar_event(dest: &mut Vec<CalendarEventAction>, candidate: CalendarEventAction) {
    let key = (
        fold_to_ascii_lower(&candidate.title),
        candidate.start_iso.clone(),
    );
    if !dest.iter().any(|existing| {
        (
            fold_to_ascii_lower(&existing.title),
            existing.start_iso.clone(),
        ) == key
    }) {
        dest.push(candidate);
    }
}

fn derive_extractive_title(
    is_spanish: bool,
    email_drafts: &[EmailDraftAction],
    calendar_events: &[CalendarEventAction],
    decisions: &[String],
    action_items: &[ActionItem],
) -> String {
    if !email_drafts.is_empty() && !calendar_events.is_empty() {
        return if is_spanish {
            format!(
                "Correo a {} y {}",
                email_drafts[0].recipient_name, calendar_events[0].title
            )
        } else {
            format!(
                "Email to {} & {}",
                email_drafts[0].recipient_name, calendar_events[0].title
            )
        };
    }
    if let Some(draft) = email_drafts.first() {
        return if is_spanish {
            format!("Correo a {}: {}", draft.recipient_name, draft.subject)
        } else {
            format!("Email to {}: {}", draft.recipient_name, draft.subject)
        };
    }
    if let Some(ev) = calendar_events.first() {
        return ev.title.clone();
    }
    if let Some(dec) = decisions.first() {
        let short: String = dec.chars().take(48).collect();
        if !short.trim().is_empty() {
            return short.trim().to_string();
        }
    }
    if !action_items.is_empty() {
        return if is_spanish {
            "Borrador de acciones".to_string()
        } else {
            "Action Drafts".to_string()
        };
    }
    if is_spanish {
        "\u{0052}esumen de nota".to_string()
    } else {
        "Meeting Summary".to_string()
    }
}

fn synthesize_structured_summary(
    is_spanish: bool,
    email_drafts: &[EmailDraftAction],
    calendar_events: &[CalendarEventAction],
    proposal_drafts: &[ProposalDraftAction],
    message_drafts: &[MessageDraftAction],
    reminder_tasks: &[ReminderTaskAction],
    note_highlights: &[String],
    spoken_highlights: &[String],
) -> String {
    let mut sentences: Vec<String> = Vec::new();

    if let Some(prop) = proposal_drafts.first() {
        if is_spanish {
            sentences.push(format!(
                "En esta sesi\u{00f3}n se trat\u{00f3} la preparaci\u{00f3}n de {} ({}).",
                prop.title, prop.scope_summary
            ));
        } else {
            sentences.push(format!(
                "This session covered preparing {} ({}).",
                prop.title, prop.scope_summary
            ));
        }
    } else if let Some(first_note) = note_highlights.first() {
        let note_sentence = ensure_sentence_period(first_note);
        if is_spanish {
            sentences.push(format!("Tema central anotado: {note_sentence}"));
        } else {
            sentences.push(format!("Core topic noted: {note_sentence}"));
        }
    } else if !spoken_highlights.is_empty() && email_drafts.is_empty() && calendar_events.is_empty() {
        let clean_points: Vec<String> = spoken_highlights
            .iter()
            .take(2)
            .map(|h| ensure_sentence_period(h))
            .filter(|s| !s.is_empty())
            .collect();
        if !clean_points.is_empty() {
            if is_spanish {
                sentences.push(format!(
                    "Durante la sesi\u{00f3}n se revis\u{00f3} lo siguiente: {}",
                    clean_points.join(" ")
                ));
            } else {
                sentences.push(format!(
                    "During the session, discussion focused on: {}",
                    clean_points.join(" ")
                ));
            }
        }
    } else if is_spanish {
        sentences.push(
            "En esta reuni\u{00f3}n se alinearon los acuerdos clave y las siguientes acciones comerciales."
                .to_string(),
        );
    } else {
        sentences.push(
            "This session aligned key agreements and concrete next steps.".to_string(),
        );
    }

    for ev in calendar_events.iter().take(2) {
        let date_part = ev.start_iso.split('T').next().unwrap_or(&ev.start_iso);
        let time_part = ev
            .start_iso
            .split('T')
            .nth(1)
            .and_then(|t| t.get(..5))
            .unwrap_or("09:00");
        if is_spanish {
            sentences.push(format!(
                "Se acord\u{00f3} agendar \"{}\" para el {} a las {}.",
                ev.title, date_part, time_part
            ));
        } else {
            sentences.push(format!(
                "Agreed to schedule \"{}\" on {} at {}.",
                ev.title, date_part, time_part
            ));
        }
    }

    for draft in email_drafts.iter().take(2) {
        if is_spanish {
            sentences.push(format!(
                "Qued\u{00f3} pendiente enviar un correo a {} con el asunto \"{}\".",
                draft.recipient_name, draft.subject
            ));
        } else {
            sentences.push(format!(
                "Follow-up email queued for {} regarding \"{}\".",
                draft.recipient_name, draft.subject
            ));
        }
    }

    if let Some(msg) = message_drafts.first() {
        if is_spanish {
            sentences.push(format!(
                "Tambi\u{00e9}n se prepar\u{00f3} un aviso r\u{00e1}pido por {} para {}.",
                msg.channel, msg.recipient
            ));
        } else {
            sentences.push(format!(
                "Prepared a {} update for {}.",
                msg.channel, msg.recipient
            ));
        }
    }

    if !reminder_tasks.is_empty() {
        let count = reminder_tasks.len();
        if is_spanish {
            sentences.push(format!(
                "Se registraron {count} recordatorio(s) de seguimiento para ejecutar en 1 clic."
            ));
        } else {
            sentences.push(format!(
                "Captured {count} follow-up reminder(s) ready for 1-click creation."
            ));
        }
    }

    if sentences.is_empty() {
        if is_spanish {
            "Sesi\u{00f3}n lista para revisi\u{00f3}n. Activa la IA local para obtener un an\u{00e1}lisis ejecutivo profundo.".to_string()
        } else {
            "Session ready for review. Enable Local AI for deeper executive synthesis.".to_string()
        }
    } else {
        sentences.join(" ")
    }
}

fn compose_bespoke_email_body(
    recipient_name: &str,
    subject: &str,
    is_spanish: bool,
    proposal_drafts: &[ProposalDraftAction],
    calendar_events: &[CalendarEventAction],
    spoken_highlights: &[String],
    note_highlights: &[String],
) -> String {
    let context_detail = proposal_drafts
        .first()
        .map(|p| format!("{} — {}", p.title, p.scope_summary))
        .or_else(|| {
            note_highlights
                .iter()
                .chain(spoken_highlights.iter())
                .find(|h| !is_mic_test_noise(h) && h.trim().len() >= 12)
                .map(|h| ensure_sentence_period(h))
        })
        .unwrap_or_else(|| subject.to_string());

    let schedule_line = calendar_events.first().map(|ev| {
        let d = ev.start_iso.split('T').next().unwrap_or(&ev.start_iso);
        let t = ev
            .start_iso
            .split('T')
            .nth(1)
            .and_then(|s| s.get(..5))
            .unwrap_or("09:00");
        if is_spanish {
            format!("\n\nAdem\u{00e1}s, tal como comentamos, podemos reservar el {d} a las {t} ({}) para revisarlo juntos.", ev.title)
        } else {
            format!("\n\nAs discussed, let's also lock in {d} at {t} ({}) to review everything together.", ev.title)
        }
    }).unwrap_or_default();

    if is_spanish {
        format!(
            "Hola {recipient_name},\n\nComo hemos visto hoy sobre \"{subject}\", comparto contigo los puntos clave para avanzar sin fricciones:\n- {context_detail}{schedule_line}\n\nDime por favor si te encaja as\u{00ed} o si ajustamos alg\u{00fa}n detalle antes de dar el siguiente paso.\n\nUn abrazo,"
        )
    } else {
        format!(
            "Hi {recipient_name},\n\nFollowing up on our discussion around \"{subject}\", here is a quick recap so we can move forward smoothly:\n- {context_detail}{schedule_line}\n\nLet me know if everything looks good on your end or if you want to adjust anything before the next step.\n\nBest regards,"
        )
    }
}

fn extract_proposal_drafts_from_sentence(
    sentence: &str,
    is_spanish: bool,
) -> Vec<ProposalDraftAction> {
    let folded = fold_to_ascii_lower(sentence);
    let triggers = [
        "presupuesto",
        "cotizacion",
        "propuesta",
        "quote",
        "proposal",
        "pricing",
        "budget",
    ];
    if !triggers.iter().any(|t| folded.contains(t)) {
        return Vec::new();
    }

    let tokens = tokenize_extractive(sentence);
    let mut client_parts: Vec<String> = Vec::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(tok.folded.as_str(), "para" | "for" | "to" | "a") {
            let mut cursor = idx + 1;
            if tokens
                .get(cursor)
                .is_some_and(|next| matches!(next.folded.as_str(), "la" | "el" | "los" | "the"))
            {
                cursor += 1;
            }
            while cursor < tokens.len() && client_parts.len() < 4 {
                let cand = &tokens[cursor];
                if matches!(
                    cand.folded.as_str(),
                    "por" | "con" | "sobre" | "y" | "and" | "ademas" | "el" | "para" | "before" | "antes"
                ) {
                    break;
                }
                client_parts.push(cand.trimmed.to_string());
                cursor += 1;
                if cand.stops_clause_after {
                    break;
                }
            }
            if !client_parts.is_empty() {
                break;
            }
        }
    }

    let client_name = if client_parts.is_empty() {
        if is_spanish {
            "Cliente".to_string()
        } else {
            "Client".to_string()
        }
    } else {
        client_parts.join(" ")
    };

    let is_budget = folded.contains("presupuesto") || folded.contains("cotizacion") || folded.contains("quote") || folded.contains("budget");
    let title = if is_spanish {
        if is_budget {
            format!("Presupuesto para {client_name}")
        } else {
            format!("Propuesta comercial — {client_name}")
        }
    } else if is_budget {
        format!("Commercial Quote — {client_name}")
    } else {
        format!("Commercial Proposal — {client_name}")
    };

    let scope_summary = ensure_sentence_period(sentence);
    let deliverables = vec![sentence.trim().to_string()];
    let next_step = Some(if is_spanish {
        "Confirmar alcance econ\u{00f3}mico y enviar documento final".to_string()
    } else {
        "Confirm pricing scope and deliver final proposal".to_string()
    });
    let markdown_body = format!(
        "# {title}\n\n## {}\n{scope_summary}\n\n## {}\n- {}\n\n## {}\n{}",
        if is_spanish { "Alcance" } else { "Scope" },
        if is_spanish { "Entregables" } else { "Deliverables" },
        deliverables.join("\n- "),
        if is_spanish { "Pr\u{00f3}ximo paso" } else { "Next Step" },
        next_step.as_deref().unwrap_or("")
    );

    vec![ProposalDraftAction {
        client_name,
        title,
        scope_summary,
        deliverables,
        pricing_notes: Some(if is_spanish {
            "Validar desglose de conceptos antes de emitir".to_string()
        } else {
            "Confirm line-item breakdown prior to sending".to_string()
        }),
        next_step,
        markdown_body,
    }]
}

fn extract_message_drafts_from_sentence(
    sentence: &str,
    is_spanish: bool,
) -> Vec<MessageDraftAction> {
    let folded = fold_to_ascii_lower(sentence);
    let channel = if folded.contains("whatsapp") {
        "whatsapp"
    } else if folded.contains("slack") {
        "slack"
    } else if folded.contains("teams") {
        "teams"
    } else {
        return Vec::new();
    };

    let tokens = tokenize_extractive(sentence);
    let mut recipient_parts: Vec<String> = Vec::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(tok.folded.as_str(), "a" | "para" | "to") {
            let candidate = tokens.get(idx + 1).map(|t| t.folded.as_str()).unwrap_or("");
            if !matches!(candidate, "la" | "el" | "whatsapp" | "slack" | "teams") {
                for cur in tokens.iter().skip(idx + 1).take(3) {
                    if matches!(cur.folded.as_str(), "por" | "en" | "on" | "sobre" | "con" | "que") {
                        break;
                    }
                    recipient_parts.push(cur.trimmed.to_string());
                    if cur.stops_clause_after {
                        break;
                    }
                }
                if !recipient_parts.is_empty() {
                    break;
                }
            }
        }
    }

    let recipient = if recipient_parts.is_empty() {
        if is_spanish { "Equipo".to_string() } else { "Team".to_string() }
    } else {
        recipient_parts.join(" ")
    };

    let message = if is_spanish {
        format!("Hola {recipient}, te comparto actualizaci\u{00f3}n r\u{00e1}pida: {}", ensure_sentence_period(sentence))
    } else {
        format!("Hi {recipient}, quick update: {}", ensure_sentence_period(sentence))
    };

    vec![MessageDraftAction {
        channel: channel.to_string(),
        recipient,
        message,
        context_reason: Some(if is_spanish {
            "Detectado mensaje directo en la nota".to_string()
        } else {
            "Direct chat update mentioned in note".to_string()
        }),
    }]
}

fn extract_reminder_tasks_from_sentence(
    sentence: &str,
    now: chrono::DateTime<Local>,
    is_spanish: bool,
) -> Vec<ReminderTaskAction> {
    let folded = fold_to_ascii_lower(sentence);
    let target = if folded.contains("linear") {
        "linear"
    } else if folded.contains("jira") || folded.contains("incidencia") || folded.contains("bug") {
        "jira"
    } else if folded.contains("notion") {
        "notion"
    } else if folded.contains("recordar")
        || folded.contains("recordatorio")
        || folded.contains("remind")
        || folded.contains("ticket")
        || folded.contains("presupuesto")
    {
        "apple_reminders"
    } else {
        return Vec::new();
    };

    let tokens = tokenize_extractive(sentence);
    let due_iso = resolve_date_from_tokens(&tokens, now.date_naive())
        .map(|d| format!("{}T09:00:00", d.format("%Y-%m-%d")));

    vec![ReminderTaskAction {
        title: sentence.trim().to_string(),
        due_iso,
        priority: if folded.contains("urgente") || folded.contains("hoy") || folded.contains("high") {
            ActionPriority::High
        } else {
            ActionPriority::Medium
        },
        target: target.to_string(),
        notes: Some(if is_spanish {
            "Acci\u{00f3}n generada autom\u{00e1}ticamente desde la sesi\u{00f3}n".to_string()
        } else {
            "Automatically extracted from session notes".to_string()
        }),
    }]
}

fn push_unique_proposal_draft(dest: &mut Vec<ProposalDraftAction>, candidate: ProposalDraftAction) {
    let key = fold_to_ascii_lower(&candidate.title);
    if !dest.iter().any(|p| fold_to_ascii_lower(&p.title) == key) {
        dest.push(candidate);
    }
}

fn push_unique_message_draft(dest: &mut Vec<MessageDraftAction>, candidate: MessageDraftAction) {
    let key = (
        fold_to_ascii_lower(&candidate.channel),
        fold_to_ascii_lower(&candidate.recipient),
    );
    if !dest.iter().any(|m| {
        (fold_to_ascii_lower(&m.channel), fold_to_ascii_lower(&m.recipient)) == key
    }) {
        dest.push(candidate);
    }
}

fn push_unique_reminder_task(dest: &mut Vec<ReminderTaskAction>, candidate: ReminderTaskAction) {
    let key = (
        fold_to_ascii_lower(&candidate.target),
        fold_to_ascii_lower(&candidate.title),
    );
    if !dest.iter().any(|r| {
        (fold_to_ascii_lower(&r.target), fold_to_ascii_lower(&r.title)) == key
    }) {
        dest.push(candidate);
    }
}

fn fold_to_ascii_lower(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            '\u{00E0}'..='\u{00E5}' | '\u{00C0}'..='\u{00C5}' => 'a',
            '\u{00E8}'..='\u{00EB}' | '\u{00C8}'..='\u{00CB}' => 'e',
            '\u{00EC}'..='\u{00EF}' | '\u{00CC}'..='\u{00CF}' => 'i',
            '\u{00F2}'..='\u{00F6}' | '\u{00D2}'..='\u{00D6}' => 'o',
            '\u{00F9}'..='\u{00FC}' | '\u{00D9}'..='\u{00DC}' => 'u',
            '\u{00F1}' | '\u{00D1}' => 'n',
            '\u{00E7}' | '\u{00C7}' => 'c',
            other => other,
        };
        out.push(mapped.to_ascii_lowercase());
    }
    out
}

fn classify_extractive_sentence(
    cleaned: &str,
    is_checkbox: bool,
    highlights: &mut Vec<String>,
    decisions: &mut Vec<String>,
    action_items: &mut Vec<ActionItem>,
    open_questions: &mut Vec<String>,
) {
    let lower = fold_to_ascii_lower(cleaned);
    if cleaned.ends_with('?') {
        if open_questions.len() < 8 {
            open_questions.push(cleaned.to_string());
        }
    } else if is_checkbox
        || lower.contains("todo")
        || lower.contains("action")
        || lower.contains("accion")
        || lower.contains("tarea")
        || lower.contains("pendiente")
        || lower.contains("follow up")
        || lower.contains("siguiente paso")
        || lower.contains("send ")
        || lower.contains("enviar ")
        || lower.contains("prepare ")
        || lower.contains("preparar ")
        || lower.contains("schedule ")
        || lower.contains("agendar ")
        || lower.contains("revisar ")
        || lower.contains("recordar ")
        || lower.contains("llamar ")
    {
        if action_items.len() < 10 {
            action_items.push(ActionItem {
                task: cleaned.to_string(),
                owner: ActionOwner::Me,
                due_hint: Some("This week".to_string()),
                priority: ActionPriority::High,
            });
        }
    } else if lower.contains("decid")
        || lower.contains("agreed")
        || lower.contains("approved")
        || lower.contains("acord")
        || lower.contains("aprobad")
        || lower.contains("decision")
    {
        if decisions.len() < 8 {
            decisions.push(cleaned.to_string());
        }
    } else {
        highlights.push(cleaned.to_string());
    }
}

pub fn create_solo_note_sync(
    repo: &MeetingRepository,
    app_handle: Option<&AppHandle>,
    title: Option<String>,
) -> HelpyResult<MeetingDetail> {
    let settings = load_settings_from_repo(repo)?;
    let default_title = match settings.ui_language {
        UiLanguage::Es => "Nota personal",
        UiLanguage::En => "Solo Note",
    };
    let clean_title = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_title);
    let note_id = format!("note-{}", Uuid::new_v4());
    let now = Utc::now().timestamp();
    let meeting = repo.create_meeting(&note_id, Some(clean_title), now)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &meeting);
    load_meeting_detail(repo, &note_id)
}

pub fn start_note_dictation_sync_with_runtime(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    use_fixture_audio: bool,
    runtime_ctx: Option<(&Path, Option<&Path>)>,
) -> HelpyResult<MeetingDetail> {
    {
        let guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        if let Some(existing) = guard.as_ref() {
            return Err(HelpyError::Validation(format!(
                "session '{}' is already recording",
                existing.meeting_id
            )));
        }
    }

    let prior = repo.get_meeting(meeting_id)?;
    let restore_status = if prior.insights_json.is_some() {
        MeetingStatus::ReadyForReview
    } else {
        MeetingStatus::Idle
    };
    let baseline_segment_id = repo
        .list_transcript_segments(meeting_id)?
        .iter()
        .map(|s| s.id)
        .max()
        .unwrap_or(0);

    let settings = load_settings_from_repo(repo)?;
    let _recording_meeting = repo.begin_note_dictation(meeting_id)?;

    let vad_path = settings
        .vad_model_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists());
    let (vad_me, vad_others, chunker_config) = if use_fixture_audio {
        (
            Box::new(SileroOnnxVad::load_or_fallback(vad_path.as_deref())?),
            Box::new(SileroOnnxVad::load_or_fallback(vad_path.as_deref())?),
            SpeechChunkerConfig::default(),
        )
    } else {
        (
            Box::new(SileroOnnxVad::load_or_live_fallback(vad_path.as_deref())?),
            Box::new(SileroOnnxVad::load_or_live_fallback(vad_path.as_deref())?),
            SpeechChunkerConfig::live_dictation(),
        )
    };

    let (runtime_root_opt, resource_dir_opt) = match runtime_ctx {
        Some((db_path, res_dir)) => {
            let base_dir = resolve_runtime_base_dir(db_path);
            let (rt_root, _) = LocalRuntimeManager::resolve_runtime_root(base_dir);
            (Some(rt_root), res_dir)
        }
        None => (None, None),
    };

    let stt = match build_stt_engine_with_runtime(
        &settings,
        secrets,
        resource_dir_opt,
        runtime_root_opt.as_deref(),
    ) {
        Ok(engine) => engine,
        Err(err) => {
            let _ = repo.finish_note_dictation(meeting_id, restore_status);
            return Err(err);
        }
    };
    let capturer = match build_mic_only_audio_capturer(use_fixture_audio) {
        Ok(cap) => cap,
        Err(err) => {
            let _ = repo.finish_note_dictation(meeting_id, restore_status);
            return Err(err);
        }
    };

    let mut pipeline = AudioInferencePipeline::new(
        repo.clone(),
        meeting_id,
        capturer,
        vad_me,
        vad_others,
        stt,
        chunker_config,
    );

    if let Err(err) = pipeline.start() {
        let _ = repo.finish_note_dictation(meeting_id, restore_status);
        if let Ok(restored) = repo.get_meeting(meeting_id) {
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &restored);
        }
        return Err(err);
    }

    let active_note = repo.get_meeting(meeting_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &active_note);

    let pipeline_arc = Arc::new(Mutex::new(Some(pipeline)));
    let monitor_stop = Arc::new(AtomicBool::new(false));
    let last_merged_segment_id = Arc::new(Mutex::new(None));
    let monitor_thread = spawn_recording_monitor(
        repo.clone(),
        meeting_id.to_string(),
        Arc::clone(&pipeline_arc),
        Arc::clone(&monitor_stop),
        app_handle.cloned(),
        baseline_segment_id,
        true,
        Arc::clone(&last_merged_segment_id),
    );

    {
        let mut guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        *guard = Some(ActiveRecordingHandle {
            meeting_id: meeting_id.to_string(),
            pipeline: pipeline_arc,
            monitor_stop,
            monitor_thread,
            baseline_segment_id: Some(baseline_segment_id),
            last_merged_segment_id,
        });
    }

    load_meeting_detail(repo, meeting_id)
}

pub fn stop_note_dictation_sync(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    app_handle: Option<&AppHandle>,
    meeting_id: Option<String>,
) -> HelpyResult<MeetingDetail> {
    let handle_opt = {
        let mut guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        guard.take()
    };

    let Some(mut handle) = handle_opt else {
        return Err(HelpyError::Validation(
            "no active dictation session to stop".to_string(),
        ));
    };

    if let Some(ref requested_id) = meeting_id {
        if requested_id != &handle.meeting_id {
            let mut guard = active_recording
                .lock()
                .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
            *guard = Some(handle);
            return Err(HelpyError::Validation(format!(
                "requested note '{requested_id}' does not match active dictation"
            )));
        }
    }

    let target_id = handle.meeting_id.clone();
    let baseline_id = handle.baseline_segment_id.unwrap_or(0);
    handle.monitor_stop.store(true, Ordering::Release);
    if let Some(thread_handle) = handle.monitor_thread.take() {
        let _ = thread_handle.join();
    }
    let already_merged_id = handle
        .last_merged_segment_id
        .lock()
        .ok()
        .and_then(|g| *g)
        .unwrap_or(0);
    let merge_after_id = baseline_id.max(already_merged_id);

    let existing_segments = repo.list_transcript_segments(&target_id)?;
    let last_seen_id = existing_segments.iter().map(|s| s.id).max().unwrap_or(0);

    let mut pipeline = {
        let mut p_guard = handle
            .pipeline
            .lock()
            .map_err(|_| HelpyError::Inference("pipeline lock poisoned".to_string()))?;
        p_guard.take().ok_or_else(|| {
            HelpyError::Inference("active pipeline already consumed".to_string())
        })?
    };

    let stop_result = pipeline.stop();
    drop(pipeline);

    let all_segments = repo.list_transcript_segments(&target_id)?;
    for seg in all_segments.iter().filter(|s| s.id > last_seen_id) {
        emit_event(app_handle, EVENT_TRANSCRIPT_SEGMENT, seg);
    }

    if let Err(err) = stop_result {
        if let Ok(failed) = repo.get_meeting(&target_id) {
            emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &failed);
        }
        return Err(err);
    }

    let current = repo.get_meeting(&target_id)?;
    let dictated_chunks: Vec<String> = all_segments
        .iter()
        .filter(|s| s.id > merge_after_id)
        .map(|s| s.text.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if !dictated_chunks.is_empty() {
        let addition = dictated_chunks.join(" ");
        let merged = append_dictated_text_into_notes(&current.manual_notes, &addition);
        let _ = repo.update_manual_notes(&target_id, &merged);
    }

    let restore_status = if current.insights_json.is_some() {
        MeetingStatus::ReadyForReview
    } else {
        MeetingStatus::Idle
    };
    let finished = repo.finish_note_dictation(&target_id, restore_status)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &finished);
    load_meeting_detail(repo, &target_id)
}

pub fn generate_note_insights_sync_with_runtime(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    managed_llm_ctx: Option<(&Arc<ManagedLlamaServer>, &Path, Option<&Path>)>,
) -> HelpyResult<MeetingDetail> {
    let meeting = repo.get_meeting(meeting_id)?;
    let segments = repo.list_transcript_segments(meeting_id)?;
    if meeting.manual_notes.trim().is_empty() && segments.is_empty() {
        return Err(HelpyError::Validation(
            "Write some notes or record speech first before generating AI insights.".to_string(),
        ));
    }

    match meeting.status {
        MeetingStatus::Recording => {
            return Err(HelpyError::Validation(
                "Stop the active recording before running AI insights.".to_string(),
            ));
        }
        MeetingStatus::Idle => {
            repo.transition_meeting_status(meeting_id, MeetingStatus::Recording)?;
            repo.transition_meeting_status(meeting_id, MeetingStatus::FinalizingTranscript)?;
            if !meeting_id.starts_with("note-") {
                let now = Utc::now().timestamp();
                let _ = repo.update_meeting_timestamps(meeting_id, meeting.started_at, Some(now));
            }
            run_post_stop_insights_and_auto_dispatch_with_runtime(
                repo,
                secrets,
                app_handle,
                meeting_id,
                false,
                managed_llm_ctx,
            )?;
            return load_meeting_detail(repo, meeting_id);
        }
        MeetingStatus::Failed => {
            return retry_meeting_sync_with_runtime(
                repo,
                secrets,
                app_handle,
                meeting_id,
                managed_llm_ctx,
            );
        }
        MeetingStatus::FinalizingTranscript | MeetingStatus::GeneratingInsights => {
            run_post_stop_insights_and_auto_dispatch_with_runtime(
                repo,
                secrets,
                app_handle,
                meeting_id,
                false,
                managed_llm_ctx,
            )?;
            return load_meeting_detail(repo, meeting_id);
        }
        MeetingStatus::ReadyForReview | MeetingStatus::Dispatching | MeetingStatus::Completed => {
            // Re-run insights on an already processed solo note or meeting.
        }
    }

    let settings = load_settings_from_repo(repo)?;
    let llm_config = managed_llm_ctx
        .and_then(|(managed, db_path, res_dir)| {
            resolve_and_start_managed_local_llm_with_secrets(
                repo,
                db_path,
                res_dir,
                managed,
                Some(secrets),
            )
        })
        .unwrap_or_else(|| build_llm_config(&settings));

    let client = OpenAiCompatibleLlmClient::new(llm_config.clone(), Arc::clone(secrets));
    let engine = InsightsEngine::new(llm_config);
    let ui_lang = match settings.ui_language {
        UiLanguage::Es => "es",
        UiLanguage::En => "en",
    };
    let known_contacts = repo.list_known_contact_names(25).unwrap_or_default();

    let scratch_db = Database::open_in_memory()?;
    let scratch_repo = scratch_db.repository();
    scratch_repo.create_meeting(
        &meeting.id,
        meeting.title.as_deref(),
        meeting.started_at,
    )?;
    if !meeting.manual_notes.is_empty() {
        scratch_repo.update_manual_notes(&meeting.id, &meeting.manual_notes)?;
    }
    for seg in &segments {
        scratch_repo.append_transcript_segment(
            &meeting.id,
            seg.speaker,
            seg.start_ms,
            seg.end_ms,
            &seg.text,
        )?;
    }
    scratch_repo.transition_meeting_status(&meeting.id, MeetingStatus::Recording)?;
    scratch_repo.transition_meeting_status(&meeting.id, MeetingStatus::FinalizingTranscript)?;

    let mut generated = match engine.generate_for_meeting_with_context(
        &scratch_repo,
        &meeting.id,
        &client,
        false,
        ui_lang,
        &known_contacts,
    ) {
        Ok(insights) => insights,
        Err(err) => {
            if settings.execution_mode != ExecutionMode::Cloud {
                build_local_extractive_insights(&meeting, &segments, settings.ui_language)
            } else {
                return Err(err);
            }
        }
    };

    enrich_insights_with_contacts(&mut generated, repo);

    let insights_json = serde_json::to_string(&generated)
        .map_err(|e| HelpyError::Llm(format!("failed to serialize insights JSON: {e}")))?;
    repo.set_insights_json(meeting_id, &insights_json)?;
    if let Some(title) = meeting.title.as_deref() {
        let lower = title.trim().to_ascii_lowercase();
        if lower.is_empty()
            || lower == "solo note"
            || lower == "nota personal"
            || lower == "untitled"
            || lower == "untitled meeting"
        {
            let _ = repo.update_meeting_title(meeting_id, Some(&generated.title));
        }
    } else {
        let _ = repo.update_meeting_title(meeting_id, Some(&generated.title));
    }
    repo.sync_meeting_fts(meeting_id)?;
    let updated_meeting = repo.get_meeting(meeting_id)?;
    emit_event(app_handle, EVENT_MEETING_STATE_CHANGED, &updated_meeting);
    load_meeting_detail(repo, meeting_id)
}

pub fn factory_reset_workspace_sync(
    repo: &MeetingRepository,
    db_path: &Path,
    secrets: &Arc<dyn SecretStore>,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
) -> HelpyResult<AppSnapshot> {
    if let Ok(mut guard) = active_recording.lock() {
        if let Some(mut handle) = guard.take() {
            handle.monitor_stop.store(true, Ordering::Release);
            if let Some(thread_handle) = handle.monitor_thread.take() {
                let _ = thread_handle.join();
            }
            if let Ok(mut p_guard) = handle.pipeline.lock() {
                drop(p_guard.take());
            }
        }
    }

    let known_secret_keys = [
        "openrouter_api_key",
        "groq_api_key",
        "openai_api_key",
        "byok_api_key",
        "telegram_bot_token",
        "slack_webhook_url",
        "teams_webhook_url",
        "smtp_app_password",
        "webhook_signing_secret",
        "helpy_sync_token",
        "helpy_auth_token",
        "helpy_auth_session_token",
        "helpy_license_key",
    ];
    for key in known_secret_keys {
        let _ = secrets.delete_secret(key);
    }

    repo.reset_all_data()?;

    let base_dir = resolve_runtime_base_dir(db_path);
    let runtime_dir = base_dir.join("runtime");
    if runtime_dir.exists() {
        let _ = std::fs::remove_dir_all(&runtime_dir);
    }

    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with("helpy-") && !name.starts_with("helpy-cloud-stt-") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    build_app_snapshot_sync(repo, active_recording)
}

#[allow(clippy::too_many_arguments)]
pub fn execute_action_card_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    meeting_id: &str,
    target: &str,
    title: &str,
    body: &str,
    priority: Option<&str>,
    open_in_browser: bool,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let clean_target = target.trim().to_ascii_lowercase();
    let clean_title = if title.trim().is_empty() {
        "Helpy Action Item"
    } else {
        title.trim()
    };
    let clean_body = body.trim();
    let _ = priority;

    let rendered = if clean_body.is_empty() {
        clean_title.to_string()
    } else {
        format!("{clean_title}\n\n{clean_body}")
    };

    let preferred_connector_types: &[&str] = match clean_target.as_str() {
        "linear" => &["linear"],
        "jira" => &["jira"],
        "telegram" => &["telegram"],
        "slack" | "slack_webhook" => &["slack_webhook"],
        "teams" | "teams_webhook" => &["teams_webhook"],
        "markdown" => &["markdown"],
        "whatsapp" => &["whatsapp"],
        "gmail" => &["smtp", "gmail_oauth"],
        "outlook" => &["smtp", "graph_oauth"],
        _ => &[],
    };

    if !preferred_connector_types.is_empty() {
        if let Ok(connectors) = repo.list_connectors() {
            if let Some(conn) = connectors.into_iter().find(|c| {
                c.enabled
                    && preferred_connector_types
                        .iter()
                        .any(|t| *t == c.connector_type.as_str())
            }) {
                if let Ok(payload) = build_export_payload_for_meeting(
                    repo,
                    meeting_id,
                    Some(rendered.clone()),
                    false,
                    true,
                ) {
                    if let Ok(receipt) =
                        DispatchManager::new(repo.clone(), Arc::clone(secrets))
                            .dispatch(&conn, &payload)
                    {
                        return Ok(ActionCardExecutionReceipt {
                            target: clean_target,
                            mode: "connector".to_string(),
                            summary: receipt.summary,
                            launch_url: receipt.artifacts.into_iter().next(),
                            clipboard_text: rendered,
                            external_id: receipt.external_id,
                        });
                    }
                }
            }
        }
    }

    let enc_title = urlencoding::encode(clean_title);
    let enc_body = urlencoding::encode(clean_body);
    let extracted_to = extract_to_email_from_action_body(clean_body);
    let to_param = extracted_to
        .as_deref()
        .map(|addr| format!("&to={}", urlencoding::encode(addr)))
        .unwrap_or_default();
    let whatsapp_raw = format!("{clean_title}\n{clean_body}");
    let whatsapp_msg = urlencoding::encode(&whatsapp_raw);

    let (launch_url, summary) = match clean_target.as_str() {
        "gmail" => (
            Some(format!(
                "https://mail.google.com/mail/?view=cm&fs=1{to_param}&su={enc_title}&body={enc_body}"
            )),
            "Opened pre-filled Gmail compose draft.".to_string(),
        ),
        "outlook" => (
            Some(format!(
                "https://outlook.office.com/mail/deeplink/compose?subject={enc_title}&body={enc_body}{to_param}"
            )),
            "Opened pre-filled Outlook Web compose draft.".to_string(),
        ),
        "whatsapp" => (
            Some(format!("https://wa.me/?text={whatsapp_msg}")),
            "Prepared 1-click WhatsApp share draft.".to_string(),
        ),
        "linear" => (
            Some(format!(
                "https://linear.new?title={enc_title}&description={enc_body}"
            )),
            "Opened Linear 1-click issue composer (add Linear API key in Settings for silent API creation).".to_string(),
        ),
        "jira" => (
            None,
            "Prepared Jira ticket text ready to paste (connect Jira in Settings for 1-click ticket creation).".to_string(),
        ),
        "slack" | "slack_webhook" => (
            None,
            "Prepared Slack message ready to copy (connect your Slack webhook in Settings for 1-click channel posting).".to_string(),
        ),
        "teams" | "teams_webhook" => (
            None,
            "Prepared Teams message ready to copy (connect your Teams webhook in Settings for 1-click channel posting).".to_string(),
        ),
        _ => {
            return Err(HelpyError::Validation(format!(
                "unsupported action card target '{clean_target}'"
            )));
        }
    };

    if open_in_browser {
        if let Some(ref url) = launch_url {
            if is_safe_open_target(url) {
                open_with_system_handler(url);
            }
        }
    }

    if !meeting_id.trim().is_empty() {
        let _ = record_smart_followup_timestamp(repo, meeting_id.trim(), Utc::now().timestamp());
    }

    Ok(ActionCardExecutionReceipt {
        target: clean_target,
        mode: if launch_url.is_some() {
            "deeplink".to_string()
        } else {
            "clipboard".to_string()
        },
        summary,
        launch_url,
        clipboard_text: rendered,
        external_id: None,
    })
}

/// Validates and persists a contact into SQLite `contacts` with `"helpy_directory"` source.
pub fn save_contact_sync(
    repo: &MeetingRepository,
    display_name: &str,
    email: &str,
    organization: Option<&str>,
) -> HelpyResult<ResolvedContact> {
    let clean_email = email.trim().to_ascii_lowercase();
    if clean_email.is_empty() || !clean_email.contains('@') {
        return Err(HelpyError::Validation(
            "contact email must be a non-empty address containing '@'".to_string(),
        ));
    }
    let clean_name = {
        let trimmed = display_name.trim();
        if trimmed.is_empty() {
            clean_email.clone()
        } else {
            trimmed.to_string()
        }
    };
    let clean_org = organization
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    repo.upsert_contact(
        &clean_name,
        &clean_email,
        clean_org.as_deref(),
        "helpy_directory",
    )?;

    Ok(ResolvedContact {
        display_name: clean_name,
        email: clean_email,
        organization: clean_org,
        source: "helpy_directory".to_string(),
    })
}

/// Executes an `EmailActionRequest` across Apple Mail (`.eml`), Gmail, Outlook, SMTP, or Copy.
pub fn execute_email_action_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    db_path: &Path,
    request: EmailActionRequest,
    open_externally: bool,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let clean_target = request.target.trim().to_ascii_lowercase();
    let to_name = request.to_name.trim();
    let to_email = request.to_email.trim();
    let subject = if request.subject.trim().is_empty() {
        "Follow-up"
    } else {
        request.subject.trim()
    };
    let body = request.body.trim();

    if to_email.contains('@') && !to_name.is_empty() {
        let _ = repo.upsert_contact(to_name, to_email, None, "helpy_directory");
    }

    let clipboard_text = format!("To: {to_email}\nSubject: {subject}\n\n{body}");
    let exports_dir = resolve_runtime_base_dir(db_path).join("exports");

    if let Some(mid) = request.meeting_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if clean_target != "copy" {
            let _ = record_smart_followup_timestamp(repo, mid, Utc::now().timestamp());
        }
    }

    match clean_target.as_str() {
        "apple_mail" => {
            let eml_path =
                write_unsent_eml_draft(&exports_dir, None, to_name, to_email, subject, body)?;
            let eml_str = eml_path.to_string_lossy().to_string();
            let to_vec = if to_email.is_empty() {
                Vec::new()
            } else {
                vec![to_email.to_string()]
            };
            let mailto = build_mailto_uri(&to_vec, &[], subject, body);

            if open_externally {
                if !open_with_system_handler(&eml_str) {
                    let _ = open_with_system_handler(&mailto);
                }
            }

            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "eml_draft".to_string(),
                summary: format!("Opened email draft in Apple Mail ({eml_str})."),
                launch_url: Some(eml_str.clone()),
                clipboard_text,
                external_id: Some(eml_str),
            })
        }
        "gmail" => {
            let to_param = if to_email.is_empty() {
                String::new()
            } else {
                format!("&to={}", urlencoding::encode(to_email))
            };
            let url = format!(
                "https://mail.google.com/mail/?view=cm&fs=1{to_param}&su={}&body={}",
                urlencoding::encode(subject),
                urlencoding::encode(body)
            );
            if open_externally {
                let _ = open_with_system_handler(&url);
            }
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "deeplink".to_string(),
                summary: "Opened pre-filled Gmail compose draft.".to_string(),
                launch_url: Some(url),
                clipboard_text,
                external_id: None,
            })
        }
        "outlook" => {
            let to_param = if to_email.is_empty() {
                String::new()
            } else {
                format!("to={}&", urlencoding::encode(to_email))
            };
            let url = format!(
                "https://outlook.office.com/mail/deeplink/compose?{to_param}subject={}&body={}",
                urlencoding::encode(subject),
                urlencoding::encode(body)
            );
            if open_externally {
                let _ = open_with_system_handler(&url);
            }
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "deeplink".to_string(),
                summary: "Opened pre-filled Outlook Web compose draft.".to_string(),
                launch_url: Some(url),
                clipboard_text,
                external_id: None,
            })
        }
        "smtp" => {
            if to_email.is_empty() || !to_email.contains('@') {
                return Err(HelpyError::Validation(
                    "a valid recipient email address is required for direct SMTP delivery"
                        .to_string(),
                ));
            }
            let connectors = repo.list_connectors()?;
            let smtp_conn = connectors
                .into_iter()
                .find(|c| c.enabled && c.connector_type == "smtp")
                .ok_or_else(|| {
                    HelpyError::Validation(
                        "SMTP connector is not configured or enabled; add SMTP in Settings or open in Apple Mail / Gmail"
                            .to_string(),
                    )
                })?;
            let smtp_cfg: SmtpConfig =
                serde_json::from_str(&smtp_conn.config_json).map_err(|e| {
                    HelpyError::Validation(format!("invalid SMTP connector config: {e}"))
                })?;
            let connector =
                EmailConnector::smtp(smtp_conn.id.clone(), smtp_cfg, Arc::clone(secrets));
            let summary = connector.send_with_recipient_override(to_email, subject, body)?;
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "smtp".to_string(),
                summary,
                launch_url: None,
                clipboard_text,
                external_id: Some(smtp_conn.id),
            })
        }
        "copy" => Ok(ActionCardExecutionReceipt {
            target: clean_target,
            mode: "copied".to_string(),
            summary: "Copied email draft to clipboard.".to_string(),
            launch_url: None,
            clipboard_text,
            external_id: None,
        }),
        _ => Err(HelpyError::Validation(format!(
            "unsupported email action target '{clean_target}'"
        ))),
    }
}

/// Executes a `CalendarActionRequest` across Apple Calendar, Google Calendar, Outlook Calendar, or `.ics`.
pub fn execute_calendar_action_sync(
    _repo: &MeetingRepository,
    db_path: &Path,
    request: CalendarActionRequest,
    open_externally: bool,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let clean_target = request.target.trim().to_ascii_lowercase();
    let title = request.title.trim();
    if title.is_empty() {
        return Err(HelpyError::Validation(
            "calendar event title cannot be empty".to_string(),
        ));
    }
    if request.start_iso.trim().is_empty() {
        return Err(HelpyError::Validation(
            "calendar event start_iso cannot be empty".to_string(),
        ));
    }

    let event = CalendarEventAction {
        title: title.to_string(),
        start_iso: request.start_iso.trim().to_string(),
        end_iso: request.end_iso.trim().to_string(),
        duration_minutes: request.duration_minutes.unwrap_or(30).max(1),
        attendees: request.attendees.unwrap_or_default(),
        attendee_emails: request.attendee_emails.unwrap_or_default(),
        location: request
            .location
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        notes: request
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
    };
    let exports_dir = resolve_runtime_base_dir(db_path).join("exports");

    match clean_target.as_str() {
        "apple_calendar" => {
            if open_externally {
                if let Ok(event_id) = create_apple_calendar_event(&event) {
                    return Ok(ActionCardExecutionReceipt {
                        target: clean_target,
                        mode: "sent".to_string(),
                        summary: "Added directly to Apple Calendar".to_string(),
                        launch_url: None,
                        clipboard_text: format!("{} ({})", event.title, event.start_iso),
                        external_id: Some(event_id),
                    });
                }
            }
            let ics_path = write_ics_file(&exports_dir, &event)?;
            let path_str = ics_path.to_string_lossy().to_string();
            if open_externally {
                let _ = open_with_system_handler(&path_str);
            }
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "ics_open".to_string(),
                summary: format!("Opened calendar invite in Apple Calendar ({path_str})."),
                launch_url: Some(path_str.clone()),
                clipboard_text: path_str.clone(),
                external_id: Some(path_str),
            })
        }
        "google_calendar" => {
            let url = build_google_calendar_url(&event);
            if open_externally {
                let _ = open_with_system_handler(&url);
            }
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "deeplink".to_string(),
                summary: "Opened Google Calendar event composer.".to_string(),
                launch_url: Some(url),
                clipboard_text: format!("{} ({})", event.title, event.start_iso),
                external_id: None,
            })
        }
        "outlook_calendar" => {
            let url = build_outlook_calendar_url(&event);
            if open_externally {
                let _ = open_with_system_handler(&url);
            }
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "deeplink".to_string(),
                summary: "Opened Outlook Calendar event composer.".to_string(),
                launch_url: Some(url),
                clipboard_text: format!("{} ({})", event.title, event.start_iso),
                external_id: None,
            })
        }
        "ics" => {
            let ics_path = write_ics_file(&exports_dir, &event)?;
            let path_str = ics_path.to_string_lossy().to_string();
            if open_externally {
                #[cfg(target_os = "macos")]
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg("-R")
                    .arg(&path_str)
                    .spawn();
            }
            Ok(ActionCardExecutionReceipt {
                target: clean_target,
                mode: "ics".to_string(),
                summary: format!("Saved calendar invite to {path_str}"),
                launch_url: Some(path_str.clone()),
                clipboard_text: path_str.clone(),
                external_id: Some(path_str),
            })
        }
        _ => Err(HelpyError::Validation(format!(
            "unsupported calendar action target '{clean_target}'"
        ))),
    }
}

/// Executes a reminder or task action card: Apple Reminders (macOS explicit user trigger),
/// Linear, Jira, or Notion task preparation.
pub fn execute_reminder_action_sync(
    repo: &MeetingRepository,
    secrets: &Arc<dyn SecretStore>,
    request: ReminderActionRequest,
    open_externally: bool,
) -> HelpyResult<ActionCardExecutionReceipt> {
    let clean_target = request.target.trim().to_ascii_lowercase();
    let clean_title = request.title.trim();
    if clean_title.is_empty() {
        return Err(HelpyError::Validation(
            "reminder task title cannot be empty".to_string(),
        ));
    }
    let clean_notes = request.notes.as_deref().unwrap_or("").trim();
    let due_part = request
        .due_iso
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match clean_target.as_str() {
        "linear" | "jira" => {
            let meeting_id = request.meeting_id.as_deref().unwrap_or("note-reminder");
            let body = if let Some(due) = due_part {
                if clean_notes.is_empty() {
                    format!("Due: {due}")
                } else {
                    format!("{clean_notes}\n\nDue: {due}")
                }
            } else {
                clean_notes.to_string()
            };
            execute_action_card_sync(
                repo,
                secrets,
                meeting_id,
                &clean_target,
                clean_title,
                &body,
                request.priority.as_deref(),
                open_externally,
            )
        }
        "notion" => {
            let mut md = format!("- [ ] {clean_title}");
            if let Some(due) = due_part {
                md.push_str(&format!(" (Due: {due})"));
            }
            if !clean_notes.is_empty() {
                md.push_str(&format!("\n  {clean_notes}"));
            }
            Ok(ActionCardExecutionReceipt {
                target: "notion".to_string(),
                mode: "clipboard".to_string(),
                summary: "Copied formatted Notion task block to clipboard.".to_string(),
                launch_url: Some("https://www.notion.so".to_string()),
                clipboard_text: md,
                external_id: None,
            })
        }
        "apple_reminders" => {
            let clipboard_text = if clean_notes.is_empty() {
                clean_title.to_string()
            } else {
                format!("{clean_title} — {clean_notes}")
            };

            #[cfg(target_os = "macos")]
            if open_externally {
                let escaped_name = clean_title.replace('\\', "\\\\").replace('"', "\\\"");
                let escaped_body = clean_notes.replace('\\', "\\\\").replace('"', "\\\"");
                let script = format!(
                    "tell application \"Reminders\"\n\
                     make new reminder with properties {{name:\"{escaped_name}\", body:\"{escaped_body}\"}}\n\
                     end tell"
                );
                if let Ok(output) = std::process::Command::new("/usr/bin/osascript")
                    .arg("-e")
                    .arg(&script)
                    .output()
                {
                    if output.status.success() {
                        return Ok(ActionCardExecutionReceipt {
                            target: "apple_reminders".to_string(),
                            mode: "apple_reminders".to_string(),
                            summary: format!("Created Apple Reminder: {clean_title}"),
                            launch_url: None,
                            clipboard_text,
                            external_id: None,
                        });
                    }
                }
            }

            Ok(ActionCardExecutionReceipt {
                target: "apple_reminders".to_string(),
                mode: "clipboard".to_string(),
                summary: "Reminder text ready to paste into Apple Reminders.".to_string(),
                launch_url: None,
                clipboard_text,
                external_id: None,
            })
        }
        _ => Err(HelpyError::Validation(format!(
            "unsupported reminder target '{clean_target}'"
        ))),
    }
}

fn extract_to_email_from_action_body(body: &str) -> Option<String> {
    for line in body.lines().take(4) {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("to:")
            .or_else(|| lower.strip_prefix("para:"))
            .map(|_| trimmed.split_once(':').map(|(_, rhs)| rhs.trim()).unwrap_or(""));
        if let Some(candidate) = rest {
            if candidate.contains('@') && !candidate.contains(char::is_whitespace) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn is_safe_open_target(target: &str) -> bool {
    let trimmed = target.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("mailto:") {
        return true;
    }
    let path = Path::new(trimmed);
    let valid_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("eml") || e.eq_ignore_ascii_case("ics"));
    let inside_exports = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "exports");
    valid_ext && inside_exports && path.is_file()
}

fn open_with_system_handler(target: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        if !is_safe_open_target(target) {
            return false;
        }
        return std::process::Command::new("/usr/bin/open")
            .arg(target)
            .spawn()
            .is_ok();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = target;
        false
    }
}

#[allow(dead_code)]
trait PriorityLabelExt {
    fn priority_as_label(&self) -> &'static str;
}

impl PriorityLabelExt for ActionItem {
    fn priority_as_label(&self) -> &'static str {
        match self.priority {
            ActionPriority::High => "high",
            ActionPriority::Medium => "medium",
            ActionPriority::Low => "low",
        }
    }
}

fn sanitize_fts_query(raw: &str) -> String {
    raw.split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|tok| tok.len() >= 2)
        .take(6)
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn is_llm_endpoint_reachable_fast(base_url: &str) -> bool {
    let trimmed = base_url.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(&trimmed);
    let host_port = without_scheme.split('/').next().unwrap_or("");
    if host_port.starts_with("127.0.0.1:") || host_port.starts_with("localhost:") {
        let addr_candidate = host_port.replacen("localhost:", "127.0.0.1:", 1);
        if let Ok(sock) = addr_candidate.parse::<std::net::SocketAddr>() {
            return std::net::TcpStream::connect_timeout(&sock, Duration::from_millis(120)).is_ok();
        }
    }
    false
}

/// Core implementation for the interactive `ask_helpy_companion` command.
/// Grounded in SQLite FTS5 meetings, Manual Notes, action items, and hardware runtime status,
/// cleanly falling back to offline synthesis when no LLM server is reachable.
pub fn ask_helpy_companion_core(
    repo: &MeetingRepository,
    db_path: &Path,
    secrets: &Arc<dyn SecretStore>,
    question: &str,
    meeting_id: Option<&str>,
) -> HelpyResult<CompanionReply> {
    ask_helpy_companion_with_runtime(repo, db_path, None, None, secrets, question, meeting_id)
}

/// Core implementation for the interactive `ask_helpy_companion` command.
/// Grounded in SQLite FTS5 meetings, Manual Notes, action items, and hardware runtime status,
/// using the bundled managed `llama-server` when available and falling back to offline synthesis.
pub fn ask_helpy_companion_with_runtime(
    repo: &MeetingRepository,
    db_path: &Path,
    resource_dir: Option<&Path>,
    managed_llm: Option<&Arc<ManagedLlamaServer>>,
    secrets: &Arc<dyn SecretStore>,
    question: &str,
    meeting_id: Option<&str>,
) -> HelpyResult<CompanionReply> {
    let q = question.trim();
    if q.is_empty() {
        return Err(HelpyError::Validation(
            "Companion question cannot be empty".to_string(),
        ));
    }

    let settings = load_settings_from_repo(repo)?;
    let all_meetings = repo.list_meetings().unwrap_or_default();
    let runtime_status = LocalRuntimeManager::status_with_runtime(
        resolve_runtime_base_dir(db_path),
        resource_dir,
        Some(&settings.local_runtime_pack),
        settings.low_impact_mode,
        managed_llm.map(|m| m.is_healthy()).unwrap_or(false),
    );

    let mut cited_meeting_ids: Vec<String> = Vec::new();
    let mut focus_meeting: Option<Meeting> = None;
    if let Some(explicit_id) = meeting_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(found) = repo.get_meeting(explicit_id) {
            cited_meeting_ids.push(found.id.clone());
            focus_meeting = Some(found);
        }
    }
    if focus_meeting.is_none() {
        if let Some(latest) = all_meetings.first().cloned() {
            cited_meeting_ids.push(latest.id.clone());
            focus_meeting = Some(latest);
        }
    }

    let mut search_snippets: Vec<String> = Vec::new();
    let fts_query = sanitize_fts_query(q);
    if !fts_query.is_empty() {
        if let Ok(hits) = repo.search_meetings_fts(&fts_query) {
            for hit in hits.into_iter().take(3) {
                if !cited_meeting_ids.contains(&hit.meeting.id) {
                    cited_meeting_ids.push(hit.meeting.id.clone());
                }
                let title = hit
                    .meeting
                    .title
                    .clone()
                    .unwrap_or_else(|| hit.meeting.id.clone());
                search_snippets.push(format!("{}: {}", title, hit.snippet.trim()));
            }
        }
    }

    let mut open_actions: Vec<String> = Vec::new();
    for m in all_meetings.iter().take(6) {
        if let Some(raw_insights) = m.insights_json.as_deref() {
            if let Ok(parsed) = serde_json::from_str::<MeetingInsights>(raw_insights) {
                let checks = load_action_checks(repo, m).unwrap_or_default();
                for (idx, item) in parsed.action_items.iter().enumerate() {
                    if !checks.get(idx).copied().unwrap_or(false) {
                        open_actions.push(format!(
                            "[{}] {}",
                            m.title.as_deref().unwrap_or(&parsed.title),
                            item.task
                        ));
                    }
                }
            }
        }
    }

    let mut context_blocks: Vec<String> = Vec::new();
    if let Some(ref fm) = focus_meeting {
        let title = fm.title.as_deref().unwrap_or("Untitled Meeting");
        context_blocks.push(format!("Active Meeting ({}): {} [{}]", fm.id, title, fm.status));
        if !fm.manual_notes.trim().is_empty() {
            let notes_clip: String = fm.manual_notes.trim().chars().take(600).collect();
            context_blocks.push(format!("Manual Notes:\n{notes_clip}"));
        }
        if let Some(raw_insights) = fm.insights_json.as_deref() {
            if let Ok(parsed) = serde_json::from_str::<MeetingInsights>(raw_insights) {
                context_blocks.push(format!("Executive Summary: {}", parsed.executive_summary));
                if !parsed.key_decisions.is_empty() {
                    context_blocks.push(format!(
                        "Key Decisions: {}",
                        parsed.key_decisions.join("; ")
                    ));
                }
            }
        }
        let segs = repo.list_transcript_segments(&fm.id).unwrap_or_default();
        if !segs.is_empty() {
            let lines: Vec<String> = segs
                .iter()
                .take(8)
                .map(|s| format!("{}: {}", s.speaker.as_str(), s.text.trim()))
                .collect();
            context_blocks.push(format!("Transcript Excerpts:\n{}", lines.join("\n")));
        }
    }
    if !search_snippets.is_empty() {
        context_blocks.push(format!("FTS5 Matches:\n{}", search_snippets.join("\n")));
    }
    if !open_actions.is_empty() {
        context_blocks.push(format!(
            "Open Action Items ({}):\n{}",
            open_actions.len(),
            open_actions.iter().take(6).cloned().collect::<Vec<_>>().join("\n")
        ));
    }
    context_blocks.push(format!(
        "Local Runtime: mode={}, bundle_ready={}, pack={}, cpu_cores={}, ram_gb={}",
        runtime_status.runtime_mode,
        runtime_status.bundle_ready,
        runtime_status.selected_pack.name,
        runtime_status.hardware.cpu_cores,
        runtime_status.hardware.total_ram_gb
    ));

    let grounded_context = context_blocks.join("\n\n");

    let mut known_secrets = Vec::new();
    for key_opt in [settings.byok_secret_key.as_deref(), settings.stt_secret_key.as_deref()] {
        if let Some(k) = key_opt {
            if let Ok(Some(val)) = secrets.get_secret(k) {
                known_secrets.push(val);
            }
        }
    }
    let secret_refs: Vec<&str> = known_secrets.iter().map(String::as_str).collect();

    let mut suggested_actions = Vec::new();
    if all_meetings.is_empty() {
        suggested_actions.push(CompanionAction {
            id: "act-demo".to_string(),
            label: "Run 2-Min Demo Call".to_string(),
            action_type: "run_demo".to_string(),
        });
        suggested_actions.push(CompanionAction {
            id: "act-start".to_string(),
            label: "Start Local Recording".to_string(),
            action_type: "start_meeting".to_string(),
        });
    } else {
        if focus_meeting
            .as_ref()
            .and_then(|m| m.insights_json.as_ref())
            .is_some()
        {
            suggested_actions.push(CompanionAction {
                id: "act-insights".to_string(),
                label: "Open Post-Meeting Insights".to_string(),
                action_type: "open_insights".to_string(),
            });
        }
        suggested_actions.push(CompanionAction {
            id: "act-start".to_string(),
            label: "Record New Meeting".to_string(),
            action_type: "start_meeting".to_string(),
        });
    }
    if !runtime_status.bundle_ready {
        suggested_actions.push(CompanionAction {
            id: "act-bundle".to_string(),
            label: "Prepare Local Bundle".to_string(),
            action_type: "prepare_bundle".to_string(),
        });
    }

    // Attempt live LLM answer via managed local llama-server, Ollama, or configured Cloud key.
    let managed_cfg = managed_llm.and_then(|managed| {
        resolve_and_start_managed_local_llm_with_secrets(
            repo,
            db_path,
            resource_dir,
            managed,
            Some(secrets),
        )
    });
    let cloud_key_ready = settings.execution_mode != ExecutionMode::Local
        && settings
            .byok_secret_key
            .as_deref()
            .and_then(|k| secrets.get_secret(k).ok().flatten())
            .is_some();
    if managed_cfg.is_some()
        || is_llm_endpoint_reachable_fast(&settings.llm_base_url)
        || cloud_key_ready
    {
        let mut llm_cfg = managed_cfg.unwrap_or_else(|| build_llm_config(&settings));
        llm_cfg.max_retries = 0;
        llm_cfg.timeout_secs = 20;
        let client = OpenAiCompatibleLlmClient::new(llm_cfg, Arc::clone(secrets));
        let lang_hint = if settings.ui_language == UiLanguage::Es {
            "Reply concisely in Spanish."
        } else {
            "Reply concisely in English."
        };
        let messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: format!(
                    "You are Helpy Companion, a local-first AI meeting assistant. Answer using only the workspace context below. {lang_hint}"
                ),
            },
            ChatMessage {
                role: "user".to_string(),
                content: format!("Workspace Context:\n{grounded_context}\n\nUser Question: {q}"),
            },
        ];
        if let Ok(raw) = client.generate_raw(&messages, &serde_json::Value::Null) {
            let safe = redact_known_secrets(raw.content.trim(), &secret_refs);
            if !safe.is_empty() {
                return Ok(CompanionReply {
                    answer: safe,
                    mood: "happy".to_string(),
                    source_mode: "llm_grounded".to_string(),
                    cited_meeting_ids,
                    suggested_actions,
                });
            }
        }
    }

    let q_lower = q.to_ascii_lowercase();
    let answer_raw = if q_lower.contains("action")
        || q_lower.contains("task")
        || q_lower.contains("todo")
        || q_lower.contains("tarea")
        || q_lower.contains("pendiente")
    {
        if open_actions.is_empty() {
            "All tracked action items are currently completed, or no meetings with action items have been finalized yet.".to_string()
        } else {
            format!(
                "You currently have {} open action item(s):\n{}",
                open_actions.len(),
                open_actions
                    .iter()
                    .take(5)
                    .map(|item| format!("- {item}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        }
    } else if q_lower.contains("local")
        || q_lower.contains("bundle")
        || q_lower.contains("ollama")
        || q_lower.contains("record")
        || q_lower.contains("grabar")
        || q_lower.contains("setup")
        || q_lower.contains("status")
    {
        format!(
            "Local Readiness: pack '{}' ({} CPU cores, {} GB RAM, max {} thread cap, bundle_ready={}). STT backend is set to '{}' (uses native Apple Speech / Whisper with zero external install needed).",
            runtime_status.selected_pack.name,
            runtime_status.hardware.cpu_cores,
            runtime_status.hardware.total_ram_gb,
            runtime_status.policy.recommended_threads,
            runtime_status.bundle_ready,
            serde_json::to_string(&settings.stt_backend).unwrap_or_else(|_| "\"bundled_local\"".to_string()).trim_matches('"')
        )
    } else if let Some(ref fm) = focus_meeting {
        let title = fm.title.as_deref().unwrap_or("Untitled Meeting");
        let summary = fm
            .insights_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<MeetingInsights>(raw).ok())
            .map(|ins| ins.executive_summary)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                let notes = fm.manual_notes.trim();
                if notes.is_empty() {
                    None
                } else {
                    Some(format!("From manual notes: {}", notes.chars().take(240).collect::<String>()))
                }
            })
            .unwrap_or_else(|| format!("Meeting '{}' is currently in status {}.", title, fm.status));

        let mut parts = vec![format!("{} — {}", title, summary)];
        if !search_snippets.is_empty() {
            parts.push(format!("Related matches: {}", search_snippets[0]));
        }
        if !open_actions.is_empty() {
            parts.push(format!("Open follow-ups: {} item(s) tracked.", open_actions.len()));
        }
        parts.join("\n\n")
    } else {
        format!(
            "Hi! I am Helpy Companion. I scanned {} stored meeting(s) locally on your machine ({} ready bundle). Start a local recording or launch the 2-minute demo to generate structured insights you can query here anytime.",
            all_meetings.len(),
            runtime_status.selected_pack.name
        )
    };

    Ok(CompanionReply {
        answer: redact_known_secrets(&answer_raw, &secret_refs),
        mood: "happy".to_string(),
        source_mode: "local_knowledge".to_string(),
        cited_meeting_ids,
        suggested_actions,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use super::*;
    use crate::llm::schema::{
        ActionItem, ActionOwner, ActionPriority, FollowUpSuggestion, SuggestionType,
    };
    use crate::secrets::InMemorySecretStore;
    use tempfile::tempdir;

    #[test]
    fn phase5_settings_and_secret_store_isolation() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("commands_test.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let defaults = load_settings_from_repo(&repo).unwrap();
        assert_eq!(defaults.stt_model, SttModelOption::LargeV3TurboQ5);
        assert_eq!(defaults.llm_model, DEFAULT_OLLAMA_MODEL);

        let updated = AppSettings {
            stt_model: SttModelOption::SmallQ5,
            stt_backend: SttBackendOption::Mock,
            llm_backend: LlmBackendOption::Remote,
            llm_base_url: "https://api.example.invalid/v1".to_string(),
            llm_model: "gemma3:4b".to_string(),
            byok_secret_key: Some("byok_api_key".to_string()),
            vad_model_path: None,
            whisper_binary_path: None,
            whisper_model_path: None,
            auto_dispatch_enabled: false,
            ..AppSettings::default()
        };
        save_settings_to_repo(&repo, &updated).unwrap();
        let reloaded = load_settings_from_repo(&repo).unwrap();
        assert_eq!(reloaded, updated);

        let secret_val = "helpy-secret-value-never-in-sqlite";
        save_secret_sync(&secrets, "byok_api_key", secret_val).unwrap();
        assert_eq!(
            secrets.get_secret("byok_api_key").unwrap().as_deref(),
            Some(secret_val)
        );

        let db_bytes = std::fs::read(&db_path).unwrap();
        assert!(
            !String::from_utf8_lossy(&db_bytes).contains(secret_val),
            "secret must never be written to SQLite"
        );
    }

    #[test]
    fn phase5_update_insights_persists_action_checks_and_dry_run_connector() {
        let dir = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        repo.create_meeting("mtg-cmd-1", Some("Initial Title"), 1_700_000_000)
            .unwrap();
        repo.transition_meeting_status("mtg-cmd-1", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("mtg-cmd-1", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("mtg-cmd-1", MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status("mtg-cmd-1", MeetingStatus::ReadyForReview)
            .unwrap();

        let insights = MeetingInsights {
            title: "Updated Review Title".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Reviewed release plan and owner tasks.".to_string(),
            key_decisions: vec!["Ship MVP locally".to_string()],
            action_items: vec![ActionItem {
                task: "Verify Markdown export".to_string(),
                owner: ActionOwner::Me,
                due_hint: Some("Today".to_string()),
                priority: ActionPriority::High,
            }],
            follow_up_suggestions: vec![FollowUpSuggestion {
                kind: SuggestionType::EmailDraft,
                title: "Send recap".to_string(),
                suggested_content: "Attached summary.".to_string(),
            }],
            open_questions: vec![],
            ..Default::default()
        };

        let detail = update_insights_sync(&repo, "mtg-cmd-1", insights, Some(vec![true])).unwrap();
        assert_eq!(detail.meeting.title.as_deref(), Some("Updated Review Title"));
        assert_eq!(detail.action_checks, vec![true]);

        let connector = save_connector_sync(
            &repo,
            &secrets,
            Connector {
                id: "md-vault".to_string(),
                connector_type: "markdown".to_string(),
                name: "Obsidian Vault".to_string(),
                config_json: serde_json::json!({
                    "output_dir": dir.path().to_string_lossy()
                })
                .to_string(),
                enabled: true,
                auto_dispatch: false,
            },
        )
        .unwrap();

        let receipt = test_connector_sync(&repo, &secrets, &connector.id, Some("mtg-cmd-1")).unwrap();
        assert!(receipt.dry_run);
        assert!(receipt.preview_body.contains("Updated Review Title"));
        assert!(Path::new(&dir.path()).read_dir().unwrap().next().is_none());
    }

    #[test]
    fn v02_p1_settings_v01_json_deserializes_with_v02_defaults() {
        let v01_json = r#"{
            "stt_model": "small-q5",
            "stt_backend": "whisper_cpp",
            "llm_backend": "ollama",
            "llm_base_url": "http://127.0.0.1:11434/v1",
            "llm_model": "qwen2.5:7b-instruct-q4_K_M",
            "byok_secret_key": null,
            "vad_model_path": null,
            "whisper_binary_path": null,
            "whisper_model_path": null,
            "auto_dispatch_enabled": true
        }"#;

        let parsed: AppSettings = serde_json::from_str(v01_json).unwrap();
        assert_eq!(parsed.stt_model, SttModelOption::SmallQ5);
        assert_eq!(parsed.stt_backend, SttBackendOption::WhisperCpp);
        assert_eq!(parsed.llm_backend, LlmBackendOption::Ollama);
        assert_eq!(parsed.execution_mode, ExecutionMode::Local);
        assert!(!parsed.onboarding_completed);
        assert_eq!(parsed.stt_cloud_base_url, DEFAULT_GROQ_STT_URL);
        assert_eq!(parsed.stt_cloud_model, DEFAULT_GROQ_STT_MODEL);
        assert_eq!(parsed.stt_secret_key.as_deref(), Some("groq_api_key"));
        assert!(parsed.call_detector_enabled);
        assert!(parsed.calendar_sync_enabled);
        assert_eq!(parsed.theme, ThemeOption::Dark);
        assert_eq!(parsed.custom_vocabulary, None);

        // Verify OpenRouter config wiring with empty URL/model falling back to OpenRouter defaults
        let openrouter_settings = AppSettings {
            llm_backend: LlmBackendOption::OpenRouter,
            llm_base_url: String::new(),
            llm_model: String::new(),
            byok_secret_key: Some("openrouter_api_key".to_string()),
            ..parsed.clone()
        };
        let llm_cfg = build_llm_config(&openrouter_settings);
        assert_eq!(llm_cfg.backend, LlmBackend::OpenRouter);
        assert_eq!(llm_cfg.base_url, DEFAULT_OPENROUTER_BASE_URL);
        assert_eq!(llm_cfg.model, OPENROUTER_FREE_MODEL);
        assert_eq!(
            llm_cfg.byok_secret_key.as_deref(),
            Some("openrouter_api_key")
        );

        // Verify GroqWhisper STT wiring via build_stt_engine
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        secrets
            .set_secret("groq_api_key", "helpy-groq-test-token-settings")
            .unwrap();
        let groq_settings = AppSettings {
            stt_backend: SttBackendOption::GroqWhisper,
            execution_mode: ExecutionMode::Hybrid,
            custom_vocabulary: Some("Helpy, OpenRouter".to_string()),
            ..parsed
        };
        let mut stt = build_stt_engine(&groq_settings, &secrets).unwrap();
        assert!(!stt.is_loaded());
        stt.load().unwrap();
        assert!(stt.is_loaded());
        stt.unload();
        assert!(!stt.is_loaded());

        // Verify model presets include OpenRouter Free and Groq Whisper Turbo
        let presets = get_model_presets_sync();
        assert!(presets.iter().any(|p| p.id == "openrouter-free" && p.is_free));
        assert!(presets.iter().any(|p| p.id == "groq-whisper-turbo" && p.is_free));
        assert!(presets.iter().any(|p| p.id == "ollama-qwen25-7b"));
        assert!(presets.iter().any(|p| p.id == "ollama-gemma3-4b"));
        assert!(presets.iter().any(|p| p.id == "local-whisper-cpp"));
    }

    #[test]
    fn v02_p3_get_model_presets_includes_openrouter_free_and_local_ollama() {
        let presets = get_model_presets();
        let openrouter = presets
            .iter()
            .find(|p| p.id == "openrouter-free")
            .expect("openrouter-free preset missing");
        assert_eq!(openrouter.execution_mode, ExecutionMode::Cloud);
        assert_eq!(openrouter.backend, "openrouter");
        assert_eq!(openrouter.model, OPENROUTER_FREE_MODEL);
        assert_eq!(
            openrouter.secret_key.as_deref(),
            Some("openrouter_api_key")
        );
        assert!(openrouter.is_free);

        let ollama_qwen = presets
            .iter()
            .find(|p| p.id == "ollama-qwen25-7b")
            .expect("ollama-qwen25-7b preset missing");
        assert_eq!(ollama_qwen.execution_mode, ExecutionMode::Local);
        assert_eq!(ollama_qwen.backend, "ollama");
        assert_eq!(ollama_qwen.model, DEFAULT_OLLAMA_MODEL);
        assert_eq!(ollama_qwen.secret_key, None);
        assert!(ollama_qwen.is_free);

        assert!(presets.iter().any(|p| p.id == "ollama-gemma3-4b"));
        assert!(presets.iter().any(|p| p.id == "groq-whisper-turbo"));
        assert!(presets.iter().any(|p| p.id == "local-whisper-cpp"));
    }

    #[test]
    fn v02_p3_workspace_analytics_and_telemetry_export_work_via_repo() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.create_meeting(
            "mtg-v02-p3",
            Some("Private Roadmap Alignment"),
            1_700_000_000,
        )
        .unwrap();
        {
            let conn = db.lock_conn().unwrap();
            conn.execute(
                "UPDATE meetings SET status = ?1, ended_at = ?2 WHERE id = ?3",
                rusqlite::params![
                    MeetingStatus::Completed.as_str(),
                    1_700_000_900_i64,
                    "mtg-v02-p3"
                ],
            )
            .unwrap();
        }
        repo.update_manual_notes(
            "mtg-v02-p3",
            "Discussed pricing tier with secret-client@example.invalid.",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-v02-p3",
            crate::domain::Speaker::Me,
            0,
            6_000,
            "Let us review our annual pricing model.",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-v02-p3",
            crate::domain::Speaker::Others,
            7_000,
            11_000,
            "Timeline looks good for Q4.",
        )
        .unwrap();

        let insights = MeetingInsights {
            title: "Private Roadmap Alignment".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Aligned on pricing and Q4 launch timeline.".to_string(),
            key_decisions: vec!["Confirm pricing tier".to_string()],
            action_items: vec![ActionItem {
                task: "Publish Q4 pricing sheet".to_string(),
                owner: ActionOwner::Me,
                due_hint: Some("Friday".to_string()),
                priority: ActionPriority::High,
            }],
            follow_up_suggestions: vec![],
            open_questions: vec![],
            ..Default::default()
        };
        update_insights_sync(&repo, "mtg-v02-p3", insights, Some(vec![true])).unwrap();

        let keywords = vec!["pricing".to_string(), "timeline".to_string()];
        let analytics = compute_workspace_analytics(&repo, &keywords).unwrap();
        assert_eq!(analytics.total_meetings, 1);
        assert!((analytics.total_call_minutes - 15.0).abs() < 1e-6);
        assert!((analytics.action_completion_rate - 1.0).abs() < 1e-6);
        assert_eq!(analytics.tracker_hits.len(), 2);
        assert!(analytics
            .tracker_hits
            .iter()
            .any(|h| h.keyword == "pricing" && h.match_count >= 3));

        let telemetry_json = export_telemetry_summary_sync(&repo, &keywords).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&telemetry_json).unwrap();
        assert_eq!(parsed["schema_version"], "helpy.edge_telemetry.v1");
        assert_eq!(parsed["total_meetings"], 1);
        assert_eq!(parsed["total_action_items_completed"], 1);
        assert!(!telemetry_json.contains("Private Roadmap Alignment"));
        assert!(!telemetry_json.contains("secret-client@example.invalid"));
        assert!(!telemetry_json.contains("mtg-v02-p3"));
    }

    #[test]
    fn v02_p3_call_detector_dismiss_suppresses_repeat_alert() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));
        let call_detector = Arc::new(Mutex::new(CallDetector::with_cooldown(300)));
        let zoom_probe = crate::detector::MockProcessProbe::new(vec![
            "/Applications/zoom.us.app/Contents/MacOS/zoom.us".to_string(),
        ]);

        let first = check_active_call_with_probe(
            &repo,
            &active_recording,
            &call_detector,
            &zoom_probe,
            10_000,
        )
        .unwrap();
        assert_eq!(
            first.as_ref().map(|e| e.app_name.as_str()),
            Some("Zoom")
        );

        dismiss_detected_call_sync(&call_detector, "Zoom", 10_010).unwrap();

        // Suppressed within cooldown window even after initial detection
        let suppressed = check_active_call_with_probe(
            &repo,
            &active_recording,
            &call_detector,
            &zoom_probe,
            10_200,
        )
        .unwrap();
        assert_eq!(suppressed, None);

        // Disabling call detector in settings suppresses alerts even after cooldown expires
        let mut settings = load_settings_from_repo(&repo).unwrap();
        settings.call_detector_enabled = false;
        save_settings_to_repo(&repo, &settings).unwrap();
        let disabled = check_active_call_with_probe(
            &repo,
            &active_recording,
            &call_detector,
            &zoom_probe,
            10_400,
        )
        .unwrap();
        assert_eq!(disabled, None);

        // Re-enabling after cooldown allows detection again
        settings.call_detector_enabled = true;
        save_settings_to_repo(&repo, &settings).unwrap();
        let resumed = check_active_call_with_probe(
            &repo,
            &active_recording,
            &call_detector,
            &zoom_probe,
            10_400,
        )
        .unwrap();
        assert_eq!(
            resumed.as_ref().map(|e| e.app_name.as_str()),
            Some("Zoom")
        );
    }

    #[test]
    fn v03_p1_auth_simulation_connector_autoseed_and_team_overview_flow() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v03_flow.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));
        let active_simulation = Arc::new(AtomicBool::new(false));

        // 1. Sign in as demo_admin
        let session = sign_in_sync(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "demo_admin".to_string(),
                email: None,
                password: None,
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap();
        assert_eq!(session.organization, "Acme Corp");

        // AppSnapshot includes active auth_session
        let snap_before = build_app_snapshot_sync(&repo, &active_recording).unwrap();
        assert_eq!(snap_before.auth_session.as_ref(), Some(&session));
        assert!(snap_before.connectors.is_empty());

        // 2. Run instant simulated meeting (also auto-seeds conn-demo-markdown)
        let detail = run_simulated_meeting_sync(
            &repo,
            &db_path,
            &active_recording,
            &active_simulation,
            None,
            Some("enterprise_sales"),
            true,
        )
        .unwrap();
        assert_eq!(detail.meeting.status, MeetingStatus::ReadyForReview);
        assert!(detail.segments.len() >= 10);

        let connectors = repo.list_connectors().unwrap();
        assert_eq!(connectors.len(), 1);
        assert_eq!(connectors[0].id, "conn-demo-markdown");
        assert_eq!(connectors[0].name, "Local Demo Markdown Vault");
        assert_eq!(connectors[0].connector_type, "markdown");
        assert!(connectors[0].enabled);
        assert!(!connectors[0].auto_dispatch);
        let expected_exports = dir.path().join("exports");
        let cfg: serde_json::Value = serde_json::from_str(&connectors[0].config_json).unwrap();
        assert_eq!(
            cfg["output_dir"].as_str(),
            Some(expected_exports.to_string_lossy().as_ref())
        );

        // Verify dry-run against the auto-seeded connector works immediately
        let preview =
            test_connector_sync(&repo, &secrets, "conn-demo-markdown", Some(&detail.meeting.id))
                .unwrap();
        assert!(preview.dry_run);
        assert!(preview
            .preview_body
            .contains("Acme Corp Enterprise Pilot & Security Review"));

        // 3. Team Admin overview reflects authenticated org/plan and Seat 1 live meeting
        let trackers = default_team_tracker_keywords();
        let overview = get_team_admin_overview_sync(&repo, &trackers).unwrap();
        assert_eq!(overview.organization, "Acme Corp");
        assert_eq!(overview.plan, crate::auth::AccountPlan::Enterprise);
        let seat_1 = overview.members.iter().find(|m| m.is_current_user).unwrap();
        assert_eq!(seat_1.total_meetings, 1);
        assert!(seat_1.total_call_minutes >= 2.0);

        // 4. Sign out clears session in snapshot and SecretStore
        sign_out_sync(&repo, &secrets).unwrap();
        let snap_after = build_app_snapshot_sync(&repo, &active_recording).unwrap();
        assert_eq!(snap_after.auth_session, None);
        assert_eq!(
            secrets
                .get_secret(crate::auth::AUTH_SESSION_SECRET_KEY)
                .unwrap(),
            None
        );
    }

    #[test]
    fn v03_p2_team_admin_overview_and_simulation_ipc_pipeline() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v03_p2_flow.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));
        let active_simulation = Arc::new(AtomicBool::new(false));

        // 1. Sign in via demo_admin
        let session = sign_in_sync(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "demo_admin".to_string(),
                email: None,
                password: None,
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap();
        assert_eq!(session.role, crate::auth::AccountRole::Admin);

        // 2. Run simulated product_sprint meeting (>= 120s) -> auto-seeds conn-demo-markdown
        let detail = run_simulated_meeting_sync(
            &repo,
            &db_path,
            &active_recording,
            &active_simulation,
            None,
            Some("product_sprint"),
            true,
        )
        .unwrap();
        assert_eq!(detail.meeting.status, MeetingStatus::ReadyForReview);
        let duration_secs = detail.meeting.ended_at.unwrap() - detail.meeting.started_at;
        assert!(duration_secs >= 120);
        assert!(detail.segments.iter().any(|s| s.speaker == crate::domain::Speaker::Me));
        assert!(detail.segments.iter().any(|s| s.speaker == crate::domain::Speaker::Others));

        // 3. Get Team Admin overview -> Seat 1 reflects the simulated 2-minute call
        let trackers = default_team_tracker_keywords();
        let overview = get_team_admin_overview_sync(&repo, &trackers).unwrap();
        assert_eq!(overview.organization, "Acme Corp");
        assert!(overview.privacy_tier.contains("Private by design"));
        assert!(overview.team_total_meetings >= 1);
        let seat_1 = overview.members.iter().find(|m| m.is_current_user).unwrap();
        assert_eq!(seat_1.total_meetings, 1);
        assert!(seat_1.total_call_minutes >= 2.0);

        // 4. Dry-run dispatch against auto-seeded conn-demo-markdown
        let receipt = dispatch_meeting_sync(
            &repo,
            &secrets,
            None,
            &detail.meeting.id,
            "conn-demo-markdown",
            None,
            true,
            false,
        )
        .unwrap();
        assert!(receipt.dry_run);
        assert!(receipt
            .preview_body
            .contains("Helpy v0.3 Commercial Release Sprint Sync"));
    }

    #[test]
    fn v04_p1_runtime_provisioning_settings_compat_trial_auth_and_sync_receipts() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v04_p1_flow.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        // 1. v0.3 AppSettings JSON without v0.4 fields deserializes with expected v0.4 defaults
        let v03_settings_json = r#"{
            "stt_model": "large-v3-turbo-q5",
            "stt_backend": "whisper_cpp",
            "llm_backend": "ollama",
            "llm_base_url": "http://127.0.0.1:11434/v1",
            "llm_model": "qwen2.5:7b-instruct-q4_K_M",
            "byok_secret_key": null,
            "vad_model_path": null,
            "whisper_binary_path": null,
            "whisper_model_path": null,
            "auto_dispatch_enabled": true,
            "execution_mode": "local",
            "onboarding_completed": true,
            "stt_cloud_base_url": "https://api.groq.com/openai/v1/audio/transcriptions",
            "stt_cloud_model": "whisper-large-v3-turbo",
            "stt_secret_key": "groq_api_key",
            "call_detector_enabled": true,
            "calendar_sync_enabled": true,
            "theme": "dark",
            "custom_vocabulary": null
        }"#;
        let parsed_v03: AppSettings = serde_json::from_str(v03_settings_json).unwrap();
        assert_eq!(parsed_v03.ui_language, UiLanguage::En);
        assert_eq!(parsed_v03.local_runtime_pack, "auto");
        assert_eq!(
            parsed_v03.sync_api_url.as_deref(),
            Some("http://127.0.0.1:8787")
        );
        assert!(parsed_v03.low_impact_mode);

        // 2. Persist ui_language: Es and confirm round-trip
        let mut settings = parsed_v03;
        settings.ui_language = UiLanguage::Es;
        settings.sync_api_url = Some("http://127.0.0.1:9".to_string()); // closed port for offline test
        let saved = save_settings_to_repo(&repo, &settings).unwrap();
        assert_eq!(saved.ui_language, UiLanguage::Es);
        let reloaded = load_settings_from_repo(&repo).unwrap();
        assert_eq!(reloaded.ui_language, UiLanguage::Es);

        // 3. Zero-setup local runtime status & provisioning
        let rt_before = get_local_runtime_status_sync(&repo, &db_path).unwrap();
        assert!(!rt_before.bundle_ready);
        assert_eq!(rt_before.runtime_mode, "builtin_ready");
        assert_eq!(rt_before.policy.llm_idle_shutdown_seconds, 0);
        assert!(rt_before.policy.recommended_threads <= rt_before.hardware.cpu_cores);

        let rt_after = provision_local_runtime_sync(
            &repo,
            &db_path,
            None,
            Some("helpy-compact-local"),
        )
        .unwrap();
        assert!(rt_after.bundle_ready);
        assert_eq!(rt_after.runtime_mode, "managed_provisioned");
        assert_eq!(rt_after.selected_pack.id, "helpy-compact-local");
        assert_eq!(rt_after.policy.llm_idle_shutdown_seconds, 0);

        let rt_rechecked = get_local_runtime_status_sync(&repo, &db_path).unwrap();
        assert!(rt_rechecked.bundle_ready);
        assert_eq!(rt_rechecked.selected_pack.id, "helpy-compact-local");

        // 4. trial_pro auth session fields
        let trial_session = sign_in_sync(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "trial_pro".to_string(),
                email: None,
                password: None,
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap();
        assert_eq!(trial_session.plan, crate::auth::AccountPlan::Pro);
        assert_eq!(
            trial_session.subscription_status,
            crate::auth::SubscriptionStatus::Trialing
        );
        assert_eq!(trial_session.trial_days_remaining, Some(14));
        assert_eq!(trial_session.seats_licensed, 1);

        // 5. Offline-safe telemetry sync and deterministic share link preview
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));
        let active_simulation = Arc::new(AtomicBool::new(false));
        let detail = run_simulated_meeting_sync(
            &repo,
            &db_path,
            &active_recording,
            &active_simulation,
            None,
            Some("enterprise_sales"),
            true,
        )
        .unwrap();

        let sync_receipt =
            sync_telemetry_to_webapp_sync(&repo, &default_team_tracker_keywords()).unwrap();
        assert!(!sync_receipt.synced);
        assert_eq!(sync_receipt.org_name, "Helpy Pro Trial");
        assert!(sync_receipt.total_team_meetings >= 1);

        let share_receipt =
            publish_shareable_summary_sync(&repo, &detail.meeting.id).unwrap();
        assert!(share_receipt.share_id.starts_with("shr-"));
        assert!(share_receipt.share_url.contains(&share_receipt.share_id));
        assert!(share_receipt.share_url.contains("/s/shr-"));
        assert_eq!(
            share_receipt.title,
            "Acme Corp Enterprise Pilot & Security Review"
        );
    }

    #[test]
    fn v04_p3_ui_language_and_bundle_settings_roundtrip() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v04_p3_settings.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let mut settings = AppSettings::default();
        assert_eq!(settings.ui_language, UiLanguage::En);
        assert_eq!(settings.local_runtime_pack, "auto");
        assert_eq!(
            settings.sync_api_url.as_deref(),
            Some("http://127.0.0.1:8787")
        );
        assert!(settings.low_impact_mode);

        settings.ui_language = UiLanguage::Es;
        settings.local_runtime_pack = "helpy-pro-local".to_string();
        settings.sync_api_url = Some("https://portal.helpy.example/".to_string());
        settings.low_impact_mode = false;
        settings.byok_secret_key = Some("byok_api_key".to_string());

        let secret_token = "helpy-secret-never-in-sqlite-999";
        save_secret_sync(&secrets, "byok_api_key", secret_token).unwrap();

        let saved = save_settings_to_repo(&repo, &settings).unwrap();
        assert_eq!(saved.ui_language, UiLanguage::Es);
        assert_eq!(saved.local_runtime_pack, "helpy-pro-local");
        assert_eq!(
            saved.sync_api_url.as_deref(),
            Some("https://portal.helpy.example")
        );
        assert!(!saved.low_impact_mode);

        let reloaded = load_settings_from_repo(&repo).unwrap();
        assert_eq!(reloaded, saved);

        let raw_json = repo.get_setting(APP_SETTINGS_KEY).unwrap().unwrap();
        assert!(!raw_json.contains(secret_token));
        assert_eq!(
            secrets.get_secret("byok_api_key").unwrap().as_deref(),
            Some(secret_token)
        );
    }

    #[test]
    fn v05_p1_settings_tour_completed_and_bundled_local_backward_compat() {
        let defaults = AppSettings::default();
        assert!(!defaults.tour_completed);
        assert_eq!(defaults.stt_backend, SttBackendOption::BundledLocal);

        let v04_json = r#"{
            "stt_model": "large-v3-turbo-q5",
            "stt_backend": "whisper_cpp",
            "llm_backend": "llama_server",
            "llm_base_url": "http://127.0.0.1:11434/v1",
            "llm_model": "qwen2.5:7b-instruct-q4_K_M",
            "byok_secret_key": null,
            "vad_model_path": null,
            "whisper_binary_path": null,
            "whisper_model_path": null,
            "auto_dispatch_enabled": true,
            "execution_mode": "local",
            "onboarding_completed": true,
            "stt_cloud_base_url": "https://api.groq.com/openai/v1/audio/transcriptions",
            "stt_cloud_model": "whisper-large-v3-turbo",
            "stt_secret_key": "groq_api_key",
            "call_detector_enabled": true,
            "calendar_sync_enabled": true,
            "theme": "dark",
            "custom_vocabulary": null,
            "ui_language": "es",
            "local_runtime_pack": "auto",
            "sync_api_url": "http://127.0.0.1:8787",
            "low_impact_mode": true
        }"#;
        let parsed: AppSettings = serde_json::from_str(v04_json).unwrap();
        assert!(!parsed.tour_completed);
        assert_eq!(parsed.ui_language, UiLanguage::Es);
    }

    #[test]
    fn v05_p1_bundled_local_stt_engine_builds_without_whisper_binary() {
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let mut settings = AppSettings::default();
        settings.stt_backend = SttBackendOption::BundledLocal;
        settings.whisper_binary_path = Some("/nonexistent/whisper-cli".to_string());
        settings.whisper_model_path = Some("/nonexistent/ggml.bin".to_string());

        let mut engine = build_stt_engine(&settings, &secrets).unwrap();
        engine.load().unwrap();
        assert!(engine.is_loaded());
        engine.unload();
        assert!(!engine.is_loaded());
    }

    #[test]
    fn v05_p1_local_extractive_insights_fallback_recovers_without_ollama() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v05_extractive.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let mut settings = AppSettings::default();
        settings.execution_mode = ExecutionMode::Local;
        settings.llm_base_url = "http://127.0.0.1:9/v1".to_string();
        settings.auto_dispatch_enabled = false;
        save_settings_to_repo(&repo, &settings).unwrap();

        repo.create_meeting("mtg-v05-ext", Some("Zero-Setup Local Check"), 1_700_000_500)
            .unwrap();
        repo.transition_meeting_status("mtg-v05-ext", MeetingStatus::Recording)
            .unwrap();
        repo.update_manual_notes(
            "mtg-v05-ext",
            "- Decided to ship on-device capture\n- [ ] Prepare DMG installer for team review",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-v05-ext",
            crate::domain::Speaker::Me,
            0,
            6000,
            "Testing Helpy on-device recording without installing Ollama.",
        )
        .unwrap();
        repo.transition_meeting_status("mtg-v05-ext", MeetingStatus::FinalizingTranscript)
            .unwrap();

        run_post_stop_insights_and_auto_dispatch(&repo, &secrets, None, "mtg-v05-ext", false)
            .unwrap();

        let final_meeting = repo.get_meeting("mtg-v05-ext").unwrap();
        assert_eq!(final_meeting.status, MeetingStatus::ReadyForReview);
        let parsed: MeetingInsights =
            serde_json::from_str(final_meeting.insights_json.as_deref().unwrap()).unwrap();
        assert!(parsed
            .key_decisions
            .iter()
            .any(|d| d.contains("ship on-device capture")));
        assert!(parsed
            .action_items
            .iter()
            .any(|a| a.task.contains("Prepare DMG installer")));
        assert!(parsed.executive_summary.contains("Testing Helpy on-device"));
    }

    #[test]
    fn v05_p1_ask_helpy_companion_grounds_answers_and_redacts_secrets() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v05_companion.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let secret_tok = "sk-helpy-companion-never-leak-778899";
        save_secret_sync(&secrets, "byok_api_key", secret_tok).unwrap();
        let mut settings = AppSettings::default();
        settings.execution_mode = ExecutionMode::Local;
        settings.llm_base_url = "http://127.0.0.1:9/v1".to_string();
        settings.byok_secret_key = Some("byok_api_key".to_string());
        save_settings_to_repo(&repo, &settings).unwrap();

        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));
        let active_simulation = Arc::new(AtomicBool::new(false));
        let detail = run_simulated_meeting_sync(
            &repo,
            &db_path,
            &active_recording,
            &active_simulation,
            None,
            Some("enterprise_sales"),
            true,
        )
        .unwrap();

        let reply = ask_helpy_companion_core(
            &repo,
            &db_path,
            &secrets,
            "What action items are still open from Acme?",
            Some(&detail.meeting.id),
        )
        .unwrap();

        assert_eq!(reply.source_mode, "local_knowledge");
        assert!(reply.cited_meeting_ids.contains(&detail.meeting.id));
        assert!(reply.answer.contains("open action item"));
        assert!(!reply.answer.contains(secret_tok));
        assert!(!reply.suggested_actions.is_empty());
    }

    #[test]
    fn v06_p1_gguf_catalog_maps_all_packs_and_status_reports_real_llm_readiness() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v06_runtime.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let managed = Arc::new(ManagedLlamaServer::new());

        let compact = spec_for_pack_id("helpy-compact-local");
        assert_eq!(compact.model_alias, "qwen2.5-1.5b-instruct");
        assert!(compact.download_url.contains("Qwen2.5-1.5B-Instruct-GGUF"));

        let pro = spec_for_pack_id("helpy-pro-local");
        assert_eq!(pro.model_alias, "qwen2.5-3b-instruct");
        assert!(pro.download_url.contains("Qwen2.5-3B-Instruct-GGUF"));

        let ultra = spec_for_pack_id("helpy-ultra-local");
        assert_eq!(ultra.model_alias, "qwen2.5-7b-instruct");
        assert!(ultra.download_url.contains("Qwen2.5-7B-Instruct-GGUF"));

        let status =
            get_local_runtime_status_with_runtime(&repo, &db_path, None, &managed).unwrap();
        assert_eq!(status.llm_endpoint, MANAGED_LLAMA_BASE_URL);
        assert!(!status.llm_server_running);
        assert!(!status.llm_model_ready);
        assert!(status.llm_model_file.is_some());
    }

    #[test]
    fn v06_p1_client_omits_json_schema_response_format_for_null_companion_chat() {
        let cfg = LlmConfig::llama_server(MANAGED_LLAMA_BASE_URL, "qwen2.5-3b-instruct");
        let client = OpenAiCompatibleLlmClient::without_secrets(cfg);
        let msgs = vec![ChatMessage::user("Hello")];

        let chat_body = client.build_request_body_with_format(&msgs, &serde_json::Value::Null, false);
        assert!(chat_body.get("response_format").is_none());

        let schema_body = client.build_request_body(&msgs, &crate::llm::insights_json_schema());
        assert!(schema_body.get("response_format").is_some());
    }

    #[test]
    fn v06_p1_managed_llama_server_stops_cleanly_when_idle() {
        let managed = ManagedLlamaServer::new();
        assert!(!managed.is_healthy());
        managed.stop();
        assert!(!managed.is_healthy());
    }

    #[test]
    fn v07_solo_note_insights_and_factory_reset_lifecycle() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v07_solo_reset.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));

        let mut settings = AppSettings::default();
        settings.execution_mode = ExecutionMode::Local;
        settings.llm_base_url = "http://127.0.0.1:9/v1".to_string();
        settings.ui_language = UiLanguage::Es;
        settings.onboarding_completed = true;
        save_settings_to_repo(&repo, &settings).unwrap();
        save_secret_sync(&secrets, "byok_api_key", "sk-reset-test-123").unwrap();

        // Stage a runtime folder that should be wiped by Factory Reset
        let rt_dir = dir.path().join("runtime").join("models");
        std::fs::create_dir_all(&rt_dir).unwrap();
        std::fs::write(rt_dir.join("dummy.bin"), b"test-bytes").unwrap();

        let note = create_solo_note_sync(&repo, None, Some("Plan semanal".to_string())).unwrap();
        assert_eq!(note.meeting.status, MeetingStatus::Idle);
        repo.update_manual_notes(
            &note.meeting.id,
            "- Decision: Priorizar lanzamiento desktop esta semana\n- tarea: enviar propuesta a cliente manana",
        )
        .unwrap();

        let enriched = generate_note_insights_sync_with_runtime(
            &repo,
            &secrets,
            None,
            &note.meeting.id,
            None,
        )
        .unwrap();
        assert_eq!(enriched.meeting.status, MeetingStatus::ReadyForReview);
        let parsed: MeetingInsights =
            serde_json::from_str(enriched.meeting.insights_json.as_deref().unwrap()).unwrap();
        assert!(parsed
            .key_decisions
            .iter()
            .any(|d| d.contains("Priorizar lanzamiento")));
        assert!(parsed
            .action_items
            .iter()
            .any(|a| a.task.contains("enviar propuesta")));

        // Verify FTS5 indexes the enriched solo note
        assert_eq!(repo.search_meetings_fts("propuesta").unwrap().len(), 1);

        // Factory Reset wipes DB tables, settings, secrets, and runtime cache cleanly
        let reset_snapshot =
            factory_reset_workspace_sync(&repo, &db_path, &secrets, &active_recording).unwrap();
        assert!(reset_snapshot.meetings.is_empty());
        assert!(reset_snapshot.active_meeting.is_none());
        assert!(!reset_snapshot.settings.onboarding_completed);
        assert!(secrets.get_secret("byok_api_key").unwrap().is_none());
        assert!(!dir.path().join("runtime").exists());
    }

    #[test]
    fn v10_starter_connectors_and_action_card_executor_work_end_to_end() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v10_actions.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let _session = sign_in_sync(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "trial_pro".to_string(),
                email: None,
                password: None,
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap();
        ensure_default_starter_connectors(&repo).unwrap();
        let starter_conns = repo.list_connectors().unwrap();
        assert!(starter_conns.iter().any(|c| c.connector_type == "markdown"));
        assert!(starter_conns.iter().any(|c| c.connector_type == "email_draft"));

        repo.create_meeting("mtg-v10-act", Some("Launch Sync"), 1_700_000_000)
            .unwrap();
        let gmail = execute_action_card_sync(
            &repo,
            &secrets,
            "mtg-v10-act",
            "gmail",
            "Send Q4 contract",
            "Attached final pricing terms.",
            Some("high"),
            false,
        )
        .unwrap();
        assert_eq!(gmail.mode, "deeplink");
        assert!(gmail
            .launch_url
            .unwrap()
            .starts_with("https://mail.google.com/mail/"));

        let linear = execute_action_card_sync(
            &repo,
            &secrets,
            "mtg-v10-act",
            "linear",
            "Fix Whisper bundle",
            "Verify ggml-metal plugin on ARM64.",
            Some("high"),
            false,
        )
        .unwrap();
        assert!(linear
            .launch_url
            .unwrap()
            .starts_with("https://linear.new"));
    }

    #[test]
    fn v10_clean_human_summary_and_contextual_email_draft_without_debug_jargon() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v10_clean_summary.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();

        let meeting = repo
            .create_meeting("mtg-v10-clean", None, 1_700_000_000)
            .unwrap();
        let segs = vec![TranscriptSegment {
            id: 1,
            meeting_id: meeting.id.clone(),
            speaker: crate::domain::Speaker::Me,
            start_ms: 0,
            end_ms: 4000,
            text: "Hay que enviar un email a Marta con la propuesta final antes del viernes"
                .to_string(),
        }];

        let insights = build_local_extractive_insights(&meeting, &segs, UiLanguage::Es);
        assert_eq!(insights.language, MeetingLanguage::Es);
        assert!(!insights.title.contains("Helpy Local Recording Summary"));
        assert!(!insights.executive_summary.contains("Captured"));
        assert!(!insights.executive_summary.contains("Others"));
        assert!(!insights.executive_summary.contains("Me:"));
        assert!(insights
            .executive_summary
            .contains("Hay que enviar un email a Marta"));

        let draft = &insights.follow_up_suggestions[0];
        assert!(draft.suggested_content.contains("Asunto:"));
        assert!(!draft.suggested_content.contains("Summary for"));
        assert!(!draft.suggested_content.contains("[high]"));
        assert!(!draft.suggested_content.contains("Captured"));
    }

    #[test]
    fn v11_action_card_dispatches_to_slack_and_teams_connectors() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();
        let server_handle = std::thread::spawn(move || {
            let mut hits = 0usize;
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                    hits += 1;
                }
            }
            hits
        });

        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v11_slack_teams.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        repo.create_meeting("mtg-v11-chat", Some("Weekly Sync"), 1_700_000_000)
            .unwrap();
        repo.transition_meeting_status("mtg-v11-chat", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("mtg-v11-chat", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("mtg-v11-chat", MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status("mtg-v11-chat", MeetingStatus::ReadyForReview)
            .unwrap();
        repo.set_insights_json(
            "mtg-v11-chat",
            &serde_json::to_string(&MeetingInsights {
                title: "Weekly Sync".to_string(),
                language: MeetingLanguage::Es,
                executive_summary: "Alineados con los entregables de esta semana.".to_string(),
                key_decisions: vec![],
                action_items: vec![],
                follow_up_suggestions: vec![],
                open_questions: vec![],
                ..Default::default()
            })
            .unwrap(),
        )
        .unwrap();

        secrets
            .set_secret("slack_webhook_url", &format!("http://{addr}/slack"))
            .unwrap();
        secrets
            .set_secret("teams_webhook_url", &format!("http://{addr}/teams"))
            .unwrap();

        repo.upsert_connector(&Connector {
            id: "slack-team".to_string(),
            connector_type: "slack_webhook".to_string(),
            name: "Slack Team".to_string(),
            config_json: serde_json::json!({"webhook_secret_key": "slack_webhook_url"}).to_string(),
            enabled: true,
            auto_dispatch: false,
        })
        .unwrap();
        repo.upsert_connector(&Connector {
            id: "teams-channel".to_string(),
            connector_type: "teams_webhook".to_string(),
            name: "Microsoft Teams".to_string(),
            config_json: serde_json::json!({"webhook_secret_key": "teams_webhook_url"}).to_string(),
            enabled: true,
            auto_dispatch: false,
        })
        .unwrap();

        let slack_res = execute_action_card_sync(
            &repo,
            &secrets,
            "mtg-v11-chat",
            "slack",
            "Send summary to Slack",
            "Aligned with this week deliverables.",
            None,
            false,
        )
        .unwrap();
        assert_eq!(slack_res.mode, "connector");

        let teams_res = execute_action_card_sync(
            &repo,
            &secrets,
            "mtg-v11-chat",
            "teams",
            "Share to Teams",
            "Aligned with this week deliverables.",
            None,
            false,
        )
        .unwrap();
        assert_eq!(teams_res.mode, "connector");
        assert_eq!(server_handle.join().unwrap(), 2);
    }

    #[test]
    fn v11_solo_note_voice_dictation_appends_transcript_to_manual_notes() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v11_dictation.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));

        let mut settings = AppSettings::default();
        settings.stt_backend = SttBackendOption::Mock;
        save_settings_to_repo(&repo, &settings).unwrap();

        let note = create_solo_note_sync(&repo, None, Some("Quick idea".to_string())).unwrap();
        repo.update_manual_notes(&note.meeting.id, "Initial heading")
            .unwrap();

        let started = start_note_dictation_sync_with_runtime(
            &repo,
            &secrets,
            &active_recording,
            None,
            &note.meeting.id,
            true,
            None,
        )
        .unwrap();
        assert_eq!(started.meeting.status, MeetingStatus::Recording);

        // Give the fixture capturer a brief window to stream a voiced burst if needed, then stop cleanly.
        std::thread::sleep(std::time::Duration::from_millis(80));
        let stopped =
            stop_note_dictation_sync(&repo, &active_recording, None, Some(note.meeting.id.clone()))
                .unwrap();
        assert_eq!(stopped.meeting.status, MeetingStatus::Idle);
        assert!(stopped.meeting.manual_notes.contains("Initial heading"));
    }

    #[test]
    fn v12_update_meeting_title_and_delete_meeting_work() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));

        repo.create_meeting("mtg-v12-edit", Some("Original Title"), 1_700_000_000)
            .unwrap();

        let updated =
            update_meeting_title_sync(&repo, None, "mtg-v12-edit", "  Updated Q1 Roadmap  ")
                .unwrap();
        assert_eq!(updated.title.as_deref(), Some("Updated Q1 Roadmap"));
        assert_eq!(
            repo.get_meeting("mtg-v12-edit").unwrap().title.as_deref(),
            Some("Updated Q1 Roadmap")
        );

        // Refuse deleting while actively recording
        {
            let mut guard = active_recording.lock().unwrap();
            *guard = Some(ActiveRecordingHandle {
                meeting_id: "mtg-v12-edit".to_string(),
                pipeline: Arc::new(Mutex::new(None)),
                monitor_stop: Arc::new(AtomicBool::new(true)),
                monitor_thread: None,
                baseline_segment_id: None,
                last_merged_segment_id: Arc::new(Mutex::new(None)),
            });
        }
        let blocked = delete_meeting_sync(&repo, &active_recording, "mtg-v12-edit");
        assert!(matches!(blocked, Err(HelpyError::Validation(_))));

        // Allow deleting once recording is cleared
        {
            let mut guard = active_recording.lock().unwrap();
            *guard = None;
        }
        delete_meeting_sync(&repo, &active_recording, "mtg-v12-edit").unwrap();
        assert!(matches!(
            repo.get_meeting("mtg-v12-edit"),
            Err(HelpyError::NotFound(_))
        ));
    }

    #[test]
    fn v12_verify_and_sign_in_remote_http_lifecycle() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server_handle = std::thread::spawn(move || {
            for idx in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap();
                let req_text = String::from_utf8_lossy(&buf[..n]).to_string();

                let (status_line, body) = match idx {
                    0 => {
                        assert!(req_text.starts_with("POST /api/v1/auth/login "));
                        (
                            "HTTP/1.1 401 Unauthorized",
                            r#"{"ok":false,"error":"Invalid email or password"}"#,
                        )
                    }
                    1 => {
                        assert!(req_text.starts_with("POST /api/v1/auth/login "));
                        (
                            "HTTP/1.1 200 OK",
                            r#"{"ok":true,"token":"eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.email-jwt-secret","session":{"user_id":"usr-remote-1","email":"founder@acme.io","display_name":"Valentin","organization":"Acme","plan":"pro","role":"admin","subscription_status":"unpaid","trial_days_remaining":null,"seats_licensed":3}}"#,
                        )
                    }
                    2 => {
                        assert!(req_text.starts_with("GET /api/v1/auth/me "));
                        assert!(req_text
                            .to_ascii_lowercase()
                            .contains("authorization: bearer "));
                        assert!(req_text.contains(
                            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.email-jwt-secret"
                        ));
                        (
                            "HTTP/1.1 200 OK",
                            r#"{"ok":true,"session":{"user_id":"usr-remote-1","email":"founder@acme.io","display_name":"Valentin","organization":"Acme","plan":"pro","role":"admin","subscription_status":"active","trial_days_remaining":null,"seats_licensed":3}}"#,
                        )
                    }
                    3 => {
                        assert!(req_text.starts_with("POST /api/v1/licenses/validate "));
                        (
                            "HTTP/1.1 200 OK",
                            r#"{"ok":true,"token":"eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.license-jwt-secret","session":{"user_id":"usr-lic-1","email":"cto@acme.io","display_name":"Acme CTO","organization":"Acme","plan":"enterprise","role":"admin","subscription_status":"active","seats_licensed":50}}"#,
                        )
                    }
                    _ => {
                        assert!(req_text.starts_with("GET /api/v1/auth/me "));
                        (
                            "HTTP/1.1 401 Unauthorized",
                            r#"{"ok":false,"error":"Session expired"}"#,
                        )
                    }
                };

                let resp = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v12_remote_auth.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let mut settings = AppSettings::default();
        settings.sync_api_url = Some(format!("http://{addr}"));
        save_settings_to_repo(&repo, &settings).unwrap();

        let bad_password = "wrong-secret-password";
        let err = verify_and_sign_in_remote(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "email".to_string(),
                email: Some("founder@acme.io".to_string()),
                password: Some(bad_password.to_string()),
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("Invalid email or password"));
        assert!(!err.to_string().contains(bad_password));
        assert_eq!(get_auth_session_sync(&repo).unwrap(), None);
        assert_eq!(secrets.get_secret(AUTH_TOKEN_SECRET_KEY).unwrap(), None);

        let good_password = "correct-horse-battery-staple";
        let session = verify_and_sign_in_remote(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "email".to_string(),
                email: Some("founder@acme.io".to_string()),
                password: Some(good_password.to_string()),
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap();
        assert_eq!(session.subscription_status, SubscriptionStatus::Unpaid);
        assert_eq!(session.plan, AccountPlan::Pro);
        assert_eq!(session.auth_method, "email");
        assert_eq!(session.session_secret_key, AUTH_TOKEN_SECRET_KEY);
        assert_eq!(
            secrets.get_secret(AUTH_TOKEN_SECRET_KEY).unwrap().as_deref(),
            Some("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.email-jwt-secret")
        );

        let refreshed = refresh_auth_session_sync(&repo, &secrets)
            .unwrap()
            .expect("refreshed session must be present");
        assert_eq!(refreshed.subscription_status, SubscriptionStatus::Active);

        let secret_license = "HLP-ENT-9988-ACME";
        let lic_session = verify_and_sign_in_remote(
            &repo,
            &secrets,
            &SignInRequest {
                mode: "license".to_string(),
                email: Some("cto@acme.io".to_string()),
                password: None,
                license_key: Some(secret_license.to_string()),
                sso_domain: None,
                display_name: None,
            },
        )
        .unwrap();
        assert_eq!(lic_session.plan, AccountPlan::Enterprise);
        assert_eq!(lic_session.seats_licensed, 50);
        assert_eq!(
            secrets.get_secret(AUTH_TOKEN_SECRET_KEY).unwrap().as_deref(),
            Some("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.license-jwt-secret")
        );
        assert_eq!(
            secrets.get_secret(LICENSE_KEY_SECRET_KEY).unwrap().as_deref(),
            Some(secret_license)
        );

        let db_bytes = std::fs::read(&db_path).unwrap();
        let db_text = String::from_utf8_lossy(&db_bytes);
        assert!(!db_text.contains(good_password));
        assert!(!db_text.contains(secret_license));
        assert!(!db_text.contains("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9"));

        // 401 from /api/v1/auth/me clears session & secrets
        let expired = refresh_auth_session_sync(&repo, &secrets).unwrap();
        assert_eq!(expired, None);
        assert_eq!(get_auth_session_sync(&repo).unwrap(), None);
        assert_eq!(secrets.get_secret(AUTH_TOKEN_SECRET_KEY).unwrap(), None);
        assert_eq!(secrets.get_secret(LICENSE_KEY_SECRET_KEY).unwrap(), None);

        server_handle.join().unwrap();
    }

    #[test]
    fn v13_offline_intent_extracts_noelia_email_calendar_and_filters_mic_noise() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v13_offline_intent.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();

        let meeting = repo
            .create_meeting("mtg-v13-offline", None, 1_700_000_000)
            .unwrap();
        let segs = vec![TranscriptSegment {
            id: 1,
            meeting_id: meeting.id.clone(),
            speaker: Speaker::Me,
            start_ms: 0,
            end_ms: 14_000,
            text: "Queremos agua o no s\u{00ed} a ver transcribe 123. Nota personal n\u{00fa}mero uno nota acceso 123. Prueba n\u{00fa}mero uno de que la captura de notas de voz es correcta y adecuada si es as\u{00ed} deber\u{00ed}as generar. \u{0045}nviar un e-mail a Noelia con el asunto prueba exitosa adem\u{00e1}s agendar cita para el 10 10 a las 12:00 de la ma\u{00f1}ana.".to_string(),
        }];

        let insights = build_local_extractive_insights(&meeting, &segs, UiLanguage::Es);
        assert_eq!(
            insights.generation_source.as_deref(),
            Some("offline_structured")
        );
        assert_eq!(insights.language, MeetingLanguage::Es);
        assert!(!insights.executive_summary.contains("Queremos agua"));
        assert!(!insights.executive_summary.contains("123"));

        assert!(
            !insights.email_drafts.is_empty(),
            "expected at least one extracted email draft"
        );
        let email = &insights.email_drafts[0];
        assert_eq!(email.recipient_name, "Noelia");
        assert!(email.subject.contains("Prueba exitosa"));
        assert!(!email.body.contains("Queremos agua"));
        assert!(!email.body.contains("123"));

        assert!(
            !insights.calendar_events.is_empty(),
            "expected at least one extracted calendar event"
        );
        let cal = &insights.calendar_events[0];
        assert!(
            cal.start_iso.contains("-10-10T12:00"),
            "unexpected start_iso: {}",
            cal.start_iso
        );
        assert_eq!(cal.duration_minutes, 30);
    }

    #[test]
    fn v13_ready_solo_note_routes_through_insights_engine_retry_and_resolves_contacts() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server_handle = std::thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let _ = stream.read(&mut buf);
                let assistant_content = if attempt == 0 {
                    "{invalid json response"
                } else {
                    r#"{"title":"Correo a Noelia","language":"es","executive_summary":"Preparar correo para Noelia sobre la prueba exitosa.","key_decisions":[],"action_items":[{"task":"Preparar correo para Noelia","owner":"me","due_hint":"Hoy","priority":"high"}],"follow_up_suggestions":[],"open_questions":[],"email_drafts":[{"recipient_name":"Noelia","recipient_email":null,"subject":"Prueba exitosa","body":"Hola Noelia,\n\nTe escribo sobre la prueba exitosa.\n\nUn saludo,","context_reason":"Solicitado en la nota"}],"calendar_events":[]}"#
                };
                let completion = serde_json::json!({
                    "id": "chatcmpl-test",
                    "object": "chat.completion",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": assistant_content
                        },
                        "finish_reason": "stop"
                    }]
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    completion.len(),
                    completion
                );
                stream.write_all(resp.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        });

        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v13_ready_retry.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let mut settings = AppSettings::default();
        settings.execution_mode = ExecutionMode::Local;
        settings.llm_backend = LlmBackendOption::LlamaServer;
        settings.llm_base_url = format!("http://{addr}/v1");
        settings.llm_model = "qwen2.5-7b-instruct".to_string();
        settings.ui_language = UiLanguage::Es;
        save_settings_to_repo(&repo, &settings).unwrap();

        let saved_contact = save_contact_sync(
            &repo,
            "Noelia Garcia",
            "noelia@acme.com",
            Some("Acme"),
        )
        .unwrap();
        assert_eq!(saved_contact.email, "noelia@acme.com");
        assert_eq!(saved_contact.source, "helpy_directory");

        let note = create_solo_note_sync(&repo, None, None).unwrap();
        repo.update_manual_notes(&note.meeting.id, "\u{0045}nviar correo a Noelia con asunto prueba exitosa")
            .unwrap();
        repo.transition_meeting_status(&note.meeting.id, MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status(&note.meeting.id, MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status(&note.meeting.id, MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status(&note.meeting.id, MeetingStatus::ReadyForReview)
            .unwrap();

        let refreshed = generate_note_insights_sync_with_runtime(
            &repo,
            &secrets,
            None,
            &note.meeting.id,
            None,
        )
        .unwrap();
        assert_eq!(refreshed.meeting.status, MeetingStatus::ReadyForReview);
        let parsed: MeetingInsights =
            serde_json::from_str(refreshed.meeting.insights_json.as_deref().unwrap()).unwrap();
        assert_eq!(parsed.email_drafts.len(), 1);
        assert_eq!(
            parsed.email_drafts[0].recipient_email.as_deref(),
            Some("noelia@acme.com")
        );
        assert_eq!(
            parsed.generation_source.as_deref(),
            Some("llama_server:qwen2.5-7b-instruct")
        );

        server_handle.join().unwrap();
    }

    #[test]
    fn v13_contacts_email_and_calendar_action_executors() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("v13_actions.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        assert!(save_contact_sync(&repo, "Bad", "invalid-email", None).is_err());

        let apple_mail = execute_email_action_sync(
            &repo,
            &secrets,
            &db_path,
            EmailActionRequest {
                meeting_id: None,
                target: "apple_mail".to_string(),
                to_name: "Noelia".to_string(),
                to_email: "noelia@acme.com".to_string(),
                subject: "Prueba exitosa".to_string(),
                body: "Hola Noelia, todo listo.".to_string(),
            },
            false,
        )
        .unwrap();
        assert_eq!(apple_mail.mode, "eml_draft");
        let eml_path = PathBuf::from(apple_mail.launch_url.unwrap());
        assert!(eml_path.exists());
        let eml_raw = std::fs::read_to_string(&eml_path).unwrap();
        assert!(eml_raw.contains("X-Unsent: 1"));
        assert!(eml_raw.contains("noelia@acme.com"));

        // Upsert contact side effect from email execution
        let saved = repo.search_saved_contacts("Noelia").unwrap();
        assert!(saved.iter().any(|c| c.email == "noelia@acme.com"));

        let copy_res = execute_email_action_sync(
            &repo,
            &secrets,
            &db_path,
            EmailActionRequest {
                meeting_id: None,
                target: "copy".to_string(),
                to_name: "Noelia".to_string(),
                to_email: "noelia@acme.com".to_string(),
                subject: "Prueba exitosa".to_string(),
                body: "Hola Noelia".to_string(),
            },
            false,
        )
        .unwrap();
        assert_eq!(copy_res.mode, "copied");
        assert!(copy_res.clipboard_text.contains("To: noelia@acme.com"));

        // SMTP without configured connector must return explicit error (no fake success)
        let smtp_err = execute_email_action_sync(
            &repo,
            &secrets,
            &db_path,
            EmailActionRequest {
                meeting_id: None,
                target: "smtp".to_string(),
                to_name: "Noelia".to_string(),
                to_email: "noelia@acme.com".to_string(),
                subject: "Prueba exitosa".to_string(),
                body: "Hola".to_string(),
            },
            false,
        );
        assert!(smtp_err.is_err());

        let ics_res = execute_calendar_action_sync(
            &repo,
            &db_path,
            CalendarActionRequest {
                meeting_id: None,
                target: "ics".to_string(),
                title: "Cita con Noelia".to_string(),
                start_iso: "2027-10-10T12:00:00".to_string(),
                end_iso: "2027-10-10T12:30:00".to_string(),
                duration_minutes: Some(30),
                attendees: Some(vec!["Noelia".to_string()]),
                attendee_emails: Some(vec!["noelia@acme.com".to_string()]),
                location: None,
                notes: None,
            },
            false,
        )
        .unwrap();
        assert_eq!(ics_res.mode, "ics");
        assert!(PathBuf::from(ics_res.clipboard_text).exists());

        let gcal = execute_calendar_action_sync(
            &repo,
            &db_path,
            CalendarActionRequest {
                meeting_id: None,
                target: "google_calendar".to_string(),
                title: "Cita".to_string(),
                start_iso: "2027-10-10T12:00:00".to_string(),
                end_iso: "2027-10-10T12:30:00".to_string(),
                duration_minutes: Some(30),
                attendees: None,
                attendee_emails: None,
                location: None,
                notes: None,
            },
            false,
        )
        .unwrap();
        assert!(gcal
            .launch_url
            .unwrap()
            .starts_with("https://calendar.google.com/calendar/render?"));

        let mut settings = AppSettings::default();
        settings.ui_language = UiLanguage::Es;
        assert_eq!(effective_stt_language(&settings), "es");
        settings.stt_language = Some("en".to_string());
        assert_eq!(effective_stt_language(&settings), "en");
    }

    #[test]
    fn v14_deletion_commands_and_non_prompting_contacts_work() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let active_recording: Arc<Mutex<Option<ActiveRecordingHandle>>> =
            Arc::new(Mutex::new(None));

        let m = repo
            .create_meeting("mtg-v14-del", Some("Nota para borrar"), 1_700_000_000)
            .unwrap();
        let seg1 = repo
            .append_transcript_segment(&m.id, Speaker::Me, 0, 1200, "Primer segmento")
            .unwrap();
        let seg2 = repo
            .append_transcript_segment(&m.id, Speaker::Me, 1300, 2400, "Segundo segmento")
            .unwrap();
        let insights = MeetingInsights {
            title: "Nota borrable".to_string(),
            language: MeetingLanguage::Es,
            executive_summary: "sintesis limpia.".to_string(),
            ..Default::default()
        };
        repo.set_insights_json(&m.id, &serde_json::to_string(&insights).unwrap())
            .unwrap();

        let after_seg_del = delete_transcript_segment_sync(
            &repo,
            &active_recording,
            None,
            &m.id,
            seg1.id,
        )
        .unwrap();
        assert_eq!(after_seg_del.segments.len(), 1);
        assert_eq!(after_seg_del.segments[0].id, seg2.id);

        let after_clear_insights =
            clear_meeting_insights_sync(&repo, &active_recording, None, &m.id).unwrap();
        assert!(after_clear_insights.meeting.insights_json.is_none());
        assert_eq!(after_clear_insights.meeting.status, MeetingStatus::Idle);

        let after_clear_tx =
            clear_transcript_sync(&repo, &active_recording, None, &m.id).unwrap();
        assert!(after_clear_tx.segments.is_empty());

        let merged_once = append_dictated_text_into_notes("Hola mundo", "seguimos probando");
        assert_eq!(merged_once, "Hola mundo seguimos probando");

        let chunker = SpeechChunkerConfig::live_dictation();
        assert_eq!(chunker.min_burst_ms, 850);
        assert_eq!(chunker.max_burst_ms, 4_500);
        assert_eq!(chunker.hangover_ms, 480);

        let perms = get_macos_permissions_status_sync(&repo);
        assert_eq!(perms.contacts, "not_determined");
    }

    #[test]
    fn v15_executive_summary_and_bespoke_email_avoid_transcript_dump_and_templates() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let meeting = repo
            .create_meeting("mtg-v15-proposal", None, 1_700_000_000)
            .unwrap();
        let segs = vec![TranscriptSegment {
            id: 1,
            meeting_id: meeting.id.clone(),
            speaker: Speaker::Me,
            start_ms: 0,
            end_ms: 12_000,
            text: "Hay que preparar un presupuesto para la Empresa A por el despliegue anual. Agendar una reunion el dia 12 a las 11:00 y enviar un email a Noelia con el presupuesto revisado.".to_string(),
        }];

        let insights = build_local_extractive_insights(&meeting, &segs, UiLanguage::Es);
        assert!(!insights.executive_summary.contains("Te escribo"));
        assert!(insights.executive_summary.contains("Presupuesto para Empresa A"));
        assert!(!insights.proposal_drafts.is_empty());
        assert_eq!(insights.proposal_drafts[0].client_name, "Empresa A");
        assert!(!insights.calendar_events.is_empty());
        assert!(insights.calendar_events[0].start_iso.contains("T11:00"));
        assert!(!insights.email_drafts.is_empty());
        assert_eq!(insights.email_drafts[0].recipient_name, "Noelia");
        assert!(!insights.email_drafts[0].body.contains("Te escribo en relaci"));
        assert!(insights.email_drafts[0].body.contains("Presupuesto para Empresa A"));
    }

    #[test]
    fn v15_uninstall_local_ai_runtime_removes_models_and_preserves_meetings() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("helpy_v15_uninstall.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let managed_llm = Arc::new(ManagedLlamaServer::new());

        repo.create_meeting("mtg-keep-me", Some("Keep Session"), 1_700_000_000)
            .unwrap();

        let (runtime_root, _) = LocalRuntimeManager::resolve_runtime_root(dir.path());
        std::fs::create_dir_all(runtime_root.join("models")).unwrap();
        std::fs::create_dir_all(runtime_root.join("bin")).unwrap();
        std::fs::write(
            runtime_root.join("models").join("fake-model.gguf"),
            vec![0u8; 2 * 1024 * 1024],
        )
        .unwrap();
        std::fs::write(runtime_root.join("bin").join("llama-server"), b"bin").unwrap();

        let receipt = uninstall_local_ai_runtime_sync(&repo, &db_path, None, &managed_llm).unwrap();
        assert!(receipt.freed_mb >= 2);
        assert!(receipt.removed_files >= 2);
        assert!(!receipt.runtime_status.llm_model_ready);
        assert!(!runtime_root.join("models").exists());

        // Meetings database remains untouched
        let kept = repo.get_meeting("mtg-keep-me").unwrap();
        assert_eq!(kept.title.as_deref(), Some("Keep Session"));
    }

    #[test]
    fn v20_license_activation_persists_active_session_offline() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let session = AuthSession {
            user_id: "usr-onetime-1".to_string(),
            email: "buyer@indiemac.app".to_string(),
            display_name: "Buyer".to_string(),
            organization: "IndieMac".to_string(),
            plan: AccountPlan::Pro,
            role: AccountRole::Member,
            auth_method: "license".to_string(),
            signed_in_at: Utc::now().timestamp(),
            session_secret_key: AUTH_TOKEN_SECRET_KEY.to_string(),
            subscription_status: SubscriptionStatus::PastDue,
            trial_days_remaining: Some(3),
            seats_licensed: 1,
        };
        repo.save_auth_session(&session).unwrap();
        secrets
            .set_secret(AUTH_TOKEN_SECRET_KEY, "ls-onetime-1")
            .unwrap();

        let refreshed = refresh_auth_session_sync(&repo, &secrets)
            .unwrap()
            .expect("one-time license session remains unlocked");
        assert_eq!(refreshed.auth_method, "license");
        assert_eq!(refreshed.subscription_status, SubscriptionStatus::Active);
        assert_eq!(refreshed.trial_days_remaining, None);
    }
}
