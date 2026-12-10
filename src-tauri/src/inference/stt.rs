use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::audio::{compute_rms, write_16khz_mono_wav};
use crate::domain::Speaker;
use crate::error::{HelpyError, HelpyResult};
use crate::inference::vad::SpeechBurst;
use crate::secrets::{redact_known_secrets, SecretStore};

/// Default Groq Cloud Whisper transcription endpoint URL.
pub const DEFAULT_GROQ_STT_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";

/// Default Groq Cloud Whisper model identifier.
pub const DEFAULT_GROQ_STT_MODEL: &str = "whisper-large-v3-turbo";

/// Default OpenAI Cloud Whisper transcription endpoint URL.
pub const DEFAULT_OPENAI_STT_URL: &str = "https://api.openai.com/v1/audio/transcriptions";

/// Default OpenAI Cloud Whisper model identifier.
pub const DEFAULT_OPENAI_STT_MODEL: &str = "whisper-1";

/// Supported local Whisper quantized model variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhisperModelVariant {
    #[default]
    LargeV3TurboQ5,
    SmallQ5,
}

impl WhisperModelVariant {
    /// Returns the canonical identifier used by local Whisper backends.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LargeV3TurboQ5 => "large-v3-turbo-q5_0",
            Self::SmallQ5 => "small-q5_0",
        }
    }
}

/// Supported local Whisper CLI backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhisperBackend {
    #[default]
    WhisperCpp,
    MlxWhisper,
}

/// Local speech-to-text transcription interface with explicit load/unload lifecycle.
pub trait SttEngine: Send + Sync {
    /// Prepares or loads the STT model for transcription during `RECORDING`.
    fn load(&mut self) -> HelpyResult<()>;

    /// Returns `true` while the STT model handle is active.
    fn is_loaded(&self) -> bool;

    /// Transcribes a voiced `SpeechBurst` into English/UTF-8 transcript text.
    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String>;

    /// Unloads the STT model handle and frees associated runtime buffers on Stop.
    fn unload(&mut self);
}

/// Active runtime handle for `WhisperLocalStt`, dropped completely on `unload()`.
#[derive(Debug, Clone)]
struct LoadedWhisperHandle {
    binary_path: PathBuf,
    model_path: Option<PathBuf>,
    backend: WhisperBackend,
    variant: WhisperModelVariant,
    language: String,
}

/// Maximum trailing characters retained in rolling per-session STT prompt context.
const MAX_ROLLING_CONTEXT_CHARS: usize = 220;

/// Local Whisper STT engine supporting `whisper.cpp` CLI or `mlx_whisper` on Apple Silicon.
#[derive(Debug, Clone)]
pub struct WhisperLocalStt {
    pub variant: WhisperModelVariant,
    pub backend: WhisperBackend,
    pub binary_path: PathBuf,
    pub model_path: Option<PathBuf>,
    pub language: String,
    pub initial_prompt: Option<String>,
    pub custom_vocabulary: Option<String>,
    pub max_threads: Option<usize>,
    rolling_context: Arc<Mutex<String>>,
    active_handle: Option<LoadedWhisperHandle>,
}

impl WhisperLocalStt {
    /// Creates a `WhisperLocalStt` driver configured for the chosen backend and model variant.
    pub fn new(
        variant: WhisperModelVariant,
        backend: WhisperBackend,
        binary_path: impl Into<PathBuf>,
        model_path: Option<PathBuf>,
    ) -> Self {
        Self {
            variant,
            backend,
            binary_path: binary_path.into(),
            model_path,
            language: "auto".to_string(),
            initial_prompt: None,
            custom_vocabulary: None,
            max_threads: None,
            rolling_context: Arc::new(Mutex::new(String::new())),
            active_handle: None,
        }
    }

    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        let raw = language.into();
        let trimmed = raw.trim();
        self.language = if trimmed.is_empty() {
            "auto".to_string()
        } else {
            trimmed.to_string()
        };
        self
    }

    pub fn with_initial_prompt(mut self, prompt: Option<String>) -> Self {
        self.initial_prompt = prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        self
    }

    pub fn with_custom_vocabulary(mut self, vocabulary: Option<String>) -> Self {
        self.custom_vocabulary = vocabulary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        self
    }

    pub fn with_max_threads(mut self, threads: usize) -> Self {
        self.max_threads = Some(threads.clamp(1, 8));
        self
    }

    fn current_rolling_context(&self) -> String {
        self.rolling_context
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn clear_rolling_context(&self) {
        if let Ok(mut guard) = self.rolling_context.lock() {
            guard.clear();
        }
    }

    fn build_combined_prompt(&self) -> Option<String> {
        let rolling = self.current_rolling_context();
        combine_stt_prompt(
            self.initial_prompt.as_deref(),
            self.custom_vocabulary.as_deref(),
            &rolling,
        )
    }

    fn validate_paths(&self) -> HelpyResult<()> {
        if self.binary_path.as_os_str().is_empty() || !self.binary_path.exists() {
            return Err(HelpyError::Inference(format!(
                "Whisper binary not found at {}",
                self.binary_path.display()
            )));
        }
        if self.backend == WhisperBackend::WhisperCpp {
            let model_path = self.model_path.as_ref().ok_or_else(|| {
                HelpyError::Validation(
                    "whisper.cpp backend requires an explicit GGML/GGUF model path".to_string(),
                )
            })?;
            if !model_path.exists() {
                return Err(HelpyError::Inference(format!(
                    "Whisper model file not found at {}",
                    model_path.display()
                )));
            }
        }
        Ok(())
    }
}

