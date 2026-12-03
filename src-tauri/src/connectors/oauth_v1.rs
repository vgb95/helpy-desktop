use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::connectors::{
    format_meeting_summary_markdown, resolve_preview_body, DeliveryConnector, DispatchReceipt,
    MeetingExportPayload,
};
use crate::error::{HelpyError, HelpyResult};

const GMAIL_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GMAIL_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const GMAIL_DEFAULT_SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/gmail.compose",
    "https://www.googleapis.com/auth/gmail.send",
];

const GRAPH_DEFAULT_SCOPES: &[&str] = &["Mail.Send", "offline_access", "User.Read"];

/// Public OAuth2 PKCE configuration (contains zero client secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthPkceConfig {
    pub client_id: String,
    pub redirect_uri: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub tenant_id: Option<String>,
    #[serde(default)]
    pub token_secret_key: Option<String>,
}

/// RFC 7636 PKCE verifier and S256 challenge pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PkceChallenge {
    pub code_verifier: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
}

impl PkceChallenge {
    /// Generates a fresh 64-character URL-safe PKCE verifier and S256 challenge.
    pub fn generate() -> Self {
        let raw = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        Self::from_verifier(raw)
    }

    /// Computes an S256 PKCE challenge from an explicit verifier string.
    pub fn from_verifier(verifier: impl Into<String>) -> Self {
        let code_verifier = verifier.into();
        let hash = Sha256::digest(code_verifier.as_bytes());
        let code_challenge = base64_url_encode_nopad(&hash);
        Self {
            code_verifier,
            code_challenge,
            code_challenge_method: "S256".to_string(),
        }
    }
}

/// Trait implemented by V1 OAuth2 PKCE provider scaffolds (Gmail API, Microsoft Graph).
pub trait OAuthPkceProvider: Send + Sync {
    /// Returns the provider identifier (e.g. `"gmail_oauth"` or `"graph_oauth"`).
    fn provider_id(&self) -> &str;

    /// Returns the OAuth2 authorization endpoint URL.
    fn authorization_endpoint(&self) -> String;

    /// Returns the OAuth2 token exchange endpoint URL.
    fn token_endpoint(&self) -> String;

    /// Returns default scopes when `OAuthPkceConfig.scopes` is empty.
    fn default_scopes(&self) -> &[&str];

