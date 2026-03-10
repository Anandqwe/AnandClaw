use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// An inbound message from a channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundMessage {
    /// Unique message ID from the channel.
    pub id: String,
    /// Channel this message came from.
    pub channel: String,
    /// Sender identifier (user ID, phone number, etc.).
    pub sender: String,
    /// Display name of the sender.
    pub sender_name: Option<String>,
    /// Text content.
    pub text: String,
    /// Whether this is a group message.
    pub is_group: bool,
    /// Group/chat ID if applicable.
    pub group_id: Option<String>,
    /// Attached media (images, voice, docs).
    pub attachments: Vec<Attachment>,
}

/// An outbound message to send via a channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboundMessage {
    /// Destination (chat ID, user ID, etc.).
    pub destination: String,
    /// Text content.
    pub text: String,
    /// Optional reply-to message ID.
    pub reply_to: Option<String>,
    /// Attachments to send.
    pub attachments: Vec<Attachment>,
}

/// A media attachment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub kind: AttachmentKind,
    /// File path or URL.
    pub source: String,
    /// MIME type.
    pub mime_type: Option<String>,
    /// Caption/alt text.
    pub caption: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    Image,
    Audio,
    Video,
    Document,
    Voice,
}

/// Core trait for messaging channels (Telegram, Discord, CLI, etc.).
#[async_trait]
pub trait Channel: Send + Sync {
    /// Unique identifier for this channel.
    fn id(&self) -> &str;

    /// Display name.
    fn name(&self) -> &str;

    /// Start listening for messages. Calls the callback for each inbound message.
    async fn start(
        &mut self,
        sender: tokio::sync::mpsc::Sender<InboundMessage>,
    ) -> anyhow::Result<()>;

    /// Send an outbound message.
    async fn send(&self, message: OutboundMessage) -> anyhow::Result<()>;

    /// Check if a sender is allowed (allowlist/denylist logic).
    fn is_allowed(&self, sender: &str) -> bool;

    /// Stop the channel.
    async fn stop(&mut self) -> anyhow::Result<()>;
}