impl SttEngine for WhisperLocalStt {
    fn load(&mut self) -> HelpyResult<()> {
        self.validate_paths()?;
        #[cfg(target_os = "macos")]
        if let Some(dir) = self.binary_path.parent() {
            let _ = Command::new("/usr/bin/xattr")
                .args(["-cr", &dir.to_string_lossy()])
                .status();
        }
        self.clear_rolling_context();
        self.active_handle = Some(LoadedWhisperHandle {
            binary_path: self.binary_path.clone(),
            model_path: self.model_path.clone(),
            backend: self.backend,
            variant: self.variant,
            language: self.language.clone(),
        });
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.active_handle.is_some()
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        let handle = self.active_handle.as_ref().ok_or_else(|| {
            HelpyError::Inference("WhisperLocalStt cannot transcribe before load()".to_string())
        })?;
        if burst.samples.is_empty() {
            return Ok(String::new());
        }

        let temp_wav = tempfile::Builder::new()
            .prefix("helpy-stt-")
            .suffix(".wav")
            .tempfile()
            .map_err(|e| {
                HelpyError::Inference(format!("failed to create temporary WAV file: {e}"))
            })?;
        write_16khz_mono_wav(temp_wav.path(), &burst.samples)?;

        let combined_prompt = self.build_combined_prompt();
        let threads = self.max_threads.unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| (n.get() / 2).clamp(2, 4))
                .unwrap_or(4)
        });

        let mut cmd = Command::new(&handle.binary_path);
        if let Some(bin_dir) = handle.binary_path.parent() {
            let dir_str = bin_dir.to_string_lossy().into_owned();
            if !dir_str.is_empty() {
                cmd.env("DYLD_LIBRARY_PATH", &dir_str);
                cmd.env("DYLD_FALLBACK_LIBRARY_PATH", &dir_str);
                cmd.env("GGML_BACKEND_PATH", &dir_str);
            }
        }
        match handle.backend {
            WhisperBackend::WhisperCpp => {
                let model = handle.model_path.as_ref().ok_or_else(|| {
                    HelpyError::Inference("missing whisper.cpp model path".to_string())
                })?;
                cmd.arg("-m")
                    .arg(model)
                    .arg("-f")
                    .arg(temp_wav.path())
                    .arg("-l")
                    .arg(&handle.language)
                    .arg("-t")
                    .arg(threads.to_string())
                    .arg("-bs")
                    .arg("1")
                    .arg("-bo")
                    .arg("1")
                    .arg("-fa")
                    .arg("--suppress-nst");
                if let Some(ref prompt) = combined_prompt {
                    cmd.arg("--prompt").arg(prompt);
                }
                cmd.arg("-nt").arg("-np");
            }
            WhisperBackend::MlxWhisper => {
                let model_arg = handle
                    .model_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| handle.variant.as_str().to_string());
                cmd.arg(temp_wav.path())
                    .arg("--model")
                    .arg(model_arg)
                    .arg("--output-format")
                    .arg("txt");
                if handle.language != "auto" {
                    cmd.arg("--language").arg(&handle.language);
                }
                if let Some(ref prompt) = combined_prompt {
                    cmd.arg("--initial-prompt").arg(prompt);
                }
            }
        }

        let output = cmd.output().map_err(|e| {
            HelpyError::Inference(format!(
                "failed to execute local Whisper binary {}: {e}",
                handle.binary_path.display()
            ))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(HelpyError::Inference(format!(
                "Whisper process exited with {}: {}",
                output.status,
                stderr.trim()
            )));
        }

        let raw = String::from_utf8_lossy(&output.stdout);
        let cleaned = clean_whisper_output(&raw);
        if !cleaned.is_empty() {
            append_rolling_context(&self.rolling_context, &cleaned);
        }
        Ok(cleaned)
    }

    fn unload(&mut self) {
        self.clear_rolling_context();
        self.active_handle = None;
    }
}

/// Deterministic offline STT engine for CI and integration tests.
#[derive(Debug)]
pub struct DeterministicMockStt {
    pub variant: WhisperModelVariant,
    loaded: bool,
    transcribe_calls: usize,
    internal_buffer: Vec<f32>,
}

impl Default for DeterministicMockStt {
    fn default() -> Self {
        Self::new(WhisperModelVariant::LargeV3TurboQ5)
    }
}

impl DeterministicMockStt {
    pub fn new(variant: WhisperModelVariant) -> Self {
        Self {
            variant,
            loaded: false,
            transcribe_calls: 0,
            internal_buffer: Vec::new(),
        }
    }

