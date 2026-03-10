use crate::traits::provider::{CompletionResponse, Message, MessageRole, ToolCall};
use crate::traits::tool::{Tool, ToolResult};

/// Strategy for how tool calls are communicated between the agent and the model.
///
/// Inspired by ZeroClaw's `ToolDispatcher` trait:
/// - **NativeDispatcher**: Uses the provider's native tool calling API (OpenAI, Anthropic, etc.)
/// - **XmlDispatcher**: Embeds tool schemas in the system prompt and parses XML tool calls
///   from the model's text response. Used for providers without native tool support.
///
/// The agent selects the dispatcher automatically based on `provider.capabilities().native_tool_calling`.
pub trait ToolDispatcher: Send + Sync {
    /// Extract tool calls from a completion response.
    /// Returns the text content and any parsed tool calls.
    fn parse_response(&self, response: &CompletionResponse) -> (String, Vec<ToolCall>);

    /// Format tool execution results into messages for the conversation.
    fn format_results(&self, results: &[(ToolCall, ToolResult)]) -> Vec<Message>;

    /// Generate system prompt instructions describing available tools.
    /// For native dispatchers, this returns None (tools are sent via API).
    /// For XML dispatchers, this returns the tool calling protocol instructions.
    fn tool_prompt_instructions(&self, tools: &[Box<dyn Tool>]) -> Option<String>;

    /// Whether tool definitions should be sent via the API's tools parameter.
    fn should_send_tool_specs(&self) -> bool;
}

/// Native API tool calling dispatcher — uses the provider's structured tool calling.
pub struct NativeDispatcher;

impl ToolDispatcher for NativeDispatcher {
    fn parse_response(&self, response: &CompletionResponse) -> (String, Vec<ToolCall>) {
        let text = response.message.content.clone();
        let tool_calls = response
            .message
            .tool_calls
            .clone()
            .unwrap_or_default();
        (text, tool_calls)
    }

    fn format_results(&self, results: &[(ToolCall, ToolResult)]) -> Vec<Message> {
        results
            .iter()
            .map(|(tc, result)| Message {
                role: MessageRole::Tool,
                content: result.output.clone(),
                name: Some(tc.name.clone()),
                tool_calls: None,
                tool_call_id: Some(tc.id.clone()),
            })
            .collect()
    }

    fn tool_prompt_instructions(&self, _tools: &[Box<dyn Tool>]) -> Option<String> {
        None
    }

    fn should_send_tool_specs(&self) -> bool {
        true
    }
}

/// XML/prompt-guided tool calling dispatcher — for providers without native tool support.
///
/// Embeds tool schemas in the system prompt using an XML protocol:
/// ```text
/// <tool_call>{"name": "shell", "arguments": {"command": "ls"}}</tool_call>
/// ```
///
/// Inspired by ZeroClaw's robust XML tool call parser that handles many format variants.
pub struct XmlDispatcher;

