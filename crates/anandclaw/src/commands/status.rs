use anandclaw_core::auth::AuthProfileStore;
use anandclaw_core::AppConfig;

/// Show status of providers, channels, and services.
pub async fn run(config: &AppConfig) -> anyhow::Result<()> {
    println!("AnandClaw Status");
    println!("================\n");

    // Data directory
    let data_dir = config.data_dir();
    println!("Data directory: {}", data_dir.display());
    println!("Config: {}", data_dir.join("config.toml").display());
    println!();

    // Provider status
    println!("Providers:");
    let default = &config.providers.default;
    for name in anandclaw_providers::available_providers() {
        let is_default = *name == default.as_str();
        let marker = if is_default { " (default)" } else { "" };
        println!("  {}{}", name, marker);
    }
    println!();

    // Auth profiles
    let auth_path = AuthProfileStore::default_path();
    if auth_path.exists() {
        let store = AuthProfileStore::load(&auth_path)?;
        println!("Auth profiles ({}):", store.profiles.len());
        for (key, profile) in &store.profiles {
            println!("  {} — {:?} ({})", key, profile.auth_type, profile.provider);
        }
    } else {
        println!("Auth profiles: none (run `anandclaw onboard`)");
    }
    println!();

    // Gateway
    println!(
        "Gateway: {}",
        if config.gateway.enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
    if config.gateway.enabled {
        println!("  Address: {}:{}", config.gateway.host, config.gateway.port);
    }

    Ok(())
}
