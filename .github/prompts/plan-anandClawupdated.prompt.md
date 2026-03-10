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
 Codex OAuth  Telegram      Shell/File
 GH Copilot   WhatsApp      Browser
 OpencodeZen  Discord       Cron/Git
 Custom       CLI/WebChat   HTTP/Screenshot
              CLI/WebChat   Voice (TTS/STT)
                │           Skills (dynamic)
                │
           Memory System (trait)
           SQLite+FTS5+Vectors+Markdown
```

6 core traits: `Provider`, `Channel`, `Tool`, `MemoryBackend`, `TunnelProvider`, `Observer`

---

## Providers (Detailed — Based on OpenClaw's Implementation)

AnandClaw targets 3 first-class providers + a custom endpoint escape hatch:

### 1. OpenAI Codex (OAuth Subscription)

**How OpenClaw does it** (studied from `src/commands/openai-codex-oauth.ts`, `src/agents/auth-profiles/oauth.ts`):
- Provider ID: `openai-codex`
- API mode: `openai-codex-responses` (dedicated API, not standard completions)
- Base URL: `https://chatgpt.com/backend-api`
- Models: `gpt-5.3-codex`, `gpt-5.4`, etc.

**OAuth PKCE flow**:
1. Generate PKCE verifier + challenge + random `state`
2. Open browser to `https://auth.openai.com/oauth/authorize?...`
3. Listen on `http://127.0.0.1:1455/auth/callback` for redirect (or manual paste for headless)
4. Exchange code at `https://auth.openai.com/oauth/token`
5. Extract `accountId` from access token, store `{ access, refresh, expires, accountId }`

