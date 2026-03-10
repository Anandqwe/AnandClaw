use async_trait::async_trait;
use serde::Deserialize;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

use anandclaw_core::config::TelegramChannelConfig;
use anandclaw_core::traits::channel::*;

const TELEGRAM_API_BASE: &str = "https://api.telegram.org/bot";

/// Telegram Bot API channel — supports long polling and webhook modes.
pub struct TelegramChannel {
    config: TelegramChannelConfig,
    token: String,
    client: reqwest::Client,
    shutdown: Option<tokio::sync::watch::Sender<bool>>,
}

// --- Telegram API response types ---

#[derive(Debug, Deserialize)]
struct TgResponse<T> {
    ok: bool,
    result: Option<T>,
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TgUpdate {
    update_id: i64,
    message: Option<TgMessage>,
}

#[derive(Debug, Deserialize)]
struct TgMessage {
    message_id: i64,
    from: Option<TgUser>,
    chat: TgChat,
    text: Option<String>,
    voice: Option<TgVoice>,
    document: Option<TgDocument>,
    photo: Option<Vec<TgPhotoSize>>,
    caption: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TgUser {
    id: i64,
    first_name: String,
    last_name: Option<String>,
    username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TgChat {
    id: i64,
    #[serde(rename = "type")]
    chat_type: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct TgVoice {
    file_id: String,
    duration: i32,
}

#[derive(Debug, Deserialize)]
struct TgDocument {
    file_id: String,
    file_name: Option<String>,
    mime_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TgPhotoSize {
    file_id: String,
    width: i32,
    height: i32,
}

impl TelegramChannel {
    pub fn new(config: &TelegramChannelConfig) -> anyhow::Result<Self> {
        let token = std::env::var(&config.bot_token_env).map_err(|_| {
            anyhow::anyhow!(
                "Telegram bot token not found in env var '{}'",
                config.bot_token_env
            )
        })?;

        Ok(Self {
            config: config.clone(),
            token,
            client: reqwest::Client::new(),
            shutdown: None,
        })
    }

    fn api_url(&self, method: &str) -> String {
        format!("{}{}/{}", TELEGRAM_API_BASE, self.token, method)
    }

    /// Send a text message to a chat.
    async fn send_text(
        &self,
        chat_id: i64,
        text: &str,
        reply_to: Option<i64>,
    ) -> anyhow::Result<()> {
        // Telegram limits messages to 4096 chars — split if needed
        let chunks = split_message(text, 4096);

        for (i, chunk) in chunks.iter().enumerate() {
            let mut body = serde_json::json!({
                "chat_id": chat_id,
                "text": chunk,
                "parse_mode": "Markdown",
            });

            // Only reply_to on the first chunk
            if i == 0 {
                if let Some(reply_id) = reply_to {
                    body["reply_to_message_id"] = serde_json::json!(reply_id);
                }
            }

            let resp = self
                .client
                .post(self.api_url("sendMessage"))
                .json(&body)
                .send()
                .await?;

            if !resp.status().is_success() {
                let err_text = resp.text().await.unwrap_or_default();
                // If Markdown parsing fails, retry without parse_mode
                if err_text.contains("can't parse entities") {
                    let fallback_body = serde_json::json!({
                        "chat_id": chat_id,
                        "text": chunk,
                    });
                    self.client
                        .post(self.api_url("sendMessage"))
                        .json(&fallback_body)
                        .send()
                        .await?;
                } else {
                    warn!("Telegram sendMessage failed: {}", err_text);
                }
            }
        }

        Ok(())
    }

    /// Convert a Telegram message into an InboundMessage.
    fn convert_message(msg: &TgMessage) -> Option<InboundMessage> {
        let text = msg.text.clone().or_else(|| msg.caption.clone())?;
        let sender = msg
            .from
            .as_ref()
            .map(|u| u.id.to_string())
            .unwrap_or_default();
        let sender_name = msg.from.as_ref().map(|u| {
            let mut name = u.first_name.clone();
            if let Some(ref last) = u.last_name {
                name.push(' ');
                name.push_str(last);
            }
            name
        });

        let is_group = msg.chat.chat_type == "group" || msg.chat.chat_type == "supergroup";

        let mut attachments = Vec::new();

        // Voice attachment
        if let Some(ref voice) = msg.voice {
            attachments.push(Attachment {
                kind: AttachmentKind::Voice,
                source: voice.file_id.clone(),
                mime_type: Some("audio/ogg".to_string()),
                caption: None,
            });
        }

        // Document attachment
        if let Some(ref doc) = msg.document {
            attachments.push(Attachment {
                kind: AttachmentKind::Document,
                source: doc.file_id.clone(),
                mime_type: doc.mime_type.clone(),
                caption: doc.file_name.clone(),
            });
        }

        // Photo attachment (use largest size)
        if let Some(ref photos) = msg.photo {
            if let Some(largest) = photos.iter().max_by_key(|p| p.width * p.height) {
                attachments.push(Attachment {
                    kind: AttachmentKind::Image,
                    source: largest.file_id.clone(),
                    mime_type: Some("image/jpeg".to_string()),
                    caption: msg.caption.clone(),
                });
            }
        }

        Some(InboundMessage {
            id: msg.message_id.to_string(),
            channel: "telegram".to_string(),
            sender,
            sender_name,
            text,
            is_group,
            group_id: if is_group {
                Some(msg.chat.id.to_string())
            } else {
                None
            },
            attachments,
        })
    }

    /// Check if a user is allowed based on the allowlist.
    fn check_allowed(&self, user_id: &str, username: Option<&str>) -> bool {
        if self.config.allowed_users.is_empty() {
            return true; // No allowlist = allow all
        }
        if self.config.allowed_users.contains(&user_id.to_string()) {
            return true;
        }
        if let Some(uname) = username {
            if self.config.allowed_users.contains(&uname.to_string())
                || self.config.allowed_users.contains(&format!("@{}", uname))
            {
                return true;
            }
        }
        false
    }
}

#[async_trait]
impl Channel for TelegramChannel {
    fn id(&self) -> &str {
        "telegram"
    }

    fn name(&self) -> &str {
        "Telegram"
    }

    async fn start(&mut self, sender: mpsc::Sender<InboundMessage>) -> anyhow::Result<()> {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        self.shutdown = Some(shutdown_tx);

        let client = self.client.clone();
        let api_base = format!("{}{}", TELEGRAM_API_BASE, self.token);
        let allowed_users = self.config.allowed_users.clone();

        info!("Telegram channel started (long polling)");

        tokio::spawn(async move {
            let mut offset: Option<i64> = None;
            let mut shutdown_rx = shutdown_rx;

            loop {
                if *shutdown_rx.borrow() {
                    break;
                }

                let mut url = format!("{}/getUpdates?timeout=30", api_base);
                if let Some(off) = offset {
                    url.push_str(&format!("&offset={}", off));
                }

                let result = tokio::select! {
                    res = client.get(&url).send() => res,
                    _ = shutdown_rx.changed() => break,
                };

                match result {
                    Ok(resp) => {
                        if let Ok(data) = resp.json::<TgResponse<Vec<TgUpdate>>>().await {
                            if !data.ok {
                                warn!(
                                    "Telegram API error: {}",
                                    data.description.unwrap_or_default()
                                );
                                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                                continue;
                            }

                            if let Some(updates) = data.result {
                                for update in updates {
                                    offset = Some(update.update_id + 1);

                                    if let Some(ref msg) = update.message {
                                        // Check allowlist
                                        let user_id = msg
                                            .from
                                            .as_ref()
                                            .map(|u| u.id.to_string())
                                            .unwrap_or_default();
                                        let username =
                                            msg.from.as_ref().and_then(|u| u.username.as_deref());

                                        if !allowed_users.is_empty()
                                            && !allowed_users.contains(&user_id)
                                            && !username
                                                .map(|u| {
                                                    allowed_users.contains(&u.to_string())
                                                        || allowed_users
                                                            .contains(&format!("@{}", u))
                                                })
                                                .unwrap_or(false)
                                        {
                                            debug!(
                                                user_id,
                                                "Telegram message from non-allowed user, ignoring"
                                            );
                                            continue;
                                        }

                                        if let Some(inbound) = TelegramChannel::convert_message(msg)
                                        {
                                            if sender.send(inbound).await.is_err() {
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        error!("Telegram polling error: {}", e);
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                }
            }

            info!("Telegram polling loop ended");
        });

        Ok(())
    }

    async fn send(&self, message: OutboundMessage) -> anyhow::Result<()> {
        let chat_id: i64 = message
            .destination
            .parse()
            .map_err(|_| anyhow::anyhow!("Invalid Telegram chat_id: {}", message.destination))?;

        let reply_to: Option<i64> = message.reply_to.as_ref().and_then(|r| r.parse().ok());

        self.send_text(chat_id, &message.text, reply_to).await
    }

    fn is_allowed(&self, sender: &str) -> bool {
        self.check_allowed(sender, None)
    }

    async fn stop(&mut self) -> anyhow::Result<()> {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(true);
        }
        info!("Telegram channel stopped");
        Ok(())
    }
}

/// Split a message into chunks not exceeding `max_len` bytes,
/// preferring to split at newlines.
fn split_message(text: &str, max_len: usize) -> Vec<String> {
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

        // Find a good split point (newline near the limit)
        let split_at = remaining[..max_len].rfind('\n').unwrap_or(max_len);

        chunks.push(remaining[..split_at].to_string());
        remaining = remaining[split_at..].trim_start_matches('\n');
    }

    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_message_short() {
        let chunks = split_message("Hello", 4096);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0], "Hello");
    }

    #[test]
    fn test_split_message_long() {
        let text = "a\n".repeat(3000);
        let chunks = split_message(&text, 4096);
        assert!(!chunks.is_empty());
        for chunk in &chunks {
            assert!(chunk.len() <= 4096);
        }
    }
}
