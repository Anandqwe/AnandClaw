use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::{debug, warn};

/// An authentication profile stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthProfile {
    #[serde(rename = "type")]
    pub auth_type: AuthProfileType,
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cooldown_until: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthProfileType {
    Oauth,
    Token,
    ApiKey,
}

/// Container for all auth profiles, serialized to `auth-profiles.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthProfileStore {
    #[serde(default)]
    pub profiles: HashMap<String, AuthProfile>,
}

impl AuthProfileStore {
    /// Load profiles from disk.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if path.exists() {
            let content = std::fs::read_to_string(path)?;
            let store: AuthProfileStore = toml::from_str(&content)?;
            Ok(store)
        } else {
            Ok(AuthProfileStore::default())
        }
    }

    /// Save profiles to disk.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Get the default auth profiles path.
    pub fn default_path() -> PathBuf {
        dirs::home_dir()
            .expect("Could not determine home directory")
            .join(".anandclaw")
            .join("auth-profiles.toml")
    }

    /// Get all profiles for a given provider, sorted by `last_used` (oldest first for round-robin).
    pub fn profiles_for_provider(&self, provider: &str) -> Vec<(&String, &AuthProfile)> {
        let now = Utc::now().timestamp_millis();
        let mut profiles: Vec<_> = self
            .profiles
            .iter()
            .filter(|(_, p)| p.provider == provider)
            .filter(|(_, p)| {
                // Skip profiles currently in cooldown
                match p.cooldown_until {
                    Some(until) if until > now => {
                        debug!(
                            profile_provider = provider,
                            "Profile in cooldown until {}", until
                        );
                        false
                    }
                    _ => true,
                }
            })
            .collect();
        // Sort by last_used ascending (oldest first = round-robin)
        profiles.sort_by_key(|(_, p)| p.last_used.unwrap_or(0));
        profiles
    }

    /// Select the best profile for a provider (round-robin, oldest first).
    /// OAuth profiles are preferred over API key profiles.
    pub fn select_profile(&self, provider: &str) -> Option<(&String, &AuthProfile)> {
        let profiles = self.profiles_for_provider(provider);
        // Prefer OAuth, then Token, then ApiKey
        for auth_type in &[
            AuthProfileType::Oauth,
            AuthProfileType::Token,
            AuthProfileType::ApiKey,
        ] {
            if let Some(profile) = profiles.iter().find(|(_, p)| &p.auth_type == auth_type) {
                return Some((profile.0, profile.1));
            }
        }
        None
    }

    /// Mark a profile as just used.
    pub fn mark_used(&mut self, key: &str) {
        if let Some(profile) = self.profiles.get_mut(key) {
            profile.last_used = Some(Utc::now().timestamp_millis());
            profile.failure_count = Some(0);
            profile.cooldown_until = None;
        }
    }

    /// Mark a profile as failed with exponential backoff cooldown.
    /// Backoff: 1m → 5m → 25m → 1h cap.
    pub fn mark_failed(&mut self, key: &str) {
        if let Some(profile) = self.profiles.get_mut(key) {
            let count = profile.failure_count.unwrap_or(0) + 1;
            profile.failure_count = Some(count);

            let backoff_mins = match count {
                1 => 1,
                2 => 5,
                3 => 25,
                _ => 60,
            };
            let cooldown_ms = backoff_mins as i64 * 60 * 1000;
            profile.cooldown_until = Some(Utc::now().timestamp_millis() + cooldown_ms);

            warn!(
                profile = key,
                failures = count,
                cooldown_mins = backoff_mins,
                "Profile marked as failed, entering cooldown"
            );
        }
    }

    /// Add or update a profile.
    pub fn upsert(&mut self, key: String, profile: AuthProfile) {
        self.profiles.insert(key, profile);
    }

    /// Remove a profile.
    pub fn remove(&mut self, key: &str) -> Option<AuthProfile> {
        self.profiles.remove(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip_serialization() {
        let mut store = AuthProfileStore::default();
        store.upsert(
            "copilot:default".to_string(),
            AuthProfile {
                auth_type: AuthProfileType::Token,
                provider: "copilot".to_string(),
                access: None,
                refresh: None,
                expires: None,
                account_id: None,
                token: Some("gho_test123".to_string()),
                key: None,
                last_used: None,
                cooldown_until: None,
                failure_count: None,
            },
        );
        let serialized = toml::to_string_pretty(&store).unwrap();
        let deserialized: AuthProfileStore = toml::from_str(&serialized).unwrap();
        assert_eq!(deserialized.profiles.len(), 1);
    }

    #[test]
    fn test_profile_selection_prefers_oauth() {
        let mut store = AuthProfileStore::default();
        store.upsert(
            "codex:oauth".to_string(),
            AuthProfile {
                auth_type: AuthProfileType::Oauth,
                provider: "codex".to_string(),
                access: Some("access_token".to_string()),
                refresh: Some("refresh_token".to_string()),
                expires: Some(9999999999999),
                account_id: Some("acct-123".to_string()),
                token: None,
                key: None,
                last_used: Some(100),
                cooldown_until: None,
                failure_count: None,
            },
        );
        store.upsert(
            "codex:apikey".to_string(),
            AuthProfile {
                auth_type: AuthProfileType::ApiKey,
                provider: "codex".to_string(),
                access: None,
                refresh: None,
                expires: None,
                account_id: None,
                token: None,
                key: Some("sk-test".to_string()),
                last_used: Some(50), // older, but API key should not be preferred
                cooldown_until: None,
                failure_count: None,
            },
        );
        let selected = store.select_profile("codex").unwrap();
        assert_eq!(selected.0, "codex:oauth");
    }

    #[test]
    fn test_exponential_backoff() {
        let mut store = AuthProfileStore::default();
        store.upsert(
            "test:1".to_string(),
            AuthProfile {
                auth_type: AuthProfileType::Token,
                provider: "test".to_string(),
                access: None,
                refresh: None,
                expires: None,
                account_id: None,
                token: Some("tok".to_string()),
                key: None,
                last_used: None,
                cooldown_until: None,
                failure_count: None,
            },
        );

        store.mark_failed("test:1");
        let profile = store.profiles.get("test:1").unwrap();
        assert_eq!(profile.failure_count, Some(1));
        assert!(profile.cooldown_until.is_some());

        store.mark_used("test:1");
        let profile = store.profiles.get("test:1").unwrap();
        assert_eq!(profile.failure_count, Some(0));
        assert!(profile.cooldown_until.is_none());
    }
}
