use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::repository::MeetingRepository;
use crate::error::{HelpyError, HelpyResult};
use crate::secrets::SecretStore;

/// Non-sensitive `app_settings` key storing the active `AuthSession` metadata JSON.
pub const AUTH_SESSION_SETTINGS_KEY: &str = "auth_session";

/// `SecretStore` key holding the generated session token (never stored in SQLite).
pub const AUTH_SESSION_SECRET_KEY: &str = "helpy_auth_session_token";

/// `SecretStore` key holding the verified server-issued auth token (never stored in SQLite).
pub const AUTH_TOKEN_SECRET_KEY: &str = "helpy_auth_token";

/// `SecretStore` key holding an optional commercial license key (never stored in SQLite).
pub const LICENSE_KEY_SECRET_KEY: &str = "helpy_license_key";

/// Commercial subscription tier associated with the active Helpy account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountPlan {
    Starter,
    Pro,
    Team,
    Enterprise,
}

/// Workspace permission role for the signed-in account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountRole {
    Member,
    Manager,
    Admin,
}

/// Subscription billing status for the signed-in workspace account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    #[default]
    Active,
    Trialing,
    PastDue,
    Unpaid,
    Canceled,
}

fn default_subscription_status() -> SubscriptionStatus {
    SubscriptionStatus::Active
}

fn default_seats_licensed() -> u32 {
    1
}

/// Non-sensitive authenticated session metadata persisted in SQLite `app_settings`.
///
/// The actual session token and any license key live exclusively in `SecretStore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSession {
    pub user_id: String,
    pub email: String,
    pub display_name: String,
    pub organization: String,
    pub plan: AccountPlan,
    pub role: AccountRole,
    pub auth_method: String,
    pub signed_in_at: i64,
    pub session_secret_key: String,
    #[serde(default = "default_subscription_status")]
    pub subscription_status: SubscriptionStatus,
    #[serde(default)]
    pub trial_days_remaining: Option<u32>,
    #[serde(default = "default_seats_licensed")]
    pub seats_licensed: u32,
}

/// Input payload accepted by `sign_in` across local demo, email, SSO, and license modes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignInRequest {
    pub mode: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub license_key: Option<String>,
    #[serde(default)]
    pub sso_domain: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
}

/// Pluggable authentication provider contract for desktop session lifecycle.
pub trait AuthProvider: Send + Sync {
    /// Authenticates a user, stores the generated session token in `SecretStore`,
    /// and persists non-sensitive session metadata in SQLite.
    fn sign_in(
        &self,
        req: &SignInRequest,
        repo: &MeetingRepository,
        secrets: &dyn SecretStore,
    ) -> HelpyResult<AuthSession>;

    /// Returns the active persisted session metadata if signed in.
    fn current_session(&self, repo: &MeetingRepository) -> HelpyResult<Option<AuthSession>>;

    /// Signs out by removing session metadata from SQLite and clearing tokens in `SecretStore`.
    fn sign_out(&self, repo: &MeetingRepository, secrets: &dyn SecretStore) -> HelpyResult<()>;
}

/// Local-first authentication provider supporting demo profiles, guest, email, SSO, and license keys.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalAuthProvider;

impl LocalAuthProvider {
    /// Creates a new `LocalAuthProvider`.
    pub fn new() -> Self {
        Self
    }
}

