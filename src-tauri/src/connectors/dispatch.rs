use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::connectors::{
    expand_secret_variants, extract_referenced_secret_keys, is_transient_connector_error,
    ConnectorFactory, DeliveryConnector, DispatchReceipt, MeetingExportPayload,
};
use crate::db::repository::MeetingRepository;
use crate::domain::{Connector, DispatchStatus, MeetingStatus};
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::MeetingInsights;
use crate::secrets::{redact_known_secrets, SecretStore};

/// Default bounded retry count for transient connector delivery failures.
pub const DEFAULT_DISPATCH_MAX_RETRIES: usize = 2;

const DEFAULT_RETRY_BACKOFF_MS: u64 = 50;

#[derive(Serialize)]
struct CanonicalExportContent<'a> {
    meeting_id: &'a str,
    title: &'a str,
    started_at: i64,
    ended_at: Option<i64>,
    manual_notes: &'a str,
    insights: &'a MeetingInsights,
    rendered_override: Option<&'a str>,
}

/// Computes a canonical SHA-256 hex digest of the export payload content
/// (excluding transient control flags `dry_run` and `force`).
pub fn compute_payload_hash(payload: &MeetingExportPayload) -> String {
    let canonical = CanonicalExportContent {
        meeting_id: &payload.meeting_id,
        title: &payload.title,
        started_at: payload.started_at,
        ended_at: payload.ended_at,
        manual_notes: &payload.manual_notes,
        insights: &payload.insights,
        rendered_override: payload.rendered_override.as_deref(),
    };

    let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    hex::encode(digest)
}

/// Computes the deterministic SHA-256 idempotency key for `{meeting_id}:{connector_id}:{payload_hash}`.
pub fn compute_idempotency_key(meeting_id: &str, connector_id: &str, payload_hash: &str) -> String {
    let input = format!("{meeting_id}:{connector_id}:{payload_hash}");
    let digest = Sha256::digest(input.as_bytes());
    hex::encode(digest)
}

/// Coordinates connector construction, dry-run previews, idempotent dispatch, bounded retries,
/// secret redaction, and meeting lifecycle transitions.
#[derive(Clone)]
pub struct DispatchManager {
    repo: MeetingRepository,
    secrets: Arc<dyn SecretStore>,
    max_retries: usize,
    retry_backoff_ms: u64,
}

impl std::fmt::Debug for DispatchManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DispatchManager")
            .field("max_retries", &self.max_retries)
            .field("retry_backoff_ms", &self.retry_backoff_ms)
            .finish()
    }
}

