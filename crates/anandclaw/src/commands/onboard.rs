use anandclaw_core::AppConfig;

/// Interactive onboarding flow.
pub async fn run(config: &AppConfig) -> anyhow::Result<()> {
    println!("🦀 Welcome to AnandClaw!");
    println!();
    println!("Let's set up your personal AI assistant.");
    println!();

    // Create data directory
    let data_dir = config.data_dir();
    std::fs::create_dir_all(&data_dir)?;
    println!("Data directory: {}", data_dir.display());

    // Create workspace directory
    let workspace_dir = data_dir.join("workspace");
    std::fs::create_dir_all(&workspace_dir)?;

    // Create default identity file if it doesn't exist
    let identity_path = workspace_dir.join("IDENTITY.md");
    if !identity_path.exists() {
        std::fs::write(
            &identity_path,
            "# AnandClaw Identity\n\n\
             You are AnandClaw, a helpful personal AI assistant. \
             You are concise, accurate, and helpful.\n",
        )?;
        println!("Created default identity: {}", identity_path.display());
    }

    // Save default config if none exists
    let config_path = data_dir.join("config.toml");
    if !config_path.exists() {
        config.save(Some(&config_path))?;
        println!("Created default config: {}", config_path.display());
    }

    println!();
    println!("Provider setup:");
    println!("  GitHub Copilot: Set COPILOT_GITHUB_TOKEN, GH_TOKEN, or run `gh auth login`");
    println!("  OpenAI Codex:   Run `anandclaw agent --provider codex` to start OAuth flow");
    println!("  OpencodeZen:    Set ANANDCLAW_OPENCODE_API_KEY or OPENCODE_API_KEY");
    println!();
    println!("Try it out:");
    println!("  anandclaw agent -m \"Hello!\"");
    println!("  anandclaw status");
    println!("  anandclaw models list");
    println!();
    println!("Setup complete!");

    Ok(())
}
