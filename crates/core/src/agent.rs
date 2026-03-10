use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, error, warn};

use crate::config::AppConfig;
use crate::identity::Identity;
use crate::session::SessionRegistry;
use crate::traits::dispatcher::select_dispatcher;
use crate::traits::hooks::Hook;
use crate::traits::observer::{AgentEvent, Observer};
use crate::traits::provider::{CompletionRequest, Message, MessageRole, Provider, ToolCall};
use crate::traits::tool::{tool_to_definition, Tool, ToolResult};

/// The agent engine: orchestrates conversations between providers and tools.
///
/// Improvements inspired by OpenClaw and ZeroClaw:
/// - **ToolDispatcher** strategy (native vs XML tool calling) — auto-selected
/// - **Parallel tool execution** via `tokio::spawn` when safe
/// - **Hook pipeline** for before/after lifecycle interception
/// - **Provider capabilities** awareness
pub struct AgentEngine {
    provider: Arc<RwLock<Box<dyn Provider>>>,
    tools: Vec<Arc<dyn Tool>>,
    sessions: SessionRegistry,
    config: AppConfig,
    identity: Identity,
    observers: Vec<Arc<dyn Observer>>,
    hooks: Vec<Arc<dyn Hook>>,
    /// Whether to execute independent tool calls in parallel
    parallel_tools: bool,
}

impl AgentEngine {
    pub fn new(
        provider: Box<dyn Provider>,
        tools: Vec<Arc<dyn Tool>>,
        config: AppConfig,
        identity: Identity,
    ) -> Self {
        Self {
            provider: Arc::new(RwLock::new(provider)),
            tools,
            sessions: SessionRegistry::new(),
            config,
            identity,
            observers: Vec::new(),
            hooks: Vec::new(),
            parallel_tools: true,
        }
    }

    /// Create with a pre-existing session registry (for sharing with delegate tools).
    pub fn with_sessions(
        provider: Box<dyn Provider>,
        tools: Vec<Arc<dyn Tool>>,
        config: AppConfig,
        identity: Identity,
        sessions: SessionRegistry,
    ) -> Self {
        Self {
            provider: Arc::new(RwLock::new(provider)),
            tools,
            sessions,
            config,
            identity,
            observers: Vec::new(),
            hooks: Vec::new(),
            parallel_tools: true,
        }
    }

    pub fn add_observer(&mut self, observer: Arc<dyn Observer>) {
        self.observers.push(observer);
    }

    pub fn add_hook(&mut self, hook: Arc<dyn Hook>) {
        self.hooks.push(hook);
    }

    pub fn set_parallel_tools(&mut self, enabled: bool) {
        self.parallel_tools = enabled;
    }

    pub fn session_registry(&self) -> &SessionRegistry {
        &self.sessions
    }