    /// Returns the number of bursts transcribed since creation.
    pub fn transcribe_calls(&self) -> usize {
        self.transcribe_calls
    }

    /// Returns the current capacity/length of the internal mock scratch buffer.
    pub fn buffer_len(&self) -> usize {
        self.internal_buffer.len()
    }
}

impl SttEngine for DeterministicMockStt {
    fn load(&mut self) -> HelpyResult<()> {
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        if !self.loaded {
            return Err(HelpyError::Inference(
                "DeterministicMockStt cannot transcribe while unloaded".to_string(),
            ));
        }
        if burst.samples.is_empty() {
            return Ok(String::new());
        }

        self.internal_buffer.clear();
        self.internal_buffer.extend_from_slice(&burst.samples);
        self.transcribe_calls += 1;

        let rms = compute_rms(&self.internal_buffer);
        let duration_ms = burst.end_ms.saturating_sub(burst.start_ms);
        let topic = match burst.speaker {
            Speaker::Me => "confirmed roadmap scope and engineering tasks",
            Speaker::Others => "reviewed quarterly budget and release timeline",
        };
        Ok(format!(
            "[{}] Speaker {} {} ({}..{} ms, {} ms voiced, rms {:.3}).",
            self.variant.as_str(),
            burst.speaker.as_str(),
            topic,
            burst.start_ms,
            burst.end_ms,
            duration_ms,
            rms
        ))
    }

    fn unload(&mut self) {
        self.internal_buffer = Vec::new();
        self.loaded = false;
    }
}

/// Cloud Whisper STT engine compatible with Groq and OpenAI `/v1/audio/transcriptions` endpoints.
#[derive(Clone)]
pub struct CloudWhisperStt {
    pub endpoint_url: String,
    pub model: String,
    pub secret_key: String,
    secret_store: Arc<dyn SecretStore>,
    pub language: String,
    pub prompt: Option<String>,
    pub timeout_secs: u64,
    loaded: bool,
}

impl std::fmt::Debug for CloudWhisperStt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudWhisperStt")
            .field("endpoint_url", &self.endpoint_url)
            .field("model", &self.model)
            .field("secret_key", &self.secret_key)
            .field("language", &self.language)
            .field("prompt", &self.prompt)
            .field("timeout_secs", &self.timeout_secs)
            .field("loaded", &self.loaded)
            .finish()
    }
}

impl CloudWhisperStt {
    /// Creates a cloud Whisper STT driver using credentials fetched lazily from `secret_store`.
    pub fn new(
        endpoint_url: impl Into<String>,
        model: impl Into<String>,
        secret_key: impl Into<String>,
        secret_store: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            endpoint_url: endpoint_url.into(),
            model: model.into(),
            secret_key: secret_key.into(),
            secret_store,
            language: "auto".to_string(),
            prompt: None,
            timeout_secs: 60,
            loaded: false,
        }
    }

    /// Creates a Groq Cloud Whisper STT driver (`whisper-large-v3-turbo`).
    pub fn groq(secret_key: impl Into<String>, secret_store: Arc<dyn SecretStore>) -> Self {
        Self::new(
            DEFAULT_GROQ_STT_URL,
            DEFAULT_GROQ_STT_MODEL,
            secret_key,
            secret_store,
        )
    }

    /// Creates an OpenAI Cloud Whisper STT driver (`whisper-1`).
    pub fn openai(secret_key: impl Into<String>, secret_store: Arc<dyn SecretStore>) -> Self {
        Self::new(
            DEFAULT_OPENAI_STT_URL,
            DEFAULT_OPENAI_STT_MODEL,
            secret_key,
            secret_store,
        )
    }

    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    pub fn with_prompt(mut self, prompt: Option<String>) -> Self {
        self.prompt = prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        self
    }

    pub fn with_timeout_secs(mut self, timeout_secs: u64) -> Self {
        self.timeout_secs = timeout_secs.max(1);
        self
    }

    fn validate_config(&self) -> HelpyResult<String> {
        let endpoint = self.endpoint_url.trim();
        if !endpoint.starts_with("http://") && !endpoint.starts_with("https://") {
            return Err(HelpyError::Validation(
                "Cloud Whisper endpoint_url must start with http:// or https://".to_string(),
            ));
        }
        if self.model.trim().is_empty() {
            return Err(HelpyError::Validation(
                "Cloud Whisper model name cannot be empty".to_string(),
            ));
        }
        Ok(endpoint.to_string())
    }

    fn resolve_api_key_at_call_time(&self) -> HelpyResult<String> {
        let key_trimmed = self.secret_key.trim();
        if key_trimmed.is_empty() {
            return Err(HelpyError::SecretStore(
                "Cloud Whisper secret_key cannot be empty".to_string(),
            ));
        }
        match self.secret_store.get_secret(key_trimmed)? {
            Some(secret) if !secret.trim().is_empty() => Ok(secret),
            _ => Err(HelpyError::SecretStore(format!(
                "missing Cloud Whisper API key in secret store for key '{key_trimmed}'"
            ))),
        }
    }
}

