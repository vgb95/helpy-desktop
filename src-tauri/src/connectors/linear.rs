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

pub const DEFAULT_LINEAR_GRAPHQL_URL: &str = "https://api.linear.app/graphql";

/// Non-secret configuration for the Linear Issues GraphQL connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinearConfig {
    pub team_id: String,
    pub api_key_secret_key: String,
    #[serde(default)]
    pub api_url: Option<String>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

/// Linear Issues GraphQL delivery driver (`issueCreate` mutation).
pub struct LinearConnector {
    id: String,
    config: LinearConfig,
    secrets: Arc<dyn SecretStore>,
}

impl LinearConnector {
    pub fn new(id: String, config: LinearConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config,
            secrets,
        }
    }

    fn resolved_api_url(&self) -> &str {
        self.config
            .api_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_LINEAR_GRAPHQL_URL)
    }
}

impl DeliveryConnector for LinearConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        if self.config.team_id.trim().is_empty() {
            return Err(HelpyError::Validation(
                "linear team_id cannot be empty".to_string(),
            ));
        }
        if self.config.api_key_secret_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "linear api_key_secret_key cannot be empty".to_string(),
            ));
        }
        validate_http_url(self.resolved_api_url(), "linear api_url")?;
        Ok(())
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, |p| {
            format_meeting_summary_markdown(p)
        }))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let description = self.render_preview(payload)?;
        let title = effective_title(payload).to_string();

        if payload.dry_run {
            return Ok(DispatchReceipt {
                connector_id: self.id.clone(),
                external_id: None,
                summary: format!(
                    "Dry run: would create Linear issue in team '{}'.",
                    self.config.team_id.trim()
                ),
                dry_run: true,
                preview_body: description,
                artifacts: vec![],
            });
        }

        let api_key = load_required_secret(
            &self.secrets,
            &self.config.api_key_secret_key,
            "linear api_key",
        )?;

        let mut input = json!({
            "teamId": self.config.team_id.trim(),
            "title": title,
            "description": description,
        });
        if let Some(prio) = self.config.priority {
            input["priority"] = json!(prio.clamp(0, 4));
        }

        let gql_body = json!({
            "query": "mutation IssueCreate($input: IssueCreateInput!) { issueCreate(input: $input) { success issue { id identifier url } } }",
            "variables": { "input": input }
        });
        let body_bytes = serde_json::to_vec(&gql_body).map_err(|e| {
            HelpyError::Connector(format!("failed to serialize Linear GraphQL body: {e}"))
        })?;

        let response = post_json_with_secrets(
            self.resolved_api_url(),
            vec![("Authorization".to_string(), api_key.trim().to_string())],
            body_bytes,
            self.config.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS),
            vec![api_key],
        )?;

        let parsed: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
        if let Some(errs) = parsed.get("errors").and_then(Value::as_array) {
            if !errs.is_empty() {
                return Err(HelpyError::Connector(format!(
                    "Linear GraphQL returned error: {}",
                    errs[0]
                )));
            }
        }
        let issue = &parsed["data"]["issueCreate"]["issue"];
        let identifier = issue["identifier"]
            .as_str()
            .or_else(|| issue["id"].as_str())
            .map(ToString::to_string);
        let url = issue["url"].as_str().map(ToString::to_string);
        let summary_text = format!(
            "Created Linear issue ({}) in team '{}'.",
            identifier.as_deref().unwrap_or("created"),
            self.config.team_id.trim()
        );

        Ok(DispatchReceipt {
            connector_id: self.id.clone(),
            external_id: identifier,
            summary: summary_text,
            dry_run: false,
            preview_body: description,
            artifacts: url.into_iter().collect(),
        })
    }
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

    fn sample_payload() -> MeetingExportPayload {
        MeetingExportPayload {
            meeting_id: "mtg-linear-1".to_string(),
            title: "Ship Linear 1-click ticket".to_string(),
            started_at: 1_700_000_000,
            ended_at: Some(1_700_000_120),
            manual_notes: "- Create ticket in Linear".to_string(),
            insights: MeetingInsights {
                title: "Ship Linear 1-click ticket".to_string(),
                language: MeetingLanguage::En,
                executive_summary: "Dispatch action item directly to Linear.".to_string(),
                key_decisions: vec!["Track in ENG team".to_string()],
                action_items: vec![ActionItem {
                    task: "Verify GraphQL payload".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Today".to_string()),
                    priority: ActionPriority::High,
                }],
                follow_up_suggestions: vec![],
                open_questions: vec![],
                ..Default::default()
            },
            rendered_override: None,
            dry_run: false,
            force: false,
        }
    }

    #[test]
    fn v10_linear_connector_creates_issue_and_redacts_secret_on_error() {
        let secret = "lin_api_test_secret_token_xyz987";
        let store: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
        store.set_secret("linear_api_key", secret).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server_url = format!("http://{addr}/graphql");

        let handle = thread::spawn(move || {
            for idx in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf).unwrap();
                let (status, body) = if idx == 0 {
                    (
                        "200 OK",
                        r#"{"data":{"issueCreate":{"success":true,"issue":{"id":"iss-1","identifier":"ENG-42","url":"https://linear.app/helpy/issue/ENG-42"}}}}"#.to_string(),
                    )
                } else {
                    (
                        "401 Unauthorized",
                        format!(r#"{{"error":"bad key {secret}"}}"#),
                    )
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

        let connector = LinearConnector::new(
            "conn-linear".to_string(),
            LinearConfig {
                team_id: "team-eng".to_string(),
                api_key_secret_key: "linear_api_key".to_string(),
                api_url: Some(server_url),
                priority: Some(2),
                timeout_secs: Some(5),
            },
            Arc::clone(&store),
        );

        let receipt = connector.send(&sample_payload()).unwrap();
        assert_eq!(receipt.external_id.as_deref(), Some("ENG-42"));
        assert!(receipt.artifacts.iter().any(|u| u.contains("ENG-42")));

        let err_msg = connector.send(&sample_payload()).unwrap_err().to_string();
        assert!(!err_msg.contains(secret));
        assert!(err_msg.contains("[REDACTED]"));

        handle.join().unwrap();
    }
}
