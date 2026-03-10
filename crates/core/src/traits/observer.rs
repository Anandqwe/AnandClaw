use async_trait::async_trait;

/// Events that observers can receive.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// Agent started processing a message.
    MessageReceived { channel: String, sender: String },
    /// Agent is calling a tool.
    ToolCallStarted { tool: String, arguments: String },
    /// Tool call completed.
    ToolCallCompleted { tool: String, success: bool },
    /// Agent produced a response.
    ResponseGenerated {
        model: String,
        tokens_used: Option<u32>,
    },
    /// An error occurred.
    Error { message: String },
    /// Session started.
    SessionStarted { session_id: String },
    /// Session ended.
    SessionEnded { session_id: String },
}

/// Core trait for observing agent events (logging, metrics, webhooks).
#[async_trait]
pub trait Observer: Send + Sync {
    /// Called when an agent event occurs.
    async fn on_event(&self, event: &AgentEvent);
}