impl SttEngine for CloudWhisperStt {
    fn load(&mut self) -> HelpyResult<()> {
        let _ = self.validate_config()?;
        let _ = self.resolve_api_key_at_call_time()?;
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        if !self.loaded {
            return Err(HelpyError::Inference(
                "CloudWhisperStt cannot transcribe before load()".to_string(),
            ));
        }
        if burst.samples.is_empty() {
            return Ok(String::new());
        }

        let endpoint_url = self.validate_config()?;
        let api_key = self.resolve_api_key_at_call_time()?;

        let temp_wav = tempfile::Builder::new()
            .prefix("helpy-cloud-stt-")
            .suffix(".wav")
            .tempfile()
            .map_err(|e| {
                HelpyError::Inference(format!("failed to create temporary WAV file: {e}"))
            })?;
        write_16khz_mono_wav(temp_wav.path(), &burst.samples)?;
        let wav_bytes = std::fs::read(temp_wav.path()).map_err(|e| {
            HelpyError::Inference(format!("failed to read temporary WAV file: {e}"))
        })?;

        let boundary = format!("helpy-whisper-boundary-{}", Uuid::new_v4().simple());
        let body = build_multipart_whisper_payload(
            &boundary,
            self.model.trim(),
            self.language.trim(),
            self.prompt.as_deref(),
            &wav_bytes,
        );
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let timeout_secs = self.timeout_secs.max(1);

        let handle = std::thread::Builder::new()
            .name("helpy-stt-http".to_string())
            .spawn(move || -> HelpyResult<String> {
                let secret_refs = [api_key.as_str()];
                let mut builder = Client::builder().timeout(Duration::from_secs(timeout_secs));
                if is_loopback_url(&endpoint_url) {
                    builder = builder.no_proxy();
                }
                let client = builder.build().map_err(|err| {
                    HelpyError::Inference(format!(
                        "failed to construct Cloud Whisper HTTP client: {}",
                        redact_known_secrets(&err.to_string(), &secret_refs)
                    ))
                })?;

                let response = client
                    .post(&endpoint_url)
                    .header(reqwest::header::CONTENT_TYPE, content_type)
                    .bearer_auth(&api_key)
                    .body(body)
                    .send()
                    .map_err(|err| {
                        HelpyError::Inference(format!(
                            "Cloud Whisper HTTP request failed: {}",
                            redact_known_secrets(&err.to_string(), &secret_refs)
                        ))
                    })?;

                let status = response.status();
                let response_text = response.text().map_err(|err| {
                    HelpyError::Inference(format!(
                        "failed to read Cloud Whisper response body: {}",
                        redact_known_secrets(&err.to_string(), &secret_refs)
                    ))
                })?;

                if !status.is_success() {
                    let safe_body = redact_known_secrets(&response_text, &secret_refs);
                    let truncated: String = safe_body.chars().take(512).collect();
                    return Err(HelpyError::Inference(format!(
                        "Cloud Whisper endpoint returned HTTP {status}: {truncated}"
                    )));
                }

                let parsed: Value = serde_json::from_str(&response_text).map_err(|err| {
                    HelpyError::Inference(format!(
                        "Cloud Whisper endpoint returned invalid JSON: {}",
                        redact_known_secrets(&err.to_string(), &secret_refs)
                    ))
                })?;

                let text = parsed.get("text").and_then(Value::as_str).ok_or_else(|| {
                    HelpyError::Inference(
                        "Cloud Whisper JSON response missing 'text' field".to_string(),
                    )
                })?;

                Ok(text.trim().to_string())
            })
            .map_err(|err| {
                HelpyError::Inference(format!("failed to spawn Cloud Whisper HTTP thread: {err}"))
            })?;

        handle
            .join()
            .map_err(|_| HelpyError::Inference("Cloud Whisper HTTP thread panicked".to_string()))?
    }

    fn unload(&mut self) {
        self.loaded = false;
    }
}

#[cfg(target_os = "macos")]
extern "C" {
    fn helpy_apple_speech_transcribe_wav(
        wav_path: *const c_char,
        locale_id: *const c_char,
        out_buf: *mut c_char,
        out_buf_len: usize,
    ) -> c_int;
    fn helpy_apple_speech_auth_status() -> c_int;
    fn helpy_apple_speech_request_auth() -> c_int;
}

