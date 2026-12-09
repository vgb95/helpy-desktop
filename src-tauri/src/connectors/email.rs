use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use lettre::message::header::ContentType;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::{Deserialize, Serialize};

use crate::connectors::{
    effective_title, format_meeting_summary_markdown, load_required_secret, resolve_preview_body,
    sanitize_filename_slug, DeliveryConnector, DispatchReceipt, MeetingExportPayload,
    DEFAULT_HTTP_TIMEOUT_SECS,
};
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::{redact_known_secrets, SecretStore};

/// Transport security mode for Option A direct SMTP delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmtpTlsMode {
    StartTls,
    Tls,
    Plain,
}

impl Default for SmtpTlsMode {
    fn default() -> Self {
        Self::StartTls
    }
}

/// Option A: Direct SMTP configuration using `lettre` and a Keychain App Password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub tls_mode: SmtpTlsMode,
    pub username: String,
    pub from: String,
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub subject_prefix: Option<String>,
    pub password_secret_key: String,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

impl SmtpConfig {
    /// Builds a preset configuration for Gmail (`smtp.gmail.com:587` STARTTLS + App Password).
    pub fn gmail(
        username: impl Into<String>,
        from: impl Into<String>,
        to: Vec<String>,
        password_secret_key: impl Into<String>,
    ) -> Self {
        Self {
            host: "smtp.gmail.com".to_string(),
            port: 587,
            tls_mode: SmtpTlsMode::StartTls,
            username: username.into(),
            from: from.into(),
            to,
            cc: Vec::new(),
            subject_prefix: None,
            password_secret_key: password_secret_key.into(),
            timeout_secs: None,
        }
    }

    /// Builds a preset configuration for Outlook / Office 365 (`smtp.office365.com:587` STARTTLS).
    pub fn outlook(
        username: impl Into<String>,
        from: impl Into<String>,
        to: Vec<String>,
        password_secret_key: impl Into<String>,
    ) -> Self {
        Self {
            host: "smtp.office365.com".to_string(),
            port: 587,
            tls_mode: SmtpTlsMode::StartTls,
            username: username.into(),
            from: from.into(),
            to,
            cc: Vec::new(),
            subject_prefix: None,
            password_secret_key: password_secret_key.into(),
            timeout_secs: None,
        }
    }
}

/// Option B: Zero-credential 1-click `.eml` draft + `mailto:` URI configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailDraftConfig {
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub subject_prefix: Option<String>,
    pub output_dir: String,
}

/// Supported modes for `EmailConnector`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmailConfig {
    Smtp(SmtpConfig),
    Draft(EmailDraftConfig),
}

/// Email delivery connector supporting Option A (Direct SMTP via `lettre`) and
/// Option B (Zero-Credential `.eml` draft + `mailto:` URI).
pub struct EmailConnector {
    id: String,
    config: EmailConfig,
    secrets: Option<Arc<dyn SecretStore>>,
}

impl EmailConnector {
    /// Creates an Option A Direct SMTP connector reading its App Password from `secrets`.
    pub fn smtp(id: String, config: SmtpConfig, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            id,
            config: EmailConfig::Smtp(config),
            secrets: Some(secrets),
        }
    }

    /// Creates an Option B zero-credential `.eml` draft + `mailto:` URI connector.
    pub fn draft(id: String, config: EmailDraftConfig) -> Self {
        Self {
            id,
            config: EmailConfig::Draft(config),
            secrets: None,
        }
    }

    fn build_subject(&self, payload: &MeetingExportPayload) -> String {
        let base = effective_title(payload);
        let prefix = match &self.config {
            EmailConfig::Smtp(cfg) => cfg.subject_prefix.as_deref(),
            EmailConfig::Draft(cfg) => cfg.subject_prefix.as_deref(),
        };
        let raw = match prefix.map(str::trim).filter(|s| !s.is_empty()) {
            Some(p) => format!("{p} {base}"),
            None => format!("Meeting Summary: {base}"),
        };
        strip_header_linebreaks(&raw)
    }

    /// Dispatches a single targeted email via configured SMTP credentials to `to_email`.
    pub fn send_with_recipient_override(
        &self,
        to_email: &str,
        subject: &str,
        body: &str,
    ) -> HelpyResult<String> {
        let clean_to = to_email.trim();
        parse_mailbox(clean_to, "SMTP to")?;

        match &self.config {
            EmailConfig::Smtp(cfg) => {
                let store = self.secrets.as_ref().ok_or_else(|| {
                    HelpyError::SecretStore("missing SecretStore for SMTP connector".to_string())
                })?;
                let password = load_required_secret(
                    store,
                    &cfg.password_secret_key,
                    "SMTP password",
                )?;
                let mut override_cfg = cfg.clone();
                override_cfg.to = vec![clean_to.to_string()];
                override_cfg.cc.clear();
                override_cfg.subject_prefix = None;
                validate_smtp_config(&override_cfg)?;

                let clean_subject = strip_header_linebreaks(subject);
                let final_subject = if clean_subject.is_empty() {
                    "Follow-up".to_string()
                } else {
                    clean_subject
                };
                let message = build_lettre_message(&override_cfg, &final_subject, body)?;
                send_smtp_message(&override_cfg, &password, message)?;
                Ok(format!(
                    "Sent SMTP email via {}:{} to {}",
                    override_cfg.host, override_cfg.port, clean_to
                ))
            }
            EmailConfig::Draft(_) => Err(HelpyError::Validation(
                "configured email connector is draft-only, not SMTP".to_string(),
            )),
        }
    }
}

