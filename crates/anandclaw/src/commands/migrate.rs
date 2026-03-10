use std::path::{Path, PathBuf};

use serde::Deserialize;
use tracing::info;

use anandclaw_core::config::AppConfig;

/// Migrate from OpenClaw to AnandClaw.
///
/// Imports: config, identity files, workspace, auth profiles.
///
/// OpenClaw's config structure (subset for migration).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct OpenClawConfig {
    provider: Option<String>,
    model: Option<String>,
    #[serde(default)]
    approved_tools: Vec<String>,
    #[serde(default)]
    disabled_tools: Vec<String>,
    notify: Option<OpenClawNotify>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct OpenClawNotify {
    telegram: Option<OpenClawTelegram>,
    discord: Option<OpenClawDiscord>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct OpenClawTelegram {
    bot_token: Option<String>,
    chat_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct OpenClawDiscord {
    webhook_url: Option<String>,
}

/// OpenClaw auth profile entry.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct OpenClawAuthProfile {
    #[serde(rename = "type")]
    auth_type: Option<String>,
    provider: Option<String>,
    access: Option<String>,
    refresh: Option<String>,
    expires: Option<i64>,
    account_id: Option<String>,
    token: Option<String>,
    key: Option<String>,
}

pub struct MigrationResult {
    pub config_migrated: bool,
    pub identity_files: Vec<String>,
    pub auth_profiles: usize,
    pub warnings: Vec<String>,
}

/// Run migration from OpenClaw.
pub fn migrate(
    openclaw_dir: &Path,
    anandclaw_config: &AppConfig,
    dry_run: bool,
) -> anyhow::Result<MigrationResult> {
    let mut result = MigrationResult {
        config_migrated: false,
        identity_files: Vec::new(),
        auth_profiles: 0,
        warnings: Vec::new(),
    };

    let dest_dir = anandclaw_config.data_dir();

    // 1. Migrate config
    let config_path = openclaw_dir.join("config.json");
    if config_path.exists() {
        info!("Migrating OpenClaw config...");
        match migrate_config(&config_path, anandclaw_config, &dest_dir, dry_run) {
            Ok(()) => result.config_migrated = true,
            Err(e) => result
                .warnings
                .push(format!("Config migration failed: {}", e)),
        }
    } else {
        result
            .warnings
            .push("No OpenClaw config.json found.".to_string());
    }

    // 2. Migrate identity files
    let identity_files = ["IDENTITY.md", "SOUL.md", "USER.md", "AGENTS.md"];
    let workspace_dir = dest_dir.join("workspace");

    for filename in &identity_files {
        let src = openclaw_dir.join(filename);
        if src.exists() {
            if dry_run {
                info!(file = %filename, "Would copy identity file");
            } else {
                std::fs::create_dir_all(&workspace_dir)?;
                let dest = workspace_dir.join(filename);
                if !dest.exists() {
                    std::fs::copy(&src, &dest)?;
                    info!(file = %filename, "Copied identity file");
                } else {
                    result.warnings.push(format!(
                        "Identity file {} already exists, skipping.",
                        filename
                    ));
                }
            }
            result.identity_files.push(filename.to_string());
        }
    }

    // 3. Migrate auth profiles
    let auth_path = openclaw_dir.join("auth-profiles.json");
    if auth_path.exists() {
        info!("Migrating auth profiles...");
        match migrate_auth_profiles(&auth_path, &dest_dir, dry_run) {
            Ok(count) => result.auth_profiles = count,
            Err(e) => result
                .warnings
                .push(format!("Auth migration failed: {}", e)),
        }
    }

    Ok(result)
}

fn migrate_config(
    config_path: &Path,
    _base_config: &AppConfig,
    dest_dir: &Path,
    dry_run: bool,
) -> anyhow::Result<()> {
    let content = std::fs::read_to_string(config_path)?;
    let oc_config: OpenClawConfig = serde_json::from_str(&content)?;

    // Build AnandClaw config from OpenClaw settings
    let mut config = AppConfig::default();

    if let Some(ref provider) = oc_config.provider {
        config.providers.default = match provider.as_str() {
            "openai-codex" => "codex".to_string(),
            "github-copilot" => "copilot".to_string(),
            "opencode" => "opencode".to_string(),
            other => {
                config.providers.default = "custom".to_string();
                other.to_string()
            }
        };
    }

    if let Some(ref model) = oc_config.model {
        config.providers.default_model = Some(model.clone());
    }

    if dry_run {
        info!(
            "Would write migrated config to {}/config.toml",
            dest_dir.display()
        );
        return Ok(());
    }

    std::fs::create_dir_all(dest_dir)?;
    let config_dest = dest_dir.join("config.toml");
    if !config_dest.exists() {
        config.save(Some(&config_dest))?;
        info!("Migrated config written to {}", config_dest.display());
    }

    Ok(())
}

fn migrate_auth_profiles(
    auth_path: &Path,
    dest_dir: &Path,
    dry_run: bool,
) -> anyhow::Result<usize> {
    let content = std::fs::read_to_string(auth_path)?;
    let profiles: std::collections::HashMap<String, OpenClawAuthProfile> =
        serde_json::from_str(&content)?;

    let mut toml_sections = Vec::new();
    let mut count = 0;

    for (key, profile) in &profiles {
        let provider = profile.provider.as_deref().unwrap_or("unknown");
        let auth_type = profile.auth_type.as_deref().unwrap_or("unknown");

        let section = match auth_type {
            "oauth" => {
                format!(
                    "[profiles.\"{}\"]\ntype = \"oauth\"\nprovider = \"{}\"\naccess = \"{}\"\nrefresh = \"{}\"\nexpires = {}\naccount_id = \"{}\"",
                    key,
                    provider,
                    profile.access.as_deref().unwrap_or(""),
                    profile.refresh.as_deref().unwrap_or(""),
                    profile.expires.unwrap_or(0),
                    profile.account_id.as_deref().unwrap_or(""),
                )
            }
            "token" => {
                format!(
                    "[profiles.\"{}\"]\ntype = \"token\"\nprovider = \"{}\"\ntoken = \"{}\"",
                    key,
                    provider,
                    profile.token.as_deref().unwrap_or(""),
                )
            }
            "api_key" => {
                format!(
                    "[profiles.\"{}\"]\ntype = \"api_key\"\nprovider = \"{}\"\nkey = \"{}\"",
                    key,
                    provider,
                    profile.key.as_deref().unwrap_or(""),
                )
            }
            _ => continue,
        };

        toml_sections.push(section);
        count += 1;
    }

    if dry_run {
        info!(count, "Would migrate auth profiles");
        return Ok(count);
    }

    if !toml_sections.is_empty() {
        std::fs::create_dir_all(dest_dir)?;
        let dest = dest_dir.join("auth-profiles.toml");
        if !dest.exists() {
            let content = toml_sections.join("\n\n");
            std::fs::write(&dest, content)?;
            info!(count, "Auth profiles migrated");
        }
    }

    Ok(count)
}

/// Find the OpenClaw data directory.
pub fn find_openclaw_dir() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let candidates = [home.join(".openclaw"), home.join(".config/openclaw")];
    candidates.into_iter().find(|p| p.exists())
}