pub fn apple_speech_auth_status() -> i32 {
    #[cfg(target_os = "macos")]
    {
        unsafe { helpy_apple_speech_auth_status() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        2
    }
}

pub fn apple_speech_request_auth() -> i32 {
    #[cfg(target_os = "macos")]
    {
        unsafe { helpy_apple_speech_request_auth() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        2
    }
}

/// Native macOS Speech.framework on-device transcription engine requiring zero downloads.
#[derive(Debug, Clone)]
pub struct AppleSpeechStt {
    pub locale: String,
    loaded: bool,
    auth_denied_for_session: Arc<std::sync::atomic::AtomicBool>,
}

impl AppleSpeechStt {
    pub fn new(locale: impl Into<String>) -> Self {
        let raw = locale.into();
        let clean = if raw.trim().is_empty() {
            "en-US".to_string()
        } else {
            raw.trim().to_string()
        };
        Self {
            locale: clean,
            loaded: false,
            auth_denied_for_session: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn transcribe_wav_file(&self, wav_path: &std::path::Path) -> HelpyResult<String> {
        #[cfg(target_os = "macos")]
        {
            if self
                .auth_denied_for_session
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return Ok(String::new());
            }
            let path_cstr = CString::new(wav_path.to_string_lossy().as_ref()).map_err(|_| {
                HelpyError::Inference("WAV path contains an interior null byte".to_string())
            })?;
            let locale_cstr = CString::new(self.locale.as_str()).map_err(|_| {
                HelpyError::Inference("Locale contains an interior null byte".to_string())
            })?;
            let mut out_buf = vec![0 as c_char; 8192];
            let rc = unsafe {
                helpy_apple_speech_transcribe_wav(
                    path_cstr.as_ptr(),
                    locale_cstr.as_ptr(),
                    out_buf.as_mut_ptr(),
                    out_buf.len(),
                )
            };
            if rc == 0 {
                let text = unsafe { CStr::from_ptr(out_buf.as_ptr()) }
                    .to_string_lossy()
                    .trim()
                    .to_string();
                return Ok(text);
            }
            if rc == 1 {
                return Ok(String::new());
            }
            if rc == -2 {
                self.auth_denied_for_session
                    .store(true, std::sync::atomic::Ordering::Release);
            }
            let detail = unsafe { CStr::from_ptr(out_buf.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_string();
            tracing::warn!(rc = rc, detail = %detail, "Apple Speech chunk transcription skipped");
            Ok(String::new())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = wav_path;
            Ok(String::new())
        }
    }
}

impl SttEngine for AppleSpeechStt {
    fn load(&mut self) -> HelpyResult<()> {
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        if !self.loaded {
            return Err(HelpyError::Inference(
                "AppleSpeechStt cannot transcribe before load()".to_string(),
            ));
        }
        if burst.samples.is_empty() {
            return Ok(String::new());
        }
        let temp_wav = tempfile::Builder::new()
            .prefix("helpy-apple-stt-")
            .suffix(".wav")
            .tempfile()
            .map_err(|e| {
                HelpyError::Inference(format!("failed to create temporary WAV file: {e}"))
            })?;
        write_16khz_mono_wav(temp_wav.path(), &burst.samples)?;
        self.transcribe_wav_file(temp_wav.path())
    }

    fn unload(&mut self) {
        self.loaded = false;
    }
}

/// Zero-setup bundled local STT engine: uses `whisper-cli` + model when provisioned,
/// otherwise transparently uses native on-device `AppleSpeechStt`.
#[derive(Debug)]
pub struct BundledLocalStt {
    whisper: Option<WhisperLocalStt>,
    apple_speech: AppleSpeechStt,
    initial_prompt: Option<String>,
    custom_vocabulary: Option<String>,
    rolling_context: Mutex<String>,
    loaded: bool,
}

impl BundledLocalStt {
    pub fn new(whisper: Option<WhisperLocalStt>, locale: impl Into<String>) -> Self {
        Self {
            whisper,
            apple_speech: AppleSpeechStt::new(locale),
            initial_prompt: None,
            custom_vocabulary: None,
            rolling_context: Mutex::new(String::new()),
            loaded: false,
        }
    }

    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        let raw = language.into();
        let trimmed = raw.trim();
        let lang = if trimmed.is_empty() { "auto" } else { trimmed };
        if let Some(w) = self.whisper.take() {
            self.whisper = Some(w.with_language(lang));
        }
        if !lang.eq_ignore_ascii_case("auto") {
            let lower = lang.to_ascii_lowercase();
            if lower.contains('-') || lower.contains('_') {
                self.apple_speech.locale = lang.replace('_', "-");
            } else if lower == "es" && !self.apple_speech.locale.to_ascii_lowercase().starts_with("es") {
                self.apple_speech.locale = "es-ES".to_string();
            } else if lower == "en" && !self.apple_speech.locale.to_ascii_lowercase().starts_with("en") {
                self.apple_speech.locale = "en-US".to_string();
            }
        }
        self
    }

    pub fn with_custom_vocabulary(mut self, vocabulary: Option<String>) -> Self {
        let clean = vocabulary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        self.custom_vocabulary = clean.clone();
        if let Some(w) = self.whisper.take() {
            self.whisper = Some(w.with_custom_vocabulary(clean));
        }
        self
    }

    pub fn with_initial_prompt(mut self, prompt: Option<String>) -> Self {
        let clean = prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        self.initial_prompt = clean.clone();
        if let Some(w) = self.whisper.take() {
            self.whisper = Some(w.with_initial_prompt(clean));
        }
        self
    }

    pub fn uses_apple_speech_fallback(&self) -> bool {
        self.whisper.is_none()
    }
}

impl SttEngine for BundledLocalStt {
    fn load(&mut self) -> HelpyResult<()> {
        if let Ok(mut guard) = self.rolling_context.lock() {
            guard.clear();
        }
        if let Some(ref mut w) = self.whisper {
            if w.load().is_ok() {
                self.loaded = true;
                return Ok(());
            }
        }
        self.whisper = None;
        self.apple_speech.load()?;
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        if !self.loaded {
            return Err(HelpyError::Inference(
                "BundledLocalStt cannot transcribe before load()".to_string(),
            ));
        }
        if let Some(ref mut w) = self.whisper {
            match w.transcribe(burst) {
                Ok(text) => {
                    if !text.is_empty() {
                        append_rolling_context(&self.rolling_context, &text);
                    }
                    return Ok(text);
                }
                Err(err) => {
                    tracing::warn!("whisper local failed, falling back to Apple Speech: {err}");
                    self.apple_speech.load()?;
                }
            }
        }
        let raw = self.apple_speech.transcribe(burst)?;
        let cleaned = clean_whisper_output(&raw);
        if !cleaned.is_empty() {
            append_rolling_context(&self.rolling_context, &cleaned);
        }
        Ok(cleaned)
    }

    fn unload(&mut self) {
        if let Some(ref mut w) = self.whisper {
            w.unload();
        }
        self.apple_speech.unload();
        if let Ok(mut guard) = self.rolling_context.lock() {
            guard.clear();
        }
        self.loaded = false;
    }
}

fn combine_stt_prompt(
    initial_prompt: Option<&str>,
    custom_vocabulary: Option<&str>,
    rolling_context: &str,
) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(p) = initial_prompt.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(p);
    }
    if let Some(v) = custom_vocabulary.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(v);
    }
    let rolling = rolling_context.trim();
    if !rolling.is_empty() {
        parts.push(rolling);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(". "))
    }
}

