use tracing::info;

use anandclaw_core::traits::tunnel::TunnelProvider;
use anandclaw_core::AppConfig;

/// Start the background daemon (gateway + channels + cron).
pub async fn run(config: &AppConfig) -> anyhow::Result<()> {
    println!("AnandClaw daemon starting...");

    // Start cron scheduler if enabled
    if config.tools.cron.enabled {
        let mut scheduler = anandclaw_tools::CronScheduler::new(&config.data_dir())?;
        scheduler.start().await?;
        info!("Cron scheduler started");
    }

    // Start Cloudflare tunnel if enabled
    if config.gateway.enable_tunnel {
        let mut tunnel = anandclaw_gateway::CloudflareTunnel::new();
        match tunnel.start(config.gateway.port).await {
            Ok(url) => {
                info!(url = %url, "Cloudflare tunnel available");
                println!("Tunnel URL: {}", url);
            }
            Err(e) => {
                eprintln!("Warning: Could not start tunnel: {}", e);
            }
        }
    }

    // Start gateway (blocks)
    anandclaw_gateway::start_gateway(&config.gateway.host, config.gateway.port).await
}
