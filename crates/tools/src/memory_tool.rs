use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;

use anandclaw_core::traits::memory::MemoryBackend;
use anandclaw_core::traits::tool::{Tool, ToolResult};

/// Memory tool: allows the agent to save, recall, search, and forget memories.
pub struct MemoryTool {
    backend: Arc<dyn MemoryBackend>,
}

impl MemoryTool {
    pub fn new(backend: Arc<dyn MemoryBackend>) -> Self {
        Self { backend }
    }
}

#[async_trait]
impl Tool for MemoryTool {
    fn name(&self) -> &str {
        "memory"
    }

    fn description(&self) -> &str {
        "Save, recall, search, or forget memories. Use this to remember important facts, \
         user preferences, conversation context, and anything worth retaining across sessions."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["save", "recall", "search", "forget", "recent"],
                    "description": "The memory operation to perform"
                },
                "content": {
                    "type": "string",
                    "description": "Content to save (for 'save' action)"
                },
                "id": {
                    "type": "string",
                    "description": "Memory ID (for 'recall' or 'forget' actions)"
                },
                "query": {
                    "type": "string",
                    "description": "Search query (for 'search' action)"
                },
                "tags": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Tags for categorizing the memory (for 'save' action)"
                },
                "source": {
                    "type": "string",
                    "description": "Source context for the memory (for 'save' action)"
                },
                "limit": {
                    "type": "integer",
                    "description": "Max results to return (for 'search' and 'recent', default: 5)"
                }
            },
            "required": ["action"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let action = arguments
            .get("action")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'action' argument"))?;

        match action {
            "save" => {
                let content = arguments
                    .get("content")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'content' for save"))?;

                let tags: Vec<&str> = arguments
                    .get("tags")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
                    .unwrap_or_default();

                let source = arguments
                    .get("source")
                    .and_then(|v| v.as_str())
                    .unwrap_or("agent");

                let id = self.backend.store(content, &tags, source).await?;
                Ok(ToolResult {
                    success: true,
                    output: format!("Memory saved with ID: {}", id),
                    data: Some(json!({ "id": id })),
                })
            }

            "recall" => {
                let id = arguments
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'id' for recall"))?;

                match self.backend.recall(id).await? {
                    Some(entry) => Ok(ToolResult {
                        success: true,
                        output: format!(
                            "[{}] (tags: {}, source: {})\n{}",
                            entry.id,
                            entry.tags.join(", "),
                            entry.source,
                            entry.content
                        ),
                        data: Some(serde_json::to_value(&entry)?),
                    }),
                    None => Ok(ToolResult {
                        success: false,
                        output: format!("No memory found with ID: {}", id),
                        data: None,
                    }),
                }
            }

            "search" => {
                let query = arguments
                    .get("query")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'query' for search"))?;

                let limit = arguments.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as usize;

                let results = self.backend.search(query, limit).await?;
                if results.is_empty() {
                    return Ok(ToolResult {
                        success: true,
                        output: "No matching memories found.".to_string(),
                        data: Some(json!([])),
                    });
                }

                let output = results
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        format!(
                            "{}. [{}] (score: {:.2}, tags: {})\n   {}",
                            i + 1,
                            e.id,
                            e.score.unwrap_or(0.0),
                            e.tags.join(", "),
                            if e.content.len() > 200 {
                                format!("{}...", &e.content[..200])
                            } else {
                                e.content.clone()
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                Ok(ToolResult {
                    success: true,
                    output,
                    data: Some(serde_json::to_value(&results)?),
                })
            }

            "forget" => {
                let id = arguments
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'id' for forget"))?;

                let deleted = self.backend.delete(id).await?;
                Ok(ToolResult {
                    success: deleted,
                    output: if deleted {
                        format!("Memory {} deleted.", id)
                    } else {
                        format!("No memory found with ID: {}", id)
                    },
                    data: None,
                })
            }

            "recent" => {
                let limit = arguments.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as usize;

                let results = self.backend.recent(limit).await?;
                if results.is_empty() {
                    return Ok(ToolResult {
                        success: true,
                        output: "No memories stored yet.".to_string(),
                        data: Some(json!([])),
                    });
                }

                let output = results
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        format!(
                            "{}. [{}] (tags: {}, updated: {})\n   {}",
                            i + 1,
                            e.id,
                            e.tags.join(", "),
                            e.updated_at.format("%Y-%m-%d %H:%M"),
                            if e.content.len() > 200 {
                                format!("{}...", &e.content[..200])
                            } else {
                                e.content.clone()
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                Ok(ToolResult {
                    success: true,
                    output,
                    data: Some(serde_json::to_value(&results)?),
                })
            }

            _ => Ok(ToolResult {
                success: false,
                output: format!(
                    "Unknown memory action: '{}'. Use save, recall, search, forget, or recent.",
                    action
                ),
                data: None,
            }),
        }
    }
}