fn append_rolling_context(ctx_mutex: &Mutex<String>, text: &str) {
    let addition = text.trim();
    if addition.is_empty() {
        return;
    }
    let Ok(mut guard) = ctx_mutex.lock() else {
        return;
    };
    if !guard.is_empty() {
        guard.push(' ');
    }
    guard.push_str(addition);

    let total_chars = guard.chars().count();
    if total_chars > MAX_ROLLING_CONTEXT_CHARS {
        let skip = total_chars - MAX_ROLLING_CONTEXT_CHARS;
        if let Some((byte_idx, _)) = guard.char_indices().nth(skip) {
            let tail = guard[byte_idx..].trim_start();
            *guard = tail.to_string();
        }
    }
}

/// Strips Whisper blank/non-speech markers, subtitle hallucinations, and consecutive
/// duplicate hallucinations, normalizing line breaks into clean prose.
pub fn clean_whisper_output(raw: &str) -> String {
    let mut lines_out: Vec<String> = Vec::new();
    let mut prev_line_norm = String::new();

    for line in raw.lines() {
        let stripped = strip_inline_whisper_markers(line);
        let trimmed = stripped.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_whisper_hallucination_line(trimmed) {
            continue;
        }
        let norm = normalize_hallucination_key(trimmed);
        if !norm.is_empty() && norm == prev_line_norm {
            continue;
        }
        prev_line_norm = norm;
        lines_out.push(trimmed.to_string());
    }

    let joined = lines_out.join(" ");
    let deduped_sentences = deduplicate_consecutive_sentences(&joined);
    collapse_repeated_word_runs(&deduped_sentences)
}

/// Strips Whisper blank/non-speech markers and normalizes line breaks into clean prose.
pub fn sanitize_whisper_output(raw: &str) -> String {
    clean_whisper_output(raw)
}

fn strip_inline_whisper_markers(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '[' || ch == '(' {
            let close = if ch == '[' { ']' } else { ')' };
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == close) {
                let tag: String = chars[i..=i + 1 + rel_end].iter().collect();
                if is_inline_non_speech_tag(&tag) {
                    i += 1 + rel_end + 1;
                    continue;
                }
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn is_inline_non_speech_tag(tag: &str) -> bool {
    let lower = tag.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "[blank_audio]"
            | "[silence]"
            | "(silence)"
            | "[music]"
            | "(music)"
            | "[musica]"
            | "(musica)"
            | "[m\u{00fa}sica]"
            | "(m\u{00fa}sica)"
            | "[applause]"
            | "(applause)"
            | "[laughter]"
            | "(laughter)"
            | "[inaudible]"
            | "(inaudible)"
            | "[no_speech]"
            | "[noise]"
            | "(noise)"
            | "[sound]"
            | "(sound)"
    ) || (lower.starts_with('[')
        && lower.ends_with(']')
        && (lower.contains("blank") || lower.contains("inaudible") || lower.contains("no_speech")))
}

fn is_whisper_hallucination_line(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    if is_inline_non_speech_tag(&lower) {
        return true;
    }
    let normalized = fold_spanish_accents(&lower);
    let cleaned_prefix = normalized
        .trim_matches(|c: char| !c.is_alphanumeric())
        .trim();
    cleaned_prefix.starts_with("subtitulos realizados por")
        || cleaned_prefix.starts_with("subtitulado por")
        || cleaned_prefix.starts_with("subtitulos por")
        || cleaned_prefix.starts_with("transcripcion realizada por")
        || cleaned_prefix.contains("amara.org")
}

fn fold_spanish_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{00e1}' | '\u{00e0}' => 'a',
            '\u{00e9}' | '\u{00e8}' => 'e',
            '\u{00ed}' | '\u{00ec}' => 'i',
            '\u{00f3}' | '\u{00f2}' => 'o',
            '\u{00fa}' | '\u{00fc}' | '\u{00f9}' => 'u',
            '\u{00f1}' => 'n',
            other => other,
        })
        .collect()
}

