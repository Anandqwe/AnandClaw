use anandclaw_core::traits::tool::{Tool, ToolResult};
use async_trait::async_trait;
use serde_json::json;
use std::path::PathBuf;

/// File read/write/edit tool.
pub struct FileTool {
    denied_paths: Vec<PathBuf>,
}

impl FileTool {
    pub fn new(denied_paths: Vec<PathBuf>) -> Self {
        Self { denied_paths }
    }

    fn is_path_allowed(&self, path: &str) -> bool {
        let path = PathBuf::from(path);
        for denied in &self.denied_paths {
            if path.starts_with(denied) {
                return false;
            }
        }
        true
    }
}

#[async_trait]
impl Tool for FileTool {
    fn name(&self) -> &str {
        "file"
    }

    fn description(&self) -> &str {
        "Read, write, or list files. Operations: read, write, list, exists."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "operation": {
                    "type": "string",
                    "enum": ["read", "write", "list", "exists"],
                    "description": "The file operation to perform"
                },
                "path": {
                    "type": "string",
                    "description": "The file or directory path"
                },
                "content": {
                    "type": "string",
                    "description": "Content to write (for write operation)"
                }
            },
            "required": ["operation", "path"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let operation = arguments
            .get("operation")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'operation' argument"))?;

        let path = arguments
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' argument"))?;

        if !self.is_path_allowed(path) {
            return Ok(ToolResult {
                success: false,
                output: format!("Access denied: path '{}' is not allowed", path),
                data: None,
            });
        }

        match operation {
            "read" => match tokio::fs::read_to_string(path).await {
                Ok(content) => Ok(ToolResult {
                    success: true,
                    output: content,
                    data: None,
                }),
                Err(e) => Ok(ToolResult {
                    success: false,
                    output: format!("Failed to read file: {}", e),
                    data: None,
                }),
            },
            "write" => {
                let content = arguments
                    .get("content")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'content' for write operation"))?;

                // Ensure parent directory exists
                let file_path = PathBuf::from(path);
                if let Some(parent) = file_path.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }

                match tokio::fs::write(path, content).await {
                    Ok(()) => Ok(ToolResult {
                        success: true,
                        output: format!("File written: {}", path),
                        data: None,
                    }),
                    Err(e) => Ok(ToolResult {
                        success: false,
                        output: format!("Failed to write file: {}", e),
                        data: None,
                    }),
                }
            }
            "list" => match tokio::fs::read_dir(path).await {
                Ok(mut entries) => {
                    let mut files = Vec::new();
                    while let Ok(Some(entry)) = entries.next_entry().await {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let is_dir = entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
                        files.push(if is_dir { format!("{}/", name) } else { name });
                    }
                    files.sort();
                    Ok(ToolResult {
                        success: true,
                        output: files.join("\n"),
                        data: None,
                    })
                }
                Err(e) => Ok(ToolResult {
                    success: false,
                    output: format!("Failed to list directory: {}", e),
                    data: None,
                }),
            },
            "exists" => {
                let exists = tokio::fs::try_exists(path).await.unwrap_or(false);
                Ok(ToolResult {
                    success: true,
                    output: exists.to_string(),
                    data: None,
                })
            }
            _ => Ok(ToolResult {
                success: false,
                output: format!("Unknown operation: {}", operation),
                data: None,
            }),
        }
    }
}
