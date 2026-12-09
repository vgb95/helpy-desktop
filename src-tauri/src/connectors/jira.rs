use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::connectors::{
    effective_title, format_meeting_summary_markdown, load_required_secret, post_json_with_secrets,
    resolve_preview_body, validate_http_url, DeliveryConnector, DispatchReceipt,
    MeetingExportPayload, DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

/// Non-secret configuration for the Jira Cloud REST v3 connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiraConfig {
    pub base_url: String,
    pub project_key: String,
    #[serde(default = "default_issue_type")]
    pub issue_type: String,
    pub email: String,
    pub api_token_secret_key: String,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

fn default_issue_type() -> String {
    "Task".to_string()
}

/// Jira REST API v3 delivery driver posting `/rest/api/3/issue` with Basic Auth (`email:token`).
pub struct JiraConnector {
    id: String,
    config: JiraConfig,
    secrets: Arc<dyn SecretStore>,
}

impl JiraConnector {
    pub fn new(id: String, config: JiraConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    fn issue_endpoint(&self) -> String {
        format!("{}/rest/api/3/issue", self.config.base_url.trim().trim_end_matches('/'))
    }
}

impl DeliveryConnector for JiraConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        validate_http_url(&self.config.base_url, "jira base_url")?;
        if self.config.project_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "jira project_key cannot be empty".to_string(),
            ));
        }
        if self.config.email.trim().is_empty() {
            return Err(HelpyError::Validation(
                "jira email cannot be empty".to_string(),
            ));
        }
        if self.config.api_token_secret_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "jira api_token_secret_key cannot be empty".to_string(),
            ));
        }
        Ok(())
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, |p| {
            format_meeting_summary_markdown(p)
        }))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let body_text = self.render_preview(payload)?;
        let summary = effective_title(payload).to_string();
        let issue_type = if self.config.issue_type.trim().is_empty() {
            "Task"
        } else {
            self.config.issue_type.trim()
        };

        if payload.dry_run {
            return Ok(DispatchReceipt {
                connector_id: self.id.clone(),
                external_id: None,
                summary: format!(
                    "Dry run: would create Jira {issue_type} in project '{}'.",
                    self.config.project_key.trim()
                ),
                dry_run: true,
                preview_body: body_text,
                artifacts: vec![],
            });
        }

        let token = load_required_secret(
            &self.secrets,
            &self.config.api_token_secret_key,
            "jira api_token",
        )?;
        let raw_auth = format!("{}:{}", self.config.email.trim(), token.trim());
        let encoded_auth = encode_base64(raw_auth.as_bytes());
        let auth_header = format!("Basic {encoded_auth}");

        let jira_payload = json!({
            "fields": {
                "project": { "key": self.config.project_key.trim() },
                "summary": summary,
                "issuetype": { "name": issue_type },
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [
                        {
                            "type": "paragraph",
                            "content": [
                                { "type": "text", "text": body_text }
                            ]
                        }
                    ]
                }
            }
        });
        let body_bytes = serde_json::to_vec(&jira_payload).map_err(|e| {
            HelpyError::Connector(format!("failed to serialize Jira issue payload: {e}"))
        })?;

        let response = post_json_with_secrets(
            &self.issue_endpoint(),
            vec![("Authorization".to_string(), auth_header.clone())],
            body_bytes,
            self.config.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS),
            vec![token, encoded_auth, auth_header],
        )?;

        let parsed: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
        let key = parsed["key"]
            .as_str()
            .or_else(|| parsed["id"].as_str())
            .map(ToString::to_string);
        let browse_url = key.as_ref().map(|k| {
            format!(
                "{}/browse/{k}",
                self.config.base_url.trim().trim_end_matches('/')
            )
        });
        let display_summary = format!(
            "Created Jira issue ({}) in project '{}'.",
            key.as_deref().unwrap_or("created"),
            self.config.project_key.trim()
        );

        Ok(DispatchReceipt {
            connector_id: self.id.clone(),
            external_id: key,
            summary: display_summary,
            dry_run: false,
            preview_body: body_text,
            artifacts: browse_url.into_iter().collect(),
        })
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;
    use crate::llm::{
        ActionItem, ActionOwner, ActionPriority, MeetingInsights, MeetingLanguage,
    };
    use crate::secrets::InMemorySecretStore;

    #[test]
    fn v10_jira_connector_creates_issue_with_basic_auth_and_redacts_secret() {
        let secret = "ATATT3xJiraSecretToken98765";
        let store: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        store.set_secret("jira_api_token", secret).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let handle = thread::spawn(move || {
            for idx in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf).unwrap();
                let (status, body) = if idx == 0 {
                    ("201 Created", r#"{"id":"10099","key":"HLP-19"}"#.to_string())
                } else {
                    ("403 Forbidden", format!(r#"{{"error":"denied {secret}"}}"#))
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(resp.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        });

        let payload = MeetingExportPayload {
            meeting_id: "mtg-jira-1".to_string(),
            title: "Audit Jira Sync".to_string(),
            started_at: 1_700_000_000,
            ended_at: Some(1_700_000_180),
            manual_notes: "- Create task in Jira".to_string(),
            insights: MeetingInsights {
                title: "Audit Jira Sync".to_string(),
                language: MeetingLanguage::En,
                executive_summary: "Automate sprint action creation.".to_string(),
                key_decisions: vec!["Use Jira Cloud project HLP".to_string()],
                action_items: vec![ActionItem {
                    task: "Verify REST v3 issue payload".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Tomorrow".to_string()),
                    priority: ActionPriority::Medium,
                }],
                follow_up_suggestions: vec![],
                open_questions: vec![],
                ..Default::default()
            },
            rendered_override: None,
            dry_run: false,
            force: false,
        };

        let connector = JiraConnector::new(
            "conn-jira".to_string(),
            JiraConfig {
                base_url: base_url.clone(),
                project_key: "HLP".to_string(),
                issue_type: "Task".to_string(),
                email: "pm@helpy.ai".to_string(),
                api_token_secret_key: "jira_api_token".to_string(),
                timeout_secs: Some(5),
            },
            Arc::clone(&store),
        );

        let receipt = connector.send(&payload).unwrap();
        assert_eq!(receipt.external_id.as_deref(), Some("HLP-19"));
        assert!(receipt
            .artifacts
            .iter()
            .any(|u| u.ends_with("/browse/HLP-19")));

        let err = connector.send(&payload).unwrap_err().to_string();
        assert!(!err.contains(secret));
        assert!(err.contains("[REDACTED]"));

        handle.join().unwrap();
    }
}
