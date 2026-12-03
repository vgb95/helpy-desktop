use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::connectors::{
    effective_title, format_owner, format_priority, format_suggestion_type, load_required_secret,
    post_json_with_secrets, resolve_preview_body, validate_http_url, DeliveryConnector,
    DispatchReceipt, MeetingExportPayload, DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

/// Default Telegram Bot API base URL.
pub const DEFAULT_TELEGRAM_API_BASE: &str = "https://api.telegram.org";

const TELEGRAM_MAX_MESSAGE_CHARS: usize = 4096;

/// Non-secret configuration for the Telegram Bot API connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramConfig {
    pub chat_id: String,
    pub secret_key: String,
    #[serde(default)]
    pub api_base: Option<String>,
    #[serde(default)]
    pub disable_notification: Option<bool>,
    #[serde(default)]
    pub message_thread_id: Option<i64>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

/// Telegram Bot API delivery driver using `sendMessage` with `parse_mode: "MarkdownV2"`.
pub struct TelegramConnector {
    id: String,
    config: TelegramConfig,
    secrets: Arc<dyn SecretStore>,
}

impl TelegramConnector {
    /// Creates a new `TelegramConnector` that reads its bot token lazily from `secrets`.
    pub fn new(id: String, config: TelegramConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    fn resolved_api_base(&self) -> &str {
        self.config
            .api_base
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_TELEGRAM_API_BASE)
    }

    fn format_markdown_v2(&self, payload: &MeetingExportPayload) -> String {
        let mut sections = Vec::new();
        let title = escape_markdown_v2(effective_title(payload));
        sections.push(format!("*{title}*"));

        sections.push(format!(
            "*Executive Summary*\n{}",
            escape_markdown_v2(payload.insights.executive_summary.trim())
        ));

        if !payload.insights.key_decisions.is_empty() {
            let mut block = String::from("*Key Decisions*");
            for decision in &payload.insights.key_decisions {
                block.push_str("\n\\- ");
                block.push_str(&escape_markdown_v2(decision.trim()));
            }
            sections.push(block);
        }

        if !payload.insights.action_items.is_empty() {
            let mut block = String::from("*Action Items*");
            for item in &payload.insights.action_items {
                let priority = escape_markdown_v2(format_priority(item.priority));
                let owner = escape_markdown_v2(format_owner(item.owner));
                let task = escape_markdown_v2(item.task.trim());
                let due = item
                    .due_hint
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|d| format!(", due: {}", escape_markdown_v2(d)))
                    .unwrap_or_default();
                block.push_str(&format!(
                    "\n\\- \\[{priority}\\] {task} \\(owner: {owner}{due}\\)"
                ));
            }
            sections.push(block);
        }

        if !payload.insights.follow_up_suggestions.is_empty() {
            let mut block = String::from("*Follow\\-up Suggestions*");
            for suggestion in &payload.insights.follow_up_suggestions {
                let kind = escape_markdown_v2(format_suggestion_type(suggestion.kind));
                let s_title = escape_markdown_v2(suggestion.title.trim());
                let content = escape_markdown_v2(suggestion.suggested_content.trim());
                block.push_str(&format!("\n\\- \\[{kind}\\] {s_title}: {content}"));
            }
            sections.push(block);
        }

        if !payload.insights.open_questions.is_empty() {
            let mut block = String::from("*Open Questions*");
            for question in &payload.insights.open_questions {
                block.push_str("\n\\- ");
                block.push_str(&escape_markdown_v2(question.trim()));
            }
            sections.push(block);
        }

        if !payload.manual_notes.trim().is_empty() {
            sections.push(format!(
                "*Manual Notes*\n{}",
                escape_markdown_v2(payload.manual_notes.trim())
            ));
        }

        truncate_markdown_v2(&sections.join("\n\n"), TELEGRAM_MAX_MESSAGE_CHARS)
    }
}

impl DeliveryConnector for TelegramConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        if self.config.chat_id.trim().is_empty() {
            return Err(HelpyError::Validation(
                "telegram chat_id cannot be empty".to_string(),
            ));
        }
        if self.config.secret_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "telegram secret_key cannot be empty".to_string(),
            ));
        }
        validate_http_url(self.resolved_api_base(), "telegram api_base")?;
        Ok(())
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, |p| {
            self.format_markdown_v2(p)
        }))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let preview_body = self.render_preview(payload)?;

        if payload.dry_run {
            return Ok(DispatchReceipt {
                connector_id: self.id.clone(),
                external_id: None,
                summary: format!(
                    "Dry run: prepared Telegram MarkdownV2 message for chat {}",
                    self.config.chat_id
                ),
                dry_run: true,
                preview_body,
                artifacts: Vec::new(),
            });
        }

        let bot_token =
            load_required_secret(&self.secrets, &self.config.secret_key, "telegram bot_token")?;
        let base = self.resolved_api_base().trim_end_matches('/');
        let endpoint = format!("{base}/bot{}/sendMessage", bot_token.trim());

        let mut body = json!({
            "chat_id": self.config.chat_id.trim(),
            "text": preview_body,
            "parse_mode": "MarkdownV2",
            "disable_notification": self.config.disable_notification.unwrap_or(false),
        });
        if let Some(thread_id) = self.config.message_thread_id {
            body["message_thread_id"] = json!(thread_id);
        }

        let body_bytes = serde_json::to_vec(&body).map_err(|err| {
            HelpyError::Connector(format!("failed to serialize Telegram payload: {err}"))
        })?;

        let response = post_json_with_secrets(
            &endpoint,
            Vec::new(),
            body_bytes,
            self.config.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS),
            vec![bot_token.clone(), endpoint.clone()],
        )?;

        let external_id = serde_json::from_str::<Value>(&response.body)
            .ok()
            .and_then(|v| {
                v.get("result")
                    .and_then(|r| r.get("message_id"))
                    .and_then(|id| id.as_i64())
                    .map(|id| id.to_string())
            });

        Ok(DispatchReceipt {
            connector_id: self.id.clone(),
            external_id,
            summary: format!("Sent Telegram summary to chat {}", self.config.chat_id),
            dry_run: false,
            preview_body,
            artifacts: Vec::new(),
        })
    }
}

/// Escapes all characters reserved by Telegram Bot API MarkdownV2 formatting.
pub fn escape_markdown_v2(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        if is_markdown_v2_reserved(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn is_markdown_v2_reserved(ch: char) -> bool {
    matches!(
        ch,
        '\\' | '_'
            | '*'
            | '['
            | ']'
            | '('
            | ')'
            | '~'
            | '`'
            | '>'
            | '#'
            | '+'
            | '-'
            | '='
            | '|'
            | '{'
            | '}'
            | '.'
            | '!'
    )
}

fn truncate_markdown_v2(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let suffix = "\\.\\.\\.";
    let limit = max_chars.saturating_sub(suffix.len());
    let mut truncated: String = text.chars().take(limit).collect();
    // Avoid leaving an odd number of trailing backslashes that would escape the suffix.
    let trailing_backslashes = truncated.chars().rev().take_while(|&c| c == '\\').count();
    if trailing_backslashes % 2 == 1 {
        truncated.pop();
    }
    truncated.push_str(suffix);
    truncated
}
