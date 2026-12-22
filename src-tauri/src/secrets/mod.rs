use std::collections::HashMap;
use std::sync::RwLock;

use keyring::credential::CredentialPersistence;
use keyring::Entry;

use crate::error::{HelpyError, HelpyResult};

/// Keychain service identifier used by Helpy on the host OS.
pub const KEYCHAIN_SERVICE_NAME: &str = "ai.helpy.desktop";

const REDACTED_PLACEHOLDER: &str = "[REDACTED]";

/// Abstraction over secure credential storage (OS keychain in production, in-memory in tests).
pub trait SecretStore: Send + Sync {
    /// Stores or updates a secret under `key`.
    fn set_secret(&self, key: &str, value: &str) -> HelpyResult<()>;

    /// Retrieves a secret by `key`, returning `Ok(None)` if no entry exists.
    fn get_secret(&self, key: &str) -> HelpyResult<Option<String>>;

    /// Deletes a secret by `key` if present (idempotent when absent).
    fn delete_secret(&self, key: &str) -> HelpyResult<()>;
}

/// OS-native credential store backed by `keyring` (`ai.helpy.desktop`).
#[derive(Debug, Clone)]
pub struct OsKeychainStore {
    service: String,
}

impl Default for OsKeychainStore {
    fn default() -> Self {
        Self {
            service: KEYCHAIN_SERVICE_NAME.to_string(),
        }
    }
}

impl OsKeychainStore {
    /// Creates an `OsKeychainStore` using the default `ai.helpy.desktop` service name.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an `OsKeychainStore` bound to a custom service name.
    pub fn with_service(service: impl Into<String>) -> HelpyResult<Self> {
        let service = service.into();
        if service.trim().is_empty() {
            return Err(HelpyError::SecretStore(
                "keychain service name cannot be empty".to_string(),
            ));
        }
        Ok(Self { service })
    }

    fn entry(&self, key: &str) -> HelpyResult<Entry> {
        validate_secret_key(key)?;
        ensure_persistent_backend()?;
        Entry::new(&self.service, key).map_err(|err| {
            HelpyError::SecretStore(format!(
                "failed to open keychain entry: {}",
                scrub_credential_patterns(&err.to_string())
            ))
        })
    }
}

impl SecretStore for OsKeychainStore {
    fn set_secret(&self, key: &str, value: &str) -> HelpyResult<()> {
        let entry = self.entry(key)?;
        entry.set_password(value).map_err(|err| {
            HelpyError::SecretStore(format!(
                "failed to store secret in keychain: {}",
                redact_known_secrets(&err.to_string(), &[value])
            ))
        })
    }

    fn get_secret(&self, key: &str) -> HelpyResult<Option<String>> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(HelpyError::SecretStore(format!(
                "failed to read secret from keychain: {}",
                scrub_credential_patterns(&err.to_string())
            ))),
        }
    }

    fn delete_secret(&self, key: &str) -> HelpyResult<()> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(HelpyError::SecretStore(format!(
                "failed to delete secret from keychain: {}",
                scrub_credential_patterns(&err.to_string())
            ))),
        }
    }
}

/// Thread-safe in-memory `SecretStore` implementation for deterministic automated tests.
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    entries: RwLock<HashMap<String, String>>,
}

impl InMemorySecretStore {
    /// Creates an empty in-memory secret store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of stored secrets.
    pub fn len(&self) -> HelpyResult<usize> {
        let guard = self
            .entries
            .read()
            .map_err(|_| HelpyError::SecretStore("secret store lock poisoned".to_string()))?;
        Ok(guard.len())
    }

    /// Returns `true` when no secrets are stored.
    pub fn is_empty(&self) -> HelpyResult<bool> {
        Ok(self.len()? == 0)
    }
}