    /// Process a user message and return the assistant response.
    /// Handles the full tool-calling loop with dispatcher selection,
    /// parallel tool execution, hooks, and error classification.
    pub async fn process_message(
        &self,
        session_id: &str,
        user_message: &str,
    ) -> anyhow::Result<String> {
        // Get or initialize session
        let mut session = self
            .sessions
            .get(session_id)
            .await
            .ok_or_else(|| anyhow::anyhow!("Session not found: {}", session_id))?;

        // Add user message
        session.add_message(Message {
            role: MessageRole::User,
            content: user_message.to_string(),
            name: None,
            tool_calls: None,
            tool_call_id: None,
        });

        // Build system prompt (with hook interception)
        let mut system_prompt = self
            .identity
            .build_system_prompt(self.config.agent.system_prompt_template.as_deref());

        for hook in &self.hooks {
            system_prompt = hook.before_prompt_build(&system_prompt).await;
        }

        // Select tool dispatcher based on provider capabilities
        let capabilities = {
            let provider = self.provider.read().await;
            provider.capabilities()
        };
        let dispatcher = select_dispatcher(capabilities.native_tool_calling);

        // Build tool definitions (conditionally, based on dispatcher)
        let tool_defs: Vec<_> = if dispatcher.should_send_tool_specs() {
            self.tools
                .iter()
                .map(|t| tool_to_definition(t.as_ref()))
                .collect()
        } else {
            Vec::new()
        };

        // If using XML dispatcher, append tool instructions to system prompt
        let boxed_tools: Vec<Box<dyn Tool>> = self
            .tools
            .iter()
            .map(|t| -> Box<dyn Tool> {
                // Create a thin wrapper to get Box<dyn Tool> from Arc<dyn Tool>
                Box::new(ArcToolWrapper(t.clone()))
            })
            .collect();

        if let Some(tool_instructions) = dispatcher.tool_prompt_instructions(&boxed_tools) {
            system_prompt.push_str(&tool_instructions);
        }

        let max_iterations = self.config.agent.max_tool_iterations;

        // Duplicate tool call detection (inspired by ZeroClaw)
        let mut seen_tool_signatures: std::collections::HashSet<String> = std::collections::HashSet::new();

        // Tool-calling loop
        for iteration in 0..max_iterations {
            debug!(iteration, "Agent loop iteration");

            // Build messages: system + session history
            let mut messages = vec![Message {
                role: MessageRole::System,
                content: system_prompt.clone(),
                name: None,
                tool_calls: None,
                tool_call_id: None,
            }];
            messages.extend(session.messages.clone());

            let request = CompletionRequest {
                model: session
                    .model
                    .clone()
                    .or_else(|| self.config.providers.default_model.clone())
                    .or_else(|| {
                        match self.config.providers.default.as_str() {
                            "copilot" => self
                                .config
                                .providers
                                .copilot
                                .as_ref()
                                .and_then(|c| c.default_model.clone()),
                            "codex" => self
                                .config
                                .providers
                                .codex
                                .as_ref()
                                .and_then(|c| c.default_model.clone()),
                            "opencode" => self
                                .config
                                .providers
                                .opencode
                                .as_ref()
                                .and_then(|c| c.default_model.clone()),
                            "custom" => self
                                .config
                                .providers
                                .custom
                                .as_ref()
                                .and_then(|c| c.default_model.clone()),
                            _ => None,
                        }
                    })
                    .unwrap_or_else(|| "claude-sonnet-4.6".to_string()),
                messages,
                tools: tool_defs.clone(),
                temperature: None,
                max_tokens: None,
                stream: false,
            };

            // Hook: before_llm_call (can short-circuit)
            for hook in &self.hooks {
                if let Some(response) = hook.before_llm_call(&request).await {
                    // Short-circuit: hook provided a response
                    session.add_message(response.message.clone());
                    self.sessions.update(session).await;
                    return Ok(response.message.content);
                }
            }

            // Call provider
            let response = {
                let provider = self.provider.read().await;
                provider.complete(&request).await?
            };

            // Hook: after_llm_call
            let mut response = response;
            for hook in &self.hooks {
                response = hook.after_llm_call(&request, &response).await;
            }

            // Use dispatcher to parse tool calls (handles both native and XML)
            let (text_content, tool_calls) = dispatcher.parse_response(&response);

            // Check for tool calls
            if !tool_calls.is_empty() {
                // Add assistant message
                session.add_message(Message {
                    role: MessageRole::Assistant,
                    content: text_content,
                    name: None,
                    tool_calls: Some(tool_calls.clone()),
                    tool_call_id: None,
                });

                // Deduplicate tool calls (inspired by ZeroClaw)
                let unique_calls: Vec<ToolCall> = tool_calls
                    .into_iter()
                    .filter(|tc| {
                        let sig = tool_call_signature(tc);
                        seen_tool_signatures.insert(sig)
                    })
                    .collect();

                if unique_calls.is_empty() {
                    warn!("All tool calls were duplicates, breaking loop");
                    self.sessions.update(session).await;
                    return Ok("I seem to be repeating myself. Let me stop here.".to_string());
                }

                // Execute tools (parallel or sequential)
                let results = if self.parallel_tools && unique_calls.len() > 1 {
                    self.execute_tools_parallel(&unique_calls).await
                } else {
                    self.execute_tools_sequential(&unique_calls).await
                };

                // Format and add tool results via dispatcher
                let result_messages = dispatcher.format_results(&results);
                for msg in result_messages {
                    session.add_message(msg);
                }

                self.sessions.update(session.clone()).await;
                continue;
            }

            // No tool calls — final response
            session.add_message(response.message.clone());
            self.sessions.update(session).await;

            self.emit_event(AgentEvent::ResponseGenerated {
                model: response.model,
                tokens_used: response.usage.map(|u| u.total_tokens),
            })
            .await;

            // Hook: on_response
            for hook in &self.hooks {
                hook.on_response(&response.message.content).await;
            }

            return Ok(response.message.content);
        }

        // Exceeded max iterations
        warn!(
            max_iterations,
            "Agent exceeded maximum tool call iterations"
        );
        anyhow::bail!(
            "Agent exceeded maximum tool call iterations ({})",
            max_iterations
        );
    }

