pub mod dispatch;
pub mod email;
pub mod jira;
pub mod linear;
pub mod markdown;
pub mod oauth_v1;
pub mod slack;
pub mod teams;
pub mod telegram;
pub mod webhook;
pub mod whatsapp;

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use serde::{Deserialize, Serialize};

use crate::domain::Connector;
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::{ActionOwner, ActionPriority, MeetingInsights, SuggestionType};
use crate::secrets::{redact_known_secrets, SecretStore};

pub use dispatch::{
    compute_idempotency_key, compute_payload_hash, DispatchManager, DEFAULT_DISPATCH_MAX_RETRIES,
};
pub use email::{EmailConfig, EmailConnector, EmailDraftConfig, SmtpConfig, SmtpTlsMode};
pub use jira::{JiraConfig, JiraConnector};
pub use linear::{LinearConfig, LinearConnector, DEFAULT_LINEAR_GRAPHQL_URL};
pub use markdown::{MarkdownConfig, MarkdownObsidianConnector};
pub use oauth_v1::{
    GmailOAuthScaffold, MicrosoftGraphOAuthScaffold, OAuthConnectorScaffold, OAuthPkceConfig,
    OAuthPkceProvider, PkceChallenge,
};
pub use slack::{SlackWebhookConfig, SlackWebhookConnector};
pub use teams::{TeamsWebhookConfig, TeamsWebhookConnector};
pub use telegram::{escape_markdown_v2, TelegramConfig, TelegramConnector, DEFAULT_TELEGRAM_API_BASE};
pub use webhook::{sign_webhook_payload, GenericWebhookConfig, GenericWebhookConnector};
pub use whatsapp::{WhatsAppConfig, WhatsAppConnector, WhatsAppDriver};

/// Default HTTP timeout in seconds for external delivery requests.
pub const DEFAULT_HTTP_TIMEOUT_SECS: u64 = 15;

/// Canonical meeting export input passed to any `DeliveryConnector`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingExportPayload {
    pub meeting_id: String,
    pub title: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub manual_notes: String,
    pub insights: MeetingInsights,
    #[serde(default)]
    pub rendered_override: Option<String>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub force: bool,
}

/// Receipt returned after previewing (dry-run) or delivering a meeting export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchReceipt {
    pub connector_id: String,
    pub external_id: Option<String>,
    pub summary: String,
    pub dry_run: bool,
    pub preview_body: String,
    pub artifacts: Vec<String>,
}

/// Unified interface implemented by all Level 1 and Level 2 delivery connectors.
pub trait DeliveryConnector: Send + Sync {
    /// Returns the persisted connector ID.
    fn id(&self) -> &str;

    /// Validates static configuration before preview or live delivery.
    fn validate_config(&self) -> HelpyResult<()>;

    /// Renders a human-readable preview (respecting `payload.rendered_override` if set).
    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String>;

    /// Executes delivery (or returns a safe preview receipt when `payload.dry_run` is true).
    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt>;
}

/// Supported Level 1 and Level 2 connector types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorType {
    Telegram,
    SlackWebhook,
    TeamsWebhook,
    Smtp,
    EmailDraft,
    Markdown,
    Webhook,
    Whatsapp,
    GmailOauth,
    GraphOauth,
    Linear,
    Jira,
}

impl ConnectorType {
    /// Returns the canonical snake_case wire string stored in `connectors.type`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Telegram => "telegram",
            Self::SlackWebhook => "slack_webhook",
            Self::TeamsWebhook => "teams_webhook",
            Self::Smtp => "smtp",
            Self::EmailDraft => "email_draft",
            Self::Markdown => "markdown",
            Self::Webhook => "webhook",
            Self::Whatsapp => "whatsapp",
            Self::GmailOauth => "gmail_oauth",
            Self::GraphOauth => "graph_oauth",
            Self::Linear => "linear",
            Self::Jira => "jira",
        }
    }
}

impl fmt::Display for ConnectorType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ConnectorType {
    type Err = HelpyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "telegram" => Ok(Self::Telegram),
            "slack_webhook" => Ok(Self::SlackWebhook),
            "teams_webhook" => Ok(Self::TeamsWebhook),
            "smtp" => Ok(Self::Smtp),
            "email_draft" => Ok(Self::EmailDraft),
            "markdown" => Ok(Self::Markdown),
            "webhook" => Ok(Self::Webhook),
            "whatsapp" => Ok(Self::Whatsapp),
            "gmail_oauth" => Ok(Self::GmailOauth),
            "graph_oauth" => Ok(Self::GraphOauth),
            "linear" => Ok(Self::Linear),
            "jira" => Ok(Self::Jira),
            other => Err(HelpyError::Validation(format!(
                "unsupported connector type: {other}"
            ))),
        }
    }
}

/// Factory that constructs concrete `DeliveryConnector` drivers from persisted metadata and `SecretStore`.
pub struct ConnectorFactory;

impl ConnectorFactory {
    /// Builds a `DeliveryConnector` from a database `Connector` record without storing secrets in SQLite.
    pub fn build(
        connector: &Connector,
        secrets: &Arc<dyn SecretStore>,
    ) -> HelpyResult<Box<dyn DeliveryConnector>> {
        if connector.id.trim().is_empty() {
            return Err(HelpyError::Validation(
                "connector id cannot be empty".to_string(),
            ));
        }

        let kind = ConnectorType::from_str(&connector.connector_type)?;
        let id = connector.id.clone();
        let store = Arc::clone(secrets);

        match kind {
            ConnectorType::Telegram => {
                let config: TelegramConfig = parse_config(&connector.config_json, "telegram")?;
                Ok(Box::new(TelegramConnector::new(id, config, store)))
            }
            ConnectorType::SlackWebhook => {
                let config: SlackWebhookConfig =
                    parse_config(&connector.config_json, "slack_webhook")?;
                Ok(Box::new(SlackWebhookConnector::new(id, config, store)))
            }
            ConnectorType::TeamsWebhook => {
                let config: TeamsWebhookConfig =
                    parse_config(&connector.config_json, "teams_webhook")?;
                Ok(Box::new(TeamsWebhookConnector::new(id, config, store)))
            }
            ConnectorType::Smtp => {
                let config: SmtpConfig = parse_config(&connector.config_json, "smtp")?;
                Ok(Box::new(EmailConnector::smtp(id, config, store)))
            }
            ConnectorType::EmailDraft => {
                let config: EmailDraftConfig =
                    parse_config(&connector.config_json, "email_draft")?;
                Ok(Box::new(EmailConnector::draft(id, config)))
            }
            ConnectorType::Markdown => {
                let config: MarkdownConfig = parse_config(&connector.config_json, "markdown")?;
                Ok(Box::new(MarkdownObsidianConnector::new(id, config)))
            }
            ConnectorType::Webhook => {
                let config: GenericWebhookConfig =
                    parse_config(&connector.config_json, "webhook")?;
                Ok(Box::new(GenericWebhookConnector::new(id, config, store)))
            }
            ConnectorType::Whatsapp => {
                let config: WhatsAppConfig = parse_config(&connector.config_json, "whatsapp")?;
                Ok(Box::new(WhatsAppConnector::new(id, config, store)))
            }
            ConnectorType::GmailOauth => {
                let config: OAuthPkceConfig =
                    parse_config(&connector.config_json, "gmail_oauth")?;
                Ok(Box::new(OAuthConnectorScaffold::gmail(id, config)))
            }
            ConnectorType::GraphOauth => {
                let config: OAuthPkceConfig =
                    parse_config(&connector.config_json, "graph_oauth")?;
                Ok(Box::new(OAuthConnectorScaffold::microsoft_graph(id, config)))
            }
            ConnectorType::Linear => {
                let config: LinearConfig = parse_config(&connector.config_json, "linear")?;
                Ok(Box::new(LinearConnector::new(id, config, store)))
            }
            ConnectorType::Jira => {
                let config: JiraConfig = parse_config(&connector.config_json, "jira")?;
                Ok(Box::new(JiraConnector::new(id, config, store)))
            }
        }
    }
}

