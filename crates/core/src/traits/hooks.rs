use async_trait::async_trait;

use crate::traits::provider::{CompletionRequest, CompletionResponse, ToolCall};
use crate::traits::tool::ToolResult;

/// Lifecycle hooks for the agent pipeline.
///
/// Inspired by ZeroClaw's `HookHandler` trait — provides extension points
/// at each stage of the agent loop without modifying core logic.
///
/// All methods have default no-op implementations, so hooks can be selective.
#[async_trait]
pub trait Hook: Send + Sync {
    /// Called before building the system prompt. Can modify the prompt.
    async fn before_prompt_build(&self, prompt: &str) -> String {
        prompt.to_string()
    }

    /// Called before sending a request to the LLM provider.
    /// Return `Some(response)` to short-circuit the provider call.
    async fn before_llm_call(
        &self,
        _request: &CompletionRequest,
    ) -> Option<CompletionResponse> {
        None
    }

    /// Called after receiving a response from the LLM provider.
    async fn after_llm_call(
        &self,
        _request: &CompletionRequest,
        response: &CompletionResponse,
    ) -> CompletionResponse {
        response.clone()
    }

    /// Called before executing a tool. Return `Some(result)` to skip execution.
    async fn before_tool_call(
        &self,
        _tool_call: &ToolCall,
    ) -> Option<ToolResult> {
        None
    }

    /// Called after a tool completes execution.
    async fn after_tool_call(
        &self,
        _tool_call: &ToolCall,
        result: &ToolResult,
    ) -> ToolResult {
        result.clone()
    }

    /// Called when the agent loop produces a final response.
    async fn on_response(&self, _response: &str) {}
}