impl SecretStore for InMemorySecretStore {
    fn set_secret(&self, key: &str, value: &str) -> HelpyResult<()> {
        validate_secret_key(key)?;
        let mut guard = self
            .entries
            .write()
            .map_err(|_| HelpyError::SecretStore("secret store lock poisoned".to_string()))?;
        guard.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn get_secret(&self, key: &str) -> HelpyResult<Option<String>> {
        validate_secret_key(key)?;
        let guard = self
            .entries
            .read()
            .map_err(|_| HelpyError::SecretStore("secret store lock poisoned".to_string()))?;
        Ok(guard.get(key).cloned())
    }

    fn delete_secret(&self, key: &str) -> HelpyResult<()> {
        validate_secret_key(key)?;
        let mut guard = self
            .entries
            .write()
            .map_err(|_| HelpyError::SecretStore("secret store lock poisoned".to_string()))?;
        guard.remove(key);
        Ok(())
    }
}

/// Redacts either a standalone credential token or credential patterns embedded in log/error text.
pub fn redact_secret(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    if !input.chars().any(char::is_whitespace) {
        return REDACTED_PLACEHOLDER.to_string();
    }
    scrub_credential_patterns(input)
}

/// Replaces any known secret values and common credential patterns in `text` with `[REDACTED]`.
pub fn redact_known_secrets(text: &str, secrets: &[&str]) -> String {
    let mut sanitized = text.to_string();
    for secret in secrets {
        if !secret.is_empty() {
            sanitized = sanitized.replace(secret, REDACTED_PLACEHOLDER);
        }
    }
    scrub_credential_patterns(&sanitized)
}

/// Rejects `keyring`'s non-persistent fallbacks (mock / kernel keyring) so secrets are
/// never silently stored in a backend that forgets them.
fn ensure_persistent_backend() -> HelpyResult<()> {
    if is_persistent(keyring::default::default_credential_builder().persistence()) {
        Ok(())
    } else {
        Err(HelpyError::SecretStore(
            "no persistent OS keychain backend available; refusing to store secrets in a \
             non-persistent fallback"
                .to_string(),
        ))
    }
}

fn is_persistent(persistence: CredentialPersistence) -> bool {
    matches!(persistence, CredentialPersistence::UntilDelete)
}

fn validate_secret_key(key: &str) -> HelpyResult<()> {
    if key.trim().is_empty() {
        return Err(HelpyError::SecretStore(
            "secret key cannot be empty".to_string(),
        ));
    }
    Ok(())
}

fn scrub_credential_patterns(text: &str) -> String {
    let url_scrubbed = scrub_url_userinfo(text);
    let mut output = String::with_capacity(url_scrubbed.len());
    let mut tokens = url_scrubbed.split_inclusive(char::is_whitespace).peekable();

    let mut redact_next_token = false;
    while let Some(chunk) = tokens.next() {
        let trimmed_end = chunk.trim_end_matches(char::is_whitespace);
        let ws_suffix = &chunk[trimmed_end.len()..];

        if redact_next_token {
            redact_next_token = false;
            if trimmed_end.is_empty() {
                output.push_str(chunk);
                continue;
            }
            let trailing_punct_len = trimmed_end
                .chars()
                .rev()
                .take_while(|c| matches!(c, ',' | ';' | ')' | ']' | '"' | '\''))
                .map(char::len_utf8)
                .sum::<usize>();
            let split_at = trimmed_end.len() - trailing_punct_len;
            output.push_str(REDACTED_PLACEHOLDER);
            output.push_str(&trimmed_end[split_at..]);
            output.push_str(ws_suffix);
            continue;
        }

        let lower = trimmed_end.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "bearer" | "basic" | "token" | "apikey" | "api_key"
        ) || lower == "authorization:"
        {
            if lower == "authorization:" {
                output.push_str(trimmed_end);
                output.push_str(ws_suffix);
                if let Some(next_chunk) = tokens.peek() {
                    let next_lower = next_chunk.trim().to_ascii_lowercase();
                    if next_lower != "bearer" && next_lower != "basic" {
                        redact_next_token = true;
                    }
                }
                continue;
            }
            output.push_str(trimmed_end);
            output.push_str(ws_suffix);
            redact_next_token = true;
            continue;
        }

        if let Some(redacted_kv) = redact_key_value_token(trimmed_end) {
            output.push_str(&redacted_kv);
            output.push_str(ws_suffix);
            continue;
        }

        output.push_str(chunk);
    }

    output
}

fn scrub_url_userinfo(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(scheme_idx) = rest.find("://") {
        let after_scheme = &rest[scheme_idx + 3..];
        let authority_end = after_scheme
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(after_scheme.len());
        let authority = &after_scheme[..authority_end];

        result.push_str(&rest[..scheme_idx + 3]);
        if let Some(at_idx) = authority.rfind('@') {
            result.push_str(REDACTED_PLACEHOLDER);
            result.push('@');
            result.push_str(&authority[at_idx + 1..]);
        } else {
            result.push_str(authority);
        }
        rest = &after_scheme[authority_end..];
    }

    result.push_str(rest);
    result
}

fn redact_key_value_token(token: &str) -> Option<String> {
    let sep_idx = token.find(['=', ':'])?;
    let key_part = &token[..sep_idx];
    let sep = &token[sep_idx..=sep_idx];
    let key_lower = key_part
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .to_ascii_lowercase();

    const SENSITIVE_KEYS: &[&str] = &[
        "api_key",
        "apikey",
        "authorization",
        "password",
        "passwd",
        "secret",
        "token",
        "x-api-key",
        "bot_token",
    ];

    if SENSITIVE_KEYS.iter().any(|k| key_lower == *k) {
        Some(format!("{key_part}{sep}{REDACTED_PLACEHOLDER}"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_secret_store_crud_is_thread_safe_and_isolated() {
        let store = InMemorySecretStore::new();
        assert_eq!(store.get_secret("missing").unwrap(), None);

        store.set_secret("byok_key", "helpy-secret-value-001").unwrap();
        assert_eq!(
            store.get_secret("byok_key").unwrap().as_deref(),
            Some("helpy-secret-value-001")
        );

        store.delete_secret("byok_key").unwrap();
        assert_eq!(store.get_secret("byok_key").unwrap(), None);
        // Deleting a non-existent entry is idempotent
        store.delete_secret("byok_key").unwrap();
    }

    #[test]
    fn only_disk_persistent_keychains_are_accepted() {
        assert!(is_persistent(CredentialPersistence::UntilDelete));
        assert!(!is_persistent(CredentialPersistence::EntryOnly));
        assert!(!is_persistent(CredentialPersistence::ProcessOnly));
        assert!(!is_persistent(CredentialPersistence::UntilReboot));
    }

    #[test]
    fn redact_secret_masks_raw_tokens_and_embedded_credentials() {
        let raw = "helpy-byok-secret-987654";
        let masked = redact_secret(raw);
        assert_eq!(masked, "[REDACTED]");
        assert!(!masked.contains(raw));

        let log_line = "HTTP 401 on https://user:topsecret@api.example.com/v1 with Authorization: Bearer helpy-byok-secret-987654";
        let scrubbed = redact_known_secrets(log_line, &[raw]);
        assert!(!scrubbed.contains("topsecret"));
        assert!(!scrubbed.contains(raw));
        assert!(scrubbed.contains("Bearer [REDACTED]"));
    }
}