impl AuthProvider for LocalAuthProvider {
    fn sign_in(
        &self,
        req: &SignInRequest,
        repo: &MeetingRepository,
        secrets: &dyn SecretStore,
    ) -> HelpyResult<AuthSession> {
        let mode = req.mode.trim().to_ascii_lowercase();
        let display_override = non_empty_trimmed(req.display_name.as_deref());
        let mut license_to_store: Option<String> = None;

        let (
            user_id,
            email,
            display_name,
            organization,
            plan,
            role,
            auth_method,
            subscription_status,
            trial_days_remaining,
            seats_licensed,
        ) = match mode.as_str() {
            "trial_pro" => {
                let email = match non_empty_trimmed(req.email.as_deref()) {
                    Some(raw) => validate_email(Some(&raw))?,
                    None => "trial@helpy.ai".to_string(),
                };
                let display_name = display_override.unwrap_or_else(|| {
                    if email == "trial@helpy.ai" {
                        "Alex Rivera".to_string()
                    } else {
                        derive_name_from_email(&email)
                    }
                });
                let organization = if email == "trial@helpy.ai" {
                    "Helpy Pro Trial".to_string()
                } else {
                    derive_org_from_email(&email)
                };
                (
                    format!("usr-trial-{}", Uuid::new_v4()),
                    email,
                    display_name,
                    organization,
                    AccountPlan::Pro,
                    AccountRole::Member,
                    "trial_pro".to_string(),
                    SubscriptionStatus::Trialing,
                    Some(14),
                    1,
                )
            }
            "demo_pro" => (
                "usr-demo-pro".to_string(),
                "pro@helpy.ai".to_string(),
                display_override.unwrap_or_else(|| "Alex Rivera".to_string()),
                "Helpy Pro Workspace".to_string(),
                AccountPlan::Pro,
                AccountRole::Member,
                "demo_pro".to_string(),
                SubscriptionStatus::Trialing,
                Some(14),
                1,
            ),
            "demo_admin" => (
                "usr-demo-admin".to_string(),
                "admin@acme-corp.io".to_string(),
                display_override.unwrap_or_else(|| "Morgan Vance".to_string()),
                "Acme Corp".to_string(),
                AccountPlan::Enterprise,
                AccountRole::Admin,
                "demo_admin".to_string(),
                SubscriptionStatus::Active,
                None,
                25,
            ),
            "guest" => (
                "usr-local-guest".to_string(),
                "local@device".to_string(),
                display_override.unwrap_or_else(|| "Local Guest".to_string()),
                "Local Workspace".to_string(),
                AccountPlan::Starter,
                AccountRole::Member,
                "guest".to_string(),
                SubscriptionStatus::Active,
                None,
                1,
            ),
            "email" => {
                let valid_email = validate_email(req.email.as_deref())?;
                let password = req
                    .password
                    .as_deref()
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .ok_or_else(|| {
                        HelpyError::Validation("password cannot be empty".to_string())
                    })?;
                let _ = password.len();

                let display_name =
                    display_override.unwrap_or_else(|| derive_name_from_email(&valid_email));
                let org = derive_org_from_email(&valid_email);
                (
                    format!("usr-{}", Uuid::new_v4()),
                    valid_email,
                    display_name,
                    org,
                    AccountPlan::Pro,
                    AccountRole::Member,
                    "email".to_string(),
                    SubscriptionStatus::Trialing,
                    Some(14),
                    1,
                )
            }
            "sso" => {
                let domain = validate_sso_domain(req.sso_domain.as_deref())?;
                let org = derive_org_from_domain(&domain);
                let email = match non_empty_trimmed(req.email.as_deref()) {
                    Some(raw) => validate_email(Some(&raw))?,
                    None => format!("member@{domain}"),
                };
                let role = if email.starts_with("admin@") {
                    AccountRole::Admin
                } else {
                    AccountRole::Manager
                };
                let display_name =
                    display_override.unwrap_or_else(|| format!("{org} SSO User"));
                (
                    format!("usr-{}", Uuid::new_v4()),
                    email,
                    display_name,
                    org,
                    AccountPlan::Enterprise,
                    role,
                    "sso".to_string(),
                    SubscriptionStatus::Active,
                    None,
                    25,
                )
            }
            "license" => {
                let raw_key = req
                    .license_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .ok_or_else(|| {
                        HelpyError::Validation("license key cannot be empty".to_string())
                    })?;

                let (plan, role, seats_licensed) = parse_license_tier(raw_key)?;
                license_to_store = Some(raw_key.to_string());

                let email = match non_empty_trimmed(req.email.as_deref()) {
                    Some(raw) => validate_email(Some(&raw))?,
                    None => "licensed@helpy.ai".to_string(),
                };
                let org = derive_org_from_email(&email);
                let display_name =
                    display_override.unwrap_or_else(|| derive_name_from_email(&email));

                (
                    format!("usr-{}", Uuid::new_v4()),
                    email,
                    display_name,
                    org,
                    plan,
                    role,
                    "license".to_string(),
                    SubscriptionStatus::Active,
                    None,
                    seats_licensed,
                )
            }
            _ => {
                return Err(HelpyError::Validation(format!(
                    "unsupported sign-in mode: '{}'",
                    req.mode
                )));
            }
        };

        // Generate ephemeral session token and store strictly in SecretStore.
        let session_token = format!("helpy_sess_{}", Uuid::new_v4());
        secrets.set_secret(AUTH_SESSION_SECRET_KEY, &session_token)?;

        if let Some(ref license_key) = license_to_store {
            secrets.set_secret(LICENSE_KEY_SECRET_KEY, license_key)?;
        }

        let session = AuthSession {
            user_id,
            email,
            display_name,
            organization,
            plan,
            role,
            auth_method,
            signed_in_at: Utc::now().timestamp(),
            session_secret_key: AUTH_SESSION_SECRET_KEY.to_string(),
            subscription_status,
            trial_days_remaining,
            seats_licensed,
        };

        repo.save_auth_session(&session)?;

        Ok(session)
    }

