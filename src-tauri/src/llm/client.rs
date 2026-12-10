use std::sync::Arc;
use std::time::Duration;

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::error::{HelpyError, HelpyResult};
use crate::llm::prompt::ChatMessage;
use crate::secrets::{redact_known_secrets, InMemorySecretStore, SecretStore};

/// Default local Ollama OpenAI-compatible base URL.
pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434/v1";

/// Default local Ollama quantized model configured for Helpy MVP.
pub const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5:7b-instruct-q4_K_M";

/// Alternate lightweight local Ollama model supported out of the box.
pub const GEMMA3_4B_MODEL: &str = "gemma3:4b";

/// Default OpenRouter API v1 base URL.
pub const DEFAULT_OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";

/// Default OpenRouter free router model identifier.
pub const OPENROUTER_FREE_MODEL: &str = "openrouter/free";

/// Default OpenRouter HTTP-Referer attribution header.
const OPENROUTER_REFERER: &str = "https://helpy.ai";

/// Default OpenRouter X-Title attribution header.
const OPENROUTER_TITLE: &str = "Helpy Desktop";

/// Supported LLM provider backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmBackend {
    Ollama,
    LlamaServer,
    OpenAiCompatibleRemote,
    OpenRouter,
}

/// Configuration for lazy LLM inference (holds no active client or loaded model).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmConfig {
    pub backend: LlmBackend,
    pub base_url: String,
    pub model: String,
    pub byok_secret_key: Option<String>,
    pub max_retries: usize,
    pub timeout_secs: u64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            backend: LlmBackend::Ollama,
            base_url: DEFAULT_OLLAMA_BASE_URL.to_string(),
            model: DEFAULT_OLLAMA_MODEL.to_string(),
            byok_secret_key: None,
            max_retries: 2,
            timeout_secs: 120,
        }
    }
}

impl LlmConfig {
    /// Creates a local Ollama configuration with `qwen2.5:7b-instruct-q4_K_M`, `gemma3:4b`, or another model tag.
    pub fn ollama(model: impl Into<String>) -> Self {
        Self {
            backend: LlmBackend::Ollama,
            model: model.into(),
            ..Self::default()
        }
    }

    /// Creates a local `llama-server` OpenAI-compatible configuration.
    pub fn llama_server(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            backend: LlmBackend::LlamaServer,
            base_url: base_url.into(),
            model: model.into(),
            byok_secret_key: None,
            max_retries: 2,
            timeout_secs: 120,
        }
    }

    /// Creates a BYOK remote OpenAI-compatible configuration referencing a key in `SecretStore`.
    pub fn openai_compatible_remote(
        base_url: impl Into<String>,
        model: impl Into<String>,
        byok_secret_key: impl Into<String>,
    ) -> Self {
        Self {
            backend: LlmBackend::OpenAiCompatibleRemote,
            base_url: base_url.into(),
            model: model.into(),
            byok_secret_key: Some(byok_secret_key.into()),
            max_retries: 2,
            timeout_secs: 120,
        }
    }

    /// Creates an OpenRouter configuration pinned to the free router (`openrouter/free`).
    pub fn openrouter_free(byok_secret_key: impl Into<String>) -> Self {
        Self::openrouter(OPENROUTER_FREE_MODEL, byok_secret_key)
    }

    /// Creates an OpenRouter configuration with the specified model and secret key name.
    pub fn openrouter(model: impl Into<String>, byok_secret_key: impl Into<String>) -> Self {
        Self {
            backend: LlmBackend::OpenRouter,
            base_url: DEFAULT_OPENROUTER_BASE_URL.to_string(),
            model: model.into(),
            byok_secret_key: Some(byok_secret_key.into()),
            max_retries: 2,
            timeout_secs: 120,
        }
    }

    /// Returns a concise lowercase identifier for this backend provider.
    pub fn provider_label(&self) -> &'static str {
        match self.backend {
            LlmBackend::Ollama => "ollama",
            LlmBackend::LlamaServer => "llama_server",
            LlmBackend::OpenAiCompatibleRemote => "openai_compatible_remote",
            LlmBackend::OpenRouter => "openrouter",
        }
    }
}

