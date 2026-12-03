use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::connectors::{
    effective_title, expand_secret_variants, format_meeting_summary_markdown, format_owner,
    format_priority, format_suggestion_type, format_utc_timestamp, load_required_secret,
    post_json_with_secrets, resolve_preview_body, validate_http_url, DeliveryConnector,
    DispatchReceipt, MeetingExportPayload, DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

/// Non-secret configuration for the Microsoft Teams Incoming / Workflows Webhook connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamsWebhookConfig {
    pub webhook_secret_key: String,
    #[serde(default)]
    pub title_prefix: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

/// Microsoft Teams delivery driver posting Adaptive Card v1.4 JSON to a Keychain-stored webhook URL.
pub struct TeamsWebhookConnector {
    id: String,
    config: TeamsWebhookConfig,
    secrets: Arc<dyn SecretStore>,
}

impl TeamsWebhookConnector {
    /// Creates a new `TeamsWebhookConnector` backed by `secrets`.
    pub fn new(id: String, config: TeamsWebhookConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    /// Builds an Adaptive Card v1.4 Teams message envelope from `payload`.
    pub fn build_adaptive_card(&self, payload: &MeetingExportPayload) -> Value {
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

        let mut body_blocks = vec![
            json!({
                "type": "TextBlock",
                "text": full_title,
                "weight": "Bolder",
                "size": "Large",
                "wrap": true
            }),
            json!({
                "type": "TextBlock",
                "text": format!("Meeting ID: {} | Started: {}", payload.meeting_id, format_utc_timestamp(payload.started_at)),
                "isSubtle": true,
                "spacing": "None",
                "wrap": true
            }),
        ];

        if let Some(custom) = payload.rendered_override.as_deref() {
            body_blocks.push(json!({
                "type": "TextBlock",
                "text": custom,
                "wrap": true,
                "spacing": "Medium"
            }));
        } else {
            body_blocks.push(json!({
                "type": "TextBlock",
                "text": "Executive Summary",
                "weight": "Bolder",
                "spacing": "Medium",
                "wrap": true
            }));
            body_blocks.push(json!({
                "type": "TextBlock",
                "text": payload.insights.executive_summary.trim(),
                "wrap": true
            }));

            if !payload.insights.key_decisions.is_empty() {
                let decisions_text = payload
                    .insights
                    .key_decisions
                    .iter()
                    .map(|d| format!("- {}", d.trim()))
                    .collect::<Vec<_>>()
                    .join("\n");
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": "Key Decisions",
                    "weight": "Bolder",
                    "spacing": "Medium",
                    "wrap": true
                }));
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": decisions_text,
                    "wrap": true
                }));
            }

            if !payload.insights.action_items.is_empty() {
                let facts: Vec<Value> = payload
                    .insights
                    .action_items
                    .iter()
                    .map(|item| {
                        let due = item
                            .due_hint
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|d| format!(", due: {d}"))
                            .unwrap_or_default();
                        json!({
                            "title": format!("[{}] {}", format_priority(item.priority), format_owner(item.owner)),
                            "value": format!("{}{}", item.task.trim(), due)
                        })
                    })
                    .collect();
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": "Action Items",
                    "weight": "Bolder",
                    "spacing": "Medium",
                    "wrap": true
                }));
                body_blocks.push(json!({
                    "type": "FactSet",
                    "facts": facts
                }));
            }

            if !payload.insights.follow_up_suggestions.is_empty() {
                let follow_ups = payload
                    .insights
                    .follow_up_suggestions
                    .iter()
                    .map(|s| {
                        format!(
                            "- [{}] {}: {}",
                            format_suggestion_type(s.kind),
                            s.title.trim(),
                            s.suggested_content.trim()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": "Follow-up Suggestions",
                    "weight": "Bolder",
                    "spacing": "Medium",
                    "wrap": true
                }));
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": follow_ups,
                    "wrap": true
                }));
            }

            if !payload.insights.open_questions.is_empty() {
                let questions = payload
                    .insights
                    .open_questions
                    .iter()
                    .map(|q| format!("- {}", q.trim()))
                    .collect::<Vec<_>>()
                    .join("\n");
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": "Open Questions",
                    "weight": "Bolder",
                    "spacing": "Medium",
                    "wrap": true
                }));
                body_blocks.push(json!({
                    "type": "TextBlock",
                    "text": questions,
                    "wrap": true
                }));
            }
        }

        json!({
            "type": "message",
            "attachments": [
                {
                    "contentType": "application/vnd.microsoft.card.adaptive",
                    "contentUrl": null,
                    "content": {
                        "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                        "type": "AdaptiveCard",
                        "version": "1.4",
                        "body": body_blocks
                    }
                }
            ]
        })
    }
}

impl DeliveryConnector for TeamsWebhookConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        if self.config.webhook_secret_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "teams webhook_secret_key cannot be empty".to_string(),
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
                summary: "Dry run: prepared Microsoft Teams Adaptive Card v1.4".to_string(),
                dry_run: true,
                preview_body,
                artifacts: Vec::new(),
            });
        }

        let webhook_url = load_required_secret(
            &self.secrets,
            &self.config.webhook_secret_key,
            "teams webhook URL",
        )?;
        validate_http_url(&webhook_url, "teams webhook URL")?;

        let card_payload = self.build_adaptive_card(payload);
        let body_bytes = serde_json::to_vec(&card_payload).map_err(|err| {
            HelpyError::Connector(format!("failed to serialize Teams Adaptive Card: {err}"))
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
            summary: "Delivered Adaptive Card v1.4 to Microsoft Teams webhook".to_string(),
            dry_run: false,
            preview_body,
            artifacts: Vec::new(),
        })
    }
}