    fn current_session(&self, repo: &MeetingRepository) -> HelpyResult<Option<AuthSession>> {
        match repo.get_setting(AUTH_SESSION_SETTINGS_KEY)? {
            Some(raw) => {
                let session = serde_json::from_str::<AuthSession>(&raw).map_err(|e| {
                    HelpyError::Validation(format!("corrupt auth_session JSON: {e}"))
                })?;
                Ok(Some(session))
            }
            None => Ok(None),
        }
    }

    fn sign_out(&self, repo: &MeetingRepository, secrets: &dyn SecretStore) -> HelpyResult<()> {
        repo.delete_setting(AUTH_SESSION_SETTINGS_KEY)?;
        secrets.delete_secret(AUTH_TOKEN_SECRET_KEY)?;
        secrets.delete_secret(AUTH_SESSION_SECRET_KEY)?;
        secrets.delete_secret(LICENSE_KEY_SECRET_KEY)?;
        Ok(())
    }
}

/// Validates and normalizes an email address for account authentication.
pub fn validate_email_input(raw: Option<&str>) -> HelpyResult<String> {
    validate_email(raw)
}

/// Derives a display name fallback from an email address.
pub fn derive_display_name_from_email(email: &str) -> String {
    derive_name_from_email(email)
}

/// Derives an organization name fallback from an email address.
pub fn derive_organization_from_email(email: &str) -> String {
    derive_org_from_email(email)
}

fn non_empty_trimmed(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn validate_email(raw: Option<&str>) -> HelpyResult<String> {
    let trimmed = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HelpyError::Validation("email address cannot be empty".to_string()))?;

    if trimmed.chars().any(char::is_whitespace) {
        return Err(HelpyError::Validation(
            "email address cannot contain whitespace".to_string(),
        ));
    }

    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err(HelpyError::Validation(
            "email address must contain '@'".to_string(),
        ));
    };

    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return Err(HelpyError::Validation(
            "email address must include valid local and domain parts".to_string(),
        ));
    }

    Ok(trimmed.to_ascii_lowercase())
}

fn validate_sso_domain(raw: Option<&str>) -> HelpyResult<String> {
    let trimmed = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HelpyError::Validation("SSO domain cannot be empty".to_string()))?;

    if trimmed.chars().any(char::is_whitespace) || !trimmed.contains('.') {
        return Err(HelpyError::Validation(
            "SSO domain must be a valid organization domain (e.g., acme-corp.io)".to_string(),
        ));
    }

    Ok(trimmed.to_ascii_lowercase())
}

fn parse_license_tier(key: &str) -> HelpyResult<(AccountPlan, AccountRole, u32)> {
    let (plan, role, seats_licensed, suffix) = if let Some(rest) = key.strip_prefix("HLP-ENT-") {
        (AccountPlan::Enterprise, AccountRole::Admin, 50, rest)
    } else if let Some(rest) = key.strip_prefix("HLP-TEAM-") {
        (AccountPlan::Team, AccountRole::Manager, 10, rest)
    } else if let Some(rest) = key.strip_prefix("HLP-PRO-") {
        (AccountPlan::Pro, AccountRole::Member, 1, rest)
    } else {
        return Err(HelpyError::Validation(
            "invalid license key prefix; expected HLP-ENT-, HLP-TEAM-, or HLP-PRO-".to_string(),
        ));
    };

    if suffix.trim().len() < 4 || suffix.chars().any(char::is_whitespace) {
        return Err(HelpyError::Validation(
            "license key suffix must contain at least 4 non-whitespace characters".to_string(),
        ));
    }

    Ok((plan, role, seats_licensed))
}

