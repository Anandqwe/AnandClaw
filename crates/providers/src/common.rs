use anyhow::Context;
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::Value;
use std::pin::Pin;
use tokio_stream::Stream;

use anandclaw_core::traits::error::{classify_error, parse_retry_after, ProviderError};
use anandclaw_core::traits::provider::{
    CompletionRequest, CompletionResponse, Message, MessageRole, StreamChunk, ToolCall, Usage,
};

/// Shared HTTP client configuration.
pub fn build_http_client() -> reqwest::Result<Client> {
    Client::builder()
        .user_agent("AnandClaw/0.1.0")
        .timeout(std::time::Duration::from_secs(120))
        .build()
}

/// Check an HTTP response status and return a classified `ProviderError` on failure.
/// Extracts `Retry-After` headers and classifies error kind from the status + body.
pub async fn check_response(response: reqwest::Response) -> anyhow::Result<reqwest::Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }

    let status_code = status.as_u16();

    // Extract Retry-After header before consuming body
    let retry_after_ms = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_retry_after);

    let body = response.text().await.unwrap_or_default();
    let kind = classify_error(status_code, &body);

    let mut err = ProviderError::new(kind, format!("API error ({}): {}", status_code, body))
        .with_status(status_code);

    if let Some(ms) = retry_after_ms {
        err = err.with_retry_after(ms);
    }

    Err(err.into())
}

/// Convert our Message type to OpenAI API format.
pub fn messages_to_openai(messages: &[Message]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| {
            let mut obj = serde_json::json!({
                "role": match m.role {
                    MessageRole::System => "system",
                    MessageRole::User => "user",
                    MessageRole::Assistant => "assistant",
                    MessageRole::Tool => "tool",
                },
                "content": m.content,
            });
            if let Some(ref name) = m.name {
                obj["name"] = Value::String(name.clone());
            }
            if let Some(ref tool_call_id) = m.tool_call_id {
                obj["tool_call_id"] = Value::String(tool_call_id.clone());
            }
            if let Some(ref tool_calls) = m.tool_calls {
                obj["tool_calls"] = serde_json::json!(tool_calls
                    .iter()
                    .map(|tc| serde_json::json!({
                        "id": tc.id,
                        "type": "function",
                        "function": {
                            "name": tc.name,
                            "arguments": tc.arguments,
                        }
                    }))
                    .collect::<Vec<_>>());
            }
            obj
        })
        .collect()
}

/// Convert tool definitions to OpenAI API format.
pub fn tools_to_openai(tools: &[anandclaw_core::traits::provider::ToolDefinition]) -> Vec<Value> {
    tools
        .iter()
        .map(|t| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.parameters,
                }
            })
        })
        .collect()
}

/// Parse an OpenAI-compatible response into our type.
pub fn parse_openai_response(body: &Value) -> anyhow::Result<CompletionResponse> {
    let choice = body
        .get("choices")
        .and_then(|c| c.get(0))
        .context("No choices in response")?;

    let message_val = choice.get("message").context("No message in choice")?;

    let role = match message_val.get("role").and_then(|r| r.as_str()) {
        Some("assistant") => MessageRole::Assistant,
        Some("system") => MessageRole::System,
        _ => MessageRole::Assistant,
    };

    let content = message_val
        .get("content")
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string();

    let tool_calls = message_val
        .get("tool_calls")
        .and_then(|tc| tc.as_array())
        .map(|tcs| {
            tcs.iter()
                .filter_map(|tc| {
                    let id = tc.get("id")?.as_str()?.to_string();
                    let func = tc.get("function")?;
                    let name = func.get("name")?.as_str()?.to_string();
                    let arguments = func.get("arguments")?.as_str()?.to_string();
                    Some(ToolCall {
                        id,
                        name,
                        arguments,
                    })
                })
                .collect::<Vec<_>>()
        })
        .filter(|tcs| !tcs.is_empty());

    let usage = body.get("usage").and_then(|u| {
        Some(Usage {
            prompt_tokens: u.get("prompt_tokens")?.as_u64()? as u32,
            completion_tokens: u.get("completion_tokens")?.as_u64()? as u32,
            total_tokens: u.get("total_tokens")?.as_u64()? as u32,
        })
    });

    let model = body
        .get("model")
        .and_then(|m| m.as_str())
        .unwrap_or("unknown")
        .to_string();

    Ok(CompletionResponse {
        message: Message {
            role,
            content,
            name: None,
            tool_calls,
            tool_call_id: None,
        },
        usage,
        model,
    })
}

/// Build an OpenAI-compatible request body.
pub fn build_openai_request(request: &CompletionRequest) -> Value {
    let mut body = serde_json::json!({
        "model": request.model,
        "messages": messages_to_openai(&request.messages),
        "stream": request.stream,
    });

    if !request.tools.is_empty() {
        body["tools"] = serde_json::json!(tools_to_openai(&request.tools));
    }

    if let Some(temp) = request.temperature {
        body["temperature"] = serde_json::json!(temp);
    }

    if let Some(max_tokens) = request.max_tokens {
        body["max_tokens"] = serde_json::json!(max_tokens);
    }

    body
}

/// Parse SSE stream into StreamChunk items.
pub fn parse_sse_stream(
    response: reqwest::Response,
) -> Pin<Box<dyn Stream<Item = StreamChunk> + Send>> {
    let stream = async_stream::stream! {
        let mut bytes_stream = response.bytes_stream();
        let mut buffer = String::new();

        while let Some(chunk) = bytes_stream.next().await {
            match chunk {
                Ok(bytes) => {
                    buffer.push_str(&String::from_utf8_lossy(&bytes));
                    // Process complete SSE events
                    while let Some(pos) = buffer.find("\n\n") {
                        let event = buffer[..pos].to_string();
                        buffer = buffer[pos + 2..].to_string();

                        for line in event.lines() {
                            if let Some(data) = line.strip_prefix("data: ") {
                                if data == "[DONE]" {
                                    yield StreamChunk::Done;
                                    return;
                                }
                                if let Ok(json) = serde_json::from_str::<Value>(data) {
                                    if let Some(delta) = json
                                        .get("choices")
                                        .and_then(|c| c.get(0))
                                        .and_then(|c| c.get("delta"))
                                    {
                                        if let Some(content) = delta.get("content").and_then(|c| c.as_str()) {
                                            if !content.is_empty() {
                                                yield StreamChunk::Text(content.to_string());
                                            }
                                        }
                                        if let Some(tool_calls) = delta.get("tool_calls").and_then(|tc| tc.as_array()) {
                                            for tc in tool_calls {
                                                let id = tc.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string();
                                                let name = tc.get("function").and_then(|f| f.get("name")).and_then(|n| n.as_str()).map(String::from);
                                                let args = tc.get("function").and_then(|f| f.get("arguments")).and_then(|a| a.as_str()).unwrap_or("").to_string();
                                                yield StreamChunk::ToolCallDelta { id, name, arguments_delta: args };
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    yield StreamChunk::Error(e.to_string());
                    return;
                }
            }
        }
        yield StreamChunk::Done;
    };

    Box::pin(stream)
}
