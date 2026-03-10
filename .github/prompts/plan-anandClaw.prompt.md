# Plan: AnandClaw — Lightweight Personal AI Assistant in Rust

**TL;DR**: Build a Rust-based personal AI assistant inspired by OpenClaw's rich feature set but with ZeroClaw's performance-first philosophy. Single binary, <15MB, <10MB RAM, <50ms startup. Trait-driven architecture where providers, channels, tools, and memory are all swappable.

## Why Rust (vs OpenClaw's TypeScript)

| Criteria | TypeScript (OpenClaw) | **Rust (AnandClaw)** |
|---|---|---|
| RAM | >1GB (Node.js runtime) | **<10MB** |
| Startup | >500ms | **<50ms** |
| Binary | ~28MB dist + Node.js | **~10-15MB single binary** |
| Concurrency | Event loop (single-threaded) | **Tokio async (multi-threaded)** |
| Safety | Runtime errors | **Compile-time guarantees** |
| Deploy | Node install required | **Drop single binary** |

Key crates: `tokio`, `axum` (gateway), `reqwest`+`rustls` (HTTP, no OpenSSL), `rusqlite` (memory), `clap` (CLI), `serde`+`toml` (config), `chromiumoxide` (browser), `cpal` (voice audio).

---

## Architecture (Trait-Driven)

```
             AnandClaw Single Binary
                      │
      ┌───────────────┼───────────────┐
   CLI           Gateway (axum)    Daemon
                  │         │
           WebSocket API  REST API
                  │
           Agent Engine (multi-agent)
                  │
    ┌─────────────┼─────────────┐
 Providers     Channels       Tools
 (trait)       (trait)        (trait)
    │             │              │
 OpenAI       Telegram      Shell/File
 Claude       WhatsApp      Browser
 Ollama       Discord       Cron/Git
 Gemini       Signal        HTTP/Screenshot
 OpenRouter   iMessage      Voice (TTS/STT)
 Custom       CLI/WebChat   Skills (dynamic)
                  │
           Memory System (trait)
           SQLite+FTS5+Vectors+Markdown
```

6 core traits: `Provider`, `Channel`, `Tool`, `MemoryBackend`, `TunnelProvider`, `Observer`

---

## Project Structure

```
AnandClaw/
├── Cargo.toml                  — workspace manifest
├── Cargo.lock
├── README.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── config.example.toml         — example configuration
├── bootstrap.sh                — one-click setup script
├── Dockerfile
├── docker-compose.yml
├── crates/
│   ├── anandclaw/              — binary crate (CLI entry point)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs         — CLI dispatch (clap)
│   │       ├── commands/       — onboard, agent, gateway, daemon, status, migrate, etc.
│   │       └── ...
│   ├── core/                   — core library (traits, config, agent engine)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── config.rs       — TOML config structs + deserialization
│   │       ├── agent.rs        — agent engine + tool loop
│   │       ├── session.rs      — session management + multi-agent
│   │       ├── identity.rs     — identity file loading (SOUL.md, IDENTITY.md)
│   │       ├── traits/
│   │       │   ├── provider.rs — Provider trait
│   │       │   ├── channel.rs  — Channel trait
│   │       │   ├── tool.rs     — Tool trait
│   │       │   ├── memory.rs   — MemoryBackend trait
│   │       │   ├── tunnel.rs   — TunnelProvider trait
│   │       │   └── observer.rs — Observer trait
│   │       └── ...
│   ├── providers/              — LLM provider implementations
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── openai.rs       — OpenAI + OpenRouter + custom compatible
│   │       ├── anthropic.rs    — Claude Messages API
│   │       ├── ollama.rs       — Local Ollama
│   │       ├── gemini.rs       — Google Gemini
│   │       └── ...
│   ├── channels/               — channel implementations
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── cli.rs          — CLI stdin/stdout channel
│   │       ├── telegram.rs     — Telegram Bot API
│   │       ├── whatsapp.rs     — WhatsApp Web
│   │       ├── discord.rs      — Discord bot
│   │       ├── signal.rs       — Signal via signal-cli
│   │       ├── imessage.rs     — iMessage via BlueBubbles
│   │       └── ...
│   ├── tools/                  — tool implementations
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── shell.rs        — command execution
│   │       ├── file.rs         — file read/write/edit
│   │       ├── browser.rs      — CDP browser control
│   │       ├── cron.rs         — scheduled tasks
│   │       ├── git.rs          — git operations
│   │       ├── http.rs         — HTTP requests
│   │       ├── screenshot.rs   — screen capture
│   │       ├── voice.rs        — TTS/STT
│   │       ├── memory_tool.rs  — memory save/recall/search
│   │       ├── delegate.rs     — agent-to-agent delegation
│   │       └── skills.rs       — dynamic skill loading
│   ├── memory/                 — memory backends
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── sqlite.rs       — SQLite + FTS5 + vector embeddings
│   │       ├── markdown.rs     — file-based memory
│   │       ├── embedding.rs    — embedding provider trait + impls
│   │       └── hybrid.rs       — weighted merge search
│   ├── gateway/                — HTTP/WS server
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── server.rs       — axum server setup
│   │       ├── routes.rs       — REST endpoints
│   │       ├── ws.rs           — WebSocket handler
│   │       ├── pairing.rs      — pairing code logic
│   │       └── tunnel.rs       — Cloudflare tunnel integration
│   └── web/                    — web UI assets
│       ├── Cargo.toml
│       ├── static/             — HTML/CSS/JS assets
│       │   ├── index.html
│       │   ├── chat.js
│       │   ├── dashboard.js
│       │   └── style.css
│       └── src/
│           └── lib.rs          — asset embedding + serving
├── docs/
│   ├── README.md
│   ├── architecture.md
│   ├── config-reference.md
│   ├── channels-reference.md
│   └── ...
└── tests/
    ├── integration/
    └── ...
```

