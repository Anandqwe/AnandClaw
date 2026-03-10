use anandclaw_core::AppConfig;

/// List available models.
pub async fn list(config: &AppConfig) -> anyhow::Result<()> {
    println!("Available Models");
    println!("================\n");

    for provider_name in anandclaw_providers::available_providers() {
        if let Some(provider) = anandclaw_providers::create_provider(provider_name, config) {
            let models = provider.list_models().await?;
            if !models.is_empty() {
                println!("{}:", provider.name());
                for model in &models {
                    let ctx = model
                        .context_window
                        .map(|c| format!(" ({}k ctx)", c / 1000))
                        .unwrap_or_default();
                    println!("  {}{}", model.id, ctx);
                }
                println!();
            }
        }
    }

    Ok(())
}

/// Show provider authentication status.
pub async fn status(config: &AppConfig) -> anyhow::Result<()> {
    println!("Provider Status");
    println!("===============\n");

    for provider_name in anandclaw_providers::available_providers() {
        if let Some(provider) = anandclaw_providers::create_provider(provider_name, config) {
            let ready = provider.is_ready().await;
            let status = if ready { "ready" } else { "not authenticated" };
            println!("{}: {}", provider.name(), status);
        }
    }

    println!();
    println!("Default provider: {}", config.providers.default);
    if let Some(ref model) = config.providers.default_model {
        println!("Default model: {}", model);
    }

    Ok(())
}

/// Set the default model.
pub async fn set(config: &AppConfig, model: &str) -> anyhow::Result<()> {
    let mut new_config = config.clone();
    new_config.providers.default_model = Some(model.to_string());
    new_config.save(None)?;
    println!("Default model set to: {}", model);
    Ok(())
}