impl DeliveryConnector for EmailConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        match &self.config {
            EmailConfig::Smtp(cfg) => validate_smtp_config(cfg),
            EmailConfig::Draft(cfg) => validate_draft_config(cfg),
        }
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, format_meeting_summary_markdown))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let preview_body = self.render_preview(payload)?;
        let subject = self.build_subject(payload);

        match &self.config {
            EmailConfig::Smtp(cfg) => {
                if payload.dry_run {
                    return Ok(DispatchReceipt {
                        connector_id: self.id.clone(),
                        external_id: None,
                        summary: format!(
                            "Dry run: prepared SMTP email via {}:{} to {} recipient(s)",
                            cfg.host,
                            cfg.port,
                            cfg.to.len()
                        ),
                        dry_run: true,
                        preview_body,
                        artifacts: Vec::new(),
                    });
                }

                let store = self.secrets.as_ref().ok_or_else(|| {
                    HelpyError::SecretStore("missing SecretStore for SMTP connector".to_string())
                })?;
                let password = load_required_secret(
                    store,
                    &cfg.password_secret_key,
                    "SMTP password",
                )?;

                let message = build_lettre_message(cfg, &subject, &preview_body)?;
                send_smtp_message(cfg, &password, message)?;

                Ok(DispatchReceipt {
                    connector_id: self.id.clone(),
                    external_id: None,
                    summary: format!(
                        "Sent SMTP email via {}:{} to {} recipient(s)",
                        cfg.host,
                        cfg.port,
                        cfg.to.len()
                    ),
                    dry_run: false,
                    preview_body,
                    artifacts: Vec::new(),
                })
            }
            EmailConfig::Draft(cfg) => {
                let mailto_uri = build_mailto_uri(&cfg.to, &cfg.cc, &subject, &preview_body);
                if payload.dry_run {
                    return Ok(DispatchReceipt {
                        connector_id: self.id.clone(),
                        external_id: None,
                        summary: "Dry run: prepared RFC 5322 .eml draft and mailto URI".to_string(),
                        dry_run: true,
                        preview_body,
                        artifacts: vec![mailto_uri],
                    });
                }

                let eml_contents = build_rfc5322_eml(cfg, &subject, &preview_body)?;
                let output_dir = PathBuf::from(cfg.output_dir.trim());
                fs::create_dir_all(&output_dir)?;

                let slug = sanitize_filename_slug(effective_title(payload));
                let file_name = format!("{slug}-{}.eml", sanitize_filename_slug(&payload.meeting_id));
                let eml_path = output_dir.join(file_name);
                fs::write(&eml_path, eml_contents.as_bytes())?;

                let eml_path_str = eml_path.to_string_lossy().to_string();
                Ok(DispatchReceipt {
                    connector_id: self.id.clone(),
                    external_id: Some(eml_path_str.clone()),
                    summary: format!("Generated RFC 5322 .eml draft at {eml_path_str}"),
                    dry_run: false,
                    preview_body,
                    artifacts: vec![eml_path_str, mailto_uri],
                })
            }
        }
    }
}

