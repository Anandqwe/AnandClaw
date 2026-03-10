use anandclaw_core::AppConfig;

/// Run diagnostic checks.
pub async fn run(config: &AppConfig) -> anyhow::Result<()> {
    println!("AnandClaw Doctor");
    println!("================\n");

    let mut ok = true;

    // Check data directory
    let data_dir = config.data_dir();
    if data_dir.exists() {
        println!("[OK] Data directory: {}", data_dir.display());
    } else {
        println!("[!!] Data directory missing: {}", data_dir.display());
        println!("     Run: anandclaw onboard");
        ok = false;
    }

    // Check config
    let config_path = data_dir.join("config.toml");
    if config_path.exists() {
        println!("[OK] Config file: {}", config_path.display());
    } else {
        println!("[--] No config file (using defaults)");
    }

    // Check for gh CLI
    match tokio::process::Command::new("gh")
        .arg("--version")
        .output()
        .await
    {
        Ok(output) if output.status.success() => {
            let version = String::from_utf8_lossy(&output.stdout);
            println!(
                "[OK] GitHub CLI: {}",
                version.lines().next().unwrap_or("installed")
            );
        }
        _ => {
            println!("[--] GitHub CLI not found (optional, for Copilot auth)");
        }
    }

    // Check env vars for providers
    for (var, desc) in &[
        ("COPILOT_GITHUB_TOKEN", "GitHub Copilot"),
        ("GH_TOKEN", "GitHub token"),
        ("GITHUB_TOKEN", "GitHub token"),
        ("ANANDCLAW_OPENCODE_API_KEY", "OpencodeZen"),
        ("OPENCODE_API_KEY", "OpencodeZen"),
    ] {
        if std::env::var(var).is_ok() {
            println!("[OK] {} set ({})", var, desc);
        }
    }

    println!();
    if ok {
        println!("All checks passed!");
    } else {
        println!("Some checks failed. Run `anandclaw onboard` to set up.");
    }

    Ok(())
}