/// Raw assistant completion output returned by an `LlmProvider`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmRawResponse {
    pub content: String,
    pub model: Option<String>,
}

/// Trait implemented by LLM inference providers (HTTP OpenAI-compatible client or test mocks).
pub trait LlmProvider: Send + Sync {
    /// Executes a chat completion request with the provided messages and strict JSON Schema.
    fn generate_raw(
        &self,
        messages: &[ChatMessage],
        schema: &Value,
    ) -> HelpyResult<LlmRawResponse>;
}

/// Lazy OpenAI-compatible HTTP client supporting local Ollama (`keep_alive: "0"`),
/// `llama-server`, and BYOK remote endpoints.
#[derive(Clone)]
pub struct OpenAiCompatibleLlmClient {
    config: LlmConfig,
    secret_store: Arc<dyn SecretStore>,
}

impl std::fmt::Debug for OpenAiCompatibleLlmClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatibleLlmClient")
            .field("config", &self.config)
            .finish()
    }
}

impl OpenAiCompatibleLlmClient {
    /// Creates a lazy client that reads optional BYOK credentials from `secret_store` only at call time.
    pub fn new(config: LlmConfig, secret_store: Arc<dyn SecretStore>) -> Self {
        Self {
            config,
            secret_store,
        }
    }

    /// Creates a lazy client without any configured secrets (suitable for keyless local endpoints).
    pub fn without_secrets(config: LlmConfig) -> Self {
        Self {
            config,
            secret_store: Arc::new(InMemorySecretStore::new()),
        }
    }

    pub fn config(&self) -> &LlmConfig {
        &self.config
    }

    /// Resolves the target `/v1/chat/completions` endpoint URL from `config.base_url`.
    pub fn resolve_endpoint_url(&self) -> HelpyResult<String> {
        let trimmed = normalize_base_url(&self.config.base_url)?;
        if trimmed.ends_with("/chat/completions") {
            Ok(trimmed.to_string())
        } else {
            Ok(format!("{trimmed}/chat/completions"))
        }
    }

    /// Resolves the target `/models` endpoint URL from `config.base_url`.
    pub fn resolve_models_url(&self) -> HelpyResult<String> {
        let trimmed = normalize_base_url(&self.config.base_url)?;
        let base = trimmed
            .strip_suffix("/chat/completions")
            .unwrap_or(trimmed)
            .trim_end_matches('/');
        Ok(format!("{base}/models"))
    }

    /// Builds the OpenAI-compatible request JSON body with `response_format` enabled.
    pub fn build_request_body(&self, messages: &[ChatMessage], schema: &Value) -> Value {
        self.build_request_body_with_format(messages, schema, true)
    }

    /// Builds the OpenAI-compatible request JSON body with `response_format: { "type": "json_object" }`
    /// and `"keep_alive": "0"` for Ollama.
    pub fn build_request_body_with_json_object(&self, messages: &[ChatMessage]) -> Value {
        let mut body = self.build_request_body_with_format(messages, &Value::Null, false);
        if let Some(obj) = body.as_object_mut() {
            obj.insert(
                "response_format".to_string(),
                json!({ "type": "json_object" }),
            );
        }
        body
    }