fn validate_smtp_config(cfg: &SmtpConfig) -> HelpyResult<()> {
    if cfg.host.trim().is_empty() {
        return Err(HelpyError::Validation(
            "SMTP host cannot be empty".to_string(),
        ));
    }
    if cfg.port == 0 {
        return Err(HelpyError::Validation(
            "SMTP port must be greater than 0".to_string(),
        ));
    }
    if cfg.username.trim().is_empty() {
        return Err(HelpyError::Validation(
            "SMTP username cannot be empty".to_string(),
        ));
    }
    if cfg.password_secret_key.trim().is_empty() {
        return Err(HelpyError::Validation(
            "SMTP password_secret_key cannot be empty".to_string(),
        ));
    }
    parse_mailbox(&cfg.from, "SMTP from")?;
    if cfg.to.is_empty() {
        return Err(HelpyError::Validation(
            "SMTP 'to' recipient list cannot be empty".to_string(),
        ));
    }
    for addr in &cfg.to {
        parse_mailbox(addr, "SMTP to")?;
    }
    for addr in &cfg.cc {
        parse_mailbox(addr, "SMTP cc")?;
    }
    Ok(())
}

fn validate_draft_config(cfg: &EmailDraftConfig) -> HelpyResult<()> {
    if cfg.output_dir.trim().is_empty() {
        return Err(HelpyError::Validation(
            "email_draft output_dir cannot be empty".to_string(),
        ));
    }
    if let Some(ref from) = cfg.from {
        if !from.trim().is_empty() {
            parse_mailbox(from, "email_draft from")?;
        }
    }
    for addr in &cfg.to {
        if !addr.trim().is_empty() {
            parse_mailbox(addr, "email_draft to")?;
        }
    }
    for addr in &cfg.cc {
        if !addr.trim().is_empty() {
            parse_mailbox(addr, "email_draft cc")?;
        }
    }
    Ok(())
}

fn parse_mailbox(raw: &str, label: &str) -> HelpyResult<Mailbox> {
    raw.trim()
        .parse::<Mailbox>()
        .map_err(|err| HelpyError::Validation(format!("invalid {label} address '{raw}': {err}")))
}

fn build_lettre_message(cfg: &SmtpConfig, subject: &str, body: &str) -> HelpyResult<Message> {
    let from = parse_mailbox(&cfg.from, "SMTP from")?;
    let mut builder = Message::builder()
        .from(from)
        .subject(subject)
        .header(ContentType::TEXT_PLAIN);

    for addr in &cfg.to {
        builder = builder.to(parse_mailbox(addr, "SMTP to")?);
    }
    for addr in &cfg.cc {
        builder = builder.cc(parse_mailbox(addr, "SMTP cc")?);
    }

    builder
        .body(body.to_string())
        .map_err(|err| HelpyError::Connector(format!("failed to build email message: {err}")))
}

fn send_smtp_message(cfg: &SmtpConfig, password: &str, message: Message) -> HelpyResult<()> {
    let cfg = cfg.clone();
    let password = password.to_string();

    let handle = std::thread::Builder::new()
        .name("helpy-smtp-send".to_string())
        .spawn(move || -> HelpyResult<()> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| {
                    HelpyError::Connector(format!("failed to create SMTP async runtime: {err}"))
                })?;

            rt.block_on(async move {
                let creds = Credentials::new(cfg.username.clone(), password.clone());
                let timeout = Duration::from_secs(cfg.timeout_secs.unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS));

                let builder = match cfg.tls_mode {
                    SmtpTlsMode::StartTls => {
                        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&cfg.host).map_err(
                            |err| {
                                HelpyError::Connector(format!(
                                    "SMTP STARTTLS configuration error: {}",
                                    redact_known_secrets(&err.to_string(), &[&password])
                                ))
                            },
                        )?
                    }
                    SmtpTlsMode::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&cfg.host)
                        .map_err(|err| {
                            HelpyError::Connector(format!(
                                "SMTP TLS configuration error: {}",
                                redact_known_secrets(&err.to_string(), &[&password])
                            ))
                        })?,
                    SmtpTlsMode::Plain => {
                        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&cfg.host)
                    }
                };

                let mailer = builder
                    .port(cfg.port)
                    .credentials(creds)
                    .timeout(Some(timeout))
                    .build();

                mailer.send(message).await.map_err(|err| {
                    HelpyError::Connector(format!(
                        "SMTP transport error: {}",
                        redact_known_secrets(&err.to_string(), &[&password])
                    ))
                })?;

                Ok(())
            })
        })
        .map_err(|err| HelpyError::Connector(format!("failed to spawn SMTP worker: {err}")))?;

    handle
        .join()
        .map_err(|_| HelpyError::Connector("SMTP worker thread panicked".to_string()))?
}