impl ToolDispatcher for XmlDispatcher {
    fn parse_response(&self, response: &CompletionResponse) -> (String, Vec<ToolCall>) {
        let text = &response.message.content;
        let mut tool_calls = Vec::new();
        let mut clean_text = text.clone();

        // Parse <tool_call>...</tool_call> blocks (case-insensitive, multiple variants)
        for (start_tag, end_tag) in &[
            ("<tool_call>", "</tool_call>"),
            ("<toolcall>", "</toolcall>"),
            ("<tool-call>", "</tool-call>"),
        ] {
            let lower = clean_text.to_lowercase();
            let search_from = 0;

            while let Some(start) = lower[search_from..].find(start_tag) {
                let abs_start = search_from + start;
                let content_start = abs_start + start_tag.len();

                if let Some(end) = lower[content_start..].find(end_tag) {
                    let content_end = content_start + end;
                    let json_str = &clean_text[content_start..content_end].trim();

                    if let Some(tc) = parse_tool_call_json(json_str, tool_calls.len()) {
                        tool_calls.push(tc);
                    }

                    // Remove the tool_call block from display text
                    let full_end = content_end + end_tag.len();
                    clean_text = format!(
                        "{}{}",
                        &clean_text[..abs_start],
                        &clean_text[full_end..]
                    );
                    // Don't advance search_from since text shifted
                } else {
                    // Unclosed tag — try to parse content to end of text
                    let json_str = &clean_text[content_start..].trim();
                    if let Some(tc) = parse_tool_call_json(json_str, tool_calls.len()) {
                        tool_calls.push(tc);
                    }
                    clean_text = clean_text[..abs_start].to_string();
                    break;
                }
            }
        }

        // Also parse ```tool fenced code blocks (xAI/Grok format)
        let re_fenced = regex_lite::Regex::new(r"```tool\s+(\w+)\s*\n([\s\S]*?)```").unwrap();
        for caps in re_fenced.captures_iter(text) {
            let name = caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
            let args = caps.get(2).map(|m| m.as_str().trim().to_string()).unwrap_or_default();

            // If args look like JSON, use them directly; otherwise wrap
            let arguments = if args.starts_with('{') {
                args
            } else {
                format!(r#"{{"input": "{}"}}"#, args.replace('\\', "\\\\").replace('"', "\\\""))
            };

            tool_calls.push(ToolCall {
                id: format!("xml_tc_{}", tool_calls.len()),
                name,
                arguments,
            });
        }

        (clean_text.trim().to_string(), tool_calls)
    }

    fn format_results(&self, results: &[(ToolCall, ToolResult)]) -> Vec<Message> {
        let mut content = String::new();
        for (tc, result) in results {
            content.push_str(&format!(
                "<tool_result name=\"{}\" success=\"{}\">\n{}\n</tool_result>\n",
                tc.name, result.success, result.output
            ));
        }

        vec![Message {
            role: MessageRole::User,
            content,
            name: None,
            tool_calls: None,
            tool_call_id: None,
        }]
    }

    fn tool_prompt_instructions(&self, tools: &[Box<dyn Tool>]) -> Option<String> {
        if tools.is_empty() {
            return None;
        }

        let mut instructions = String::from(
            "\n\n# Available Tools\n\n\
             You can call tools by wrapping a JSON object in <tool_call> tags.\n\
             Format: <tool_call>{\"name\": \"tool_name\", \"arguments\": {\"arg1\": \"value1\"}}</tool_call>\n\n\
             You may call multiple tools in a single response.\n\
             Wait for <tool_result> before continuing.\n\n\
             ## Tools:\n\n",
        );

        for tool in tools {
            instructions.push_str(&format!(
                "### {}\n{}\nParameters: {}\n\n",
                tool.name(),
                tool.description(),
                tool.parameters_schema()
            ));
        }

        Some(instructions)
    }

    fn should_send_tool_specs(&self) -> bool {
        false
    }
}

/// Parse a JSON string into a ToolCall, handling common formatting issues.
fn parse_tool_call_json(json_str: &str, index: usize) -> Option<ToolCall> {
    // Try direct parse
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
        let name = val.get("name")?.as_str()?.to_string();
        if name.trim().is_empty() {
            return None;
        }
        let arguments = val
            .get("arguments")
            .map(|a| {
                if a.is_string() {
                    a.as_str().unwrap().to_string()
                } else {
                    a.to_string()
                }
            })
            .unwrap_or_else(|| "{}".to_string());

        return Some(ToolCall {
            id: format!("xml_tc_{}", index),
            name,
            arguments,
        });
    }

    // Try to fix truncated JSON by closing braces
    let mut fixed = json_str.to_string();
    let open_braces = fixed.chars().filter(|c| *c == '{').count();
    let close_braces = fixed.chars().filter(|c| *c == '}').count();
    for _ in 0..(open_braces.saturating_sub(close_braces)) {
        fixed.push('}');
    }

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&fixed) {
        let name = val.get("name")?.as_str()?.to_string();
        if name.trim().is_empty() {
            return None;
        }
        let arguments = val
            .get("arguments")
            .map(|a| {
                if a.is_string() {
                    a.as_str().unwrap().to_string()
                } else {
                    a.to_string()
                }
            })
            .unwrap_or_else(|| "{}".to_string());

        return Some(ToolCall {
            id: format!("xml_tc_{}", index),
            name,
            arguments,
        });
    }

    None
}

/// Select the appropriate dispatcher based on provider capabilities.
pub fn select_dispatcher(native_tool_calling: bool) -> Box<dyn ToolDispatcher> {
    if native_tool_calling {
        Box::new(NativeDispatcher)
    } else {
        Box::new(XmlDispatcher)
    }
}
