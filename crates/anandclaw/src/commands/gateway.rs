use anandclaw_core::AppConfig;

/// Start the gateway HTTP/WebSocket server.
pub async fn run(config: &AppConfig) -> anyhow::Result<()> {
    let gw = &config.gateway;
    println!("Starting AnandClaw gateway...");
    anandclaw_gateway::start_gateway(&gw.host, gw.port).await
}
