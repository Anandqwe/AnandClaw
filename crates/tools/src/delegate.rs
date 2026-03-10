use async_trait::async_trait;
use serde_json::json;
use tracing::debug;

use anandclaw_core::session::SessionRegistry;
use anandclaw_core::traits::tool::{Tool, ToolResult};

/// Delegate tool — allows multi-agent session management.
///
/// Provides: sessions_list, sessions_send, sessions_history, delegate.
pub struct DelegateTool {
    sessions: SessionRegistry,
}

impl DelegateTool {
    pub fn new(sessions: SessionRegistry) -> Self {
        Self { sessions }
    }
}

#[async_trait]
impl Tool for DelegateTool {
    fn name(&self) -> &str {
        "delegate"
    }

    fn description(&self) -> &str {
        "Multi-agent session management. Actions: sessions_list (list active sessions), \
         sessions_history (get session message history), sessions_create (create a new session), \
         sessions_remove (remove a session)."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["sessions_list", "sessions_history", "sessions_create", "sessions_remove"],
                    "description": "The delegation operation to perform"
                },
                "session_id": {
                    "type": "string",
                    "description": "Session ID (for sessions_history, sessions_remove)"
                },
                "channel": {
                    "type": "string",
                    "description": "Channel name (for sessions_create)"
                },
                "sender": {
                    "type": "string",
                    "description": "Sender identifier (for sessions_create)"
                }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let action = arguments
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'action'"))?;

        match action {
            "sessions_list" => {
                let ids = self.sessions.list().await;
                if ids.is_empty() {
                    return Ok(ToolResult {
                        success: true,
                        output: "No active sessions.".to_string(),
                        data: Some(json!([])),
                    });
                }

                let mut entries = Vec::new();
                for id in &ids {
                    if let Some(session) = self.sessions.get(id).await {
                        entries.push(json!({
                            "id": session.id,
                            "channel": session.channel,
                            "sender": session.sender,
                            "messages": session.messages.len(),
                            "model": session.model,
                            "created_at": session.created_at.to_rfc3339(),
                            "updated_at": session.updated_at.to_rfc3339(),
                        }));
                    }
                }

                let output = entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        format!(
                            "{}. [{}] {}:{} ({} msgs)",
                            i + 1,
                            &e["id"].as_str().unwrap_or("?")[..8],
                            e["channel"].as_str().unwrap_or("?"),
                            e["sender"].as_str().unwrap_or("?"),
                            e["messages"],
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                Ok(ToolResult {
                    success: true,
                    output,
                    data: Some(json!(entries)),
                })
            }

            "sessions_history" => {
                let session_id = arguments
                    .get("session_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'session_id'"))?;

                match self.sessions.get(session_id).await {
                    Some(session) => {
                        let msgs: Vec<String> = session
                            .messages
                            .iter()
                            .map(|m| {
                                format!("[{:?}] {}", m.role, &m.content[..m.content.len().min(200)])
                            })
                            .collect();

                        Ok(ToolResult {
                            success: true,
                            output: if msgs.is_empty() {
                                "No messages in session.".to_string()
                            } else {
                                msgs.join("\n")
                            },
                            data: Some(serde_json::to_value(&session.messages)?),
                        })
                    }
                    None => Ok(ToolResult {
                        success: false,
                        output: format!("Session not found: {}", session_id),
                        data: None,
                    }),
                }
            }

            "sessions_create" => {
                let channel = arguments
                    .get("channel")
                    .and_then(|v| v.as_str())
                    .unwrap_or("delegate");
                let sender = arguments
                    .get("sender")
                    .and_then(|v| v.as_str())
                    .unwrap_or("agent");

                let id = self.sessions.create(channel, sender).await;
                debug!(session_id = %id, "Delegated session created");

                Ok(ToolResult {
                    success: true,
                    output: format!("Session created: {}", &id[..8]),
                    data: Some(json!({ "session_id": id })),
                })
            }

            "sessions_remove" => {
                let session_id = arguments
                    .get("session_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'session_id'"))?;

                match self.sessions.remove(session_id).await {
                    Some(_) => Ok(ToolResult {
                        success: true,
                        output: format!("Session {} removed.", &session_id[..session_id.len().min(8)]),
                        data: None,
                    }),
                    None => Ok(ToolResult {
                        success: false,
                        output: format!("Session not found: {}", session_id),
                        data: None,
                    }),
                }
            }

            _ => Ok(ToolResult {
                success: false,
                output: format!(
                    "Unknown delegate action: '{}'. Supported: sessions_list, sessions_history, sessions_create, sessions_remove.",
                    action
                ),
                data: None,
            }),
        }
    }
}