fn normalize_hallucination_key(s: &str) -> String {
    fold_spanish_accents(&s.to_ascii_lowercase())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c.is_ascii_punctuation())
        .to_string()
}

fn deduplicate_consecutive_sentences(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut sentences: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in trimmed.chars() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            let seg = current.trim().to_string();
            if !seg.is_empty() {
                sentences.push(seg);
            }
            current.clear();
        }
    }
    let rem = current.trim();
    if !rem.is_empty() {
        sentences.push(rem.to_string());
    }

    let mut out: Vec<String> = Vec::with_capacity(sentences.len());
    let mut prev_key = String::new();
    for seg in sentences {
        let key = normalize_hallucination_key(&seg);
        if !key.is_empty() && key == prev_key {
            continue;
        }
        prev_key = key;
        out.push(seg);
    }
    out.join(" ").trim().to_string()
}

fn collapse_repeated_word_runs(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 3 {
        return text.trim().to_string();
    }
    let mut out: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0usize;
    while i < words.len() {
        let key = normalize_hallucination_key(words[i]);
        let mut run_end = i + 1;
        if !key.is_empty() {
            while run_end < words.len() && normalize_hallucination_key(words[run_end]) == key {
                run_end += 1;
            }
        }
        if run_end - i >= 3 {
            out.push(words[i]);
        } else {
            out.extend_from_slice(&words[i..run_end]);
        }
        i = run_end;
    }
    out.join(" ")
}

fn build_multipart_whisper_payload(
    boundary: &str,
    model: &str,
    language: &str,
    prompt: Option<&str>,
    wav_bytes: &[u8],
) -> Vec<u8> {
    let mut payload = Vec::with_capacity(wav_bytes.len() + 512);

    append_multipart_text_field(&mut payload, boundary, "model", model);
    append_multipart_text_field(&mut payload, boundary, "response_format", "json");

    if !language.is_empty() && !language.eq_ignore_ascii_case("auto") {
        append_multipart_text_field(&mut payload, boundary, "language", language);
    }
    if let Some(prompt_text) = prompt.map(str::trim).filter(|s| !s.is_empty()) {
        append_multipart_text_field(&mut payload, boundary, "prompt", prompt_text);
    }

    payload.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    payload.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"chunk.wav\"\r\n",
    );
    payload.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    payload.extend_from_slice(wav_bytes);
    payload.extend_from_slice(b"\r\n");
    payload.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    payload
}

fn append_multipart_text_field(payload: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    payload.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    payload.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    payload.extend_from_slice(value.as_bytes());
    payload.extend_from_slice(b"\r\n");
}

