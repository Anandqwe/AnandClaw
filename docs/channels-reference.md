# Channels Reference

Channels are the I/O interfaces through which users interact with AnandClaw. Each channel implements the `Channel` trait and runs independently.

## CLI Channel

The default interactive channel. Reads from stdin, writes to stdout.

```toml
[channels.cli]
enabled = true
streaming = true   # Stream tokens as they arrive
```

Usage:
```bash
# Interactive mode
anandclaw agent

# Single message
anandclaw agent -m "What time is it?"
```

## Telegram

Bot API integration with long polling.

### Setup

1. Create a bot via [@BotFather](https://t.me/BotFather)
2. Set the token:
   ```bash
   export ANANDCLAW_TELEGRAM_BOT_TOKEN="123456:ABC..."
   ```
3. Enable in config:
   ```toml
   [channels.telegram]
   enabled = true
   bot_token_env = "ANANDCLAW_TELEGRAM_BOT_TOKEN"
   allowed_users = ["your_username"]   # Empty = allow all
   ```
4. Start the daemon:
   ```bash
   anandclaw daemon
   ```

### Features

- Text messages → agent response
- Voice messages → auto-transcribed (if voice tool enabled) → agent response
- Documents and images received as context
- Group chats: responds only when mentioned (`@YourBotName`)
- User allowlist by Telegram username or user ID

## Discord

Discord bot via Gateway WebSocket.

### Setup

1. Create a bot at [Discord Developer Portal](https://discord.com/developers/applications)
2. Enable "Message Content Intent" under Bot settings
3. Invite the bot to your server with appropriate permissions
4. Set the token:
   ```bash
   export ANANDCLAW_DISCORD_BOT_TOKEN="MTIz..."
   ```
5. Enable in config:
   ```toml
   [channels.discord]
   enabled = true
   bot_token_env = "ANANDCLAW_DISCORD_BOT_TOKEN"
   ```

### Features

- Responds to DMs and mentions in guilds
- Slash commands (if registered)
- Message splitting for responses >2000 chars

## WhatsApp

WhatsApp Web integration.

### Setup

1. Enable in config:
   ```toml
   [channels.whatsapp]
   enabled = true
   ```
2. Start the daemon — a QR code will be displayed in the terminal
3. Scan the QR code with WhatsApp on your phone

### Features

- Text messages → agent response
- Voice messages → auto-transcribed (if voice tool enabled)
- E.164 number allowlists for access control

### Notes

- Uses Baileys (Node.js) as a subprocess for WhatsApp Web protocol
- Requires Node.js installed on the system
- Session persisted in `~/.anandclaw/whatsapp-session/`

## WebChat (via Gateway)

Browser-based chat interface served by the gateway.

### Setup

1. Enable the gateway:
   ```toml
   [gateway]
   enabled = true
   host = "127.0.0.1"
   port = 8420
   ```
2. Start:
   ```bash
   anandclaw gateway
   ```
3. Open `http://localhost:8420` in your browser

### Features

- Real-time streaming via WebSocket
- Dark theme UI
- Dashboard with session info, provider status, memory stats
- Works alongside other channels simultaneously

## Channel Architecture

All channels share the same agent engine. Messages flow:

```
Channel.on_message()
    → AgentEngine.process()
        → Provider (LLM)
        → Tools (if needed)
    → Channel.send(response)
```

Multiple channels can run simultaneously via the daemon command. Each channel maintains its own message context but shares the underlying memory and tool systems.

## Security

- **Allowlists**: Telegram and WhatsApp support user allowlists. When set, only listed users can interact.
- **Denylists**: Not implemented at the channel level — use tool-level denylists for command/path restrictions.
- **Gateway**: Bind to `127.0.0.1` by default. Use Cloudflare Tunnel for remote access instead of exposing ports.
