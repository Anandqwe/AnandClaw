use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Top-level application configuration, loaded from `~/.anandclaw/config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct AppConfig {
    pub general: GeneralConfig,
    pub providers: ProvidersConfig,
    pub agent: AgentConfig,
    pub memory: MemoryConfig,
    pub gateway: GatewayConfig,
    pub channels: ChannelsConfig,
    pub tools: ToolsConfig,
    pub identity: IdentityConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// Data directory, defaults to `~/.anandclaw`
    pub data_dir: Option<PathBuf>,
    /// Log level: trace, debug, info, warn, error
    pub log_level: String,
    /// Log format: text or json
    pub log_format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProvidersConfig {
    /// Default provider to use
    pub default: String,
    /// Default model to use
    pub default_model: Option<String>,
    /// Provider-specific configuration
    pub codex: Option<CodexProviderConfig>,
    pub copilot: Option<CopilotProviderConfig>,
    pub opencode: Option<OpencodeProviderConfig>,
    pub custom: Option<CustomProviderConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CodexProviderConfig {
    pub enabled: bool,
    pub base_url: String,
    pub models: Vec<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CopilotProviderConfig {
    pub enabled: bool,
    pub models: Vec<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OpencodeProviderConfig {
    pub enabled: bool,
    pub base_url: Option<String>,
    pub models: Vec<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomProviderConfig {
    pub enabled: bool,
    pub base_url: String,
    pub api_key_env: Option<String>,
    pub api_mode: String,
    pub models: Vec<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentConfig {
    /// Maximum tokens for context window
    pub max_context_tokens: usize,
    /// Maximum tool call iterations per turn
    pub max_tool_iterations: u32,
    /// System prompt template (uses identity files)
    pub system_prompt_template: Option<String>,
    /// Model failover list
    pub fallback_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryConfig {
    /// Memory backend: "sqlite", "markdown", "hybrid"
    pub backend: String,
    /// SQLite database path (relative to data_dir)
    pub db_path: String,
    /// Embedding provider: "openai", "local", "custom"
    pub embedding_provider: String,
    /// Auto-save conversation summaries
    pub auto_save: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GatewayConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub enable_tunnel: bool,
    pub tunnel_provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelsConfig {
    pub cli: Option<CliChannelConfig>,
    pub telegram: Option<TelegramChannelConfig>,
    pub discord: Option<DiscordChannelConfig>,
    pub whatsapp: Option<WhatsAppChannelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CliChannelConfig {
    pub enabled: bool,
    pub streaming: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramChannelConfig {
    pub enabled: bool,
    pub bot_token_env: String,
    pub allowed_users: Vec<String>,
    pub webhook_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordChannelConfig {
    pub enabled: bool,
    pub bot_token_env: String,
    pub allowed_guilds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WhatsAppChannelConfig {
    pub enabled: bool,
    /// Allowed phone numbers (E.164 format, e.g. "+1234567890").
    pub allowed_numbers: Vec<String>,
    /// Port for the Baileys bridge subprocess.
    pub bridge_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct ToolsConfig {
    pub shell: ShellToolConfig,
    pub file: FileToolConfig,
    pub browser: BrowserToolConfig,
    pub http: HttpToolConfig,
    pub git: GitToolConfig,
    pub cron: CronToolConfig,
    pub screenshot: ScreenshotToolConfig,
    pub voice: VoiceToolConfig,
    pub skills: SkillsConfig,
    pub delegate: DelegateToolConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellToolConfig {
    pub enabled: bool,
    pub timeout_secs: u64,
    pub allowed_commands: Vec<String>,
    pub denied_commands: Vec<String>,
    pub workspace_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FileToolConfig {
    pub enabled: bool,
    pub allowed_paths: Vec<PathBuf>,
    pub denied_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct BrowserToolConfig {
    pub enabled: bool,
    pub allowed_domains: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpToolConfig {
    pub enabled: bool,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GitToolConfig {
    pub enabled: bool,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct CronToolConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct ScreenshotToolConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct VoiceToolConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct SkillsConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct DelegateToolConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IdentityConfig {
    /// Path to workspace directory containing identity files
    pub workspace_dir: Option<PathBuf>,
    /// Identity files to load (e.g., IDENTITY.md, SOUL.md)
    pub files: Vec<String>,
}

// --- Default implementations ---

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            data_dir: None,
            log_level: "info".to_string(),
            log_format: "text".to_string(),
        }
    }
}

impl Default for ProvidersConfig {
    fn default() -> Self {
        Self {
            default: "copilot".to_string(),
            default_model: None,
            codex: Some(CodexProviderConfig::default()),
            copilot: Some(CopilotProviderConfig::default()),
            opencode: Some(OpencodeProviderConfig::default()),
            custom: None,
        }
    }
}

impl Default for CodexProviderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: "https://chatgpt.com/backend-api".to_string(),
            models: vec!["gpt-5.3-codex".to_string(), "gpt-5.4".to_string()],
            default_model: Some("gpt-5.3-codex".to_string()),
        }
    }
}

impl Default for CopilotProviderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            models: vec![
                "claude-sonnet-4.6".to_string(),
                "claude-sonnet-4.5".to_string(),
                "gpt-4o".to_string(),
                "gpt-4.1".to_string(),
                "gpt-4.1-mini".to_string(),
                "o3-mini".to_string(),
            ],
            default_model: Some("claude-sonnet-4.6".to_string()),
        }
    }
}

impl Default for OpencodeProviderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: None,
            models: vec!["opencode/claude-opus-4-6".to_string()],
            default_model: Some("opencode/claude-opus-4-6".to_string()),
        }
    }
}

impl Default for CustomProviderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            api_key_env: None,
            api_mode: "openai-completions".to_string(),
            models: Vec::new(),
            default_model: None,
        }
    }
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_context_tokens: 128_000,
            max_tool_iterations: 25,
            system_prompt_template: None,
            fallback_models: vec![
                "claude-sonnet-4.6".to_string(),
                "gpt-4.1".to_string(),
                "gpt-4o".to_string(),
            ],
        }
    }
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            backend: "sqlite".to_string(),
            db_path: "memory.db".to_string(),
            embedding_provider: "openai".to_string(),
            auto_save: true,
        }
    }
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".to_string(),
            port: 8420,
            enable_tunnel: false,
            tunnel_provider: "cloudflare".to_string(),
        }
    }
}

impl Default for ChannelsConfig {
    fn default() -> Self {
        Self {
            cli: Some(CliChannelConfig::default()),
            telegram: None,
            discord: None,
            whatsapp: None,
        }
    }
}

impl Default for CliChannelConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            streaming: true,
        }
    }
}

impl Default for TelegramChannelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bot_token_env: "ANANDCLAW_TELEGRAM_BOT_TOKEN".to_string(),
            allowed_users: Vec::new(),
            webhook_mode: false,
        }
    }
}

impl Default for DiscordChannelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bot_token_env: "ANANDCLAW_DISCORD_BOT_TOKEN".to_string(),
            allowed_guilds: Vec::new(),
        }
    }
}

impl Default for WhatsAppChannelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            allowed_numbers: Vec::new(),
            bridge_port: 3457,
        }
    }
}

impl Default for ShellToolConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            timeout_secs: 30,
            allowed_commands: Vec::new(),
            denied_commands: vec!["rm -rf /".to_string(), "mkfs".to_string(), "dd".to_string()],
            workspace_dir: None,
        }
    }
}

impl Default for FileToolConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            allowed_paths: Vec::new(),
            denied_paths: vec![PathBuf::from("/etc/shadow"), PathBuf::from("/etc/passwd")],
        }
    }
}

impl Default for HttpToolConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            timeout_secs: 30,
        }
    }
}

impl Default for GitToolConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            timeout_secs: 30,
        }
    }
}

impl Default for IdentityConfig {
    fn default() -> Self {
        Self {
            workspace_dir: None,
            files: vec![
                "IDENTITY.md".to_string(),
                "SOUL.md".to_string(),
                "USER.md".to_string(),
            ],
        }
    }
}

impl AppConfig {
    /// Get the data directory, defaulting to `~/.anandclaw`.
    pub fn data_dir(&self) -> PathBuf {
        self.general.data_dir.clone().unwrap_or_else(|| {
            dirs::home_dir()
                .expect("Could not determine home directory")
                .join(".anandclaw")
        })
    }

    /// Load config from the default path or a specified path.
    pub fn load(path: Option<&Path>) -> anyhow::Result<Self> {
        let config_path = match path {
            Some(p) => p.to_path_buf(),
            None => {
                let data_dir = dirs::home_dir()
                    .expect("Could not determine home directory")
                    .join(".anandclaw");
                data_dir.join("config.toml")
            }
        };

        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            let config: AppConfig = toml::from_str(&content)?;
            Ok(config)
        } else {
            Ok(AppConfig::default())
        }
    }

    /// Save config to the default path or a specified path.
    pub fn save(&self, path: Option<&Path>) -> anyhow::Result<()> {
        let config_path = match path {
            Some(p) => p.to_path_buf(),
            None => self.data_dir().join("config.toml"),
        };

        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self)?;
        std::fs::write(&config_path, content)?;
        Ok(())
    }

    /// Apply environment variable overrides (ANANDCLAW_* prefix).
    pub fn apply_env_overrides(&mut self) {
        if let Ok(val) = std::env::var("ANANDCLAW_LOG_LEVEL") {
            self.general.log_level = val;
        }
        if let Ok(val) = std::env::var("ANANDCLAW_DEFAULT_PROVIDER") {
            self.providers.default = val;
        }
        if let Ok(val) = std::env::var("ANANDCLAW_DEFAULT_MODEL") {
            self.providers.default_model = Some(val);
        }
        if let Ok(val) = std::env::var("ANANDCLAW_GATEWAY_PORT") {
            if let Ok(port) = val.parse() {
                self.gateway.port = port;
            }
        }
        if let Ok(val) = std::env::var("ANANDCLAW_DATA_DIR") {
            self.general.data_dir = Some(PathBuf::from(val));
        }
    }
}