fn is_loopback_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("https://localhost")
        || lower.starts_with("https://[::1]")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::secrets::InMemorySecretStore;

    struct RawHttpRequest {
        method_path: String,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    fn read_raw_http_request(stream: &mut std::net::TcpStream) -> RawHttpRequest {
        let mut buffer = Vec::new();
        let mut temp = [0u8; 2048];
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

        let mut body = buffer[header_end..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut temp).expect("read request body");
            assert!(n > 0, "unexpected EOF reading HTTP body");
            body.extend_from_slice(&temp[..n]);
        }
        body.truncate(content_length);

        RawHttpRequest {
            method_path,
            headers,
            body,
        }
    }

    #[test]
    fn v02_p1_groq_cloud_stt_uploads_multipart_wav_and_redacts_secrets() {
        let groq_secret = "helpy-groq-test-token-beta-5678";
        let secret_store: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        secret_store
            .set_secret("groq_api_key", groq_secret)
            .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock stt port");
        let addr = listener.local_addr().expect("local_addr");
        let endpoint_url = format!("http://{addr}/openai/v1/audio/transcriptions");

        let recorded = Arc::new(std::sync::Mutex::new(Vec::<RawHttpRequest>::new()));
        let recorded_clone = Arc::clone(&recorded);
        let secret_for_server = groq_secret.to_string();

        let server_handle = thread::spawn(move || {
            let replies = [
                (
                    "200 OK",
                    r#"{"text":"Confirmed Helpy roadmap and ScreenCaptureKit audio capture."}"#
                        .to_string(),
                ),
                (
                    "401 Unauthorized",
                    format!(r#"{{"error":"Invalid Authorization: Bearer {secret_for_server}"}}"#),
                ),
            ];
            for (status_line, body) in replies {
                let (mut stream, _) = listener.accept().expect("accept stt request");
                let req = read_raw_http_request(&mut stream);
                recorded_clone.lock().unwrap().push(req);

                let response = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream
                    .write_all(response.as_bytes())
                    .expect("write mock stt response");
                stream.flush().expect("flush mock stt response");
            }
        });

        let mut stt = CloudWhisperStt::new(
            endpoint_url,
            DEFAULT_GROQ_STT_MODEL,
            "groq_api_key",
            Arc::clone(&secret_store),
        )
        .with_language("en")
        .with_prompt(Some("Helpy, ScreenCaptureKit".to_string()));

        assert!(!stt.is_loaded());
        stt.load().unwrap();
        assert!(stt.is_loaded());

        let burst = SpeechBurst {
            speaker: Speaker::Me,
            start_ms: 0,
            end_ms: 1000,
            samples: vec![0.15f32; 16_000],
        };

        let transcript = stt.transcribe(&burst).unwrap();
        assert_eq!(
            transcript,
            "Confirmed Helpy roadmap and ScreenCaptureKit audio capture."
        );

        // Unloading clears loaded state and rejects subsequent transcription attempts
        stt.unload();
        assert!(!stt.is_loaded());
        assert!(matches!(
            stt.transcribe(&burst).unwrap_err(),
            HelpyError::Inference(_)
        ));

        // Reload and verify HTTP 401 error redacts secret cleanly
        stt.load().unwrap();
        let err = stt.transcribe(&burst).unwrap_err();
        let err_msg = err.to_string();
        assert!(!err_msg.contains(groq_secret));
        assert!(err_msg.contains("[REDACTED]"));

        server_handle.join().expect("mock stt server panicked");

        let requests = recorded.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0]
            .method_path
            .starts_with("POST /openai/v1/audio/transcriptions"));
        assert_eq!(
            requests[0].headers.get("authorization").map(String::as_str),
            Some("Bearer helpy-groq-test-token-beta-5678")
        );
        let content_type = requests[0]
            .headers
            .get("content-type")
            .expect("missing content-type");
        assert!(content_type.starts_with("multipart/form-data; boundary="));

        let body_lossy = String::from_utf8_lossy(&requests[0].body);
        assert!(body_lossy.contains("filename=\"chunk.wav\""));
        assert!(body_lossy.contains(DEFAULT_GROQ_STT_MODEL));
        assert!(body_lossy.contains("Helpy, ScreenCaptureKit"));
        assert!(requests[0].body.windows(4).any(|w| w == b"RIFF"));
    }

    #[test]
    fn v07_whisper_output_sanitizes_blank_markers_and_preserves_speech() {
        assert_eq!(sanitize_whisper_output("  [BLANK_AUDIO]\n[Silence]  "), "");
        assert_eq!(
            sanitize_whisper_output("[BLANK_AUDIO]\nHola equipo\n  vamos a lanzar Helpy.  \n(music)"),
            "Hola equipo vamos a lanzar Helpy."
        );
    }

    #[test]
    fn clean_whisper_output_strips_hallucinations_and_duplicates() {
        let raw = "[BLANK_AUDIO]\n[INAUDIBLE]\n(musica)\nSubt\u{00ed}tulos realizados por la comunidad de Amara.org\nBuenos d\u{00ed}as.\nBuenos d\u{00ed}as.\nRevisamos el roadmap.\nRevisamos el roadmap.\nsi si si si\n";
        let cleaned = clean_whisper_output(raw);
        assert_eq!(cleaned, "Buenos d\u{00ed}as. Revisamos el roadmap. si");
    }

    #[test]
    fn whisper_prompt_carryover_combines_initial_vocab_and_rolling_context() {
        let stt = WhisperLocalStt::new(
            WhisperModelVariant::LargeV3TurboQ5,
            WhisperBackend::WhisperCpp,
            "/tmp/whisper-cli",
            None,
        )
        .with_language("es")
        .with_initial_prompt(Some("Reunion de arquitectura".to_string()))
        .with_custom_vocabulary(Some("Helpy, ScreenCaptureKit".to_string()));

        assert_eq!(stt.language, "es");
        append_rolling_context(&stt.rolling_context, &"a".repeat(300));
        let rolling = stt.current_rolling_context();
        assert!(rolling.chars().count() <= MAX_ROLLING_CONTEXT_CHARS);

        let combined = stt.build_combined_prompt().unwrap();
        assert!(combined.contains("Reunion de arquitectura"));
        assert!(combined.contains("Helpy, ScreenCaptureKit"));
        assert!(combined.contains(&rolling));

        let bundled = BundledLocalStt::new(Some(stt), "en-US")
            .with_language("es")
            .with_custom_vocabulary(Some("Tauri, Qwen".to_string()))
            .with_initial_prompt(Some("Sprint sync".to_string()));
        assert_eq!(bundled.apple_speech.locale, "es-ES");
        assert_eq!(
            bundled.whisper.as_ref().unwrap().custom_vocabulary.as_deref(),
            Some("Tauri, Qwen")
        );
        assert_eq!(
            bundled.whisper.as_ref().unwrap().initial_prompt.as_deref(),
            Some("Sprint sync")
        );
    }
}