fn parse_config<T: for<'de> Deserialize<'de>>(config_json: &str, kind: &str) -> HelpyResult<T> {
    serde_json::from_str::<T>(config_json).map_err(|err| {
        HelpyError::Validation(format!("invalid {kind} connector config JSON: {err}"))
    })
}

/// Resolves an optional `rendered_override` or delegates to a default formatter.
pub(crate) fn resolve_preview_body(
    payload: &MeetingExportPayload,
    default_render: impl FnOnce(&MeetingExportPayload) -> String,
) -> String {
    match payload.rendered_override.as_deref() {
        Some(custom) => custom.to_string(),
        None => default_render(payload),
    }
}

/// Formats a clean human-readable Markdown summary for a `MeetingExportPayload`.
pub(crate) fn format_meeting_summary_markdown(payload: &MeetingExportPayload) -> String {
    let mut lines = Vec::new();
    let title = effective_title(payload);
    lines.push(format!("# {title}"));
    lines.push(String::new());
    lines.push(format!("Date: {}", format_utc_timestamp(payload.started_at)));
    lines.push(String::new());
    lines.push("## Executive Summary".to_string());
    lines.push(payload.insights.executive_summary.trim().to_string());

    if !payload.insights.key_decisions.is_empty() {
        lines.push(String::new());
        lines.push("## Key Decisions".to_string());
        for decision in &payload.insights.key_decisions {
            lines.push(format!("- {}", decision.trim()));
        }
    }

    if !payload.insights.action_items.is_empty() {
        lines.push(String::new());
        lines.push("## Action Items".to_string());
        for item in &payload.insights.action_items {
            let priority = format_priority(item.priority);
            let owner = format_owner(item.owner);
            let due = item
                .due_hint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|d| format!(", due: {d}"))
                .unwrap_or_default();
            lines.push(format!(
                "- [ ] [{priority}] {} (owner: {owner}{due})",
                item.task.trim()
            ));
        }
    }

    if !payload.insights.follow_up_suggestions.is_empty() {
        lines.push(String::new());
        lines.push("## Follow-up Suggestions".to_string());
        for suggestion in &payload.insights.follow_up_suggestions {
            lines.push(format!(
                "- [{}] {}: {}",
                format_suggestion_type(suggestion.kind),
                suggestion.title.trim(),
                suggestion.suggested_content.trim()
            ));
        }
    }

    if !payload.insights.open_questions.is_empty() {
        lines.push(String::new());
        lines.push("## Open Questions".to_string());
        for question in &payload.insights.open_questions {
            lines.push(format!("- {}", question.trim()));
        }
    }

    if !payload.manual_notes.trim().is_empty() {
        lines.push(String::new());
        lines.push("## Manual Notes".to_string());
        lines.push(payload.manual_notes.trim().to_string());
    }

    lines.join("\n")
}

pub(crate) fn effective_title(payload: &MeetingExportPayload) -> &str {
    let trimmed = payload.title.trim();
    if trimmed.is_empty() {
        payload.insights.title.trim()
    } else {
        trimmed
    }
}

pub(crate) fn format_utc_timestamp(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| ts.to_string())
}

pub(crate) fn format_utc_date(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "1970-01-01".to_string())
}

pub(crate) fn format_owner(owner: ActionOwner) -> &'static str {
    match owner {
        ActionOwner::Me => "me",
        ActionOwner::Other => "other",
        ActionOwner::Unassigned => "unassigned",
    }
}

pub(crate) fn format_priority(priority: ActionPriority) -> &'static str {
    match priority {
        ActionPriority::High => "high",
        ActionPriority::Medium => "medium",
        ActionPriority::Low => "low",
    }
}

pub(crate) fn format_suggestion_type(kind: SuggestionType) -> &'static str {
    match kind {
        SuggestionType::EmailDraft => "email_draft",
        SuggestionType::ChatMessage => "chat_message",
        SuggestionType::QuestionUnresolved => "question_unresolved",
        SuggestionType::RiskAlert => "risk_alert",
    }
}

pub(crate) fn sanitize_filename_slug(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "meeting".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

pub(crate) fn validate_http_url(url: &str, label: &str) -> HelpyResult<()> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(HelpyError::Validation(format!("{label} cannot be empty")));
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(HelpyError::Validation(format!(
            "{label} must start with http:// or https://"
        )));
    }
    Ok(())
}

