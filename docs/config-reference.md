# Configuration Reference

AnandClaw is configured via TOML at `~/.anandclaw/config.toml`. All settings have sensible defaults. Environment variables override config file values using the `ANANDCLAW_` prefix.

## General

```toml
[general]
data_dir = "~/.anandclaw"    # Data directory (identity, memory, auth)
log_level = "info"           # trace, debug, info, warn, error
log_format = "text"          # text or json
```

| Env Override | Description |
|---|---|
| `ANANDCLAW_DATA_DIR` | Override data directory |
| `ANANDCLAW_LOG_LEVEL` | Override log level |

## Providers

```toml
[providers]
default = "copilot"                     # Default provider: copilot, codex, opencode, custom
default_model = "claude-sonnet-4.6"     # Default model (optional)
```

### GitHub Copilot

```toml
[providers.copilot]
enabled = true
models = ["claude-sonnet-4.6", "gpt-4o", "gpt-4.1", "o3-mini"]
default_model = "claude-sonnet-4.6"
```

Auth resolved automatically: `COPILOT_GITHUB_TOKEN` → `GH_TOKEN` → `GITHUB_TOKEN` → `gh auth token` → VS Code token.

### OpenAI Codex

```toml
[providers.codex]
enabled = false
base_url = "https://chatgpt.com/backend-api"
models = ["gpt-5.3-codex", "gpt-5.4"]
default_model = "gpt-5.3-codex"
```

Uses OAuth PKCE. Run `anandclaw agent --provider codex` to trigger the browser login flow. Tokens stored in `~/.anandclaw/auth-profiles.toml`.

### OpencodeZen

```toml
[providers.opencode]
enabled = false
base_url = "https://api.opencode.ai/v1"   # Optional override
models = ["opencode/claude-opus-4-6"]
default_model = "opencode/claude-opus-4-6"
```

| Env Override | Description |
|---|---|
| `ANANDCLAW_OPENCODE_API_KEY` | API key |
| `OPENCODE_API_KEY` | API key (fallback) |

### Custom Provider

```toml
[providers.custom]
enabled = false
base_url = "http://localhost:11434/v1"
api_key_env = "CUSTOM_API_KEY"
api_mode = "openai-completions"   # openai-completions or openai-responses
models = ["llama3"]
```

Works with any OpenAI-compatible endpoint (Ollama, vLLM, LiteLLM, etc.).

## Agent

```toml
[agent]
max_context_tokens = 128000   # Context window limit
max_tool_iterations = 25      # Max tool-call loops per turn
fallback_models = ["claude-sonnet-4.6", "gpt-4.1", "gpt-4o"]
```

## Memory

```toml
[memory]
backend = "sqlite"          # sqlite, markdown, or hybrid
db_path = "memory.db"       # Relative to data_dir
embedding_provider = "openai"
auto_save = true            # Auto-save conversation summaries
```

## Gateway

```toml
[gateway]
enabled = false
host = "127.0.0.1"
port = 8420
enable_tunnel = false
tunnel_provider = "cloudflare"
```

| Env Override | Description |
|---|---|
| `ANANDCLAW_GATEWAY_ENABLED` | Enable gateway |
| `ANANDCLAW_GATEWAY_PORT` | Override port |

## Channels

```toml
[channels.cli]
enabled = true
streaming = true

[channels.telegram]
enabled = false
bot_token_env = "ANANDCLAW_TELEGRAM_BOT_TOKEN"
allowed_users = []    # Empty = allow all

[channels.discord]
enabled = false
bot_token_env = "ANANDCLAW_DISCORD_BOT_TOKEN"

[channels.whatsapp]
enabled = false
```

## Tools

All tools can be individually enabled/disabled:

```toml
[tools.shell]
enabled = true
timeout_secs = 30
denied_commands = ["rm -rf /", "mkfs", "dd"]

[tools.file]
enabled = true
denied_paths = ["/etc/shadow", "/etc/passwd"]

[tools.browser]
enabled = false

[tools.http]
enabled = true
timeout_secs = 30

[tools.git]
enabled = true
timeout_secs = 30

[tools.cron]
enabled = false

[tools.screenshot]
enabled = false

[tools.voice]
enabled = false
stt_command = "whisper"     # STT backend (whisper CLI)
tts_command = "espeak-ng"   # TTS backend (espeak-ng, espeak, or say)

[tools.skills]
enabled = false
skills_dir = "skills"       # Relative to data_dir

[tools.delegate]
enabled = false
```

## Environment Variables Summary

| Variable | Purpose |
|---|---|
| `ANANDCLAW_DATA_DIR` | Data directory |
| `ANANDCLAW_LOG_LEVEL` | Log level |
| `COPILOT_GITHUB_TOKEN` | GitHub Copilot token |
| `GH_TOKEN` | GitHub token (fallback) |
| `GITHUB_TOKEN` | GitHub token (fallback) |
| `ANANDCLAW_OPENCODE_API_KEY` | OpencodeZen API key |
| `OPENCODE_API_KEY` | OpencodeZen API key (fallback) |
| `ANANDCLAW_TELEGRAM_BOT_TOKEN` | Telegram bot token |
| `ANANDCLAW_DISCORD_BOT_TOKEN` | Discord bot token |
| `ANANDCLAW_GATEWAY_ENABLED` | Enable gateway |
| `ANANDCLAW_GATEWAY_PORT` | Gateway port |