    /// Execute tool calls sequentially.
    async fn execute_tools_sequential(
        &self,
        tool_calls: &[ToolCall],
    ) -> Vec<(ToolCall, ToolResult)> {
        let mut results = Vec::with_capacity(tool_calls.len());

        for tool_call in tool_calls {
            self.emit_event(AgentEvent::ToolCallStarted {
                tool: tool_call.name.clone(),
                arguments: tool_call.arguments.clone(),
            })
            .await;

            let result = self.execute_tool_with_hooks(tool_call).await;

            self.emit_event(AgentEvent::ToolCallCompleted {
                tool: tool_call.name.clone(),
                success: result.success,
            })
            .await;

            results.push((tool_call.clone(), result));
        }

        results
    }

    /// Execute tool calls in parallel using tokio::spawn.
    /// Inspired by ZeroClaw's parallel tool execution with ordered result collection.
    async fn execute_tools_parallel(
        &self,
        tool_calls: &[ToolCall],
    ) -> Vec<(ToolCall, ToolResult)> {
        let mut handles = Vec::with_capacity(tool_calls.len());

        for tool_call in tool_calls {
            self.emit_event(AgentEvent::ToolCallStarted {
                tool: tool_call.name.clone(),
                arguments: tool_call.arguments.clone(),
            })
            .await;

            let tc = tool_call.clone();
            let tools = self.tools.clone();

            let handle = tokio::spawn(async move {
                let result = execute_tool_raw(&tools, &tc).await;
                (tc, result)
            });

            handles.push(handle);
        }

        let mut results = Vec::with_capacity(handles.len());
        for handle in handles {
            match handle.await {
                Ok((tc, result)) => {
                    self.emit_event(AgentEvent::ToolCallCompleted {
                        tool: tc.name.clone(),
                        success: result.success,
                    })
                    .await;
                    results.push((tc, result));
                }
                Err(e) => {
                    error!("Tool execution task panicked: {}", e);
                }
            }
        }

        results
    }

    /// Execute a single tool call with hook interception.
    async fn execute_tool_with_hooks(&self, tool_call: &ToolCall) -> ToolResult {
        // Hook: before_tool_call
        for hook in &self.hooks {
            if let Some(result) = hook.before_tool_call(tool_call).await {
                return result;
            }
        }

        let mut result = execute_tool_raw(&self.tools, tool_call).await;

        // Hook: after_tool_call
        for hook in &self.hooks {
            result = hook.after_tool_call(tool_call, &result).await;
        }

        result
    }

    async fn emit_event(&self, event: AgentEvent) {
        for observer in &self.observers {
            observer.on_event(&event).await;
        }
    }
}

/// Execute a tool call against a tool registry (standalone, safe for use in tokio::spawn).
async fn execute_tool_raw(tools: &[Arc<dyn Tool>], tool_call: &ToolCall) -> ToolResult {
    let tool = tools.iter().find(|t| t.name() == tool_call.name);

    match tool {
        Some(tool) => match serde_json::from_str(&tool_call.arguments) {
            Ok(args) => match tool.execute(args).await {
                Ok(result) => result,
                Err(e) => {
                    error!(tool = tool_call.name, error = %e, "Tool execution failed");
                    ToolResult {
                        success: false,
                        output: format!("Tool execution error: {}", e),
                        data: None,
                    }
                }
            },
            Err(e) => {
                error!(tool = tool_call.name, error = %e, "Failed to parse tool arguments");
                ToolResult {
                    success: false,
                    output: format!("Invalid tool arguments: {}", e),
                    data: None,
                }
            }
        },
        None => {
            warn!(tool = tool_call.name, "Tool not found");
            ToolResult {
                success: false,
                output: format!("Tool '{}' not found", tool_call.name),
                data: None,
            }
        }
    }
}

/// Generate a signature for a tool call to detect duplicates.
/// Inspired by ZeroClaw's `tool_call_signature()`.
fn tool_call_signature(tc: &ToolCall) -> String {
    format!("{}:{}", tc.name, tc.arguments)
}

/// Wrapper to get Box<dyn Tool> from Arc<dyn Tool> for the dispatcher interface.
struct ArcToolWrapper(Arc<dyn Tool>);

#[async_trait::async_trait]
impl Tool for ArcToolWrapper {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn description(&self) -> &str {
        self.0.description()
    }

    fn parameters_schema(&self) -> serde_json::Value {
        self.0.parameters_schema()
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        self.0.execute(arguments).await
    }
}
