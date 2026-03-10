# AnandClaw Architecture

## Overview

AnandClaw is a lightweight personal AI assistant built in Rust. It compiles to a single binary (<15MB) with <50ms startup and <10MB RAM usage.

## Crate Structure

```
AnandClaw/
└── crates/
    ├── anandclaw/    CLI binary — clap dispatch, command handlers
    ├── core/         Traits, config, agent engine, sessions, identity, auth
    ├── providers/    LLM provider implementations (Codex, Copilot, OpencodeZen, Custom)
    ├── channels/     I/O channels (CLI, Telegram, Discord, WhatsApp)
    ├── tools/        Agent tools (shell, file, browser, git, HTTP, cron, etc.)
    ├── memory/       Memory backends (SQLite+FTS5, markdown, hybrid)
    ├── gateway/      HTTP/WebSocket server, pairing, Cloudflare tunnel
    └── web/          Embedded web UI assets
```

## Core Traits

All major subsystems are built on 6 core traits, making every component swappable:

### Provider (`crates/core/src/traits/provider.rs`)

```rust
#[async_trait]
pub trait Provider: Send + Sync {
    fn name(&self) -> &str;
    fn api_mode(&self) -> ModelApi;
    async fn auth(&self) -> AuthKind;
    async fn is_ready(&self) -> bool;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn chat_completion(&self, req: CompletionRequest) -> Result<CompletionResponse>;
    async fn stream_completion(&self, req: CompletionRequest) -> Result<StreamResponse>;
}
```

Providers handle LLM communication. Four implementations:
- **CodexProvider** — OAuth PKCE against `chatgpt.com/backend-api`
- **CopilotProvider** — GitHub Copilot proxy (accesses GPT, Claude, o-series)
- **OpencodeZenProvider** — API key, multi-model proxy
- **CustomProvider** — Any OpenAI-compatible endpoint

### Channel (`crates/core/src/traits/channel.rs`)

```rust
#[async_trait]
pub trait Channel: Send + Sync {
    fn name(&self) -> &str;
    async fn start(&mut self) -> Result<()>;
    async fn send(&self, message: &str) -> Result<()>;
    async fn on_message(&self) -> Result<String>;
    async fn stop(&mut self) -> Result<()>;
}
```

Channels handle user I/O. Implementations: CLI, Telegram, Discord, WhatsApp.

### Tool (`crates/core/src/traits/tool.rs`)

```rust
#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> serde_json::Value;
    async fn execute(&self, arguments: Value) -> Result<ToolResult>;
}
```

Tools extend agent capabilities. 12 built-in tools: shell, file, memory, HTTP, git, browser, cron, screenshot, voice, skills, delegate.

### MemoryBackend (`crates/core/src/traits/memory.rs`)

```rust
#[async_trait]
pub trait MemoryBackend: Send + Sync {
    async fn store(&self, content: &str, tags: &[&str], source: Option<&str>) -> Result<String>;
    async fn recall(&self, id: &str) -> Result<Option<String>>;
    async fn search(&self, query: &str, limit: usize) -> Result<Vec<MemoryEntry>>;
    async fn delete(&self, id: &str) -> Result<bool>;
}
```

Memory backends persist knowledge. SQLite backend uses FTS5 for keyword search and cosine-similarity vector search. Hybrid backend merges results from multiple backends.

### TunnelProvider (`crates/core/src/traits/tunnel.rs`)

Exposes the local gateway to the internet (Cloudflare Tunnel via `cloudflared` subprocess).

### Observer (`crates/core/src/traits/observer.rs`)

Event hooks for agent lifecycle (tool calls, completions, errors). Enables logging, metrics, and custom integrations.

## Agent Engine

The `AgentEngine` (`crates/core/src/agent.rs`) is the central orchestrator:

```
User message
    ↓
System prompt assembly (identity files + tool definitions)
    ↓
LLM request (via Provider)
    ↓
Response parsing
    ├── Text → return to user
    └── Tool calls → execute tools → feed results back → loop
```

Key behaviors:
- **Tool loop**: Iterates up to `max_tool_iterations` (default 25)
- **Streaming**: Real-time token output via `stream_completion()`
- **Failover**: Profile rotation → fallback model list → exponential backoff
- **Sessions**: Isolated conversation contexts via `SessionRegistry`

## Auth System

Auth profiles live in `~/.anandclaw/auth-profiles.toml`:

```
[profiles."github-copilot:default"]
type = "token"
provider = "github-copilot"
token = "gho_..."
last_used = 1709683200
```

Profile rotation: OAuth profiles tried first → API keys next. Round-robin by `last_used`. Cooldown with exponential backoff (1m → 5m → 25m → 1h cap).

## Data Flow

```
CLI/Telegram/Discord/WhatsApp
         ↓
    Channel trait
         ↓
    AgentEngine
    ├── Provider (LLM calls)
    ├── Tools (shell, file, browser, ...)
    └── Memory (store/recall/search)
         ↓
    Response → Channel → User
```

## Gateway

The gateway (`crates/gateway/`) runs an axum HTTP/WS server:
- `GET /health` — Health check
- `POST /pair` — Pairing code exchange
- `POST /webhook` — Incoming webhooks (Telegram, etc.)
- `GET /ws` — WebSocket for real-time sessions
- `GET /` — Embedded web UI

Optional Cloudflare Tunnel integration exposes the gateway without port forwarding.

## Memory System

SQLite backend (`crates/memory/src/sqlite.rs`):
- **FTS5** full-text search with BM25 ranking
- **Vector embeddings** stored as BLOBs, cosine similarity search
- **Hybrid** backend merges keyword + semantic results with configurable weights

Embedding providers: OpenAI API, custom URL, or local (via `EmbeddingProvider` trait).
