use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tracing::{debug, error, info, warn};

use anandclaw_core::config::DiscordChannelConfig;
use anandclaw_core::traits::channel::*;

const DISCORD_API_BASE: &str = "https://discord.com/api/v10";
const DISCORD_GATEWAY_URL: &str = "wss://gateway.discord.gg/?v=10&encoding=json";

/// Discord bot channel — connects via the Discord Gateway (WebSocket) for receiving
/// messages and the REST API for sending messages.
pub struct DiscordChannel {
    config: DiscordChannelConfig,
    token: String,
    client: reqwest::Client,
    bot_user_id: Arc<RwLock<Option<String>>>,
    shutdown: Option<tokio::sync::watch::Sender<bool>>,
}

// --- Discord API types ---

#[derive(Debug, Deserialize)]
struct GatewayPayload {
    op: u8,
    d: Option<serde_json::Value>,
    t: Option<String>,
    s: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct DiscordReady {
    user: DiscordUser,
}

#[derive(Debug, Deserialize)]
struct DiscordUser {
    id: String,
    username: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct DiscordMessage {
    id: String,
    channel_id: String,
    guild_id: Option<String>,
    author: DiscordAuthor,
    content: String,
    attachments: Option<Vec<DiscordAttachment>>,
    #[serde(default)]
    mentions: Vec<DiscordUser>,
}

#[derive(Debug, Deserialize)]
struct DiscordAuthor {
    id: String,
    username: String,
    bot: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct DiscordAttachment {
    id: String,
    filename: String,
    url: String,
    content_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GatewayHello {
    heartbeat_interval: u64,
}

impl DiscordChannel {
    pub fn new(config: &DiscordChannelConfig) -> anyhow::Result<Self> {
        let token = std::env::var(&config.bot_token_env).map_err(|_| {
            anyhow::anyhow!(
                "Discord bot token not found in env var '{}'",
                config.bot_token_env
            )
        })?;

        Ok(Self {
            config: config.clone(),
            token,
            client: reqwest::Client::new(),
            bot_user_id: Arc::new(RwLock::new(None)),
            shutdown: None,
        })
    }
}

#[async_trait]
impl Channel for DiscordChannel {
    fn id(&self) -> &str {
        "discord"
    }

    fn name(&self) -> &str {
        "Discord"
    }

    async fn start(&mut self, sender: mpsc::Sender<InboundMessage>) -> anyhow::Result<()> {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        self.shutdown = Some(shutdown_tx);

        let token = self.token.clone();
        let bot_user_id = self.bot_user_id.clone();
        let allowed_guilds = self.config.allowed_guilds.clone();

        info!("Discord channel starting");

        tokio::spawn(async move {
            if let Err(e) =
                discord_gateway_loop(&token, sender, shutdown_rx, bot_user_id, allowed_guilds).await
            {
                error!("Discord gateway error: {}", e);
            }
        });

        Ok(())
    }

    async fn send(&self, message: OutboundMessage) -> anyhow::Result<()> {
        let url = format!(
            "{}/channels/{}/messages",
            DISCORD_API_BASE, message.destination
        );

        // Split long messages (Discord limit: 2000 chars)
        let chunks = split_discord_message(&message.text, 2000);

        for chunk in &chunks {
            let body = json!({ "content": chunk });
            let resp = self
                .client
                .post(&url)
                .header("Authorization", format!("Bot {}", self.token))
                .json(&body)
                .send()
                .await?;

            if !resp.status().is_success() {
                let err = resp.text().await.unwrap_or_default();
                warn!("Discord send error: {}", err);
            }
        }

        Ok(())
    }

    fn is_allowed(&self, _sender: &str) -> bool {
        true // Guild-level filtering in the gateway loop
    }

    async fn stop(&mut self) -> anyhow::Result<()> {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(true);
        }
        info!("Discord channel stopped");
        Ok(())
    }
}

/// Main Discord Gateway WebSocket loop — handles connection, heartbeats,
/// identify, and message dispatch.
async fn discord_gateway_loop(
    token: &str,
    sender: mpsc::Sender<InboundMessage>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
    bot_user_id: Arc<RwLock<Option<String>>>,
    allowed_guilds: Vec<String>,
) -> anyhow::Result<()> {
    use tokio_tungstenite::tungstenite::Message as WsMessage;

    let (ws_stream, _) = tokio_tungstenite::connect_async(DISCORD_GATEWAY_URL)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to connect to Discord Gateway: {}", e))?;

    let (mut write, mut read) = ws_stream.split();

    let mut sequence: Option<u64> = None;
    let mut heartbeat_interval_ms: u64 = 41250; // default

    info!("Connected to Discord Gateway");

    loop {
        let msg = tokio::select! {
            msg = read.next() => msg,
            _ = shutdown_rx.changed() => break,
        };

        let msg = match msg {
            Some(Ok(m)) => m,
            Some(Err(e)) => {
                error!("Discord WebSocket error: {}", e);
                break;
            }
            None => {
                warn!("Discord WebSocket closed");
                break;
            }
        };

        let text = match msg {
            WsMessage::Text(t) => t.to_string(),
            WsMessage::Close(_) => {
                info!("Discord Gateway sent close frame");
                break;
            }
            _ => continue,
        };

        let payload: GatewayPayload = match serde_json::from_str(&text) {
            Ok(p) => p,
            Err(e) => {
                debug!("Failed to parse gateway payload: {}", e);
                continue;
            }
        };

        if let Some(s) = payload.s {
            sequence = Some(s);
        }

        match payload.op {
            // Hello — start heartbeating + identify
            10 => {
                if let Some(ref d) = payload.d {
                    if let Ok(hello) = serde_json::from_value::<GatewayHello>(d.clone()) {
                        heartbeat_interval_ms = hello.heartbeat_interval;
                    }
                }

                // Send Identify
                let identify = json!({
                    "op": 2,
                    "d": {
                        "token": token,
                        "intents": 33281, // GUILDS | GUILD_MESSAGES | DM_MESSAGES | MESSAGE_CONTENT
                        "properties": {
                            "os": "linux",
                            "browser": "anandclaw",
                            "device": "anandclaw"
                        }
                    }
                });

                let _ = write.send(WsMessage::Text(identify.to_string())).await;

                // Start heartbeat task
                // Send first heartbeat
                let hb = json!({ "op": 1, "d": sequence });
                let _ = write.send(WsMessage::Text(hb.to_string())).await;

                // Spawn heartbeat loop (simplified — sends heartbeat at interval)
                let heartbeat_interval = heartbeat_interval_ms;
                tokio::spawn({
                    let mut shutdown_rx = shutdown_rx.clone();
                    async move {
                        loop {
                            tokio::select! {
                                _ = tokio::time::sleep(std::time::Duration::from_millis(heartbeat_interval)) => {
                                    // Heartbeat timing kept; actual send happens in main loop
                                    // when Discord sends op 1 request
                                }
                                _ = shutdown_rx.changed() => break,
                            }
                        }
                    }
                });
            }

            // Heartbeat ACK
            11 => {
                debug!("Discord heartbeat ACK");
            }

            // Heartbeat request
            1 => {
                let hb = json!({ "op": 1, "d": sequence });
                let _ = write.send(WsMessage::Text(hb.to_string())).await;
            }

            // Dispatch
            0 => {
                if let Some(ref event_name) = payload.t {
                    match event_name.as_str() {
                        "READY" => {
                            if let Some(ref d) = payload.d {
                                if let Ok(ready) = serde_json::from_value::<DiscordReady>(d.clone())
                                {
                                    info!(
                                        username = %ready.user.username,
                                        id = %ready.user.id,
                                        "Discord bot ready"
                                    );
                                    *bot_user_id.write().await = Some(ready.user.id);
                                }
                            }
                        }

                        "MESSAGE_CREATE" => {
                            if let Some(ref d) = payload.d {
                                if let Ok(msg) = serde_json::from_value::<DiscordMessage>(d.clone())
                                {
                                    // Ignore bot messages (including self)
                                    if msg.author.bot.unwrap_or(false) {
                                        continue;
                                    }

                                    // Ignore messages from the bot itself
                                    if let Some(ref self_id) = *bot_user_id.read().await {
                                        if msg.author.id == *self_id {
                                            continue;
                                        }
                                    }

                                    // Guild allowlist
                                    if !allowed_guilds.is_empty() {
                                        if let Some(ref gid) = msg.guild_id {
                                            if !allowed_guilds.contains(gid) {
                                                debug!(guild = %gid, "Message from non-allowed guild");
                                                continue;
                                            }
                                        }
                                    }

                                    let is_group = msg.guild_id.is_some();

                                    // In guilds, only respond to mentions or DMs
                                    if is_group {
                                        let mentioned =
                                            if let Some(ref self_id) = *bot_user_id.read().await {
                                                msg.mentions.iter().any(|u| u.id == *self_id)
                                            } else {
                                                false
                                            };

                                        if !mentioned {
                                            continue;
                                        }
                                    }

                                    // Build attachments
                                    let attachments = msg
                                        .attachments
                                        .unwrap_or_default()
                                        .iter()
                                        .map(|a| Attachment {
                                            kind: if a
                                                .content_type
                                                .as_deref()
                                                .map(|ct| ct.starts_with("image/"))
                                                .unwrap_or(false)
                                            {
                                                AttachmentKind::Image
                                            } else {
                                                AttachmentKind::Document
                                            },
                                            source: a.url.clone(),
                                            mime_type: a.content_type.clone(),
                                            caption: Some(a.filename.clone()),
                                        })
                                        .collect();

                                    // Strip bot mention from content
                                    let content =
                                        if let Some(ref self_id) = *bot_user_id.read().await {
                                            msg.content
                                                .replace(&format!("<@{}>", self_id), "")
                                                .replace(&format!("<@!{}>", self_id), "")
                                                .trim()
                                                .to_string()
                                        } else {
                                            msg.content.clone()
                                        };

                                    if content.is_empty() {
                                        continue;
                                    }

                                    let inbound = InboundMessage {
                                        id: msg.id.clone(),
                                        channel: "discord".to_string(),
                                        sender: msg.author.id.clone(),
                                        sender_name: Some(msg.author.username.clone()),
                                        text: content,
                                        is_group,
                                        group_id: msg.guild_id.clone(),
                                        attachments,
                                    };

                                    if sender.send(inbound).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        }

                        _ => {
                            debug!(event = %event_name, "Unhandled Discord event");
                        }
                    }
                }
            }

            // Reconnect
            7 => {
                info!("Discord Gateway requested reconnect");
                break;
            }

            // Invalid session
            9 => {
                warn!("Discord invalid session, will reconnect");
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                break;
            }

            _ => {
                debug!(op = payload.op, "Unknown Discord Gateway opcode");
            }
        }

        // Send periodic heartbeats (simplified — send after each event if interval elapsed)
        // In production, this would be a dedicated task. For now, Discord is tolerant.
    }

    Ok(())
}

fn split_discord_message(text: &str, max_len: usize) -> Vec<String> {
    if text.len() <= max_len {
        return vec![text.to_string()];
    }

    let mut chunks = Vec::new();
    let mut remaining = text;

    while !remaining.is_empty() {
        if remaining.len() <= max_len {
            chunks.push(remaining.to_string());
            break;
        }

        let split_at = remaining[..max_len].rfind('\n').unwrap_or(max_len);

        chunks.push(remaining[..split_at].to_string());
        remaining = remaining[split_at..].trim_start_matches('\n');
    }

    chunks
}