**AnandClaw implementation**:
- Rust PKCE flow via `reqwest` + `tokio::net::TcpListener` for callback
- Token storage in `~/.anandclaw/auth-profiles.toml` (encrypted with local key)
- Auto-refresh under `tokio::sync::Mutex` lock when token expires
- Usage tracking via `https://chatgpt.com/backend-api/wham/usage` with `Bearer` + `ChatGPT-Account-Id` header
- Fallback: if refresh fails, try cached access token directly (OpenClaw's `shouldUseOpenaiCodexRefreshFallback` pattern)

### 2. GitHub Copilot (All Variants)

**How OpenClaw does it** (studied from `src/providers/github-copilot-models.ts`, `src/agents/models-config.providers.ts`):
- Provider ID: `github-copilot`
- API mode: `openai-responses` (OpenAI-compatible with Copilot-specific headers)
- Auth: `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`
- Default models: `claude-sonnet-4.6`, `claude-sonnet-4.5`, `gpt-4o`, `gpt-4.1`, `gpt-4.1-mini`, `gpt-4.1-nano`, `o1`, `o1-mini`, `o3-mini`
- Token resolution via `github-copilot-token.ts` — auto-discovers Copilot API token
- Models from Copilot are accessed through the Copilot proxy, which routes to underlying providers (OpenAI, Anthropic, etc.)

**AnandClaw implementation**:
- `GithubCopilotProvider` implementing `Provider` trait
- Token resolution: check env vars → GitHub CLI (`gh auth token`) → VS Code token extraction
- Copilot API base URL with Copilot-specific auth headers
- Model catalog: hardcoded defaults + dynamic refresh via Copilot API
- Supports all Copilot model tiers (GPT, Claude, o-series via Copilot proxy)

### 3. OpenCode Zen (API Key)

**How OpenClaw does it** (studied from `src/commands/auth-choice.apply.api-providers.ts`):
- Provider ID: `opencode`
- Auth: `OPENCODE_API_KEY` / `OPENCODE_ZEN_API_KEY` (simple API key)
- Default model: `opencode/claude-opus-4-6`
- Multi-model proxy — provides access to Claude, GPT, Gemini, etc. through a single API key
- OpenAI-compatible API endpoint

**AnandClaw implementation**:
- `OpencodeZenProvider` implementing `Provider` trait
- Simple API key auth (no OAuth complexity)
- env var: `ANANDCLAW_OPENCODE_API_KEY` or `OPENCODE_API_KEY`
- OpenAI-compatible completions/responses endpoint
- Model list fetched from OpencodeZen API

### 4. Custom Provider (Escape Hatch)

- For any OpenAI-compatible endpoint (self-hosted, other providers)
- Configured via `[providers.custom]` in config.toml with `base_url`, `api_key`, `api_mode`
- Supports `openai-completions` and `openai-responses` API modes

### Auth Profile System (Shared Infrastructure)

Based on OpenClaw's `auth-profiles.json` pattern, AnandClaw stores all auth in `~/.anandclaw/auth-profiles.toml`:

```toml
[profiles."openai-codex:user@example.com"]
type = "oauth"
provider = "openai-codex"
access = "eyJ..."
refresh = "eyJ..."
expires = 1736160000000
account_id = "acct-..."

[profiles."github-copilot:default"]
type = "token"
provider = "github-copilot"
token = "gho_..."

[profiles."opencode:default"]
type = "api_key"
provider = "opencode"
key = "ozen_..."
```

**Provider rotation** (from OpenClaw's failover pattern):
- OAuth profiles tried first → API key profiles next
- Round-robin by `last_used` (oldest first)
- Cooldown with exponential backoff (1m → 5m → 25m → 1h cap)
- Profile rotation within a provider → then model fallback list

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
│   │       ├── auth.rs         — auth profile system (OAuth, token, API key)
│   │       ├── traits/
│   │       │   ├── provider.rs — Provider trait + AuthKind enum + ModelApi enum
│   │       │   ├── channel.rs  — Channel trait
│   │       │   ├── tool.rs     — Tool trait
│   │       │   ├── memory.rs   — MemoryBackend trait
│   │       │   ├── tunnel.rs   — TunnelProvider trait
│   │       │   └── observer.rs — Observer trait
│   │       └── ...
│   ├── providers/              — LLM provider implementations
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs          — provider registry + catalog
│   │       ├── codex.rs        — OpenAI Codex (OAuth PKCE, codex-responses API)
│   │       ├── codex_oauth.rs  — Codex OAuth flow (PKCE, token refresh, callback server)
│   │       ├── copilot.rs      — GitHub Copilot (all models via Copilot proxy)
│   │       ├── copilot_token.rs — Copilot token resolution (env, gh CLI, VS Code)
│   │       ├── opencode_zen.rs — OpencodeZen (API key, multi-model proxy)
│   │       ├── custom.rs       — Custom OpenAI-compatible endpoint
│   │       └── common.rs       — Shared HTTP client, SSE streaming, response parsing
│   ├── channels/               — channel implementations
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── cli.rs          — CLI stdin/stdout channel
│   │       ├── telegram.rs     — Telegram Bot API
│   │       ├── whatsapp.rs     — WhatsApp Web
│   │       ├── discord.rs      — Discord bot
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
3. **CLI framework** — `clap` subcommands: `onboard`, `agent`, `gateway`, `daemon`, `status`, `doctor`, `migrate openclaw`, `models list/status/set`
4. **Auth profile system** — Shared auth infrastructure: OAuth token store + refresh, API key encryption with local secret key, profile rotation (oldest-first round-robin), cooldown with exponential backoff. Auth file: `~/.anandclaw/auth-profiles.toml`
5. **Provider trait + all providers** *(parallel with 3)* — Define `Provider` trait (`chat_completion()`, `stream_completion()`, `list_models()`, `auth() -> AuthKind`), `ModelApi` enum (`CodexResponses`, `OpenAIResponses`, `OpenAICompletions`). Implement:
   - **OpenAI Codex** — OAuth PKCE flow (browser → localhost callback → token exchange), `codex-responses` API against `chatgpt.com/backend-api`, auto token refresh, usage tracking
   - **GitHub Copilot** — Token resolution from env/`gh` CLI/VS Code, OpenAI Responses API with Copilot headers, full model catalog (GPT, Claude, o-series via Copilot proxy)
   - **OpencodeZen** — API key auth, OpenAI-compatible endpoint, multi-model proxy
   - **Custom** — Any OpenAI-compatible endpoint with configurable base URL + API key
6. **Agent engine** — Core conversation loop: system prompt assembly, tool-calling loop (LLM → extract tools → execute → feed back), streaming, context window management + session pruning, model failover (profile rotation → fallback model list)

**Verification**: `cargo build --release` binary <15MB, `anandclaw --help` <50ms, `anandclaw onboard` sets up Codex OAuth / Copilot / OpencodeZen, `anandclaw agent -m "Hello"` gets response, `anandclaw models status` shows auth + provider info

---

### Phase 2: Memory & Identity

7. **Memory system** — `MemoryBackend` trait (`store()`, `recall()`, `search()`, `delete()`). SQLite backend with FTS5 (BM25 keyword search), vector embeddings as BLOBs (cosine similarity), markdown backend, hybrid weighted merge search. Embedding via `EmbeddingProvider` trait (OpenAI, custom URL, local `fastembed-rs`). Auto-save/recall agent tools
8. **Identity system** *(parallel with 7)* — Markdown identity files: `IDENTITY.md`, `SOUL.md`, `USER.md`, `AGENTS.md`. Workspace at `~/.anandclaw/workspace/`. System prompt construction from identity files, template support

**Verification**: Agent remembers facts across sessions, identity personality reflected in responses, `sqlite3 ~/.anandclaw/memory.db` shows FTS5 index

---

### Phase 3: Channels

9. **Channel trait + CLI channel** — `Channel` trait (`start()`, `send()`, `on_message()`, `stop()`). CLI channel (stdin/stdout) as simplest implementation. Message routing: inbound → agent engine → outbound. Allowlist/denylist per channel
10. **Telegram channel** — Bot API via `reqwest` (long polling + webhook). Message splitting, media support (images, documents, voice), group support with mention gating, allowlist by username/user ID
11. **WhatsApp channel** *(parallel with 10)* — WhatsApp Web mode via Baileys subprocess (initial), QR pairing flow, E.164 number allowlists
12. **Discord channel** *(parallel with 10)* — Bot via Discord Gateway WebSocket, slash commands + text commands, guild/DM routing


**Verification**: Telegram bot replies with AI, CLI interactive mode with streaming, WhatsApp QR pairing, Discord bot responds to mentions

---

### Phase 4: Tools

15. **Core tools** — `Tool` trait (`name()`, `description()`, `schema()`, `execute()`). Shell (with allowlist/denylist, timeout, workspace scoping), file (read/write/edit/list), memory (save/recall/search/forget), HTTP request, git (status/diff/commit/log)
16. **Browser tool** — CDP via `chromiumoxide` crate. Navigate, screenshot, extract text, click, type. Domain allowlist
17. **Cron/scheduler tool** — In-process scheduler (no external cron), TOML-based task definitions, `anandclaw cron add/list/remove`
18. **Screenshot tool** *(parallel with 16)* — Screen capture via platform APIs or headless browser

**Verification**: Agent runs shell commands, reads/writes files, browses URLs, cron tasks fire and send to channels

---

### Phase 5: Gateway & Web UI

19. **Gateway HTTP/WS server** — `axum` on configurable port. REST: `/health`, `/pair`, `/webhook`, `/api/v1/*`. WebSocket control plane for sessions/tools/events. Pairing code exchange. Cloudflare Tunnel via `cloudflared` subprocess. OAuth callback endpoint at `/auth/callback` for Codex login
20. **Web UI** — Embedded static assets (`include_dir!`). WebChat (real-time via WebSocket), dashboard (sessions, provider status, memory stats, channel health), config editor, logs viewer. Frontend: Vanilla JS + Preact (~3KB), no heavy frameworks

**Verification**: `anandclaw gateway` starts, `/health` responds, WebChat works in browser, dashboard shows live info, Cloudflare tunnel exposes for Telegram webhooks

---

### Phase 6: Voice & Advanced Features

21. **Voice I/O** — STT: Whisper API (via Codex/Copilot/OpencodeZen) or local `whisper.cpp` via FFI. TTS: OpenAI TTS (via same providers), system fallback. Audio capture via `cpal`. Voice messages in Telegram/WhatsApp auto-transcribed
22. **Skills/plugin system** — Skill manifest: `skill.toml` + `SKILL.md`. Skill tools loaded dynamically. `anandclaw skills install/list/remove/audit`. Security audit: block symlinks, unsafe shell patterns. Open-skills directory (opt-in)
23. **OpenClaw migration** *(parallel with 22)* — `anandclaw migrate openclaw` command. Import config (JSON→TOML), identity files, workspace, credentials, auth profiles. Dry-run mode. Map OpenClaw's `auth-profiles.json` → AnandClaw's `auth-profiles.toml`
24. **Multi-agent session system** — Session registry with isolated agent instances. `sessions_list`, `sessions_send`, `sessions_history` tools. `delegate` tool for agent-to-agent. Per-session model/provider overrides. Group→session routing

**Verification**: Voice message → transcription → AI → TTS reply, skills load and extend agent capabilities, migration from OpenClaw works (including auth profiles), multi-agent delegation functional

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
| Providers | Codex OAuth + GH Copilot + OpencodeZen + Custom only | Focused scope — no Ollama/Claude/Gemini/OpenRouter clutter. Copilot already proxies to Claude/GPT/o-series. OpencodeZen proxies to multiple models. Custom endpoint covers everything else |
| Auth system | OpenClaw-compatible profile rotation + failover | Proven pattern: OAuth first → API key → round-robin → exponential backoff cooldown |

---

## Further Considerations

1. **Copilot gives you everything**: GitHub Copilot acts as a proxy to GPT-4o, GPT-4.1, Claude Sonnet 4.5/4.6, o1, o3-mini, etc. Combined with OpencodeZen (which also proxies multiple models), you effectively have access to all major models without needing direct Anthropic/Google/OpenRouter integrations. If you ever need direct provider access later, the `Custom` provider covers any OpenAI-compatible endpoint.

2. **WhatsApp in Rust**: Mature Rust WhatsApp libs are sparse. Start with Baileys (Node.js) subprocess for speed, rewrite to pure Rust later.

3. **Binary size vs features**: With all features enabled, binary may exceed 15MB (browser CDP, voice audio libs). Use cargo feature flags to let users build only what they need. Minimal build (CLI + providers + SQLite) should be ~8-10MB.
