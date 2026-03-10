use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::info;

use anandclaw_channels::CliChannel;
use anandclaw_core::agent::AgentEngine;
use anandclaw_core::config::AppConfig;
use anandclaw_core::identity::Identity;
use anandclaw_core::traits::channel::{Channel, InboundMessage, OutboundMessage};
use anandclaw_core::traits::tool::Tool;
use anandclaw_memory::{HybridMemory, SqliteMemory};
use anandclaw_tools::{
    BrowserTool, CronScheduler, CronTool, DelegateTool, FileTool, GitTool, HttpTool, MemoryTool,
    ScreenshotTool, ShellTool, SkillRegistry, VoiceTool,
};

/// Run the agent — interactive CLI or single message mode.
pub async fn run(
    config: &AppConfig,
    message: Option<String>,
    model: Option<String>,
    provider_name: Option<String>,
) -> anyhow::Result<()> {
    // Create provider
    let provider_id = provider_name
        .as_deref()
        .unwrap_or(&config.providers.default);

    let mut provider = anandclaw_providers::create_provider(provider_id, config)
        .ok_or_else(|| anyhow::anyhow!("Unknown provider: {}", provider_id))?;

    // Authenticate
    provider.authenticate().await?;
    info!(provider = provider_id, "Provider authenticated");

    // Load identity
    let identity = Identity::load(&config.identity, &config.data_dir())?;

    // Initialize memory backend
    let db_path = config.data_dir().join(&config.memory.db_path);
    let sqlite = SqliteMemory::new(&db_path)?;
    let memory: Arc<dyn anandclaw_core::traits::memory::MemoryBackend> =
        match config.memory.backend.as_str() {
            "hybrid" => Arc::new(HybridMemory::new(sqlite)),
            _ => Arc::new(sqlite), // "sqlite" or default
        };
    info!(backend = %config.memory.backend, "Memory backend initialized");

    // Create tools (including memory tool)
    let mut tools: Vec<Arc<dyn Tool>> = vec![
        Arc::new(ShellTool::new(
            config.tools.shell.timeout_secs,
            config.tools.shell.denied_commands.clone(),
        )),
        Arc::new(FileTool::new(config.tools.file.denied_paths.clone())),
        Arc::new(MemoryTool::new(memory)),
    ];

    // HTTP tool
    if config.tools.http.enabled {
        tools.push(Arc::new(HttpTool::new(config.tools.http.timeout_secs)));
    }

    // Git tool
    if config.tools.git.enabled {
        tools.push(Arc::new(GitTool::new(config.tools.git.timeout_secs)));
    }

    // Browser tool
    if config.tools.browser.enabled {
        tools.push(Arc::new(BrowserTool::new(
            config.tools.browser.allowed_domains.clone(),
            30,
        )));
    }

    // Screenshot tool
    if config.tools.screenshot.enabled {
        tools.push(Arc::new(ScreenshotTool::new()));
    }

    // Cron tool
    if config.tools.cron.enabled {
        let scheduler = Arc::new(CronScheduler::new(&config.data_dir())?);
        tools.push(Arc::new(CronTool::new(scheduler)));
    }

    // Voice tool
    if config.tools.voice.enabled {
        tools.push(Arc::new(VoiceTool::new(None, None)));
    }

    // Skills tools
    if config.tools.skills.enabled {
        match SkillRegistry::new(&config.data_dir()) {
            Ok(registry) => {
                for tool in registry.create_tools() {
                    tools.push(Arc::new(tool));
                }
            }
            Err(e) => {
                tracing::warn!("Failed to load skill tools: {}", e);
            }
        }
    }

    // Delegate tool
    if config.tools.delegate.enabled {
        // Will be populated after engine creation; share the engine's registry
    }

    // Create agent engine — use shared sessions if delegate is enabled
    let sessions = anandclaw_core::session::SessionRegistry::new();
    if config.tools.delegate.enabled {
        tools.push(Arc::new(DelegateTool::new(sessions.clone())));
    }
    let engine = AgentEngine::with_sessions(provider, tools, config.clone(), identity, sessions);

    // Single message mode
    if let Some(msg) = message {
        let session_id = engine.session_registry().create("cli", "user").await;

        if let Some(ref m) = model {
            let mut session = engine.session_registry().get(&session_id).await.unwrap();
            session.model = Some(m.clone());
            engine.session_registry().update(session).await;
        }

        let response = engine.process_message(&session_id, &msg).await?;
        println!("{}", response);
        return Ok(());
    }

    // Interactive mode
    println!("AnandClaw Agent (interactive mode)");
    println!("Type /quit to exit\n");

    let (tx, mut rx) = mpsc::channel::<InboundMessage>(32);
    let mut cli_channel = CliChannel::new(true);
    cli_channel.start(tx).await?;

    let session_id = engine.session_registry().create("cli", "user").await;

    if let Some(ref m) = model {
        let mut session = engine.session_registry().get(&session_id).await.unwrap();
        session.model = Some(m.clone());
        engine.session_registry().update(session).await;
    }

    while let Some(inbound) = rx.recv().await {
        match engine.process_message(&session_id, &inbound.text).await {
            Ok(response) => {
                cli_channel
                    .send(OutboundMessage {
                        destination: "cli".to_string(),
                        text: response,
                        reply_to: None,
                        attachments: Vec::new(),
                    })
                    .await?;
            }
            Err(e) => {
                eprintln!("Error: {}", e);
            }
        }
    }

    Ok(())
}
