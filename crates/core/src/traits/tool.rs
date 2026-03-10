use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Result returned by tool execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    /// Whether the tool executed successfully.
    pub success: bool,
    /// Output content.
    pub output: String,
    /// Optional structured data.
    pub data: Option<serde_json::Value>,
}

/// Core trait for agent tools (shell, file, browser, etc.).
#[async_trait]
pub trait Tool: Send + Sync {
    /// Unique tool name (used in tool calls).
    fn name(&self) -> &str;

    /// Human-readable description.
    fn description(&self) -> &str;

    /// JSON Schema for the tool's parameters.
    fn parameters_schema(&self) -> serde_json::Value;

    /// Execute the tool with the given arguments.
    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult>;
}

/// Convert a `Tool` to a `ToolDefinition` for sending to a provider.
pub fn tool_to_definition(tool: &dyn Tool) -> super::provider::ToolDefinition {
    super::provider::ToolDefinition {
        name: tool.name().to_string(),
        description: tool.description().to_string(),
        parameters: tool.parameters_schema(),
    }
}