fn derive_name_from_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or("User");
    let words: Vec<String> = local
        .split(['.', '_', '-'])
        .filter(|w| !w.is_empty())
        .map(capitalize_word)
        .collect();
    if words.is_empty() {
        "Helpy User".to_string()
    } else {
        words.join(" ")
    }
}

fn derive_org_from_email(email: &str) -> String {
    let domain = email.split('@').nth(1).unwrap_or("workspace");
    if matches!(
        domain,
        "gmail.com" | "outlook.com" | "icloud.com" | "proton.me" | "helpy.ai"
    ) {
        return "Personal Workspace".to_string();
    }
    derive_org_from_domain(domain)
}

fn derive_org_from_domain(domain: &str) -> String {
    let base = domain.split('.').next().unwrap_or(domain);
    let words: Vec<String> = base
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(capitalize_word)
        .collect();
    if words.is_empty() {
        "Enterprise Workspace".to_string()
    } else {
        words.join(" ")
    }
}

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::secrets::InMemorySecretStore;
    use tempfile::tempdir;

    #[test]
    fn v03_p1_auth_sign_in_modes_and_persistence_work_without_leaking_secrets() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("auth_test.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();
        let secrets = InMemorySecretStore::new();
        let provider = LocalAuthProvider::new();

        assert_eq!(provider.current_session(&repo).unwrap(), None);

        // 1. demo_admin signs in as Enterprise Admin at Acme Corp
        let admin_session = provider
            .sign_in(
                &SignInRequest {
                    mode: "demo_admin".to_string(),
                    email: None,
                    password: None,
                    license_key: None,
                    sso_domain: None,
                    display_name: None,
                },
                &repo,
                &secrets,
            )
            .unwrap();
        assert_eq!(admin_session.email, "admin@acme-corp.io");
        assert_eq!(admin_session.organization, "Acme Corp");
        assert_eq!(admin_session.plan, AccountPlan::Enterprise);
        assert_eq!(admin_session.role, AccountRole::Admin);
        assert_eq!(admin_session.session_secret_key, AUTH_SESSION_SECRET_KEY);

        let admin_token = secrets
            .get_secret(AUTH_SESSION_SECRET_KEY)
            .unwrap()
            .expect("session token must be saved in SecretStore");
        assert!(admin_token.starts_with("helpy_sess_"));
        assert_eq!(
            provider.current_session(&repo).unwrap().as_ref(),
            Some(&admin_session)
        );

        // 2. license mode validates prefixes and stores license key ONLY in SecretStore
        let bad_license = provider.sign_in(
            &SignInRequest {
                mode: "license".to_string(),
                email: None,
                password: None,
                license_key: Some("BAD-KEY-1234".to_string()),
                sso_domain: None,
                display_name: None,
            },
            &repo,
            &secrets,
        );
        assert!(matches!(bad_license, Err(HelpyError::Validation(_))));

        let secret_license = "HLP-TEAM-9988-XYZZ";
        let team_session = provider
            .sign_in(
                &SignInRequest {
                    mode: "license".to_string(),
                    email: Some("lead@northstar.io".to_string()),
                    password: None,
                    license_key: Some(secret_license.to_string()),
                    sso_domain: None,
                    display_name: None,
                },
                &repo,
                &secrets,
            )
            .unwrap();
        assert_eq!(team_session.plan, AccountPlan::Team);
        assert_eq!(team_session.role, AccountRole::Manager);
        assert_eq!(team_session.organization, "Northstar");
        assert_eq!(
            secrets.get_secret(LICENSE_KEY_SECRET_KEY).unwrap().as_deref(),
            Some(secret_license)
        );
        let team_token = secrets
            .get_secret(AUTH_SESSION_SECRET_KEY)
            .unwrap()
            .expect("team session token missing");

        // 3. email mode validates email & password and never writes password or token to SQLite
        let secret_password = "example-test-password-do-not-leak";
        let bad_email = provider.sign_in(
            &SignInRequest {
                mode: "email".to_string(),
                email: Some("not-an-email".to_string()),
                password: Some(secret_password.to_string()),
                license_key: None,
                sso_domain: None,
                display_name: None,
            },
            &repo,
            &secrets,
        );
        assert!(matches!(bad_email, Err(HelpyError::Validation(_))));

        let email_session = provider
            .sign_in(
                &SignInRequest {
                    mode: "email".to_string(),
                    email: Some("alex.chen@initech.io".to_string()),
                    password: Some(secret_password.to_string()),
                    license_key: None,
                    sso_domain: None,
                    display_name: None,
                },
                &repo,
                &secrets,
            )
            .unwrap();
        assert_eq!(email_session.email, "alex.chen@initech.io");
        assert_eq!(email_session.display_name, "Alex Chen");
        assert_eq!(email_session.organization, "Initech");
        assert_eq!(email_session.plan, AccountPlan::Pro);
        assert_eq!(email_session.role, AccountRole::Member);

        let email_token = secrets
            .get_secret(AUTH_SESSION_SECRET_KEY)
            .unwrap()
            .expect("email session token missing");

        // Verify persistence across current_session
        assert_eq!(
            provider.current_session(&repo).unwrap().as_ref(),
            Some(&email_session)
        );

        // Scan raw SQLite .db bytes to guarantee ZERO secrets leaked
        let db_bytes = std::fs::read(&db_path).unwrap();
        let db_text = String::from_utf8_lossy(&db_bytes);
        assert!(!db_text.contains(secret_password));
        assert!(!db_text.contains(secret_license));
        assert!(!db_text.contains(&admin_token));
        assert!(!db_text.contains(&team_token));
        assert!(!db_text.contains(&email_token));
        assert!(!db_text.contains("helpy_sess_"));

        // 4. sign_out clears SQLite session metadata and SecretStore secrets
        provider.sign_out(&repo, &secrets).unwrap();
        assert_eq!(provider.current_session(&repo).unwrap(), None);
        assert_eq!(secrets.get_secret(AUTH_SESSION_SECRET_KEY).unwrap(), None);
        assert_eq!(secrets.get_secret(LICENSE_KEY_SECRET_KEY).unwrap(), None);
    }

    #[test]
    fn v04_p1_auth_trial_pro_subscription_tiers_and_v03_compat() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let secrets = InMemorySecretStore::new();
        let provider = LocalAuthProvider::new();

        // trial_pro mode
        let trial = provider
            .sign_in(
                &SignInRequest {
                    mode: "trial_pro".to_string(),
                    email: None,
                    password: None,
                    license_key: None,
                    sso_domain: None,
                    display_name: None,
                },
                &repo,
                &secrets,
            )
            .unwrap();
        assert_eq!(trial.plan, AccountPlan::Pro);
        assert_eq!(trial.role, AccountRole::Member);
        assert_eq!(trial.subscription_status, SubscriptionStatus::Trialing);
        assert_eq!(trial.trial_days_remaining, Some(14));
        assert_eq!(trial.seats_licensed, 1);

        // license tiers set seat counts and active subscription status
        let ent = provider
            .sign_in(
                &SignInRequest {
                    mode: "license".to_string(),
                    email: Some("cto@acme.io".to_string()),
                    password: None,
                    license_key: Some("HLP-ENT-9999-ACME".to_string()),
                    sso_domain: None,
                    display_name: None,
                },
                &repo,
                &secrets,
            )
            .unwrap();
        assert_eq!(ent.plan, AccountPlan::Enterprise);
        assert_eq!(ent.subscription_status, SubscriptionStatus::Active);
        assert_eq!(ent.trial_days_remaining, None);
        assert_eq!(ent.seats_licensed, 50);

        // Backward compatibility with v0.3 AuthSession JSON missing v0.4 fields
        let v03_json = r#"{
            "user_id": "usr-demo-pro",
            "email": "pro@helpy.ai",
            "display_name": "Alex Rivera",
            "organization": "Helpy Pro Workspace",
            "plan": "pro",
            "role": "member",
            "auth_method": "demo_pro",
            "signed_in_at": 1700000000,
            "session_secret_key": "helpy_auth_session_token"
        }"#;
        let parsed: AuthSession = serde_json::from_str(v03_json).unwrap();
        assert_eq!(parsed.subscription_status, SubscriptionStatus::Active);
        assert_eq!(parsed.trial_days_remaining, None);
        assert_eq!(parsed.seats_licensed, 1);
    }
}
