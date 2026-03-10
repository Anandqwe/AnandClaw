use async_trait::async_trait;
use serde_json::json;
use tracing::debug;

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// Git operations tool — status, diff, commit, log, branch.
pub struct GitTool {
    timeout_secs: u64,
}

impl GitTool {
    pub fn new(timeout_secs: u64) -> Self {
        Self { timeout_secs }
    }

    async fn run_git(&self, args: &[&str], working_dir: Option<&str>) -> ToolResult {
        let mut cmd = tokio::process::Command::new("git");
        cmd.args(args);

        if let Some(dir) = working_dir {
            cmd.current_dir(dir);
        }

        debug!(args = ?args, "Running git command");

        match tokio::time::timeout(
            std::time::Duration::from_secs(self.timeout_secs),
            cmd.output(),
        )
        .await
        {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).to_string();

                let mut result = stdout;
                if !stderr.is_empty() {
                    if !result.is_empty() {
                        result.push_str("\n--- stderr ---\n");
                    }
                    result.push_str(&stderr);
                }

                ToolResult {
                    success: output.status.success(),
                    output: if result.is_empty() {
                        "(no output)".to_string()
                    } else {
                        result
                    },
                    data: Some(json!({ "exit_code": output.status.code() })),
                }
            }
            Ok(Err(e)) => ToolResult {
                success: false,
                output: format!("Failed to run git: {}", e),
                data: None,
            },
            Err(_) => ToolResult {
                success: false,
                output: format!("Git command timed out after {} seconds", self.timeout_secs),
                data: None,
            },
        }
    }
}

#[async_trait]
impl Tool for GitTool {
    fn name(&self) -> &str {
        "git"
    }

    fn description(&self) -> &str {
        "Run git operations: status, diff, log, commit, branch, add, checkout, stash. \
         Use for version control tasks."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["status", "diff", "log", "commit", "add", "branch", "checkout", "stash", "show", "blame"],
                    "description": "The git operation to perform"
                },
                "args": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Additional arguments for the git command"
                },
                "working_dir": {
                    "type": "string",
                    "description": "Working directory (defaults to current directory)"
                },
                "message": {
                    "type": "string",
                    "description": "Commit message (for 'commit' action)"
                },
                "files": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Files to operate on (for 'add', 'diff', 'blame')"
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

        let working_dir = arguments.get("working_dir").and_then(|v| v.as_str());

        let extra_args: Vec<String> = arguments
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        let files: Vec<String> = arguments
            .get("files")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        let result = match action {
            "status" => {
                let mut args = vec!["status", "--porcelain=v2", "--branch"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                self.run_git(&args, working_dir).await
            }

            "diff" => {
                let mut args = vec!["diff"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                if !files.is_empty() {
                    args.push("--");
                    let file_refs: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
                    args.extend(file_refs);
                }
                self.run_git(&args, working_dir).await
            }

            "log" => {
                let mut args = vec!["log", "--oneline", "-20"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                self.run_git(&args, working_dir).await
            }

            "commit" => {
                let message = arguments
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("(no message)");

                // Sanitize commit message — prevent injection via -m flag
                let clean_message = message.replace('\0', "");

                let args = vec!["commit", "-m", &clean_message];
                self.run_git(&args, working_dir).await
            }

            "add" => {
                let mut args = vec!["add"];
                if files.is_empty() {
                    args.push(".");
                } else {
                    let file_refs: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
                    args.extend(file_refs);
                }
                self.run_git(&args, working_dir).await
            }

            "branch" => {
                let mut args = vec!["branch"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                self.run_git(&args, working_dir).await
            }

            "checkout" => {
                let mut args = vec!["checkout"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                self.run_git(&args, working_dir).await
            }

            "stash" => {
                let mut args = vec!["stash"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                self.run_git(&args, working_dir).await
            }

            "show" => {
                let mut args = vec!["show", "--stat"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                self.run_git(&args, working_dir).await
            }

            "blame" => {
                let mut args = vec!["blame"];
                let extra_refs: Vec<&str> = extra_args.iter().map(|s| s.as_str()).collect();
                args.extend(extra_refs);
                if !files.is_empty() {
                    let file_refs: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
                    args.extend(file_refs);
                }
                self.run_git(&args, working_dir).await
            }

            _ => ToolResult {
                success: false,
                output: format!(
                    "Unknown git action: '{}'. Supported: status, diff, log, commit, add, branch, checkout, stash, show, blame.",
                    action
                ),
                data: None,
            },
        };

        Ok(result)
    }
}