---

## Phases

### Phase 1: Foundation (Core Runtime)

1. **Project scaffold** — Cargo workspace with 8 crates: `anandclaw` (binary), `core`, `providers`, `channels`, `tools`, `memory`, `gateway`, `web`
2. **Configuration system** — TOML-based config at `~/.anandclaw/config.toml` with serde deserialization, defaults, environment variable overrides (`ANANDCLAW_*`), hot-reload for provider/model changes
3. **CLI framework** — `clap` subcommands: `onboard`, `agent`, `gateway`, `daemon`, `status`, `doctor`, `migrate openclaw`
4. **Provider trait + first providers** *(parallel with 3)* — Define `Provider` trait (`chat_completion()`, `stream_completion()`, `list_models()`). Implement: OpenAI (also covers OpenRouter/custom), Anthropic (Claude Messages API), Ollama, Google Gemini. All use `reqwest` + `rustls`, streaming via SSE/chunked
5. **Agent engine** — Core conversation loop: system prompt assembly, tool-calling loop (LLM → extract tools → execute → feed back), streaming, context window management + session pruning, multi-agent session registry with `delegate` tool

**Verification**: `cargo build --release` binary <15MB, `anandclaw --help` <50ms, `anandclaw agent -m "Hello"` gets response from OpenAI/Claude

---

### Phase 2: Memory & Identity

6. **Memory system** — `MemoryBackend` trait (`store()`, `recall()`, `search()`, `delete()`). SQLite backend with FTS5 (BM25 keyword search), vector embeddings as BLOBs (cosine similarity), markdown backend, hybrid weighted merge search. Embedding via `EmbeddingProvider` trait (OpenAI, custom URL, local `fastembed-rs`). Auto-save/recall agent tools
7. **Identity system** *(parallel with 6)* — Markdown identity files: `IDENTITY.md`, `SOUL.md`, `USER.md`, `AGENTS.md`. Workspace at `~/.anandclaw/workspace/`. System prompt construction from identity files, template support

**Verification**: Agent remembers facts across sessions, identity personality reflected in responses, `sqlite3 ~/.anandclaw/memory.db` shows FTS5 index

---

### Phase 3: Channels

8. **Channel trait + CLI channel** — `Channel` trait (`start()`, `send()`, `on_message()`, `stop()`). CLI channel (stdin/stdout) as simplest implementation. Message routing: inbound → agent engine → outbound. Allowlist/denylist per channel
9. **Telegram channel** — Bot API via `reqwest` (long polling + webhook). Message splitting, media support (images, documents, voice), group support with mention gating, allowlist by username/user ID
10. **WhatsApp channel** *(parallel with 9)* — WhatsApp Web mode via Baileys subprocess (initial), QR pairing flow, E.164 number allowlists
11. **Discord channel** *(parallel with 9)* — Bot via Discord Gateway WebSocket, slash commands + text commands, guild/DM routing
12. **Signal channel** — Via `signal-cli` subprocess
13. **iMessage channel** — Via BlueBubbles API (requires macOS host; documented as macOS-only)

