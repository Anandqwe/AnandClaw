mod commands;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "anandclaw",
    about = "AnandClaw — Lightweight Personal AI Assistant",
    version,
    author
)]
struct Cli {
    /// Path to config file
    #[arg(short, long)]
    config: Option<std::path::PathBuf>,

    /// Log level override
    #[arg(short, long)]
    log_level: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Interactive onboarding — set up providers and configuration
    Onboard,

    /// Run the agent (interactive CLI or single message)
    Agent {
        /// Single message mode (non-interactive)
        #[arg(short, long)]
        message: Option<String>,

        /// Model to use
        #[arg(long)]
        model: Option<String>,

        /// Provider to use
        #[arg(long)]
        provider: Option<String>,
    },

    /// Start the gateway HTTP/WebSocket server
    Gateway,

    /// Start the background daemon
    Daemon,

    /// Show status of providers, channels, and services
    Status,

    /// Diagnostic checks
    Doctor,

    /// Model management
    Models {
        #[command(subcommand)]
        action: ModelsAction,
    },

    /// Cron task management
    Cron {
        #[command(subcommand)]
        action: CronAction,
    },

    /// Skills management
    Skills {
        #[command(subcommand)]
        action: SkillsAction,
    },

    /// Migrate from OpenClaw
    Migrate {
        /// Dry run — show what would be migrated without making changes
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum ModelsAction {
    /// List available models
    List,
    /// Show authentication and provider status
    Status,
    /// Set the default model
    Set {
        /// Model ID to set as default
        model: String,
    },
}

#[derive(Subcommand)]
enum CronAction {
    /// Add a scheduled task
    Add {
        /// Task name
        #[arg(short, long)]
        name: String,
        /// Shell command to execute
        #[arg(short, long)]
        command: String,
        /// Interval in seconds between runs
        #[arg(short, long, default_value = "3600")]
        interval: u64,
    },
    /// List all scheduled tasks
    List,
    /// Remove a scheduled task
    Remove {
        /// Task ID (or prefix)
        id: String,
    },
}

#[derive(Subcommand)]
enum SkillsAction {
    /// Install a skill from a directory
    Install {
        /// Path to the skill directory
        path: String,
    },
    /// List installed skills
    List,
    /// Remove a skill by name
    Remove {
        /// Skill name
        name: String,
    },
    /// Audit a skill for security issues
    Audit {
        /// Path to the skill directory
        path: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // Load config
    let mut config = anandclaw_core::AppConfig::load(cli.config.as_deref())?;
    config.apply_env_overrides();

    // Override log level from CLI
    if let Some(ref level) = cli.log_level {
        config.general.log_level = level.clone();
    }

    // Initialize tracing
    let filter =
        EnvFilter::try_new(&config.general.log_level).unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();

    // Dispatch command
    match cli.command {
        Commands::Onboard => commands::onboard::run(&config).await,
        Commands::Agent {
            message,
            model,
            provider,
        } => commands::agent::run(&config, message, model, provider).await,
        Commands::Gateway => commands::gateway::run(&config).await,
        Commands::Daemon => commands::daemon::run(&config).await,
        Commands::Status => commands::status::run(&config).await,
        Commands::Doctor => commands::doctor::run(&config).await,
        Commands::Models { action } => match action {
            ModelsAction::List => commands::models::list(&config).await,
            ModelsAction::Status => commands::models::status(&config).await,
            ModelsAction::Set { model } => commands::models::set(&config, &model).await,
        },
        Commands::Cron { action } => match action {
            CronAction::Add {
                name,
                command,
                interval,
            } => commands::cron::add(&config, &name, &command, interval).await,
            CronAction::List => commands::cron::list(&config).await,
            CronAction::Remove { id } => commands::cron::remove(&config, &id).await,
        },
        Commands::Skills { action } => match action {
            SkillsAction::Install { path } => commands::skills::install(&config, &path).await,
            SkillsAction::List => commands::skills::list(&config).await,
            SkillsAction::Remove { name } => commands::skills::remove(&config, &name).await,
            SkillsAction::Audit { path } => commands::skills::audit(&config, &path).await,
        },
        Commands::Migrate { dry_run } => commands::migrate::run(&config, dry_run).await,
    }
}
