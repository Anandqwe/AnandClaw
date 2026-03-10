use async_trait::async_trait;
use serde::Deserialize;
use tokio::io::AsyncBufReadExt;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

use anandclaw_core::config::WhatsAppChannelConfig;
use anandclaw_core::traits::channel::*;

/// WhatsApp channel — communicates via a Baileys Node.js bridge subprocess.
///
/// The bridge is a simple Node.js process that:
/// 1. Listens on a localhost port for outbound messages (JSON POST)
/// 2. Writes inbound messages as JSON lines to stdout
///
/// This approach uses the mature Baileys library while keeping the Rust binary
/// self-contained for everything else. The bridge script is expected at
/// `~/.anandclaw/whatsapp-bridge/index.js` or configured via env.
pub struct WhatsAppChannel {
    config: WhatsAppChannelConfig,
    bridge_process: Option<tokio::process::Child>,
    client: reqwest::Client,
    shutdown: Option<tokio::sync::watch::Sender<bool>>,
}

#[derive(Debug, Deserialize)]
struct BridgeMessage {
    /// Remote JID (phone@s.whatsapp.net or group@g.us)
    from: String,
    /// Sender name
    #[serde(default)]
    sender_name: Option<String>,
    /// Message text
    #[serde(default)]
    text: Option<String>,
    /// Message ID from WhatsApp
    #[serde(default)]
    id: Option<String>,
    /// Whether this is from a group
    #[serde(default)]
    is_group: bool,
    /// The actual sender JID in a group context
    #[serde(default)]
    participant: Option<String>,
}

impl WhatsAppChannel {
    pub fn new(config: &WhatsAppChannelConfig) -> anyhow::Result<Self> {
        Ok(Self {
            config: config.clone(),
            bridge_process: None,
            client: reqwest::Client::new(),
            shutdown: None,
        })
    }

    /// Extract the phone number portion from a WhatsApp JID.
    /// e.g., "1234567890@s.whatsapp.net" -> "1234567890"
    fn jid_to_number(jid: &str) -> &str {
        jid.split('@').next().unwrap_or(jid)
    }

    /// Check if a phone number / JID is in the allowlist.
    fn check_allowed(&self, jid: &str) -> bool {
        if self.config.allowed_numbers.is_empty() {
            return true;
        }
        let number = Self::jid_to_number(jid);
        self.config.allowed_numbers.iter().any(|allowed| {
            let clean = allowed.trim_start_matches('+');
            clean == number || allowed == number
        })
    }

    /// Find the bridge script path.
    fn bridge_script_path() -> anyhow::Result<std::path::PathBuf> {
        // Check env override first
        if let Ok(path) = std::env::var("ANANDCLAW_WHATSAPP_BRIDGE") {
            let p = std::path::PathBuf::from(path);
            if p.exists() {
                return Ok(p);
            }
        }

        // Default location
        let data_dir = dirs::data_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let path = data_dir
            .join(".anandclaw")
            .join("whatsapp-bridge")
            .join("index.js");
        if path.exists() {
            return Ok(path);
        }

        Err(anyhow::anyhow!(
            "WhatsApp bridge script not found. Expected at {} or set ANANDCLAW_WHATSAPP_BRIDGE env var.",
            path.display()
        ))
    }
}

#[async_trait]
impl Channel for WhatsAppChannel {
    fn id(&self) -> &str {
        "whatsapp"
    }

    fn name(&self) -> &str {
        "WhatsApp"
    }