    /// Builds the OpenAI-compatible request JSON body, optionally including `response_format`
    /// and adding `"keep_alive": "0"` for Ollama.
    pub fn build_request_body_with_format(
        &self,
        messages: &[ChatMessage],
        schema: &Value,
        include_response_format: bool,
    ) -> Value {
        let mut body = Map::new();
        body.insert("model".to_string(), Value::String(self.config.model.clone()));
        body.insert(
            "messages".to_string(),
            serde_json::to_value(messages).unwrap_or_else(|_| Value::Array(Vec::new())),
        );
        body.insert("temperature".to_string(), json!(0.25));
        body.insert("max_tokens".to_string(), json!(2048));
        body.insert("stream".to_string(), Value::Bool(false));
        if include_response_format {
            body.insert(
                "response_format".to_string(),
                json!({
                    "type": "json_schema",
                    "json_schema": {
                        "name": "meeting_insights",
                        "strict": true,
                        "schema": schema
                    }
                }),
            );
        }

        if self.config.backend == LlmBackend::Ollama {
            body.insert("keep_alive".to_string(), Value::String("0".to_string()));
        }

        Value::Object(body)
    }

    /// Performs a GET request to `{base_url}/models` to verify connectivity and credentials.
    pub fn test_connection(&self) -> HelpyResult<String> {
        let models_url = self.resolve_models_url()?;
        let api_key = self.resolve_api_key_at_call_time()?;
        let timeout_secs = self.config.timeout_secs.clamp(1, 30);
        let backend = self.config.backend;
        let model = self.config.model.clone();

        let handle = std::thread::Builder::new()
            .name("helpy-llm-test".to_string())
            .spawn(move || -> HelpyResult<String> {
                let secret_refs: Vec<&str> = api_key.as_deref().into_iter().collect();
                let client = build_http_client(&models_url, timeout_secs, &secret_refs)?;

                let mut req = client.get(&models_url);
                if let Some(ref key) = api_key {
                    req = req.bearer_auth(key);
                }
                if backend == LlmBackend::OpenRouter {
                    req = req
                        .header("HTTP-Referer", OPENROUTER_REFERER)
                        .header("X-Title", OPENROUTER_TITLE);
                }

                let response = req.send().map_err(|err| {
                    HelpyError::Llm(format!(
                        "LLM connection test failed: {}",
                        redact_known_secrets(&err.to_string(), &secret_refs)
                    ))
                })?;

                let status = response.status();
                let response_text = response.text().map_err(|err| {
                    HelpyError::Llm(format!(
                        "failed to read LLM connection test response: {}",
                        redact_known_secrets(&err.to_string(), &secret_refs)
                    ))
                })?;

                if !status.is_success() {
                    let safe_body = redact_known_secrets(&response_text, &secret_refs);
                    let truncated: String = safe_body.chars().take(512).collect();
                    return Err(HelpyError::Llm(format!(
                        "LLM connection test returned HTTP {status}: {truncated}"
                    )));
                }

                let model_count = serde_json::from_str::<Value>(&response_text)
                    .ok()
                    .and_then(|v| v.get("data").and_then(Value::as_array).map(Vec::len));

                match model_count {
                    Some(count) => Ok(format!(
                        "Connected to {models_url} (HTTP {status}, {count} models available, configured model: {model})"
                    )),
                    None => Ok(format!(
                        "Connected to {models_url} (HTTP {status}, configured model: {model})"
                    )),
                }
            })
            .map_err(|err| {
                HelpyError::Llm(format!("failed to spawn LLM test thread: {err}"))
            })?;

        handle
            .join()
            .map_err(|_| HelpyError::Llm("LLM connection test thread panicked".to_string()))?
    }

    fn resolve_api_key_at_call_time(&self) -> HelpyResult<Option<String>> {
        let Some(ref secret_key) = self.config.byok_secret_key else {
            return Ok(None);
        };
        let key_trimmed = secret_key.trim();
        if key_trimmed.is_empty() {
            return Ok(None);
        }

        match self.secret_store.get_secret(key_trimmed)? {
            Some(secret) if !secret.trim().is_empty() => Ok(Some(secret)),
            _ => Err(HelpyError::SecretStore(format!(
                "missing BYOK API key in secret store for key '{key_trimmed}'"
            ))),
        }
    }
}