/// Builds a properly percent-encoded `mailto:` URI for 1-click desktop email draft launching.
pub fn build_mailto_uri(to: &[String], cc: &[String], subject: &str, body: &str) -> String {
    let to_joined = to
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| urlencoding::encode(s).into_owned())
        .collect::<Vec<_>>()
        .join(",");

    let mut params = vec![
        format!("subject={}", urlencoding::encode(subject)),
        format!("body={}", urlencoding::encode(body)),
    ];

    let cc_joined = cc
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| urlencoding::encode(s).into_owned())
        .collect::<Vec<_>>()
        .join(",");
    if !cc_joined.is_empty() {
        params.push(format!("cc={cc_joined}"));
    }

    format!("mailto:{to_joined}?{}", params.join("&"))
}

/// Builds an RFC 5322 `.eml` draft payload containing `X-Unsent: 1`.
pub fn build_rfc5322_eml(cfg: &EmailDraftConfig, subject: &str, body: &str) -> HelpyResult<String> {
    let mut headers = Vec::new();
    headers.push("X-Unsent: 1".to_string());
    headers.push(format!("Date: {}", Utc::now().to_rfc2822()));
    headers.push("MIME-Version: 1.0".to_string());
    headers.push("Content-Type: text/plain; charset=utf-8".to_string());
    headers.push("Content-Transfer-Encoding: 8bit".to_string());
    headers.push("X-Mailer: Helpy".to_string());

    if let Some(ref from) = cfg.from {
        let cleaned = strip_header_linebreaks(from.trim());
        if !cleaned.is_empty() {
            headers.push(format!("From: {cleaned}"));
        }
    }

    let to_list: Vec<String> = cfg
        .to
        .iter()
        .map(|s| strip_header_linebreaks(s.trim()))
        .filter(|s| !s.is_empty())
        .collect();
    if !to_list.is_empty() {
        headers.push(format!("To: {}", to_list.join(", ")));
    }

    let cc_list: Vec<String> = cfg
        .cc
        .iter()
        .map(|s| strip_header_linebreaks(s.trim()))
        .filter(|s| !s.is_empty())
        .collect();
    if !cc_list.is_empty() {
        headers.push(format!("Cc: {}", cc_list.join(", ")));
    }

    headers.push(format!("Subject: {}", strip_header_linebreaks(subject)));

    let normalized_body = body.replace("\r\n", "\n").replace('\n', "\r\n");
    Ok(format!("{}\r\n\r\n{}\r\n", headers.join("\r\n"), normalized_body))
}

/// Writes an RFC 5322 `.eml` draft (`X-Unsent: 1`) into `export_dir` for Apple Mail / default mail app.
pub fn write_unsent_eml_draft(
    export_dir: &Path,
    from: Option<&str>,
    to_name: &str,
    to_email: &str,
    subject: &str,
    body: &str,
) -> HelpyResult<PathBuf> {
    let clean_email = strip_header_linebreaks(to_email.trim());
    let clean_name = strip_header_linebreaks(to_name.trim()).replace(['<', '>', '"'], "");
    let to_list = if clean_email.is_empty() {
        Vec::new()
    } else if clean_name.is_empty() {
        vec![clean_email]
    } else {
        vec![format!("\"{clean_name}\" <{clean_email}>")]
    };

    let draft_cfg = EmailDraftConfig {
        from: from.map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string),
        to: to_list,
        cc: Vec::new(),
        subject_prefix: None,
        output_dir: export_dir.to_string_lossy().to_string(),
    };
    let clean_subject = strip_header_linebreaks(subject);
    let final_subject = if clean_subject.is_empty() {
        "Follow-up".to_string()
    } else {
        clean_subject
    };
    let eml_contents = build_rfc5322_eml(&draft_cfg, &final_subject, body)?;

    fs::create_dir_all(export_dir)?;
    let ts = Utc::now().timestamp_millis();
    let short_id = &uuid::Uuid::new_v4().simple().to_string()[..6];
    let path = export_dir.join(format!("helpy_draft_{ts}_{short_id}.eml"));
    fs::write(&path, eml_contents.as_bytes())?;
    Ok(path)
}

fn strip_header_linebreaks(input: &str) -> String {
    input.replace(['\r', '\n'], " ").trim().to_string()
}
