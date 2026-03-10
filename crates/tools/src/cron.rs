use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use anandclaw_core::traits::tool::{Tool, ToolResult};

/// A scheduled task definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronTask {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Interval in seconds between runs.
    pub interval_secs: u64,
    /// Shell command to execute.
    pub command: String,
    /// Optional working directory.
    pub working_dir: Option<String>,
    /// Whether the task is enabled.
    pub enabled: bool,
    /// Last execution time.
    pub last_run: Option<DateTime<Utc>>,
    /// Next scheduled execution.
    pub next_run: Option<DateTime<Utc>>,
    /// Created at.
    pub created_at: DateTime<Utc>,
}

/// TOML-based task definitions stored at `~/.anandclaw/cron.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CronConfig {
    #[serde(default)]
    pub tasks: Vec<CronTask>,
}

/// In-process scheduler that manages cron tasks.
pub struct CronScheduler {
    config_path: PathBuf,
    tasks: Arc<RwLock<Vec<CronTask>>>,
    shutdown: Option<tokio::sync::watch::Sender<bool>>,
}

impl CronScheduler {
    /// Create a new scheduler, loading tasks from the config file.
    pub fn new(data_dir: &Path) -> anyhow::Result<Self> {
        let config_path = data_dir.join("cron.toml");
        let tasks = if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            let config: CronConfig = toml::from_str(&content)?;
            config.tasks
        } else {
            Vec::new()
        };

        info!(tasks = tasks.len(), "Cron scheduler loaded");

        Ok(Self {
            config_path,
            tasks: Arc::new(RwLock::new(tasks)),
            shutdown: None,
        })
    }

    /// Save tasks to disk.
    async fn save(&self) -> anyhow::Result<()> {
        let tasks = self.tasks.read().await.clone();
        let config = CronConfig { tasks };
        let content = toml::to_string_pretty(&config)?;

        if let Some(parent) = self.config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.config_path, content)?;
        Ok(())
    }

    /// Start the scheduler loop (runs tasks at their intervals).
    pub async fn start(&mut self) -> anyhow::Result<()> {
        let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        self.shutdown = Some(shutdown_tx);

        let tasks = self.tasks.clone();
        let config_path = self.config_path.clone();

        tokio::spawn(async move {
            let mut shutdown_rx = shutdown_rx;
            info!("Cron scheduler started");

            loop {
                // Check every 10 seconds
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => {}
                    _ = shutdown_rx.changed() => {
                        info!("Cron scheduler shutting down");
                        break;
                    }
                }

                let now = Utc::now();
                let mut tasks_guard = tasks.write().await;
                let mut any_changed = false;

                for task in tasks_guard.iter_mut() {
                    if !task.enabled {
                        continue;
                    }

                    let should_run = match task.next_run {
                        Some(next) => now >= next,
                        None => {
                            // First run — schedule it
                            task.next_run =
                                Some(now + chrono::Duration::seconds(task.interval_secs as i64));
                            any_changed = true;
                            false
                        }
                    };

                    if should_run {
                        debug!(task = %task.name, "Running cron task");

                        let mut cmd = tokio::process::Command::new("sh");
                        cmd.arg("-c").arg(&task.command);
                        if let Some(ref dir) = task.working_dir {
                            cmd.current_dir(dir);
                        }

                        match tokio::time::timeout(
                            std::time::Duration::from_secs(300),
                            cmd.output(),
                        )
                        .await
                        {
                            Ok(Ok(output)) => {
                                if output.status.success() {
                                    debug!(task = %task.name, "Cron task completed");
                                } else {
                                    let stderr = String::from_utf8_lossy(&output.stderr);
                                    warn!(task = %task.name, stderr = %stderr, "Cron task failed");
                                }
                            }
                            Ok(Err(e)) => {
                                error!(task = %task.name, error = %e, "Cron task exec error");
                            }
                            Err(_) => {
                                warn!(task = %task.name, "Cron task timed out (5m)");
                            }
                        }

                        task.last_run = Some(now);
                        task.next_run =
                            Some(now + chrono::Duration::seconds(task.interval_secs as i64));
                        any_changed = true;
                    }
                }

                // Persist updated timestamps
                if any_changed {
                    let config = CronConfig {
                        tasks: tasks_guard.clone(),
                    };
                    if let Ok(content) = toml::to_string_pretty(&config) {
                        let _ = std::fs::write(&config_path, content);
                    }
                }
            }
        });

        Ok(())
    }

    /// Stop the scheduler.
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(true);
        }
    }

    /// Add a task.
    pub async fn add_task(&self, task: CronTask) -> anyhow::Result<()> {
        self.tasks.write().await.push(task);
        self.save().await
    }

    /// Remove a task by ID.
    pub async fn remove_task(&self, id: &str) -> anyhow::Result<bool> {
        let mut tasks = self.tasks.write().await;
        let len_before = tasks.len();
        tasks.retain(|t| t.id != id);
        let removed = tasks.len() < len_before;
        drop(tasks);
        if removed {
            self.save().await?;
        }
        Ok(removed)
    }

    /// List all tasks.
    pub async fn list_tasks(&self) -> Vec<CronTask> {
        self.tasks.read().await.clone()
    }
}