    async fn start(&mut self, sender: mpsc::Sender<InboundMessage>) -> anyhow::Result<()> {
        let bridge_path = Self::bridge_script_path()?;
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        self.shutdown = Some(shutdown_tx);

        info!(bridge = %bridge_path.display(), "Starting WhatsApp bridge");

        let mut child = tokio::process::Command::new("node")
            .arg(&bridge_path)
            .arg("--port")
            .arg(self.config.bridge_port.to_string())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                anyhow::anyhow!(
                    "Failed to start WhatsApp bridge: {}. Is Node.js installed?",
                    e
                )
            })?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("Failed to capture bridge stdout"))?;

        let stderr = child.stderr.take();

        self.bridge_process = Some(child);

        let allowed_numbers = self.config.allowed_numbers.clone();

        // Read inbound messages from bridge stdout (JSON lines)
        tokio::spawn(async move {
            let reader = tokio::io::BufReader::new(stdout);
            let mut lines = reader.lines();
            let mut shutdown_rx = shutdown_rx;

            loop {
                let line = tokio::select! {
                    line = lines.next_line() => line,
                    _ = shutdown_rx.changed() => break,
                };

                match line {
                    Ok(Some(line)) => {
                        let line = line.trim().to_string();
                        if line.is_empty() || line.starts_with('[') {
                            // Skip empty lines and log-style output like [QR], [INFO]
                            if line.starts_with("[QR]") {
                                info!("WhatsApp QR code ready — scan with your phone");
                            } else if line.starts_with("[CONNECTED]") {
                                info!("WhatsApp connected successfully");
                            }
                            continue;
                        }

                        match serde_json::from_str::<BridgeMessage>(&line) {
                            Ok(msg) => {
                                let sender_jid = msg.participant.as_deref().unwrap_or(&msg.from);

                                // Allowlist check
                                if !allowed_numbers.is_empty() {
                                    let number = WhatsAppChannel::jid_to_number(sender_jid);
                                    let allowed = allowed_numbers.iter().any(|a| {
                                        let clean = a.trim_start_matches('+');
                                        clean == number || a == number
                                    });
                                    if !allowed {
                                        debug!(
                                            from = sender_jid,
                                            "WhatsApp message from non-allowed number"
                                        );
                                        continue;
                                    }
                                }

                                if let Some(text) = msg.text {
                                    let inbound = InboundMessage {
                                        id: msg
                                            .id
                                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                                        channel: "whatsapp".to_string(),
                                        sender: sender_jid.to_string(),
                                        sender_name: msg.sender_name,
                                        text,
                                        is_group: msg.is_group,
                                        group_id: if msg.is_group {
                                            Some(msg.from.clone())
                                        } else {
                                            None
                                        },
                                        attachments: Vec::new(),
                                    };

                                    if sender.send(inbound).await.is_err() {
                                        break;
                                    }
                                }
                            }
                            Err(e) => {
                                debug!(line = %line, error = %e, "Non-JSON line from bridge");
                            }
                        }
                    }
                    Ok(None) => {
                        warn!("WhatsApp bridge stdout closed");
                        break;
                    }
                    Err(e) => {
                        error!("WhatsApp bridge read error: {}", e);
                        break;
                    }
                }
            }
        });

        // Log stderr from bridge
        if let Some(stderr) = stderr {
            tokio::spawn(async move {
                let reader = tokio::io::BufReader::new(stderr);
                let mut lines = reader.lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    debug!(target: "whatsapp_bridge", "{}", line);
                }
            });
        }

        info!("WhatsApp channel started");
        Ok(())
    }

    async fn send(&self, message: OutboundMessage) -> anyhow::Result<()> {
        let url = format!("http://127.0.0.1:{}/send", self.config.bridge_port);

        let body = serde_json::json!({
            "to": message.destination,
            "text": message.text,
        });

        let resp = self.client.post(&url).json(&body).send().await?;

        if !resp.status().is_success() {
            let err = resp.text().await.unwrap_or_default();
            warn!("WhatsApp bridge send error: {}", err);
        }

        Ok(())
    }

    fn is_allowed(&self, sender: &str) -> bool {
        self.check_allowed(sender)
    }

    async fn stop(&mut self) -> anyhow::Result<()> {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(true);
        }
        if let Some(mut child) = self.bridge_process.take() {
            let _ = child.kill().await;
            info!("WhatsApp bridge process killed");
        }
        info!("WhatsApp channel stopped");
        Ok(())
    }
}