pub(crate) fn load_required_secret(
    store: &Arc<dyn SecretStore>,
    secret_key: &str,
    label: &str,
) -> HelpyResult<String> {
    let key = secret_key.trim();
    if key.is_empty() {
        return Err(HelpyError::Validation(format!(
            "{label} secret key cannot be empty"
        )));
    }
    match store.get_secret(key)? {
        Some(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(HelpyError::SecretStore(format!(
            "missing {label} secret in store for key '{key}'"
        ))),
    }
}

/// HTTP POST response returned by `post_json_with_secrets`.
#[derive(Debug, Clone)]
pub(crate) struct HttpPostResponse {
    pub body: String,
}

/// Executes a blocking JSON HTTP POST on a dedicated OS thread with automatic secret redaction.
pub(crate) fn post_json_with_secrets(
    url: &str,
    headers: Vec<(String, String)>,
    body_bytes: Vec<u8>,
    timeout_secs: u64,
    secret_refs: Vec<String>,
) -> HelpyResult<HttpPostResponse> {
    let target_url = url.to_string();
    let timeout = timeout_secs.max(1);

    let handle = std::thread::Builder::new()
        .name("helpy-connector-http".to_string())
        .spawn(move || -> HelpyResult<HttpPostResponse> {
            let refs: Vec<&str> = secret_refs.iter().map(String::as_str).collect();

            let mut builder = Client::builder().timeout(Duration::from_secs(timeout));
            if is_loopback_url(&target_url) {
                builder = builder.no_proxy();
            }
            let client = builder.build().map_err(|err| {
                HelpyError::Connector(format!(
                    "failed to build HTTP client: {}",
                    redact_known_secrets(&err.to_string(), &refs)
                ))
            })?;

            let mut header_map = HeaderMap::new();
            header_map.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            for (name, value) in headers {
                let header_name = HeaderName::from_bytes(name.trim().as_bytes()).map_err(|err| {
                    HelpyError::Validation(format!("invalid HTTP header name '{name}': {err}"))
                })?;
                let header_val = HeaderValue::from_str(&value).map_err(|err| {
                    HelpyError::Validation(format!(
                        "invalid HTTP header value for '{name}': {}",
                        redact_known_secrets(&err.to_string(), &refs)
                    ))
                })?;
                header_map.insert(header_name, header_val);
            }

            let response = client
                .post(&target_url)
                .headers(header_map)
                .body(body_bytes)
                .send()
                .map_err(|err| {
                    HelpyError::Connector(format!(
                        "HTTP delivery request failed: {}",
                        redact_known_secrets(&err.to_string(), &refs)
                    ))
                })?;

            let status = response.status();
            let text = response.text().map_err(|err| {
                HelpyError::Connector(format!(
                    "failed to read HTTP delivery response: {}",
                    redact_known_secrets(&err.to_string(), &refs)
                ))
            })?;

            if !status.is_success() {
                let safe_body = redact_known_secrets(&text, &refs);
                let truncated: String = safe_body.chars().take(512).collect();
                return Err(HelpyError::Connector(format!(
                    "HTTP {status} delivery error: {truncated}"
                )));
            }

            Ok(HttpPostResponse { body: text })
        })
        .map_err(|err| {
            HelpyError::Connector(format!("failed to spawn connector HTTP worker: {err}"))
        })?;

    handle
        .join()
        .map_err(|_| HelpyError::Connector("connector HTTP worker thread panicked".to_string()))?
}

pub(crate) fn is_loopback_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("https://localhost")
        || lower.starts_with("https://[::1]")
}

pub(crate) fn is_transient_connector_error(err: &HelpyError) -> bool {
    match err {
        HelpyError::Io(_) => true,
        HelpyError::Connector(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("http 400")
                || lower.contains("http 401")
                || lower.contains("http 403")
                || lower.contains("http 404")
                || lower.contains("http 422")
                || lower.contains("not yet authenticated")
            {
                return false;
            }
            lower.contains("http 408")
                || lower.contains("http 429")
                || lower.contains("http 5")
                || lower.contains("timed out")
                || lower.contains("timeout")
                || lower.contains("connection")
                || lower.contains("smtp transport error")
                || lower.contains("request failed")
        }
        _ => false,
    }
}

/// Extracts any SecretStore key names referenced in a connector's `config_json` for defense-in-depth redaction.
pub(crate) fn extract_referenced_secret_keys(config_json: &str) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(config_json) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    const CANDIDATE_FIELDS: &[&str] = &[
        "secret_key",
        "webhook_secret_key",
        "password_secret_key",
        "signing_secret_key",
        "api_key_secret_key",
        "access_token_secret_key",
        "token_secret_key",
    ];
    for field in CANDIDATE_FIELDS {
        if let Some(key) = val.get(*field).and_then(serde_json::Value::as_str) {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                keys.push(trimmed.to_string());
            }
        }
    }
    keys
}

