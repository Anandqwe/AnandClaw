use std::sync::Arc;

use anandclaw_core::config::AppConfig;
use anandclaw_tools::{CronScheduler, CronTool};

/// Add a cron task.
pub async fn add(
    config: &AppConfig,
    name: &str,
    command: &str,
    interval: u64,
) -> anyhow::Result<()> {
    let scheduler = Arc::new(CronScheduler::new(&config.data_dir())?);
    let tool = CronTool::new(scheduler);

    let args = serde_json::json!({
        "action": "add",
        "name": name,
        "command": command,
        "interval_secs": interval,
    });

    let result = anandclaw_core::traits::tool::Tool::execute(&tool, args).await?;
    println!("{}", result.output);
    Ok(())
}

/// List all cron tasks.
pub async fn list(config: &AppConfig) -> anyhow::Result<()> {
    let scheduler = CronScheduler::new(&config.data_dir())?;
    let tasks = scheduler.list_tasks().await;

    if tasks.is_empty() {
        println!("No scheduled tasks.");
        return Ok(());
    }

    for (i, task) in tasks.iter().enumerate() {
        println!(
            "{}. [{}] {} — every {}s ({})",
            i + 1,
            &task.id[..8],
            task.name,
            task.interval_secs,
            if task.enabled { "enabled" } else { "disabled" },
        );
        println!("   Command: {}", task.command);
        if let Some(last) = task.last_run {
            println!("   Last run: {}", last.format("%Y-%m-%d %H:%M:%S"));
        }
    }
    Ok(())
}

/// Remove a cron task by ID (prefix match supported).
pub async fn remove(config: &AppConfig, id: &str) -> anyhow::Result<()> {
    let scheduler = CronScheduler::new(&config.data_dir())?;

    // Support prefix matching
    let tasks = scheduler.list_tasks().await;
    let matched: Vec<_> = tasks.iter().filter(|t| t.id.starts_with(id)).collect();

    match matched.len() {
        0 => println!("No task found matching ID: {}", id),
        1 => {
            let removed = scheduler.remove_task(&matched[0].id).await?;
            if removed {
                println!(
                    "Removed task: {} ({})",
                    matched[0].name,
                    &matched[0].id[..8]
                );
            }
        }
        _ => {
            println!("Ambiguous ID prefix '{}', matches:", id);
            for t in matched {
                println!("  [{}] {}", &t.id[..8], t.name);
            }
        }
    }
    Ok(())
}