impl LlmProvider for OpenAiCompatibleLlmClient {
    fn generate_raw(
        &self,
        messages: &[ChatMessage],
        schema: &Value,
    ) -> HelpyResult<LlmRawResponse> {
        if self.config.model.trim().is_empty() {
            return Err(HelpyError::Validation(
                "LLM model name cannot be empty".to_string(),
            ));
        }

        let endpoint_url = self.resolve_endpoint_url()?;
        let use_structured_schema = !schema.is_null()
            && schema
                .as_object()
                .map_or(true, |obj| !obj.is_empty());
        let prefer_json_object_only =
            use_structured_schema && self.config.backend == LlmBackend::LlamaServer;
        let payload_with_format = if prefer_json_object_only {
            self.build_request_body_with_json_object(messages)
        } else {
            self.build_request_body_with_format(messages, schema, use_structured_schema)
        };
        let payload_json_object = self.build_request_body_with_json_object(messages);
        let payload_without_format = self.build_request_body_with_format(messages, schema, false);
        let api_key = self.resolve_api_key_at_call_time()?;
        let timeout_secs = if self.config.timeout_secs == 0 {
            120
        } else {
            self.config.timeout_secs
        };
        let backend = self.config.backend;
        let model_name = self.config.model.clone();

        tracing::info!(
            backend = ?backend,
            model = %model_name,
            has_byok_auth = api_key.is_some(),
            "invoking lazy LLM completion request"
        );

        // Execute blocking HTTP client on a dedicated OS thread so callers inside an async
        // Tokio runtime never panic when `reqwest::blocking::Client` is dropped.
        let handle = std::thread::Builder::new()
            .name("helpy-llm-http".to_string())
            .spawn(move || -> HelpyResult<LlmRawResponse> {
                let secret_refs: Vec<&str> = api_key.as_deref().into_iter().collect();
                let client = build_http_client(&endpoint_url, timeout_secs, &secret_refs)?;

                let (status, response_text) = send_chat_completion_request(
                    &client,
                    &endpoint_url,
                    backend,
                    api_key.as_deref(),
                    &payload_with_format,
                    &secret_refs,
                )?;

                if status.is_success() {
                    return parse_chat_completion_response(&response_text, &secret_refs);
                }

                if use_structured_schema
                    && should_fallback_without_response_format(status, &response_text)
                {
                    tracing::warn!(
                        backend = ?backend,
                        model = %model_name,
                        status = %status,
                        "endpoint rejected json_schema response_format; retrying with json_object"
                    );
                    let (json_obj_status, json_obj_text) = send_chat_completion_request(
                        &client,
                        &endpoint_url,
                        backend,
                        api_key.as_deref(),
                        &payload_json_object,
                        &secret_refs,
                    )?;
                    if json_obj_status.is_success() {
                        return parse_chat_completion_response(&json_obj_text, &secret_refs);
                    }

                    if should_fallback_without_response_format(json_obj_status, &json_obj_text) {
                        tracing::warn!(
                            backend = ?backend,
                            model = %model_name,
                            status = %json_obj_status,
                            "endpoint rejected json_object response_format; retrying without response_format"
                        );
                        let (retry_status, retry_text) = send_chat_completion_request(
                            &client,
                            &endpoint_url,
                            backend,
                            api_key.as_deref(),
                            &payload_without_format,
                            &secret_refs,
                        )?;
                        if retry_status.is_success() {
                            return parse_chat_completion_response(&retry_text, &secret_refs);
                        }
                        let safe_body = redact_known_secrets(&retry_text, &secret_refs);
                        let truncated: String = safe_body.chars().take(512).collect();
                        return Err(HelpyError::Llm(format!(
                            "LLM endpoint returned HTTP {retry_status}: {truncated}"
                        )));
                    }

                    let safe_body = redact_known_secrets(&json_obj_text, &secret_refs);
                    let truncated: String = safe_body.chars().take(512).collect();
                    return Err(HelpyError::Llm(format!(
                        "LLM endpoint returned HTTP {json_obj_status}: {truncated}"
                    )));
                }

                let safe_body = redact_known_secrets(&response_text, &secret_refs);
                let truncated: String = safe_body.chars().take(512).collect();
                Err(HelpyError::Llm(format!(
                    "LLM endpoint returned HTTP {status}: {truncated}"
                )))
            })
            .map_err(|err| {
                HelpyError::Llm(format!("failed to spawn LLM HTTP thread: {err}"))
            })?;

        handle
            .join()
            .map_err(|_| HelpyError::Llm("LLM HTTP worker thread panicked".to_string()))?
    }
}