    /// Validates public OAuth2 PKCE configuration (zero hardcoded client secrets).
    fn validate_pkce_config(&self, config: &OAuthPkceConfig) -> HelpyResult<()> {
        if config.client_id.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "{} client_id cannot be empty",
                self.provider_id()
            )));
        }
        let redirect = config.redirect_uri.trim();
        if redirect.is_empty()
            || (!redirect.starts_with("http://")
                && !redirect.starts_with("https://")
                && !redirect.contains("://"))
        {
            return Err(HelpyError::Validation(format!(
                "{} redirect_uri must be a valid URI",
                self.provider_id()
            )));
        }
        Ok(())
    }

    /// Builds a complete RFC 7636 PKCE authorization URL for launching in the system browser.
    fn build_authorization_url(
        &self,
        config: &OAuthPkceConfig,
        pkce: &PkceChallenge,
        state: &str,
    ) -> HelpyResult<String> {
        self.validate_pkce_config(config)?;
        if pkce.code_challenge.trim().is_empty() {
            return Err(HelpyError::Validation(
                "PKCE code_challenge cannot be empty".to_string(),
            ));
        }
        if state.trim().is_empty() {
            return Err(HelpyError::Validation(
                "OAuth state parameter cannot be empty".to_string(),
            ));
        }

        let scopes = if config.scopes.is_empty() {
            self.default_scopes()
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            config
                .scopes
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };

        let mut query = vec![
            ("response_type", "code".to_string()),
            ("client_id", config.client_id.trim().to_string()),
            ("redirect_uri", config.redirect_uri.trim().to_string()),
            ("scope", scopes),
            ("state", state.trim().to_string()),
            ("code_challenge", pkce.code_challenge.clone()),
            (
                "code_challenge_method",
                pkce.code_challenge_method.clone(),
            ),
        ];

        self.append_provider_query_params(&mut query);

        let encoded = query
            .into_iter()
            .map(|(k, v)| format!("{k}={}", urlencoding::encode(&v)))
            .collect::<Vec<_>>()
            .join("&");

        Ok(format!("{}?{encoded}", self.authorization_endpoint()))
    }

    /// Hook for provider-specific authorization query parameters (e.g. `access_type=offline`).
    fn append_provider_query_params(&self, _params: &mut Vec<(&'static str, String)>) {}
}

/// V1 OAuth2 PKCE scaffold for Google Gmail API.
#[derive(Debug, Clone, Default)]
pub struct GmailOAuthScaffold;

impl OAuthPkceProvider for GmailOAuthScaffold {
    fn provider_id(&self) -> &str {
        "gmail_oauth"
    }

    fn authorization_endpoint(&self) -> String {
        GMAIL_AUTH_ENDPOINT.to_string()
    }

    fn token_endpoint(&self) -> String {
        GMAIL_TOKEN_ENDPOINT.to_string()
    }

    fn default_scopes(&self) -> &[&str] {
        GMAIL_DEFAULT_SCOPES
    }

    fn append_provider_query_params(&self, params: &mut Vec<(&'static str, String)>) {
        params.push(("access_type", "offline".to_string()));
        params.push(("prompt", "consent".to_string()));
    }
}

/// V1 OAuth2 PKCE scaffold for Microsoft Graph Mail API.
#[derive(Debug, Clone)]
pub struct MicrosoftGraphOAuthScaffold {
    tenant_id: String,
}

impl Default for MicrosoftGraphOAuthScaffold {
    fn default() -> Self {
        Self {
            tenant_id: "common".to_string(),
        }
    }
}

impl MicrosoftGraphOAuthScaffold {
    /// Creates a Microsoft Graph OAuth2 scaffold targeting the specified tenant (or `"common"`).
    pub fn new(tenant_id: Option<&str>) -> Self {
        let tenant = tenant_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("common");
        Self {
            tenant_id: tenant.to_string(),
        }
    }
}

impl OAuthPkceProvider for MicrosoftGraphOAuthScaffold {
    fn provider_id(&self) -> &str {
        "graph_oauth"
    }

    fn authorization_endpoint(&self) -> String {
        format!(
            "https://login.microsoftonline.com/{}/oauth2/v2.0/authorize",
            self.tenant_id
        )
    }

    fn token_endpoint(&self) -> String {
        format!(
            "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
            self.tenant_id
        )
    }

    fn default_scopes(&self) -> &[&str] {
        GRAPH_DEFAULT_SCOPES
    }
}

/// `DeliveryConnector` adapter for V1 OAuth2 PKCE scaffolds (`gmail_oauth` and `graph_oauth`).
pub struct OAuthConnectorScaffold {
    id: String,
    config: OAuthPkceConfig,
    provider: Box<dyn OAuthPkceProvider>,
}

impl OAuthConnectorScaffold {
    /// Creates a V1 Gmail OAuth2 PKCE connector scaffold.
    pub fn gmail(id: String, config: OAuthPkceConfig) -> Self {
        Self {
            id,
            config,
            provider: Box::new(GmailOAuthScaffold),
        }
    }

    /// Creates a V1 Microsoft Graph OAuth2 PKCE connector scaffold.
    pub fn microsoft_graph(id: String, config: OAuthPkceConfig) -> Self {
        let provider = MicrosoftGraphOAuthScaffold::new(config.tenant_id.as_deref());
        Self {
            id,
            config,
            provider: Box::new(provider),
        }
    }

    /// Builds a fresh PKCE authorization URL using the underlying provider scaffold.
    pub fn build_authorization_url(&self, pkce: &PkceChallenge, state: &str) -> HelpyResult<String> {
        self.provider
            .build_authorization_url(&self.config, pkce, state)
    }
}

impl DeliveryConnector for OAuthConnectorScaffold {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        self.provider.validate_pkce_config(&self.config)
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, format_meeting_summary_markdown))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let preview_body = self.render_preview(payload)?;

        if payload.dry_run {
            let pkce = PkceChallenge::generate();
            let auth_url = self.build_authorization_url(&pkce, &payload.meeting_id)?;
            return Ok(DispatchReceipt {
                connector_id: self.id.clone(),
                external_id: None,
                summary: format!(
                    "Dry run: {} PKCE authorization URL scaffold ready",
                    self.provider.provider_id()
                ),
                dry_run: true,
                preview_body,
                artifacts: vec![auth_url],
            });
        }

        Err(HelpyError::Connector(format!(
            "{} is a V1 OAuth2 PKCE scaffold and is not yet authenticated",
            self.provider.provider_id()
        )))
    }
}

fn base64_url_encode_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4 + 2) / 3);

    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;

        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0b11) << 4) | (b1 >> 4)] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((b1 & 0b1111) << 2) | (b2 >> 6)] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[b2 & 0b11_1111] as char);
        }
    }

    out
}