**Verification**: Telegram bot replies with AI, CLI interactive mode with streaming, WhatsApp QR pairing, Discord bot responds to mentions

---

### Phase 4: Tools

14. **Core tools** — `Tool` trait (`name()`, `description()`, `schema()`, `execute()`). Shell (with allowlist/denylist, timeout, workspace scoping), file (read/write/edit/list), memory (save/recall/search/forget), HTTP request, git (status/diff/commit/log)
15. **Browser tool** — CDP via `chromiumoxide` crate. Navigate, screenshot, extract text, click, type. Domain allowlist
16. **Cron/scheduler tool** — In-process scheduler (no external cron), TOML-based task definitions, `anandclaw cron add/list/remove`
17. **Screenshot tool** *(parallel with 15)* — Screen capture via platform APIs or headless browser

**Verification**: Agent runs shell commands, reads/writes files, browses URLs, cron tasks fire and send to channels

---

### Phase 5: Gateway & Web UI

18. **Gateway HTTP/WS server** — `axum` on configurable port. REST: `/health`, `/pair`, `/webhook`, `/api/v1/*`. WebSocket control plane for sessions/tools/events. Pairing code exchange. Cloudflare Tunnel via `cloudflared` subprocess
19. **Web UI** — Embedded static assets (`include_dir!`). WebChat (real-time via WebSocket), dashboard (sessions, provider status, memory stats, channel health), config editor, logs viewer. Frontend: Vanilla JS + Preact (~3KB), no heavy frameworks

**Verification**: `anandclaw gateway` starts, `/health` responds, WebChat works in browser, dashboard shows live info, Cloudflare tunnel exposes for Telegram webhooks

---

### Phase 6: Voice & Advanced Features

20. **Voice I/O** — STT: Whisper API (OpenAI) or local `whisper.cpp` via FFI. TTS: ElevenLabs API, OpenAI TTS, system fallback. Audio capture via `cpal`. Voice messages in Telegram/WhatsApp auto-transcribed
21. **Skills/plugin system** — Skill manifest: `skill.toml` + `SKILL.md`. Skill tools loaded dynamically. `anandclaw skills install/list/remove/audit`. Security audit: block symlinks, unsafe shell patterns. Open-skills directory (opt-in)
22. **OpenClaw migration** *(parallel with 21)* — `anandclaw migrate openclaw` command. Import config (JSON→TOML), identity files, workspace, credentials. Dry-run mode
23. **Multi-agent session system** — Session registry with isolated agent instances. `sessions_list`, `sessions_send`, `sessions_history` tools. `delegate` tool for agent-to-agent. Per-session model/provider overrides. Group→session routing

**Verification**: Voice message → transcription → AI → TTS reply, skills load and extend agent capabilities, migration from OpenClaw works, multi-agent delegation functional

---

## Key Decisions

| Decision | Choice | Rationale |
|---|---|---|
| Language | Rust | <5MB RAM, compile-time safety, single binary deploy |
| HTTP framework | axum | Tower-based, composable, Tokio ecosystem standard |
| Config format | TOML | Comments allowed, cleaner than JSON for human editing |
| Web UI | Vanilla JS + Preact (~3KB) | Embedded in binary, no heavy SPA framework bloat |
| TLS | rustls | No system OpenSSL dependency, pure Rust |
| Feature flags | `--features whatsapp,discord,browser,voice` | Heavy optional deps behind flags, minimal builds stay small |
| License | Dual MIT + Apache-2.0 | Maximum openness, patent protection |
| WhatsApp strategy | Baileys subprocess → pure Rust later | Mature JS lib first, rewrite when stable |

---

## Further Considerations

1. **GitHub Copilot / OpencodeZen providers**: Copilot uses OAuth + proprietary endpoint — implement as custom provider with auth adapter. OpencodeZen — if OpenAI-compatible, the generic provider covers it. Implement both as `custom:` provider variants.

2. **WhatsApp in Rust**: Mature Rust WhatsApp libs are sparse. Start with Baileys (Node.js) subprocess for speed, rewrite to pure Rust later.

3. **iMessage on Linux/WSL2**: iMessage requires macOS. BlueBubbles needs a macOS host. This channel won't work on Linux/WSL2 natively. Deprioritize; document as macOS-only channel.

4. **Binary size vs features**: With all features enabled, binary may exceed 15MB (browser CDP, voice audio libs). Use cargo feature flags to let users build only what they need. Minimal build (CLI + OpenAI + SQLite) should be ~8-10MB.
