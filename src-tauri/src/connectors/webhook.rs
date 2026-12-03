use std::collections::HashMap;
use std::sync::Arc;

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;

use crate::connectors::{
    effective_title, format_meeting_summary_markdown, load_required_secret, post_json_with_secrets,
    resolve_preview_body, validate_http_url, DeliveryConnector, DispatchReceipt,
    MeetingExportPayload, DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

type HmacSha256 = Hmac<Sha256>;

/// Non-secret configuration for the generic HMAC-SHA256 signed webhook connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenericWebhookConfig {
    pub url: String,
    pub signing_secret_key: String,
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

/// Generic HTTP JSON webhook connector signing every request body with `X-Helpy-Signature: sha256=<hex>`.
pub struct GenericWebhookConnector {
    id: String,
    config: GenericWebhookConfig,
    secrets: Arc<dyn SecretStore>,
}

impl GenericWebhookConnector {
    /// Creates a new `GenericWebhookConnector` reading its HMAC signing key from `secrets`.
    pub fn new(id: String, config: GenericWebhookConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    fn build_webhook_body(&self, payload: &MeetingExportPayload, rendered_body: &str) -> Vec<u8> {
        let envelope = json!({
            "event": "meeting.exported",
            "connector_id": self.id,
            "meeting_id": payload.meeting_id,
            "title": effective_title(payload),
            "started_at": payload.started_at,
            "ended_at": payload.ended_at,
            "manual_notes": payload.manual_notes,
            "insights": payload.insights,
            "rendered_body": rendered_body,
        });
        serde_json::to_vec(&envelope).unwrap_or_default()
    }
}

impl DeliveryConnector for GenericWebhookConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        validate_http_url(&self.config.url, "webhook url")?;
        if self.config.signing_secret_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "webhook signing_secret_key cannot be empty".to_string(),
            ));
        }
        if let Some(ref headers) = self.config.headers {
            for key in headers.keys() {
                if key.trim().is_empty() {
                    return Err(HelpyError::Validation(
                        "webhook custom header name cannot be empty".to_string(),
                    ));
                }
            }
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
                summary: format!("Dry run: prepared signed webhook POST to {}", self.config.url),
                dry_run: true,
                preview_body,
                artifacts: Vec::new(),
            });
        }

        let signing_secret = load_required_secret(
            &self.secrets,
            &self.config.signing_secret_key,
            "webhook signing secret",
        )?;

        let body_bytes = self.build_webhook_body(payload, &preview_body);
        let signature = sign_webhook_payload(&signing_secret, &body_bytes)?;

        let mut headers = Vec::new();
        if let Some(ref custom_headers) = self.config.headers {
            for (k, v) in custom_headers {
                if !k.eq_ignore_ascii_case("x-helpy-signature") {
                    headers.push((k.clone(), v.clone()));
                }
            }
        }
        headers.push(("X-Helpy-Signature".to_string(), signature));

        post_json_with_secrets(
            self.config.url.trim(),
            headers,
            body_bytes,
            self.config.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS),
            vec![signing_secret],
        )?;

        Ok(DispatchReceipt {
            connector_id: self.id.clone(),
            external_id: None,
            summary: format!("Delivered signed webhook to {}", self.config.url),
            dry_run: false,
            preview_body,
            artifacts: Vec::new(),
        })
    }
}

/// Computes `sha256=<lowercase hex>` HMAC-SHA256 signature over `body_bytes`.
pub fn sign_webhook_payload(secret: &str, body_bytes: &[u8]) -> HelpyResult<String> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).map_err(|err| {
        HelpyError::Connector(format!("failed to initialize HMAC-SHA256 signer: {err}"))
    })?;
    mac.update(body_bytes);
    let signature_bytes = mac.finalize().into_bytes();
    Ok(format!("sha256={}", hex::encode(signature_bytes)))
}