/// Expands a secret value (especially a secret webhook URL) into the full value plus
/// non-trivial secret path/query token variants so partial echoes are also redacted.
pub(crate) fn expand_secret_variants(secret: &str) -> Vec<String> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut variants = vec![trimmed.to_string()];
    if let Some(scheme_pos) = trimmed.find("://") {
        let after_scheme = &trimmed[scheme_pos + 3..];
        if let Some(path_pos) = after_scheme.find('/') {
            let path_and_query = &after_scheme[path_pos..];
            if path_and_query.len() >= 8 {
                variants.push(path_and_query.to_string());
            }
            let path_only = path_and_query.split('?').next().unwrap_or("");
            for seg in path_only.split('/') {
                if seg.len() >= 12 {
                    variants.push(seg.to_string());
                }
            }
            if let Some((_, query)) = path_and_query.split_once('?') {
                for pair in query.split('&') {
                    if let Some((_, val)) = pair.split_once('=') {
                        if val.len() >= 8 {
                            variants.push(val.to_string());
                        }
                    }
                }
            }
        }
    }
    variants
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use hmac::{Hmac, Mac};
    use serde_json::{json, Value};
    use sha2::Sha256;
    use tempfile::tempdir;

    use super::*;
    use crate::db::Database;
    use crate::domain::{Connector, DispatchStatus, MeetingStatus};
    use crate::llm::schema::{
        ActionItem, ActionOwner, ActionPriority, FollowUpSuggestion, MeetingInsights,
        MeetingLanguage, SuggestionType,
    };
    use crate::secrets::InMemorySecretStore;

    #[derive(Debug, Clone)]
    struct RecordedRequest {
        method_path: String,
        headers: HashMap<String, String>,
        raw_body: Vec<u8>,
    }

    impl RecordedRequest {
        fn json_body(&self) -> Value {
            serde_json::from_slice(&self.raw_body).unwrap_or(Value::Null)
        }
    }

    struct MockHttpReply {
        status_line: &'static str,
        body: String,
    }

    struct MockConnectorServer {
        base_url: String,
        requests: Arc<Mutex<Vec<RecordedRequest>>>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl MockConnectorServer {
        fn start(replies: Vec<MockHttpReply>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback port");
            let addr = listener.local_addr().expect("local_addr");
            let base_url = format!("http://{addr}");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let requests_clone = Arc::clone(&requests);

            let handle = thread::spawn(move || {
                for reply in replies {
                    let (mut stream, _) = listener.accept().expect("accept HTTP request");
                    let req = read_raw_http_request(&mut stream);
                    requests_clone.lock().unwrap().push(req);

                    let response = format!(
                        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        reply.status_line,
                        reply.body.len(),
                        reply.body
                    );
                    stream.write_all(response.as_bytes()).expect("write response");
                    stream.flush().expect("flush response");
                }
            });

            Self {
                base_url,
                requests,
                handle: Some(handle),
            }
        }

        fn requests(&self) -> Vec<RecordedRequest> {
            self.requests.lock().unwrap().clone()
        }

        fn join(mut self) {
            if let Some(h) = self.handle.take() {
                h.join().expect("mock server thread panicked");
            }
        }
    }

    impl Drop for MockConnectorServer {
        fn drop(&mut self) {
            if let Some(h) = self.handle.take() {
                if h.is_finished() {
                    let _ = h.join();
                }
            }
        }
    }

    fn read_raw_http_request(stream: &mut std::net::TcpStream) -> RecordedRequest {
        let mut buffer = Vec::new();
        let mut temp = [0u8; 1024];
        let header_end;

        loop {
            let n = stream.read(&mut temp).expect("read headers");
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
            let n = stream.read(&mut temp).expect("read body");
            assert!(n > 0, "unexpected EOF reading HTTP body");
            body_bytes.extend_from_slice(&temp[..n]);
        }
        body_bytes.truncate(content_length);

        RecordedRequest {
            method_path,
            headers,
            raw_body: body_bytes,
        }
    }

    fn sample_payload() -> MeetingExportPayload {
        MeetingExportPayload {
            meeting_id: "mtg-p4-001".to_string(),
            title: "Platform Architecture & Release Sync (v1.0)!".to_string(),
            started_at: 1_700_000_000,
            ended_at: Some(1_700_001_800),
            manual_notes: "Check *priority* [items] #1 + deploy!".to_string(),
            insights: MeetingInsights {
                title: "Platform Architecture & Release Sync (v1.0)!".to_string(),
                language: MeetingLanguage::En,
                executive_summary:
                    "Aligned on local-first capture_v2, Keychain secrets, and idempotent dispatch."
                        .to_string(),
                key_decisions: vec![
                    "Store secrets only in OS Keychain (~100% zero SQLite secrets)".to_string(),
                    "Use Adaptive Card v1.4 for Teams".to_string(),
                ],
                action_items: vec![
                    ActionItem {
                        task: "Verify HMAC-SHA256 webhook signature".to_string(),
                        owner: ActionOwner::Me,
                        due_hint: Some("Friday".to_string()),
                        priority: ActionPriority::High,
                    },
                    ActionItem {
                        task: "Test Obsidian vault export".to_string(),
                        owner: ActionOwner::Other,
                        due_hint: None,
                        priority: ActionPriority::Medium,
                    },
                ],
                follow_up_suggestions: vec![FollowUpSuggestion {
                    kind: SuggestionType::EmailDraft,
                    title: "Send recap to engineering".to_string(),
                    suggested_content: "Please review the attached release checklist.".to_string(),
                }],
                open_questions: vec!["Should we enable auto_dispatch by default?".to_string()],
                ..Default::default()
            },
            rendered_override: None,
            dry_run: false,
            force: false,
        }
    }

    fn setup_ready_meeting(repo: &crate::db::repository::MeetingRepository, meeting_id: &str) {
        repo.create_meeting(meeting_id, Some("Platform Sync"), 1_700_000_000)
            .unwrap();
        repo.transition_meeting_status(meeting_id, MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status(meeting_id, MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status(meeting_id, MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status(meeting_id, MeetingStatus::ReadyForReview)
            .unwrap();
    }

    #[test]
    fn phase4_telegram_escapes_markdown_v2_and_posts_via_keychain_secret() {
        let raw_specials = r"_*[]()~`>#+-=|{}.!\";
        let escaped = escape_markdown_v2(raw_specials);
        assert_eq!(
            escaped,
            r"\_\*\[\]\(\)\~\`\>\#\+\-\=\|\{\}\.\!\\"
        );

        let secrets = Arc::new(InMemorySecretStore::new());
        let bot_token = "123456:ABCdef_Telegram_Secret_Token_99";
        secrets.set_secret("tg_bot_token", bot_token).unwrap();

        let server = MockConnectorServer::start(vec![MockHttpReply {
            status_line: "200 OK",
            body: json!({"ok": true, "result": {"message_id": 7788}}).to_string(),
        }]);

        let connector = Connector {
            id: "conn-tg".to_string(),
            connector_type: "telegram".to_string(),
            name: "Team Telegram".to_string(),
            config_json: json!({
                "chat_id": "-100998877",
                "secret_key": "tg_bot_token",
                "api_base": server.base_url
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };

        let driver = ConnectorFactory::build(&connector, &(secrets.clone() as Arc<dyn SecretStore>))
            .unwrap();
        driver.validate_config().unwrap();

        let payload = sample_payload();
        let receipt = driver.send(&payload).unwrap();
        assert!(!receipt.dry_run);
        assert_eq!(receipt.external_id.as_deref(), Some("7788"));
        assert!(receipt.preview_body.contains(r"\(v1\.0\)\!"));
        assert!(receipt.preview_body.contains(r"capture\_v2"));

        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0]
            .method_path
            .starts_with(&format!("POST /bot{bot_token}/sendMessage")));
        let body = reqs[0].json_body();
        assert_eq!(body["chat_id"], json!("-100998877"));
        assert_eq!(body["parse_mode"], json!("MarkdownV2"));
        assert_eq!(body["text"], json!(receipt.preview_body));

        server.join();
    }

    #[test]
    fn phase4_teams_posts_adaptive_card_using_secret_store() {
        let secrets = Arc::new(InMemorySecretStore::new());
        let server = MockConnectorServer::start(vec![MockHttpReply {
            status_line: "200 OK",
            body: "1".to_string(),
        }]);
        let secret_webhook_url = format!("{}/workflows/teams-secret-token-abc", server.base_url);
        secrets
            .set_secret("teams_hook_key", &secret_webhook_url)
            .unwrap();

        let connector = Connector {
            id: "conn-teams".to_string(),
            connector_type: "teams_webhook".to_string(),
            name: "Engineering Teams".to_string(),
            config_json: json!({
                "webhook_secret_key": "teams_hook_key",
                "title_prefix": "[Helpy]"
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };

        let driver = ConnectorFactory::build(&connector, &(secrets as Arc<dyn SecretStore>))
            .unwrap();
        let receipt = driver.send(&sample_payload()).unwrap();
        assert!(!receipt.dry_run);

        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0]
            .method_path
            .starts_with("POST /workflows/teams-secret-token-abc"));

        let body = reqs[0].json_body();
        assert_eq!(body["type"], json!("message"));
        assert_eq!(
            body["attachments"][0]["contentType"],
            json!("application/vnd.microsoft.card.adaptive")
        );
        assert_eq!(body["attachments"][0]["content"]["type"], json!("AdaptiveCard"));
        assert_eq!(body["attachments"][0]["content"]["version"], json!("1.4"));
        assert_eq!(
            body["attachments"][0]["content"]["body"][0]["text"],
            json!("[Helpy] Platform Architecture & Release Sync (v1.0)!")
        );

        server.join();
    }

    #[test]
    fn phase4_email_generates_rfc5322_eml_and_mailto_and_validates_smtp_config() {
        let dir = tempdir().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        // Option B: Zero-credential .eml draft + mailto URI
        let draft_connector = Connector {
            id: "conn-email-draft".to_string(),
            connector_type: "email_draft".to_string(),
            name: "Mail Draft".to_string(),
            config_json: json!({
                "from": "alice@example.com",
                "to": ["bob@example.com", "carol@example.com"],
                "cc": ["lead@example.com"],
                "subject_prefix": "[Recap]",
                "output_dir": dir.path().to_string_lossy()
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };

        let draft_driver = ConnectorFactory::build(&draft_connector, &secrets).unwrap();
        let payload = sample_payload();
        let receipt = draft_driver.send(&payload).unwrap();
        assert!(!receipt.dry_run);
        assert_eq!(receipt.artifacts.len(), 2);

        let eml_path = &receipt.artifacts[0];
        assert!(eml_path.ends_with(".eml"));
        let eml_content = fs::read_to_string(eml_path).unwrap();
        assert!(eml_content.contains("X-Unsent: 1\r\n"));
        assert!(eml_content.contains("MIME-Version: 1.0\r\n"));
        assert!(eml_content.contains("From: alice@example.com\r\n"));
        assert!(eml_content.contains("To: bob@example.com, carol@example.com\r\n"));
        assert!(eml_content.contains("Cc: lead@example.com\r\n"));
        assert!(eml_content.contains("Subject: [Recap] Platform Architecture & Release Sync (v1.0)!\r\n"));
        assert!(eml_content.contains("Aligned on local-first capture_v2"));

        let mailto = &receipt.artifacts[1];
        assert!(mailto.starts_with("mailto:bob%40example.com,carol%40example.com?subject="));
        assert!(mailto.contains("%5BRecap%5D%20Platform%20Architecture"));
        assert!(mailto.contains("&cc=lead%40example.com"));

        // Option A: SMTP configuration validation (Gmail & Outlook presets + invalid cases)
        let gmail_cfg = SmtpConfig::gmail(
            "user@gmail.com",
            "user@gmail.com",
            vec!["team@example.com".to_string()],
            "gmail_app_pw",
        );
        let gmail_connector = Connector {
            id: "conn-smtp-gmail".to_string(),
            connector_type: "smtp".to_string(),
            name: "Gmail SMTP".to_string(),
            config_json: serde_json::to_string(&gmail_cfg).unwrap(),
            enabled: true,
            auto_dispatch: false,
        };
        let gmail_driver = ConnectorFactory::build(&gmail_connector, &secrets).unwrap();
        gmail_driver.validate_config().unwrap();

        // Dry-run SMTP succeeds without network call
        let mut dry_payload = payload.clone();
        dry_payload.dry_run = true;
        let dry_receipt = gmail_driver.send(&dry_payload).unwrap();
        assert!(dry_receipt.dry_run);
        assert!(dry_receipt.summary.contains("smtp.gmail.com:587"));

        // Outlook preset validation
        let outlook_cfg = SmtpConfig::outlook(
            "user@outlook.com",
            "user@outlook.com",
            vec!["team@example.com".to_string()],
            "outlook_app_pw",
        );
        assert_eq!(outlook_cfg.host, "smtp.office365.com");
        assert_eq!(outlook_cfg.port, 587);
        let outlook_driver =
            EmailConnector::smtp("conn-smtp-outlook".to_string(), outlook_cfg, secrets.clone());
        outlook_driver.validate_config().unwrap();

        // Missing recipient or invalid email must fail validate_config
        let mut bad_cfg = gmail_cfg;
        bad_cfg.to = vec!["not-an-email".to_string()];
        let bad_driver = EmailConnector::smtp("conn-smtp-bad".to_string(), bad_cfg, secrets);
        assert!(bad_driver.validate_config().is_err());
    }

    #[test]
    fn phase4_markdown_obsidian_writes_frontmatter_and_checkboxes() {
        let dir = tempdir().unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());

        let connector = Connector {
            id: "conn-md".to_string(),
            connector_type: "markdown".to_string(),
            name: "Obsidian Vault".to_string(),
            config_json: json!({
                "output_dir": dir.path().to_string_lossy(),
                "tags": ["architecture"]
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };

        let driver = ConnectorFactory::build(&connector, &secrets).unwrap();
        let receipt = driver.send(&sample_payload()).unwrap();
        assert!(!receipt.dry_run);
        assert_eq!(receipt.artifacts.len(), 1);

        let md_path = &receipt.artifacts[0];
        assert!(md_path.ends_with(".md"));
        let md = fs::read_to_string(md_path).unwrap();

        assert!(md.starts_with("---\n"));
        assert!(md.contains("id: \"mtg-p4-001\""));
        assert!(md.contains("language: \"en\""));
        assert!(md.contains("tags: [meeting, helpy, architecture]"));
        assert!(md.contains("## Executive Summary"));
        assert!(md.contains("## Key Decisions"));
        assert!(md.contains("- [ ] **[high]** Verify HMAC-SHA256 webhook signature _(owner: me, due: Friday)_"));
        assert!(md.contains("- [ ] **[medium]** Test Obsidian vault export _(owner: other)_"));
        assert!(md.contains("## Follow-up Drafts"));
        assert!(md.contains("## Open Questions"));
        assert!(md.contains("## Manual Notes"));
    }

    #[test]
    fn phase4_generic_webhook_signs_payload_with_valid_hmac_sha256() {
        let secrets = Arc::new(InMemorySecretStore::new());
        let signing_secret = "helpy-webhook-hmac-key-2026-test";
        secrets
            .set_secret("webhook_hmac_key", signing_secret)
            .unwrap();

        let server = MockConnectorServer::start(vec![MockHttpReply {
            status_line: "200 OK",
            body: json!({"accepted": true}).to_string(),
        }]);

        let connector = Connector {
            id: "conn-webhook".to_string(),
            connector_type: "webhook".to_string(),
            name: "Automation Hook".to_string(),
            config_json: json!({
                "url": format!("{}/events/helpy", server.base_url),
                "signing_secret_key": "webhook_hmac_key",
                "headers": {
                    "X-Helpy-Source": "desktop"
                }
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };

        let driver = ConnectorFactory::build(&connector, &(secrets as Arc<dyn SecretStore>))
            .unwrap();
        let receipt = driver.send(&sample_payload()).unwrap();
        assert!(!receipt.dry_run);

        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0].method_path.starts_with("POST /events/helpy"));
        assert_eq!(
            reqs[0].headers.get("x-helpy-source").map(String::as_str),
            Some("desktop")
        );

        let sig_header = reqs[0]
            .headers
            .get("x-helpy-signature")
            .expect("missing X-Helpy-Signature header");
        assert!(sig_header.starts_with("sha256="));

        // Independently recompute HMAC-SHA256 over the exact received request body bytes
        type HmacSha256 = Hmac<Sha256>;
        let mut mac = HmacSha256::new_from_slice(signing_secret.as_bytes()).unwrap();
        mac.update(&reqs[0].raw_body);
        let expected_sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
        assert_eq!(sig_header, &expected_sig);

        let body = reqs[0].json_body();
        assert_eq!(body["event"], json!("meeting.exported"));
        assert_eq!(body["meeting_id"], json!("mtg-p4-001"));

        server.join();
    }

    #[test]
    fn phase4_whatsapp_supports_wame_selfhosted_and_meta_cloud_drivers() {
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .set_secret("wa_selfhosted_key", "evo-secret-key-001")
            .unwrap();
        secrets
            .set_secret("wa_meta_token", "meta-cloud-token-002")
            .unwrap();
        let secret_trait: Arc<dyn SecretStore> = secrets.clone();

        // 1. WaMeLink driver (zero credentials)
        let wame_connector = Connector {
            id: "conn-wa-link".to_string(),
            connector_type: "whatsapp".to_string(),
            name: "WhatsApp Link".to_string(),
            config_json: json!({
                "driver": "wa_me_link",
                "phone_number": "+1 (555) 123-4567"
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };
        let wame_driver = ConnectorFactory::build(&wame_connector, &secret_trait).unwrap();
        let wame_receipt = wame_driver.send(&sample_payload()).unwrap();
        assert_eq!(wame_receipt.artifacts.len(), 1);
        assert!(wame_receipt.artifacts[0].starts_with("https://wa.me/15551234567?text="));

        // 2. SelfHostedApi driver (Evolution API / WAHA) + 3. MetaCloudApi driver
        let server = MockConnectorServer::start(vec![
            MockHttpReply {
                status_line: "201 Created",
                body: json!({"id": "evo-msg-101"}).to_string(),
            },
            MockHttpReply {
                status_line: "200 OK",
                body: json!({"messages": [{"id": "wamid.HBgM123"}]}).to_string(),
            },
        ]);

        let selfhosted_connector = Connector {
            id: "conn-wa-evo".to_string(),
            connector_type: "whatsapp".to_string(),
            name: "Evolution Bridge".to_string(),
            config_json: json!({
                "driver": "self_hosted_api",
                "endpoint_url": format!("{}/message/sendText/helpy", server.base_url),
                "recipient": "15559876543",
                "api_key_secret_key": "wa_selfhosted_key",
                "api_key_header": "apikey"
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };
        let evo_driver = ConnectorFactory::build(&selfhosted_connector, &secret_trait).unwrap();
        let evo_receipt = evo_driver.send(&sample_payload()).unwrap();
        assert_eq!(evo_receipt.external_id.as_deref(), Some("evo-msg-101"));

        let meta_connector = Connector {
            id: "conn-wa-meta".to_string(),
            connector_type: "whatsapp".to_string(),
            name: "Meta Cloud".to_string(),
            config_json: json!({
                "driver": "meta_cloud_api",
                "api_base": server.base_url,
                "phone_number_id": "9988776655",
                "recipient": "15559876543",
                "access_token_secret_key": "wa_meta_token"
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };
        let meta_driver = ConnectorFactory::build(&meta_connector, &secret_trait).unwrap();
        let meta_receipt = meta_driver.send(&sample_payload()).unwrap();
        assert_eq!(meta_receipt.external_id.as_deref(), Some("wamid.HBgM123"));

        let reqs = server.requests();
        assert_eq!(reqs.len(), 2);
        assert!(reqs[0].method_path.starts_with("POST /message/sendText/helpy"));
        assert_eq!(
            reqs[0].headers.get("apikey").map(String::as_str),
            Some("evo-secret-key-001")
        );
        assert_eq!(reqs[0].json_body()["number"], json!("15559876543"));

        assert!(reqs[1]
            .method_path
            .starts_with("POST /9988776655/messages"));
        assert_eq!(
            reqs[1].headers.get("authorization").map(String::as_str),
            Some("Bearer meta-cloud-token-002")
        );
        assert_eq!(reqs[1].json_body()["messaging_product"], json!("whatsapp"));

        server.join();
    }

    #[test]
    fn phase4_dispatch_idempotency_prevents_duplicate_send_unless_forced_and_supports_dry_run() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .set_secret("hook_secret", "idempotency-test-signing-key")
            .unwrap();

        let meeting_id = "mtg-p4-idem";
        setup_ready_meeting(&repo, meeting_id);

        // Server expects EXACTLY 2 HTTP requests: first live send + forced resend.
        // Dry-run and duplicate non-forced dispatch must NOT hit the server.
        let server = MockConnectorServer::start(vec![
            MockHttpReply {
                status_line: "200 OK",
                body: json!({"ok": true}).to_string(),
            },
            MockHttpReply {
                status_line: "200 OK",
                body: json!({"ok": true}).to_string(),
            },
        ]);

        let connector = repo
            .upsert_connector(&Connector {
                id: "conn-hook-idem".to_string(),
                connector_type: "webhook".to_string(),
                name: "Idempotency Hook".to_string(),
                config_json: json!({
                    "url": format!("{}/hook", server.base_url),
                    "signing_secret_key": "hook_secret"
                })
                .to_string(),
                enabled: true,
                auto_dispatch: false,
            })
            .unwrap();

        let manager = DispatchManager::new(repo.clone(), secrets.clone() as Arc<dyn SecretStore>)
            .with_retry_backoff_ms(0);

        let mut base_payload = sample_payload();
        base_payload.meeting_id = meeting_id.to_string();

        // 1. Dry-run must NOT call network, must NOT create dispatch_logs, and keeps meeting READY_FOR_REVIEW
        let mut dry_payload = base_payload.clone();
        dry_payload.dry_run = true;
        let dry_receipt = manager.dispatch(&connector, &dry_payload).unwrap();
        assert!(dry_receipt.dry_run);
        assert!(server.requests().is_empty());
        assert!(repo.list_dispatch_logs(meeting_id).unwrap().is_empty());
        assert_eq!(
            repo.get_meeting(meeting_id).unwrap().status,
            MeetingStatus::ReadyForReview
        );

        // Canonical payload hash ignores dry_run / force flags
        assert_eq!(
            compute_payload_hash(&dry_payload),
            compute_payload_hash(&base_payload)
        );

        // 2. First live send executes HTTP POST and marks SENT + COMPLETED
        let first_receipt = manager.dispatch(&connector, &base_payload).unwrap();
        assert!(!first_receipt.dry_run);
        assert_eq!(server.requests().len(), 1);
        assert_eq!(
            repo.get_meeting(meeting_id).unwrap().status,
            MeetingStatus::Completed
        );

        let logs = repo.list_dispatch_logs(meeting_id).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].status, DispatchStatus::Sent);

        // 3. Duplicate send with same payload and force=false skips HTTP POST and returns cached receipt
        let duplicate_receipt = manager.dispatch(&connector, &base_payload).unwrap();
        assert!(!duplicate_receipt.dry_run);
        assert!(duplicate_receipt.summary.contains("Skipped duplicate"));
        assert_eq!(server.requests().len(), 1);
        assert_eq!(
            repo.get_meeting(meeting_id).unwrap().status,
            MeetingStatus::Completed
        );

        // 4. Forced resend (force=true) re-executes HTTP POST and updates SENT log
        let mut forced_payload = base_payload.clone();
        forced_payload.force = true;
        let forced_receipt = manager.dispatch(&connector, &forced_payload).unwrap();
        assert!(!forced_receipt.dry_run);
        assert_eq!(server.requests().len(), 2);
        let logs_after_force = repo.list_dispatch_logs(meeting_id).unwrap();
        assert_eq!(logs_after_force.len(), 1);
        assert_eq!(logs_after_force[0].status, DispatchStatus::Sent);
        assert_eq!(
            repo.get_meeting(meeting_id).unwrap().status,
            MeetingStatus::Completed
        );

        server.join();
    }

    #[test]
    fn phase4_zero_secrets_leak_to_sqlite_db_file_or_error_logs() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("helpy_secrets_audit.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();

        let tg_secret = "991122:TelegramTopSecretTokenXYZ987";
        let teams_secret_url_path = "teams-confidential-webhook-secret-999";
        let webhook_secret = "WebhookSigningTopSecretValue444";

        let secrets = Arc::new(InMemorySecretStore::new());
        secrets.set_secret("audit_tg_key", tg_secret).unwrap();
        secrets
            .set_secret("audit_hook_key", webhook_secret)
            .unwrap();

        let server = MockConnectorServer::start(vec![
            MockHttpReply {
                status_line: "401 Unauthorized",
                body: format!("{{\"description\":\"bad token {tg_secret}\"}}"),
            },
            MockHttpReply {
                status_line: "403 Forbidden",
                body: format!("{{\"error\":\"rejected url https://tenant.example/{teams_secret_url_path}\"}}"),
            },
            MockHttpReply {
                status_line: "200 OK",
                body: json!({"ok": true}).to_string(),
            },
        ]);

        let teams_secret_url = format!("{}/{teams_secret_url_path}", server.base_url);
        secrets
            .set_secret("audit_teams_key", &teams_secret_url)
            .unwrap();

        let tg_conn = repo
            .upsert_connector(&Connector {
                id: "conn-audit-tg".to_string(),
                connector_type: "telegram".to_string(),
                name: "Audit Telegram".to_string(),
                config_json: json!({
                    "chat_id": "12345",
                    "secret_key": "audit_tg_key",
                    "api_base": server.base_url
                })
                .to_string(),
                enabled: true,
                auto_dispatch: false,
            })
            .unwrap();

        let teams_conn = repo
            .upsert_connector(&Connector {
                id: "conn-audit-teams".to_string(),
                connector_type: "teams_webhook".to_string(),
                name: "Audit Teams".to_string(),
                config_json: json!({
                    "webhook_secret_key": "audit_teams_key"
                })
                .to_string(),
                enabled: true,
                auto_dispatch: false,
            })
            .unwrap();

        let hook_conn = repo
            .upsert_connector(&Connector {
                id: "conn-audit-hook".to_string(),
                connector_type: "webhook".to_string(),
                name: "Audit Webhook".to_string(),
                config_json: json!({
                    "url": format!("{}/audit-hook", server.base_url),
                    "signing_secret_key": "audit_hook_key"
                })
                .to_string(),
                enabled: true,
                auto_dispatch: false,
            })
            .unwrap();

        let manager = DispatchManager::new(repo.clone(), secrets.clone() as Arc<dyn SecretStore>)
            .with_max_retries(0);

        // 1. Telegram failure echoing bot token must redact secret from returned error and DB
        let mtg_tg = "mtg-audit-tg";
        setup_ready_meeting(&repo, mtg_tg);
        let mut p_tg = sample_payload();
        p_tg.meeting_id = mtg_tg.to_string();
        let tg_err = manager.dispatch(&tg_conn, &p_tg).unwrap_err();
        assert!(!tg_err.to_string().contains(tg_secret));
        assert!(tg_err.to_string().contains("[REDACTED]"));

        // 2. Teams failure echoing webhook URL must redact secret URL from returned error and DB
        let mtg_teams = "mtg-audit-teams";
        setup_ready_meeting(&repo, mtg_teams);
        let mut p_teams = sample_payload();
        p_teams.meeting_id = mtg_teams.to_string();
        let teams_err = manager.dispatch(&teams_conn, &p_teams).unwrap_err();
        assert!(!teams_err.to_string().contains(teams_secret_url_path));
        assert!(teams_err.to_string().contains("[REDACTED]"));

        // 3. Webhook success stores dispatch log cleanly
        let mtg_hook = "mtg-audit-hook";
        setup_ready_meeting(&repo, mtg_hook);
        let mut p_hook = sample_payload();
        p_hook.meeting_id = mtg_hook.to_string();
        manager.dispatch(&hook_conn, &p_hook).unwrap();

        server.join();

        // Force WAL checkpoint and close/drop DB handle so raw .db file bytes reflect everything persisted
        {
            let conn = db.lock_conn().unwrap();
            let _: (i64, i64, i64) = conn
                .query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .unwrap();
        }
        drop(repo);
        drop(db);

        let raw_db_bytes = fs::read(&db_path).unwrap();
        let raw_db_lossy = String::from_utf8_lossy(&raw_db_bytes);

        for secret in [tg_secret, teams_secret_url_path, webhook_secret] {
            assert!(
                !raw_db_lossy.contains(secret),
                "secret leaked into SQLite .db file bytes"
            );
        }

        // Also scan WAL/SHM sidecar files if present
        for ext in ["db-wal", "db-shm"] {
            let sidecar = dir.path().join(format!("helpy_secrets_audit.{ext}"));
            if sidecar.exists() {
                let bytes = fs::read(sidecar).unwrap();
                let lossy = String::from_utf8_lossy(&bytes);
                for secret in [tg_secret, teams_secret_url_path, webhook_secret] {
                    assert!(
                        !lossy.contains(secret),
                        "secret leaked into SQLite {ext} file bytes"
                    );
                }
            }
        }
    }

    #[test]
    fn phase4_oauth_v1_pkce_builds_authorization_urls_without_client_secrets() {
        let pkce = PkceChallenge::from_verifier("helpy-deterministic-pkce-verifier-0123456789");
        assert_eq!(pkce.code_challenge_method, "S256");
        assert!(!pkce.code_challenge.is_empty());
        assert!(!pkce.code_challenge.contains('='));

        let gmail_cfg = OAuthPkceConfig {
            client_id: "gmail-public-client-id".to_string(),
            redirect_uri: "http://127.0.0.1:41999/callback".to_string(),
            scopes: Vec::new(),
            tenant_id: None,
            token_secret_key: Some("gmail_oauth_token".to_string()),
        };
        let gmail_scaffold = OAuthConnectorScaffold::gmail("conn-gmail".to_string(), gmail_cfg);
        gmail_scaffold.validate_config().unwrap();
        let gmail_url = gmail_scaffold
            .build_authorization_url(&pkce, "state-123")
            .unwrap();
        assert!(gmail_url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(gmail_url.contains("code_challenge="));
        assert!(gmail_url.contains("code_challenge_method=S256"));
        assert!(!gmail_url.contains("client_secret"));

        let graph_cfg = OAuthPkceConfig {
            client_id: "graph-public-client-id".to_string(),
            redirect_uri: "http://127.0.0.1:41999/callback".to_string(),
            scopes: Vec::new(),
            tenant_id: Some("organizations".to_string()),
            token_secret_key: Some("graph_oauth_token".to_string()),
        };
        let graph_scaffold =
            OAuthConnectorScaffold::microsoft_graph("conn-graph".to_string(), graph_cfg);
        graph_scaffold.validate_config().unwrap();
        let graph_url = graph_scaffold
            .build_authorization_url(&pkce, "state-456")
            .unwrap();
        assert!(graph_url.starts_with(
            "https://login.microsoftonline.com/organizations/oauth2/v2.0/authorize?"
        ));
        assert!(graph_url.contains("code_challenge_method=S256"));
        assert!(!graph_url.contains("client_secret"));

        // Dry run returns authorization URL artifact; live send returns explicit V1 scaffold message
        let mut dry = sample_payload();
        dry.dry_run = true;
        let dry_receipt = gmail_scaffold.send(&dry).unwrap();
        assert!(dry_receipt.dry_run);
        assert_eq!(dry_receipt.artifacts.len(), 1);
        assert!(dry_receipt.artifacts[0].contains("accounts.google.com"));
        assert!(gmail_scaffold.send(&sample_payload()).is_err());
    }

    #[test]
    fn phase4_dispatch_retries_transient_http_errors_and_supports_rendered_override() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .set_secret("retry_hook_key", "retry-signing-secret")
            .unwrap();

        let meeting_id = "mtg-p4-retry";
        setup_ready_meeting(&repo, meeting_id);

        // Fail twice with 503 Service Unavailable, then succeed on 3rd attempt (max_retries = 2)
        let server = MockConnectorServer::start(vec![
            MockHttpReply {
                status_line: "503 Service Unavailable",
                body: "temporary overload".to_string(),
            },
            MockHttpReply {
                status_line: "503 Service Unavailable",
                body: "still busy".to_string(),
            },
            MockHttpReply {
                status_line: "200 OK",
                body: json!({"ok": true}).to_string(),
            },
        ]);

        let connector = repo
            .upsert_connector(&Connector {
                id: "conn-retry-hook".to_string(),
                connector_type: "webhook".to_string(),
                name: "Retry Hook".to_string(),
                config_json: json!({
                    "url": format!("{}/retry", server.base_url),
                    "signing_secret_key": "retry_hook_key"
                })
                .to_string(),
                enabled: true,
                auto_dispatch: false,
            })
            .unwrap();

        let manager = DispatchManager::new(repo.clone(), secrets as Arc<dyn SecretStore>)
            .with_max_retries(2)
            .with_retry_backoff_ms(0);

        let mut payload = sample_payload();
        payload.meeting_id = meeting_id.to_string();
        payload.rendered_override = Some("Custom edited summary from UI!".to_string());

        let receipt = manager.dispatch(&connector, &payload).unwrap();
        assert_eq!(receipt.preview_body, "Custom edited summary from UI!");
        assert_eq!(server.requests().len(), 3);
        assert_eq!(
            server.requests()[2].json_body()["rendered_body"],
            json!("Custom edited summary from UI!")
        );
        assert_eq!(
            repo.get_meeting(meeting_id).unwrap().status,
            MeetingStatus::Completed
        );

        server.join();
    }

    #[test]
    fn v11_slack_webhook_posts_block_kit_and_redacts_secret() {
        let server = MockConnectorServer::start(vec![MockHttpReply {
            status_line: "200 OK",
            body: "ok".to_string(),
        }]);
        let secret_path = "services/T000/B000/slack-secret-xyz";
        let secret_url = format!("{}/{secret_path}", server.base_url);

        let secrets = Arc::new(InMemorySecretStore::new());
        secrets.set_secret("slack_hook_key", &secret_url).unwrap();

        let connector = Connector {
            id: "conn-slack".to_string(),
            connector_type: "slack_webhook".to_string(),
            name: "Slack Workspace".to_string(),
            config_json: json!({
                "webhook_secret_key": "slack_hook_key",
                "channel_label": "product-updates"
            })
            .to_string(),
            enabled: true,
            auto_dispatch: false,
        };

        let driver = ConnectorFactory::build(&connector, &(secrets.clone() as Arc<dyn SecretStore>))
            .unwrap();
        driver.validate_config().unwrap();

        let receipt = driver.send(&sample_payload()).unwrap();
        assert!(!receipt.dry_run);
        assert!(receipt.summary.contains("Slack"));

        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0]
            .method_path
            .starts_with(&format!("POST /{secret_path}")));
        let body = reqs[0].json_body();
        assert!(body["blocks"].as_array().unwrap().len() >= 3);
        server.join();

        let err_url = format!("http://127.0.0.1:1/{secret_path}");
        secrets.set_secret("slack_hook_key", &err_url).unwrap();
        let err = driver.send(&sample_payload()).unwrap_err();
        let err_text = err.to_string();
        assert!(!err_text.contains(secret_path));
        assert!(err_text.contains("[REDACTED]"));
    }
}
