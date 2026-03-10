use async_trait::async_trait;

/// Core trait for tunnel providers (Cloudflare, ngrok, etc.).
#[async_trait]
pub trait TunnelProvider: Send + Sync {
    /// Unique identifier for this tunnel provider.
    fn id(&self) -> &str;

    /// Start the tunnel and return the public URL.
    async fn start(&mut self, local_port: u16) -> anyhow::Result<String>;

    /// Get the current public URL, if the tunnel is running.
    fn public_url(&self) -> Option<&str>;

    /// Stop the tunnel.
    async fn stop(&mut self) -> anyhow::Result<()>;
}
