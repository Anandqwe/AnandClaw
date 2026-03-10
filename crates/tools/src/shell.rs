use anandclaw_core::traits::tool::{Tool, ToolResult};
use async_trait::async_trait;
use serde_json::json;

/// Shell command execution tool.
pub struct ShellTool {
    timeout_secs: u64,
    denied_commands: Vec<String>,
}

impl ShellTool {
    pub fn new(timeout_secs: u64, denied_commands: Vec<String>) -> Self {
        Self {
            timeout_secs,
            denied_commands,
        }
    }
}

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str {
        "shell"
    }

    fn description(&self) -> &str {
        "Execute a shell command and return stdout/stderr. Use for running programs, scripts, git commands, etc."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "The shell command to execute"
                },
                "working_dir": {
                    "type": "string",
                    "description": "Optional working directory for the command"
                }
            },
            "required": ["command"]
        })
    }

    async fn execute(&self, arguments: serde_json::Value) -> anyhow::Result<ToolResult> {
        let command = arguments
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'command' argument"))?;

        // Check denied commands
        for denied in &self.denied_commands {
            if command.contains(denied) {
                return Ok(ToolResult {
                    success: false,
                    output: format!("Command denied: contains blocked pattern '{}'", denied),
                    data: None,
                });
            }
        }

        let working_dir = arguments.get("working_dir").and_then(|v| v.as_str());

        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c").arg(command);

        if let Some(dir) = working_dir {
            cmd.current_dir(dir);
        }

        let output = tokio::time::timeout(
            std::time::Duration::from_secs(self.timeout_secs),
            cmd.output(),
        )
        .await;

        match output {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);

                let mut result = String::new();
                if !stdout.is_empty() {
                    result.push_str(&stdout);
                }
                if !stderr.is_empty() {
                    if !result.is_empty() {
                        result.push_str("\n--- stderr ---\n");
                    }
                    result.push_str(&stderr);
                }

                Ok(ToolResult {
                    success: output.status.success(),
                    output: if result.is_empty() {
                        "(no output)".to_string()
                    } else {
                        result
                    },
                    data: Some(json!({
                        "exit_code": output.status.code(),
                    })),
                })
            }
            Ok(Err(e)) => Ok(ToolResult {
                success: false,
                output: format!("Failed to execute command: {}", e),
                data: None,
            }),
            Err(_) => Ok(ToolResult {
                success: false,
                output: format!("Command timed out after {} seconds", self.timeout_secs),
                data: None,
            }),
        }
    }
}
