use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::connectors::{
    effective_title, expand_secret_variants, format_meeting_summary_markdown, format_owner,
    format_suggestion_type, load_required_secret, post_json_with_secrets, resolve_preview_body,
    validate_http_url, DeliveryConnector, DispatchReceipt, MeetingExportPayload,
    DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

/// Non-secret configuration for the Slack Incoming Webhook connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlackWebhookConfig {
    pub webhook_secret_key: String,
    #[serde(default)]
    pub channel_label: Option<String>,
    #[serde(default)]
    pub title_prefix: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

/// Slack delivery driver posting clean Block Kit messages to a Keychain-stored webhook URL.
pub struct SlackWebhookConnector {
    id: String,
    config: SlackWebhookConfig,
    secrets: Arc<dyn SecretStore>,
}

impl SlackWebhookConnector {
    /// Creates a new `SlackWebhookConnector` backed by `secrets`.
    pub fn new(id: String, config: SlackWebhookConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    /// Builds a human-friendly Slack Block Kit message envelope from `payload`.
    pub fn build_block_kit(&self, payload: &MeetingExportPayload) -> Value {
        let base_title = effective_title(payload);
        let full_title = match self
            .config
            .title_prefix
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(prefix) => format!("{prefix} {base_title}"),
            None => base_title.to_string(),
        };

        let mut blocks = vec![json!({
            "type": "header",
            "text": {
                "type": "plain_text",
                "text": full_title.chars().take(150).collect::<String>(),
                "emoji": true
            }
        })];

        if let Some(custom) = payload.rendered_override.as_deref() {
            blocks.push(json!({
                "type": "section",
                "text": {
                    "type": "mrkdwn",
                    "text": custom
                }
            }));
        } else {
            if !payload.insights.executive_summary.trim().is_empty() {
                blocks.push(json!({
                    "type": "section",
                    "text": {
                        "type": "mrkdwn",
                        "text": format!("*Summary*\n{}", payload.insights.executive_summary.trim())
                    }
                }));
            }

            if !payload.insights.key_decisions.is_empty() {
                let decisions = payload
                    .insights
                    .key_decisions
                    .iter()
                    .map(|d| format!("• {}", d.trim()))
                    .collect::<Vec<_>>()
                    .join("\n");
                blocks.push(json!({
                    "type": "section",
                    "text": {
                        "type": "mrkdwn",
                        "text": format!("*Key Decisions*\n{decisions}")
                    }
                }));
            }

            if !payload.insights.action_items.is_empty() {
                let actions = payload
                    .insights
                    .action_items
                    .iter()
                    .map(|item| {
                        let due = item
                            .due_hint
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|d| format!(" ({d})"))
                            .unwrap_or_default();
                        format!(
                            "• *{}*: {}{}",
                            format_owner(item.owner),
                            item.task.trim(),
                            due
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                blocks.push(json!({
                    "type": "section",
                    "text": {
                        "type": "mrkdwn",
                        "text": format!("*Next Actions*\n{actions}")
                    }
                }));
            }

            if !payload.insights.follow_up_suggestions.is_empty() {
                let drafts = payload
                    .insights
                    .follow_up_suggestions
                    .iter()
                    .take(2)
                    .map(|s| {
                        format!(
                            "• _{}_ ({}): {}",
                            s.title.trim(),
                            format_suggestion_type(s.kind),
                            s.suggested_content.trim()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                blocks.push(json!({
                    "type": "section",
                    "text": {
                        "type": "mrkdwn",
                        "text": format!("*Follow-Up Drafts*\n{drafts}")
                    }
                }));
            }
        }

        if let Some(channel) = self
            .config
            .channel_label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            blocks.push(json!({
                "type": "context",
                "elements": [{
                    "type": "mrkdwn",
                    "text": format!("Shared via Helpy to #{channel}")
                }]
            }));
        }

        json!({
            "text": format!("{full_title}: {}", payload.insights.executive_summary.trim()),
            "blocks": blocks
        })
    }
}

impl DeliveryConnector for SlackWebhookConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        if self.config.webhook_secret_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "slack webhook_secret_key cannot be empty".to_string(),
            ));
        }
        Ok(())
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, format_meeting_summary_markdown))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let preview_body = self.render_preview(payload)?;

        if payload.dry_run {
            return Ok(DispatchReceipt {
                connector_id: self.id.clone(),
                external_id: None,
                summary: "Dry run: prepared Slack Block Kit recap".to_string(),
                dry_run: true,
                preview_body,
                artifacts: Vec::new(),
            });
        }

        let webhook_url = load_required_secret(
            &self.secrets,
            &self.config.webhook_secret_key,
            "slack webhook URL",
        )?;
        validate_http_url(&webhook_url, "slack webhook URL")?;

        let block_payload = self.build_block_kit(payload);
        let body_bytes = serde_json::to_vec(&block_payload).map_err(|err| {
            HelpyError::Connector(format!("failed to serialize Slack message: {err}"))
        })?;

        post_json_with_secrets(
            webhook_url.trim(),
            Vec::new(),
            body_bytes,
            self.config.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS),
            expand_secret_variants(&webhook_url),
        )?;

        Ok(DispatchReceipt {
            connector_id: self.id.clone(),
            external_id: None,
            summary: "Sent summary cleanly to Slack".to_string(),
            dry_run: false,
            preview_body,
            artifacts: Vec::new(),
        })
    }
}