/// CLI entry point for the migrate command.
pub async fn run(config: &AppConfig, dry_run: bool) -> anyhow::Result<()> {
    let openclaw_dir = find_openclaw_dir().ok_or_else(|| {
        anyhow::anyhow!("OpenClaw data directory not found (~/.openclaw or ~/.config/openclaw)")
    })?;

    println!("Found OpenClaw data at: {}", openclaw_dir.display());
    if dry_run {
        println!("(dry run — no changes will be made)\n");
    }

    let result = migrate(&openclaw_dir, config, dry_run)?;

    println!(
        "\nMigration {}:",
        if dry_run { "preview" } else { "complete" }
    );
    println!("  Config migrated: {}", result.config_migrated);
    println!("  Identity files: {}", result.identity_files.join(", "));
    println!("  Auth profiles: {}", result.auth_profiles);
    for w in &result.warnings {
        println!("  ⚠ {}", w);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_find_openclaw_dir() {
        // Just ensure it doesn't panic
        let _ = find_openclaw_dir();
    }

    #[test]
    fn test_migrate_dry_run() {
        let tmp = std::env::temp_dir().join("anandclaw_test_migrate");
        let _ = fs::create_dir_all(&tmp);

        // Create a minimal OpenClaw config
        let config = r#"{"provider": "github-copilot", "model": "claude-sonnet-4.6"}"#;
        fs::write(tmp.join("config.json"), config).unwrap();

        let ac_config = AppConfig::default();
        let result = migrate(&tmp, &ac_config, true).unwrap();

        assert!(result.config_migrated);
        assert_eq!(result.warnings.len(), 0);

        let _ = fs::remove_dir_all(&tmp);
    }
}
