use std::process::Stdio;
use tokio::process::{Child, Command};
use tracing::info;

use anandclaw_core::traits::tunnel::TunnelProvider;

/// Cloudflare Tunnel provider using `cloudflared` subprocess.
pub struct CloudflareTunnel {
    child: Option<Child>,
    public_url: Option<String>,
}

impl Default for CloudflareTunnel {
    fn default() -> Self {
        Self::new()
    }
}

impl CloudflareTunnel {
    pub fn new() -> Self {
        Self {
            child: None,
            public_url: None,
        }
    }

    /// Check if `cloudflared` is available.
    fn is_available() -> bool {
        std::process::Command::new("which")
            .arg("cloudflared")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

#[async_trait::async_trait]
impl TunnelProvider for CloudflareTunnel {
    fn id(&self) -> &str {
        "cloudflare"
    }

    async fn start(&mut self, local_port: u16) -> anyhow::Result<String> {
        if !Self::is_available() {
            anyhow::bail!(
                "cloudflared not found. Install it: https://developers.cloudflare.com/cloudflare-one/connections/connect-apps/install-and-setup/"
            );
        }

        info!(port = local_port, "Starting Cloudflare tunnel");

        let url = format!("http://127.0.0.1:{}", local_port);

        let child = Command::new("cloudflared")
            .args(["tunnel", "--url", &url, "--no-autoupdate"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        self.child = Some(child);

        // cloudflared prints the public URL to stderr.
        // We need to read it asynchronously. Give it a few seconds to start.
        let public_url = self.wait_for_url().await?;
        self.public_url = Some(public_url.clone());

        info!(url = %public_url, "Cloudflare tunnel started");
        Ok(public_url)
    }

    fn public_url(&self) -> Option<&str> {
        self.public_url.as_deref()
    }

    async fn stop(&mut self) -> anyhow::Result<()> {
        if let Some(mut child) = self.child.take() {
            info!("Stopping Cloudflare tunnel");
            child.kill().await?;
            self.public_url = None;
        }
        Ok(())
    }
}

impl CloudflareTunnel {
    /// Wait for cloudflared to output the public URL (up to 15 seconds).
    async fn wait_for_url(&mut self) -> anyhow::Result<String> {
        use tokio::io::AsyncBufReadExt;

        let child = self
            .child
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("Tunnel process not started"))?;

        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow::anyhow!("Cannot read tunnel stderr"))?;

        let mut reader = tokio::io::BufReader::new(stderr).lines();

        let result = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            while let Some(line) = reader.next_line().await? {
                // cloudflared outputs a line like:
                // "INF +----------------------------+"
                // "INF |  https://xxx.trycloudflare.com |"
                // Look for the URL pattern
                if let Some(url) = extract_tunnel_url(&line) {
                    return Ok::<String, anyhow::Error>(url);
                }
            }
            anyhow::bail!("cloudflared exited without providing a URL")
        })
        .await;

        match result {
            Ok(Ok(url)) => Ok(url),
            Ok(Err(e)) => Err(e),
            Err(_) => anyhow::bail!("Timed out waiting for cloudflared to start"),
        }
    }
}

/// Extract a tunnel URL from a cloudflared log line.
fn extract_tunnel_url(line: &str) -> Option<String> {
    // Look for https://*.trycloudflare.com pattern
    if let Some(idx) = line.find("https://") {
        let rest = &line[idx..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '|')
            .unwrap_or(rest.len());
        let url = rest[..end].trim().to_string();
        if url.contains("trycloudflare.com") || url.contains("cloudflare") {
            return Some(url);
        }
    }
    None
}

impl Drop for CloudflareTunnel {
    fn drop(&mut self) {
        // Best-effort cleanup
        if let Some(ref mut child) = self.child {
            let _ = child.start_kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_tunnel_url() {
        let line = "2025-01-15T10:00:00Z INF |  https://foo-bar-baz.trycloudflare.com  |";
        assert_eq!(
            extract_tunnel_url(line),
            Some("https://foo-bar-baz.trycloudflare.com".to_string())
        );
    }

    #[test]
    fn test_extract_tunnel_url_no_match() {
        assert_eq!(extract_tunnel_url("INF Starting tunnel"), None);
    }
}