fn normalize_base_url(base_url: &str) -> HelpyResult<&str> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(HelpyError::Validation(
            "LLM base_url cannot be empty".to_string(),
        ));
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(HelpyError::Validation(
            "LLM base_url must start with http:// or https://".to_string(),
        ));
    }
    Ok(trimmed)
}

fn build_http_client(
    target_url: &str,
    timeout_secs: u64,
    secret_refs: &[&str],
) -> HelpyResult<Client> {
    let mut builder = Client::builder().timeout(Duration::from_secs(timeout_secs));
    if is_loopback_url(target_url) {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|err| {
        HelpyError::Llm(format!(
            "failed to construct HTTP client: {}",
            redact_known_secrets(&err.to_string(), secret_refs)
        ))
    })
}

fn send_chat_completion_request(
    client: &Client,
    endpoint_url: &str,
    backend: LlmBackend,
    api_key: Option<&str>,
    payload: &Value,
    secret_refs: &[&str],
) -> HelpyResult<(reqwest::StatusCode, String)> {
    let mut req = client.post(endpoint_url).json(payload);
    if let Some(key) = api_key {
        req = req.bearer_auth(key);
    }
    if backend == LlmBackend::OpenRouter {
        req = req
            .header("HTTP-Referer", OPENROUTER_REFERER)
            .header("X-Title", OPENROUTER_TITLE);
    }

    let response = req.send().map_err(|err| {
        HelpyError::Llm(format!(
            "LLM HTTP request failed: {}",
            redact_known_secrets(&err.to_string(), secret_refs)
        ))
    })?;

    let status = response.status();
    let response_text = response.text().map_err(|err| {
        HelpyError::Llm(format!(
            "failed to read LLM response body: {}",
            redact_known_secrets(&err.to_string(), secret_refs)
        ))
    })?;

    Ok((status, response_text))
}

fn should_fallback_without_response_format(status: reqwest::StatusCode, body: &str) -> bool {
    let code = status.as_u16();
    if code != 400 && code != 422 && code != 500 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    lower.contains("response_format")
        || lower.contains("json_schema")
        || lower.contains("structured")
        || lower.contains("unsupported")
        || lower.contains("grammar")
        || lower.contains("schema")
        || lower.contains("invalid")
        || lower.contains("json")
}

fn parse_chat_completion_response(
    response_text: &str,
    secret_refs: &[&str],
) -> HelpyResult<LlmRawResponse> {
    let parsed: Value = serde_json::from_str(response_text).map_err(|err| {
        HelpyError::Llm(format!(
            "LLM endpoint returned invalid JSON envelope: {}",
            redact_known_secrets(&err.to_string(), secret_refs)
        ))
    })?;

    let model = parsed
        .get("model")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    if let Some(content) = parsed
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|msg| msg.get("content"))
        .and_then(Value::as_str)
    {
        return Ok(LlmRawResponse {
            content: content.to_string(),
            model,
        });
    }

    // Fallback for Ollama native /api/chat response shape if targeted directly.
    if let Some(content) = parsed
        .get("message")
        .and_then(|msg| msg.get("content"))
        .and_then(Value::as_str)
    {
        return Ok(LlmRawResponse {
            content: content.to_string(),
            model,
        });
    }

    Err(HelpyError::Llm(
        "LLM response envelope missing choices[0].message.content".to_string(),
    ))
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
