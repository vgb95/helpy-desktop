use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::connectors::{
    format_meeting_summary_markdown, load_required_secret, post_json_with_secrets,
    resolve_preview_body, validate_http_url, DeliveryConnector, DispatchReceipt,
    MeetingExportPayload, DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

const DEFAULT_META_GRAPH_API_BASE: &str = "https://graph.facebook.com/v20.0";

fn default_meta_graph_api_base() -> String {
    DEFAULT_META_GRAPH_API_BASE.to_string()
}

/// Decoupled WhatsApp delivery driver selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "driver", rename_all = "snake_case")]
pub enum WhatsAppDriver {
    /// Zero-credential deep link (`https://wa.me/...`).
    WaMeLink {
        #[serde(default)]
        phone_number: Option<String>,
    },
    /// Self-hosted Evolution API or WAHA HTTP endpoint with Keychain API key.
    SelfHostedApi {
        endpoint_url: String,
        recipient: String,
        api_key_secret_key: String,
        #[serde(default)]
        api_key_header: Option<String>,
    },
    /// Official Meta WhatsApp Cloud API (`/{phone_number_id}/messages`) with Keychain access token.
    MetaCloudApi {
        #[serde(default = "default_meta_graph_api_base")]
        api_base: String,
        phone_number_id: String,
        recipient: String,
        access_token_secret_key: String,
    },
}

/// Configuration for the WhatsApp delivery connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhatsAppConfig {
    #[serde(flatten)]
    pub driver: WhatsAppDriver,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

/// WhatsApp delivery connector supporting `wa.me` deep links, self-hosted bridges, and Meta Cloud API.
pub struct WhatsAppConnector {
    id: String,
    config: WhatsAppConfig,
    secrets: Arc<dyn SecretStore>,
}

impl WhatsAppConnector {
    /// Creates a new `WhatsAppConnector` backed by `secrets`.
    pub fn new(id: String, config: WhatsAppConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    /// Builds a properly URL-encoded `https://wa.me/` deep link.
    pub fn build_wa_me_url(phone_number: Option<&str>, text: &str) -> String {
        let digits: String = phone_number
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        let encoded_text = urlencoding::encode(text);
        if digits.is_empty() {
            format!("https://wa.me/?text={encoded_text}")
        } else {
            format!("https://wa.me/{digits}?text={encoded_text}")
        }
    }
}

impl DeliveryConnector for WhatsAppConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        match &self.config.driver {
            WhatsAppDriver::WaMeLink { .. } => Ok(()),
            WhatsAppDriver::SelfHostedApi {
                endpoint_url,
                recipient,
                api_key_secret_key,
                ..
            } => {
                validate_http_url(endpoint_url, "whatsapp self_hosted_api endpoint_url")?;
                if recipient.trim().is_empty() {
                    return Err(HelpyError::Validation(
                        "whatsapp self_hosted_api recipient cannot be empty".to_string(),
                    ));
                }
                if api_key_secret_key.trim().is_empty() {
                    return Err(HelpyError::Validation(
                        "whatsapp self_hosted_api api_key_secret_key cannot be empty".to_string(),
                    ));
                }
                Ok(())
            }
            WhatsAppDriver::MetaCloudApi {
                api_base,
                phone_number_id,
                recipient,
                access_token_secret_key,
            } => {
                validate_http_url(api_base, "whatsapp meta_cloud_api api_base")?;
                if phone_number_id.trim().is_empty() {
                    return Err(HelpyError::Validation(
                        "whatsapp meta_cloud_api phone_number_id cannot be empty".to_string(),
                    ));
                }
                if recipient.trim().is_empty() {
                    return Err(HelpyError::Validation(
                        "whatsapp meta_cloud_api recipient cannot be empty".to_string(),
                    ));
                }
                if access_token_secret_key.trim().is_empty() {
                    return Err(HelpyError::Validation(
                        "whatsapp meta_cloud_api access_token_secret_key cannot be empty"
                            .to_string(),
                    ));
                }
                Ok(())
            }
        }
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, format_meeting_summary_markdown))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let preview_body = self.render_preview(payload)?;
        let timeout_secs = self.config.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS);

        match &self.config.driver {
            WhatsAppDriver::WaMeLink { phone_number } => {
                let url = Self::build_wa_me_url(phone_number.as_deref(), &preview_body);
                let summary = if payload.dry_run {
                    "Dry run: generated WhatsApp wa.me deep link".to_string()
                } else {
                    "Generated WhatsApp wa.me deep link".to_string()
                };
                Ok(DispatchReceipt {
                    connector_id: self.id.clone(),
                    external_id: None,
                    summary,
                    dry_run: payload.dry_run,
                    preview_body,
                    artifacts: vec![url],
                })
            }
            WhatsAppDriver::SelfHostedApi {
                endpoint_url,
                recipient,
                api_key_secret_key,
                api_key_header,
            } => {
                if payload.dry_run {
                    return Ok(DispatchReceipt {
                        connector_id: self.id.clone(),
                        external_id: None,
                        summary: format!(
                            "Dry run: prepared self-hosted WhatsApp message for {recipient}"
                        ),
                        dry_run: true,
                        preview_body,
                        artifacts: Vec::new(),
                    });
                }

                let api_key = load_required_secret(
                    &self.secrets,
                    api_key_secret_key,
                    "whatsapp self-hosted API key",
                )?;
                let header_name = api_key_header
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("apikey");
                let header_value = if header_name.eq_ignore_ascii_case("authorization") {
                    format!("Bearer {api_key}")
                } else {
                    api_key.clone()
                };

                let body = json!({
                    "number": recipient.trim(),
                    "text": preview_body,
                });
                let body_bytes = serde_json::to_vec(&body).map_err(|err| {
                    HelpyError::Connector(format!("failed to serialize WhatsApp payload: {err}"))
                })?;

                let response = post_json_with_secrets(
                    endpoint_url.trim(),
                    vec![(header_name.to_string(), header_value)],
                    body_bytes,
                    timeout_secs,
                    vec![api_key],
                )?;

                let external_id = serde_json::from_str::<Value>(&response.body)
                    .ok()
                    .and_then(|v| {
                        v.get("id")
                            .or_else(|| v.get("key").and_then(|k| k.get("id")))
                            .and_then(Value::as_str)
                            .map(ToString::to_string)
                    });

                Ok(DispatchReceipt {
                    connector_id: self.id.clone(),
                    external_id,
                    summary: format!("Sent WhatsApp message via self-hosted API to {recipient}"),
                    dry_run: false,
                    preview_body,
                    artifacts: Vec::new(),
                })
            }
            WhatsAppDriver::MetaCloudApi {
                api_base,
                phone_number_id,
                recipient,
                access_token_secret_key,
            } => {
                if payload.dry_run {
                    return Ok(DispatchReceipt {
                        connector_id: self.id.clone(),
                        external_id: None,
                        summary: format!(
                            "Dry run: prepared Meta Cloud API WhatsApp message for {recipient}"
                        ),
                        dry_run: true,
                        preview_body,
                        artifacts: Vec::new(),
                    });
                }

                let access_token = load_required_secret(
                    &self.secrets,
                    access_token_secret_key,
                    "whatsapp Meta Cloud access_token",
                )?;
                let endpoint = format!(
                    "{}/{}/messages",
                    api_base.trim().trim_end_matches('/'),
                    phone_number_id.trim()
                );

                let body = json!({
                    "messaging_product": "whatsapp",
                    "to": recipient.trim(),
                    "type": "text",
                    "text": {
                        "preview_url": false,
                        "body": preview_body
                    }
                });
                let body_bytes = serde_json::to_vec(&body).map_err(|err| {
                    HelpyError::Connector(format!(
                        "failed to serialize Meta Cloud WhatsApp payload: {err}"
                    ))
                })?;

                let response = post_json_with_secrets(
                    &endpoint,
                    vec![(
                        "Authorization".to_string(),
                        format!("Bearer {access_token}"),
                    )],
                    body_bytes,
                    timeout_secs,
                    vec![access_token],
                )?;

                let external_id = serde_json::from_str::<Value>(&response.body)
                    .ok()
                    .and_then(|v| {
                        v.get("messages")
                            .and_then(Value::as_array)
                            .and_then(|arr| arr.first())
                            .and_then(|msg| msg.get("id"))
                            .and_then(Value::as_str)
                            .map(ToString::to_string)
                    });

                Ok(DispatchReceipt {
                    connector_id: self.id.clone(),
                    external_id,
                    summary: format!("Sent WhatsApp message via Meta Cloud API to {recipient}"),
                    dry_run: false,
                    preview_body,
                    artifacts: Vec::new(),
                })
            }
        }
    }
}