impl DispatchManager {
    /// Creates a `DispatchManager` using the given SQLite repository and `SecretStore`.
    pub fn new(repo: MeetingRepository, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            repo,
            secrets,
            max_retries: DEFAULT_DISPATCH_MAX_RETRIES,
            retry_backoff_ms: DEFAULT_RETRY_BACKOFF_MS,
        }
    }

    /// Configures the maximum number of retry attempts on transient delivery errors.
    pub fn with_max_retries(mut self, max_retries: usize) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Configures the base backoff delay in milliseconds between retries.
    pub fn with_retry_backoff_ms(mut self, retry_backoff_ms: u64) -> Self {
        self.retry_backoff_ms = retry_backoff_ms;
        self
    }

    /// Looks up a persisted connector by ID and dispatches `payload` to it.
    pub fn dispatch_by_id(
        &self,
        connector_id: &str,
        payload: &MeetingExportPayload,
    ) -> HelpyResult<DispatchReceipt> {
        let connector = self.repo.get_connector(connector_id)?;
        self.dispatch(&connector, payload)
    }

    /// Executes preview/dry-run or live idempotent delivery for a single connector.
    pub fn dispatch(
        &self,
        connector: &Connector,
        payload: &MeetingExportPayload,
    ) -> HelpyResult<DispatchReceipt> {
        if !connector.enabled {
            return Err(HelpyError::Validation(format!(
                "connector '{}' is disabled",
                connector.id
            )));
        }

        let driver = ConnectorFactory::build(connector, &self.secrets)?;
        driver.validate_config()?;

        // Dry-run validates config and produces a preview receipt without mutating DB state
        // or calling external networks/disk sinks.
        if payload.dry_run {
            return driver.send(payload);
        }

        let meeting = self.repo.get_meeting(&payload.meeting_id)?;
        let payload_hash = compute_payload_hash(payload);
        let idempotency_key =
            compute_idempotency_key(&payload.meeting_id, &connector.id, &payload_hash);

        let existing = self
            .repo
            .find_dispatch_by_idempotency_key(&idempotency_key)?;

        if let Some(ref log) = existing {
            if log.status == DispatchStatus::Sent && !payload.force {
                let preview_body = driver.render_preview(payload)?;
                tracing::info!(
                    meeting_id = %payload.meeting_id,
                    connector_id = %connector.id,
                    idempotency_key = %idempotency_key,
                    "skipping duplicate dispatch for already-sent idempotency key"
                );
                return Ok(DispatchReceipt {
                    connector_id: connector.id.clone(),
                    external_id: Some(log.id.clone()),
                    summary: format!(
                        "Skipped duplicate dispatch (already sent at {})",
                        log.sent_at.unwrap_or_default()
                    ),
                    dry_run: false,
                    preview_body,
                    artifacts: Vec::new(),
                });
            }
        }

        match meeting.status {
            MeetingStatus::ReadyForReview | MeetingStatus::Completed => {
                self.repo
                    .transition_meeting_status(&payload.meeting_id, MeetingStatus::Dispatching)?;
            }
            MeetingStatus::Dispatching => {}
            other => {
                return Err(HelpyError::InvalidTransition {
                    from: other.to_string(),
                    to: MeetingStatus::Dispatching.to_string(),
                });
            }
        }

        let log = match existing {
            Some(existing_log) => self.repo.reset_dispatch_to_pending(&existing_log.id)?,
            None => {
                let log_id = Uuid::new_v4().to_string();
                self.repo.insert_pending_dispatch(
                    &log_id,
                    &payload.meeting_id,
                    &connector.id,
                    &idempotency_key,
                )?
            }
        };

        match self.execute_with_retry(driver.as_ref(), payload, connector) {
            Ok(receipt) => {
                let sent_at = Utc::now().timestamp();
                self.repo.mark_dispatch_sent(&log.id, sent_at)?;
                self.repo
                    .transition_meeting_status(&payload.meeting_id, MeetingStatus::Completed)?;
                Ok(receipt)
            }
            Err(err) => {
                let safe_err_msg = self.redact_error_for_connector(connector, &err.to_string());
                self.repo.mark_dispatch_failed(&log.id, &safe_err_msg)?;
                self.repo.fail_meeting(&payload.meeting_id, &safe_err_msg)?;
                Err(rewrite_error_message(err, safe_err_msg))
            }
        }
    }

    fn execute_with_retry(
        &self,
        driver: &dyn DeliveryConnector,
        payload: &MeetingExportPayload,
        connector: &Connector,
    ) -> HelpyResult<DispatchReceipt> {
        let mut last_err: Option<HelpyError> = None;

        for attempt in 0..=self.max_retries {
            match driver.send(payload) {
                Ok(receipt) => return Ok(receipt),
                Err(err) => {
                    let retryable = is_transient_connector_error(&err) && attempt < self.max_retries;
                    let safe_msg = self.redact_error_for_connector(connector, &err.to_string());
                    tracing::warn!(
                        meeting_id = %payload.meeting_id,
                        connector_id = %connector.id,
                        attempt = attempt + 1,
                        max_attempts = self.max_retries + 1,
                        retryable,
                        "connector dispatch attempt failed: {safe_msg}"
                    );
                    last_err = Some(err);
                    if !retryable {
                        break;
                    }
                    if self.retry_backoff_ms > 0 {
                        let delay_ms = self.retry_backoff_ms.saturating_mul((attempt as u64) + 1);
                        std::thread::sleep(Duration::from_millis(delay_ms));
                    }
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            HelpyError::Connector("dispatch failed with unknown error".to_string())
        }))
    }

    fn redact_error_for_connector(&self, connector: &Connector, raw_error: &str) -> String {
        let secret_keys = extract_referenced_secret_keys(&connector.config_json);
        let mut secret_values = Vec::new();
        for key in secret_keys {
            if let Ok(Some(val)) = self.secrets.get_secret(&key) {
                secret_values.extend(expand_secret_variants(&val));
            }
        }
        let refs: Vec<&str> = secret_values.iter().map(String::as_str).collect();
        redact_known_secrets(raw_error, &refs)
    }
}

fn rewrite_error_message(err: HelpyError, safe_msg: String) -> HelpyError {
    match err {
        HelpyError::Validation(_) => HelpyError::Validation(safe_msg),
        HelpyError::SecretStore(_) => HelpyError::SecretStore(safe_msg),
        HelpyError::InvalidTransition { from, to } => HelpyError::InvalidTransition { from, to },
        HelpyError::NotFound(_) => HelpyError::NotFound(safe_msg),
        HelpyError::Database(db_err) => HelpyError::Database(db_err),
        _ => HelpyError::Connector(safe_msg),
    }
}