/// Cron tool — allows the agent to manage scheduled tasks.
pub struct CronTool {
    scheduler: Arc<CronScheduler>,
}

impl CronTool {
    pub fn new(scheduler: Arc<CronScheduler>) -> Self {
        Self { scheduler }
    }
}

#[async_trait]
impl Tool for CronTool {
    fn name(&self) -> &str {
        "cron"
    }

    fn description(&self) -> &str {
        "Manage scheduled tasks. Actions: add (create a task), list (show all tasks), \
         remove (delete a task), enable/disable (toggle a task)."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["add", "list", "remove", "enable", "disable"],
                    "description": "The cron operation to perform"
                },
                "name": {
                    "type": "string",
                    "description": "Task name (for 'add')"
                },
                "description": {
                    "type": "string",
                    "description": "Task description (for 'add')"
                },
                "command": {
                    "type": "string",
                    "description": "Shell command to execute (for 'add')"
                },
                "interval_secs": {
                    "type": "integer",
                    "description": "Interval in seconds between runs (for 'add')"
                },
                "working_dir": {
                    "type": "string",
                    "description": "Working directory for the command (for 'add')"
                },
                "id": {
                    "type": "string",
                    "description": "Task ID (for 'remove', 'enable', 'disable')"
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
            "add" => {
                let name = arguments
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'name' for add"))?;

                let command = arguments
                    .get("command")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'command' for add"))?;

                let interval_secs = arguments
                    .get("interval_secs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(3600); // Default: 1 hour

                let description = arguments
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let working_dir = arguments
                    .get("working_dir")
                    .and_then(|v| v.as_str())
                    .map(String::from);

                let task = CronTask {
                    id: Uuid::new_v4().to_string(),
                    name: name.to_string(),
                    description,
                    interval_secs,
                    command: command.to_string(),
                    working_dir,
                    enabled: true,
                    last_run: None,
                    next_run: Some(Utc::now() + chrono::Duration::seconds(interval_secs as i64)),
                    created_at: Utc::now(),
                };

                let id = task.id.clone();
                self.scheduler.add_task(task).await?;

                Ok(ToolResult {
                    success: true,
                    output: format!("Task '{}' added with ID: {}", name, id),
                    data: Some(json!({ "id": id })),
                })
            }

            "list" => {
                let tasks = self.scheduler.list_tasks().await;
                if tasks.is_empty() {
                    return Ok(ToolResult {
                        success: true,
                        output: "No scheduled tasks.".to_string(),
                        data: Some(json!([])),
                    });
                }

                let output = tasks
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        format!(
                            "{}. [{}] {} (every {}s, {})\n   cmd: {}\n   last: {} | next: {}",
                            i + 1,
                            t.id,
                            t.name,
                            t.interval_secs,
                            if t.enabled { "enabled" } else { "disabled" },
                            t.command,
                            t.last_run
                                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                                .unwrap_or_else(|| "never".to_string()),
                            t.next_run
                                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                                .unwrap_or_else(|| "N/A".to_string()),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");

                Ok(ToolResult {
                    success: true,
                    output,
                    data: Some(serde_json::to_value(&tasks)?),
                })
            }

            "remove" => {
                let id = arguments
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'id' for remove"))?;

                let removed = self.scheduler.remove_task(id).await?;
                Ok(ToolResult {
                    success: removed,
                    output: if removed {
                        format!("Task {} removed.", id)
                    } else {
                        format!("No task found with ID: {}", id)
                    },
                    data: None,
                })
            }

            "enable" | "disable" => {
                let id = arguments
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'id'"))?;

                let enable = action == "enable";
                let mut tasks = self.scheduler.tasks.write().await;
                if let Some(task) = tasks.iter_mut().find(|t| t.id == id) {
                    task.enabled = enable;
                    drop(tasks);
                    self.scheduler.save().await?;
                    Ok(ToolResult {
                        success: true,
                        output: format!(
                            "Task {} {}.",
                            id,
                            if enable { "enabled" } else { "disabled" }
                        ),
                        data: None,
                    })
                } else {
                    Ok(ToolResult {
                        success: false,
                        output: format!("No task found with ID: {}", id),
                        data: None,
                    })
                }
            }

            _ => Ok(ToolResult {
                success: false,
                output: format!(
                    "Unknown cron action: '{}'. Supported: add, list, remove, enable, disable.",
                    action
                ),
                data: None,
            }),
        }
    }
}
