use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::pin::Pin;
use tokio_stream::Stream;

/// The API mode a provider uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelApi {
    /// OpenAI Codex Responses API (chatgpt.com/backend-api)
    CodexResponses,
    /// OpenAI Responses API (standard)
    OpenAIResponses,
    /// OpenAI Chat Completions API
    OpenAICompletions,
    /// Anthropic Messages API
    AnthropicMessages,
    /// Google Generative AI (Gemini)
    GoogleGenerativeAI,
    /// Ollama native API
    Ollama,
}

/// Provider capability flags — what features this provider/model supports.
/// Inspired by OpenClaw's `ModelCompatConfig` and ZeroClaw's `ProviderCapabilities`.
#[derive(Debug, Clone)]
pub struct ProviderCapabilities {
    /// Whether the provider supports native tool/function calling via API
    pub native_tool_calling: bool,
    /// Whether the provider supports vision/image inputs
    pub vision: bool,
    /// Whether the provider supports streaming responses
    pub streaming: bool,
    /// Whether the provider supports the `developer` / `system` role
    pub system_role: bool,
    /// Whether the provider supports reasoning/thinking output
    pub reasoning: bool,
    /// The field name for max tokens (`max_tokens` vs `max_completion_tokens`)
    pub max_tokens_field: MaxTokensField,
    /// Whether the provider requires tool result messages to include the tool name
    pub requires_tool_result_name: bool,
    /// Whether the provider requires an assistant message after tool results
    pub requires_assistant_after_tool_result: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaxTokensField {
    MaxTokens,
    MaxCompletionTokens,
}

impl Default for ProviderCapabilities {
    fn default() -> Self {
        Self {
            native_tool_calling: true,
            vision: false,
            streaming: true,
            system_role: true,
            reasoning: false,
            max_tokens_field: MaxTokensField::MaxTokens,
            requires_tool_result_name: false,
            requires_assistant_after_tool_result: false,
        }
    }
}

/// How a provider authenticates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuthKind {
    /// OAuth PKCE flow (Codex)
    OAuth {
        access_token: String,
        refresh_token: Option<String>,
        expires_at: Option<i64>,
        account_id: Option<String>,
    },
    /// Bearer token (Copilot)
    Token { token: String },
    /// API key (OpencodeZen, Custom)
    ApiKey { key: String },
    /// No auth required
    None,
}

/// A model available from a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub context_window: Option<usize>,
    pub supports_tools: bool,
    pub supports_streaming: bool,
}

/// A message in the conversation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: MessageRole,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}

/// A tool call requested by the model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// A streaming chunk from the provider.
#[derive(Debug, Clone)]
pub enum StreamChunk {
    /// Text content delta
    Text(String),
    /// Tool call delta
    ToolCallDelta {
        id: String,
        name: Option<String>,
        arguments_delta: String,
    },
    /// Stream finished
    Done,
    /// Error
    Error(String),
}

/// Tool definition to send to the provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

/// Request to send to a provider.
#[derive(Debug, Clone)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDefinition>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub stream: bool,
}

/// Non-streaming response from a provider.
#[derive(Debug, Clone)]
pub struct CompletionResponse {
    pub message: Message,
    pub usage: Option<Usage>,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

pub type StreamResult = Pin<Box<dyn Stream<Item = StreamChunk> + Send>>;

/// Core trait for LLM providers.
#[async_trait]
pub trait Provider: Send + Sync {
    /// Unique identifier for this provider (e.g., "codex", "copilot", "opencode").
    fn id(&self) -> &str;

    /// Display name.
    fn name(&self) -> &str;

    /// What API mode this provider uses.
    fn api_mode(&self) -> ModelApi;

    /// Provider capability flags — what features this provider/model supports.
    /// Defaults to standard capabilities if not overridden.
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::default()
    }

    /// Check if the provider is authenticated and ready.
    async fn is_ready(&self) -> bool;

    /// Authenticate the provider (OAuth flow, token check, etc.).
    async fn authenticate(&mut self) -> anyhow::Result<AuthKind>;

    /// List available models.
    async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>>;

    /// Send a non-streaming completion request.
    async fn complete(&self, request: &CompletionRequest) -> anyhow::Result<CompletionResponse>;

    /// Send a streaming completion request.
    async fn stream(&self, request: &CompletionRequest) -> anyhow::Result<StreamResult>;
}
