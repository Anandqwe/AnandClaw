# AnandClaw

**Lightweight Personal AI Assistant in Rust** — single binary, <6MB, <10MB RAM, <5ms startup.

A trait-driven, multi-provider AI assistant with channels (CLI, Telegram, Discord, WhatsApp), tools (shell, file, browser, git, cron, voice, skills), persistent memory (SQLite+FTS5+vectors), and a web UI — all in one binary.

## Features

- **Multi-provider**: GitHub Copilot, OpenAI Codex (OAuth), OpencodeZen, any OpenAI-compatible endpoint
- **Channels**: CLI (interactive/single-shot), Telegram, Discord, WhatsApp (Baileys bridge)
- **Tools**: Shell, File I/O, HTTP, Git, Browser (headless Chrome), Cron scheduler, Screenshot, Voice (STT/TTS), Skills (plugin system), Multi-agent delegation
- **Memory**: SQLite with FTS5 full-text search, vector embeddings (cosine similarity), Markdown backend, hybrid weighted merge
- **Identity**: Markdown personality files (IDENTITY.md, SOUL.md, USER.md, AGENTS.md)
- **Gateway**: HTTP REST + WebSocket server, pairing codes, Cloudflare tunnel, webhook receiver
- **Web UI**: Embedded chat + dashboard, dark theme, real-time WebSocket updates
- **Migration**: Import from OpenClaw (config, identity, auth profiles)

## Quick Start

```bash
# Install from source
cargo install --path crates/anandclaw

# Or build manually
cargo build --release
# Binary at target/release/anandclaw (~5.5MB)

# Run onboarding
anandclaw onboard

# Interactive agent
anandclaw agent

# Single message
anandclaw agent -m "What time is it?"

# With specific provider/model
anandclaw agent --provider copilot --model claude-sonnet-4.6 -m "Hello"
```

## Configuration

Config lives at `~/.anandclaw/config.toml`. Copy the example:

```bash
mkdir -p ~/.anandclaw
cp config.example.toml ~/.anandclaw/config.toml
```

See [config.example.toml](config.example.toml) for all options.

### Environment Variables

| Variable | Description |
|---|---|
| `ANANDCLAW_LOG_LEVEL` | Override log level (trace/debug/info/warn/error) |
| `ANANDCLAW_DEFAULT_PROVIDER` | Override default provider |
| `ANANDCLAW_DEFAULT_MODEL` | Override default model |
| `ANANDCLAW_GATEWAY_PORT` | Override gateway port |
| `ANANDCLAW_DATA_DIR` | Override data directory |
| `ANANDCLAW_TELEGRAM_BOT_TOKEN` | Telegram bot token |
| `ANANDCLAW_DISCORD_BOT_TOKEN` | Discord bot token |

## Commands

```
anandclaw onboard          # Interactive setup wizard
anandclaw agent            # Interactive CLI agent
anandclaw agent -m "..."   # Single message mode
anandclaw gateway          # Start HTTP/WebSocket gateway
anandclaw daemon           # Start background daemon (gateway + cron + tunnel)
anandclaw status           # Show provider/channel/service status
anandclaw doctor           # Run diagnostic checks
anandclaw models list      # List available models
anandclaw models status    # Show auth & provider status
anandclaw models set <id>  # Set default model
anandclaw cron add ...     # Add scheduled task
anandclaw cron list        # List scheduled tasks
anandclaw cron remove <id> # Remove scheduled task
anandclaw skills install <path>  # Install a skill
anandclaw skills list      # List installed skills
anandclaw skills remove <name>   # Remove a skill
anandclaw skills audit <path>    # Security audit a skill
anandclaw migrate          # Migrate from OpenClaw
anandclaw migrate --dry-run      # Preview migration
```

## Architecture

```
         AnandClaw (~5.5MB single binary)
                    │
    ┌───────────────┼───────────────┐
 CLI           Gateway (axum)    Daemon
                │         │
         WebSocket API  REST API
                │
         Agent Engine (multi-session)
                │
  ┌─────────────┼─────────────┐
Providers     Channels       Tools
(trait)       (trait)        (trait)
  │             │              │
Codex OAuth  Telegram      Shell/File
GH Copilot   WhatsApp      Browser/Git
OpencodeZen  Discord       Cron/HTTP
Custom       CLI/WebChat   Voice/Skills
              │
         Memory System (trait)
         SQLite+FTS5+Vectors+Markdown
```

**8 crates**: `anandclaw` (binary), `core` (traits + config), `providers`, `channels`, `tools`, `memory`, `gateway`, `web`

**6 core traits**: `Provider`, `Channel`, `Tool`, `MemoryBackend`, `TunnelProvider`, `Observer`

## Building

```bash
# Debug build
cargo build

# Release build (optimized, stripped, ~5.5MB)
cargo build --release

# Run tests
cargo test

# Check without building
cargo check
```

## Skills

Skills are plugins that extend the agent with new tools. Each skill is a directory with:

```
my-skill/
├── skill.toml    # Manifest (name, version, tools)
└── SKILL.md      # Documentation (optional)
```

Example `skill.toml`:
```toml
[skill]
name = "my-skill"
version = "1.0.0"
description = "Does something useful"

[[tools]]
name = "my_tool"
description = "Runs my command"
command = "echo {{input}}"
timeout_secs = 30
```

Install: `anandclaw skills install ./my-skill`

## Identity Files

Place Markdown files in `~/.anandclaw/workspace/`:

- **IDENTITY.md** — Core personality and behavior
- **SOUL.md** — Values and communication style
- **USER.md** — User preferences and context
- **AGENTS.md** — Agent personas for multi-agent delegation

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
