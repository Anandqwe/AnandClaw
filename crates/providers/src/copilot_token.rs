use anyhow::Context;
use tracing::debug;

/// Resolve a GitHub Copilot token from various sources.
/// Priority: env vars → GitHub CLI → VS Code token extraction.
pub async fn resolve_copilot_token() -> anyhow::Result<String> {
    // 1. Check environment variables
    for var in &["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
        if let Ok(token) = std::env::var(var) {
            if !token.is_empty() {
                debug!(source = var, "Resolved Copilot token from env var");
                return Ok(token);
            }
        }
    }

    // 2. Try GitHub CLI
    match resolve_from_gh_cli().await {
        Ok(token) => {
            debug!("Resolved Copilot token from gh CLI");
            return Ok(token);
        }
        Err(e) => {
            debug!(error = %e, "Failed to resolve token from gh CLI");
        }
    }

    // 3. Try VS Code Copilot token file
    match resolve_from_vscode() {
        Ok(token) => {
            debug!("Resolved Copilot token from VS Code");
            return Ok(token);
        }
        Err(e) => {
            debug!(error = %e, "Failed to resolve token from VS Code");
        }
    }

    anyhow::bail!(
        "Could not resolve GitHub Copilot token. Set COPILOT_GITHUB_TOKEN, GH_TOKEN, or GITHUB_TOKEN, \
         or authenticate with `gh auth login`."
    )
}

/// Try to get token from `gh auth token`.
async fn resolve_from_gh_cli() -> anyhow::Result<String> {
    let output = tokio::process::Command::new("gh")
        .args(["auth", "token"])
        .output()
        .await
        .context("Failed to run `gh auth token`")?;

    if !output.status.success() {
        anyhow::bail!(
            "gh auth token failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let token = String::from_utf8(output.stdout)
        .context("Invalid UTF-8 from gh CLI")?
        .trim()
        .to_string();

    if token.is_empty() {
        anyhow::bail!("Empty token from gh CLI");
    }

    Ok(token)
}

/// Try to get token from VS Code's Copilot config files.
fn resolve_from_vscode() -> anyhow::Result<String> {
    let home = dirs::home_dir().context("No home directory")?;

    // Check common VS Code Copilot token locations
    let candidates: Vec<std::path::PathBuf> = vec![
        home.join(".config/github-copilot/hosts.json"),
        home.join(".config/github-copilot/apps.json"),
    ];

    for path in &candidates {
        if path.exists() {
            let content = std::fs::read_to_string(path)?;
            let json: serde_json::Value = serde_json::from_str(&content)?;
            // Look for oauth_token in the JSON
            if let Some(obj) = json.as_object() {
                for (_, v) in obj {
                    if let Some(token) = v.get("oauth_token").and_then(|t| t.as_str()) {
                        return Ok(token.to_string());
                    }
                }
            }
        }
    }

    anyhow::bail!("No VS Code Copilot token found")
}
