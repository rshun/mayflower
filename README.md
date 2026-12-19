# Moonstone — Cross-Platform Multi-Bot Desktop Workbench

**English** | [简体中文](./README.zh-CN.md)

**Moonstone** (formerly *Mayflower*) is a modern, tactile cross-platform desktop workbench built with **Tauri 2 + Vue 3 + TypeScript** (supporting **Windows** and **macOS**). It connects directly to multiple local `agent-bot` instances over `127.0.0.1` without requiring any third-party IM registration, offering a Telegram/Discord-inspired experience and a structured **"Default Group → Work Project → Topic"** engineering workflow.

> **Seamless migration from Mayflower**: On first launch, Moonstone automatically performs a copy-only, non-destructive migration of your legacy SQLite database (`dev.mayflower.workbench/mayflower.db` → `dev.moonstone.workbench/moonstone.db` via `VACUUM INTO`), encrypted API/bot secrets (Windows DPAPI re-encryption; macOS Keychain lazy fallback), usage ledger, and `~/.mayflower` extensions directory into `~/.moonstone`. Legacy files are never deleted, and historical `mayflower.*` export/sync bundles remain readable.

---

## Key Features

- **Modern Tactile 3D Interface & Multi-Palette Adaptive Themes**
  - Switch seamlessly between **Light**, **Soft Dark** (gentle on the eyes), and **System (Auto)** brightness modes, combined with **6 curated color palettes** (*Moonstone Blue*, *Forest Emerald*, *Warm Amber*, *Sakura Rose*, *Nebula Violet*, and *Minimal Graphite*).
  - Subtle layered 3D elevation, inner rim highlights, and theme-adaptive code syntax highlighting.
- **On-Demand Local Bot Discovery & Lifecycle Console**
  - Does not auto-scan local instances on startup; clicking `🔍 扫描本机` in the sidebar discovers locally installed `agent-bot` instances from `%LOCALAPPDATA%\AgentBot\instances.json` (Windows) or `~/.local/share/agent-bot-instances/instances.json` (macOS / Linux) and securely loads `DESKTOP_TOKEN` from each instance's local `.env` without manual copy-paste.
  - **1-Click Lifecycle & Operations**: Start offline bots silently in the background (`CREATE_NO_WINDOW`), gracefully shut down or smoothly restart online bots, toggle user-level boot auto-start, run 1-click `/mcp` diagnostics, preview live `bot.log` output, and check/trigger atomic online upgrades for both `agent-bot` and its underlying CLI (`Codex`, `Antigravity`, etc.).
- **Direct Local Multi-Bot Connections & Isolated 1-on-1 DMs**
  - Add, edit, or remove local `127.0.0.1` `agent-bot` instances (name, emoji avatar, theme color, port, `DESKTOP_TOKEN`) with live online/offline status and latency probing.
  - 1-on-1 Direct Messages are completely isolated from group topics and other bots.
- **Structured "Default Group → Work Project → Topic" Workspace**
  - **Import Existing Local AI Projects**: Read and batch-import existing projects from **Claude Code** (`~/.claude/projects`), **Codex** (`~/.codex`), or any local workspace parent folder with automatic tech-stack and AI rule detection.
  - **72+ Categorized Icons**: Assign custom icons to both Work Projects and Topics from 4 categorized tabs (72 presets + custom emoji input).
  - **Project Archive, Deletion & JSON Export**: Archive/unarchive, safely remove projects or topics from the workbench (never touching files on disk), or export the entire project (metadata, topics, and credential-scrubbed chat history) to a portable `.json` file.
- **Multi-Bot Modes & Integrations**:
  - Connect to local `127.0.0.1` `agent-bot` instances with explicit `@mention` or ordered multi-Bot comparison chips in group topics (defaults to **Sequential** `1 → 2 → 3` replies in selection order, with a quick switch to **Parallel**).
  - **Collapsible "Bot DMs" Section**: Fold/expand the private Bot list with aggregated unread badges for faster access to the default group and work projects.
  - **Local Official CLI Direct Mode**: Invoke locally authenticated official CLIs (`Codex`, `Antigravity`, `Grok`, `OpenCode`) with streaming output, collapsible reasoning, duration & token usage metadata, and model listing/switching. When headless mode blocks an unapproved interactive tool prompt, Moonstone never bypasses permissions — it automatically retries once in stricter read-only mode and discloses the skipped tools.
  - **OpenAI-Compatible & DeepSeek API Mode**: Enter API keys in the UI (protected with native OS encryption), configure custom Base URLs, stream responses via SSE, view collapsible reasoning blocks, fetch `/models` lists, and switch models in the chat header.
  - **Project & Topic Model Overrides & Group Bot Tints**: Configure models independently per project or per DM/group topic (`Topic > Project > Bot Default` precedence), and distinguish bots at a glance in group chats with adaptive per-bot bubble tints across Light/Dark modes and all 6 palettes.
  - **Shared-Directory Skills & MCP Extensions**: Manage shared `skills/` directory pointers via `~/.moonstone/extensions.json` (preconfigured for `~/.gemini/config/skills`, `~/.agents/skills`, `~/.moonstone/skills`, plus project `.agents/skills`) and standard `mcp_config.json` (one-click switch to `~/.gemini/config/mcp_config.json`), attach Skills on demand in the composer, probe Stdio / Streamable HTTP MCP servers, and run OpenAI tool-calling loops for HTTP API bots (with `env`/`headers` kept strictly inside Rust and redacted from UI/logs).
  - **Productivity Enhancements**: Filter chat view by one or more AI bots, floating **Back to Top / Jump to Bottom** controls, two-column wide Project editor with an expanded right-hand background panel, context reset dividers, Bot/chat-level System Prompt presets, opt-in project background injection, text/code/log & image attachments (Vision + Codex `-i`), one-click regenerate / switch-Bot reply / edit-resend, and `Ctrl+K` / `Cmd+K` global quick switcher.
  - **Directory Boundaries & Write Mutex**: Bind local working directories, shared project background notes, and writable directory boundaries per project, with automatic write-lock conflict protection across concurrent topics.
- **Telegram & Discord Style Composer & Reliability**
  - **`/` Slash Command Palette & `+` Quick Action Menu**: Type `/` or click `/ 菜单` to browse, filter, keyboard-navigate (`↑`/`↓`/`Tab`/`Enter`/`Esc`), or one-click send `agent-bot` commands (`/status`, `/model`, `/new`, `/discuss`, `/mcp`, `/bg`, `/task`, etc.); click `＋` to upload files, insert code fences, or `@mention` bots.
  - Rich Markdown rendering, one-click code copy, reply quotes, local SQLite WAL persistence, and full-text message search.
  - Zero-throttle real-time progress cards with explicit `Cancelling` vs. `Cancelled` states, idempotent inline callback buttons, drag-and-drop image/file attachments, and automatic `seq_id` catch-up after sleep or network recovery.

---

## Generating `DESKTOP_TOKEN` & Pairing `agent-bot`

`DESKTOP_TOKEN` is a local shared secret (Bearer token) that you generate yourself to protect your local `127.0.0.1` `agent-bot` endpoints.

### 1. Generate a 64-char random hex token (pick any command)

```bash
# Python (Windows / macOS / Linux)
python -c "import secrets; print(secrets.token_hex(32))"

# Node.js
node -e "console.log(require('crypto').randomBytes(32).toString('hex'))"

# OpenSSL (macOS / Linux)
openssl rand -hex 32
```

```powershell
# Windows PowerShell (CSPRNG)
$b = New-Object byte[] 32; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); ($b | ForEach-Object { $_.ToString("x2") }) -join ""
```

### 2. Configure `agent-bot` instances (Dual-Engine Example: Codex + Antigravity)

> All tokens below are placeholders. Replace them with your locally generated random tokens and never commit real credentials.

**Instance 1: Codex (`127.0.0.1:18791`)**

```env
BOT_ENGINE=codex
DESKTOP_LISTEN=127.0.0.1:18791
DESKTOP_TOKEN=your_codex_desktop_token_here
DESKTOP_BOT_NAME=Codex
DESKTOP_BOT_HANDLE=codex
DATA_DIR=./data-codex
GROUP_BUS_DIR=./shared-group-bus
```

**Instance 2: Antigravity (`127.0.0.1:18792`)**

```env
BOT_ENGINE=antigravity
DESKTOP_LISTEN=127.0.0.1:18792
DESKTOP_TOKEN=your_antigravity_desktop_token_here
DESKTOP_BOT_NAME=Antigravity
DESKTOP_BOT_HANDLE=antigravity
DATA_DIR=./data-antigravity
GROUP_BUS_DIR=./shared-group-bus
```

Start your `agent-bot` instance(s), open **Moonstone**, add or edit each Bot with the matching port and `DESKTOP_TOKEN`, click **Test Connection**, and save.

---

## Privacy, Security & Compliance

1. **Direct Local Execution — No Third-Party Relay**: Moonstone is a local-only desktop workbench. API mode connects directly from your machine to the configured HTTPS endpoint (or local loopback `http://127.0.0.1` / `localhost`). Direct CLI mode spawns locally installed official CLI binaries directly from Rust without any Moonstone relay server.
2. **API Key Protection & Isolation**:
   - API keys entered in the UI and local `agent-bot` `DESKTOP_TOKEN` values are protected by native OS security mechanisms (Windows DPAPI `CryptProtectData` in `app_data_dir/secrets/` with strict namespace isolation, or macOS Keychain via `/usr/bin/security -i`) and are never written in plaintext to `localStorage`, SQLite, JSON exports, or logs. Deleting a Bot removes its stored secret.
   - The sidebar footer includes both an explicit **Check Updates** button and an **Auto-Check Updates** toggle.
   - Environment variable mode (`*_API_KEY` / `*_BASE_URL`) remains supported. HTTP credentials are passed via system `curl` stdin (never in process arguments), and foreign `*_API_KEY` / `*_BASE_URL` variables are scrubbed from child environments when spawning local direct CLIs.
   - Changing the Base URL of an API Bot that already has a stored key requires explicit confirmation to prevent accidental credential exfiltration.
3. **Outbound Scope, Confirmation & Billing Risk**:
   - In API and direct CLI modes, Moonstone sends only the current message text, explicit reply quotes, and recent turns in the current topic scoped to that specific Bot — never attachments, project files, or unrelated group chat history.
   - A confirmation dialog appears before the first message to an external API / direct CLI Bot (rememberable per Bot), and every time a group message quotes another Bot's reply to an external / direct Bot.
   - External model requests may incur usage charges and be retained under the provider's policies. Clicking **Stop/Cancel** terminates local waiting and kills the local subprocess, **which does not guarantee that the remote provider halts generation or billing**.
4. **Direct CLI Permission Boundaries**:
   - Direct CLIs run inside the project's bound read-only directory (or an isolated Moonstone directory when unbound) under read-only / `plan` flags (`codex --sandbox read-only`, `agy --mode plan --sandbox`, `grok --permission-mode plan`, `opencode --agent plan`) without bypassing interactive approvals or exposing write permissions.
   - Direct CLIs **are permitted to reuse global Skills and MCP servers configured in your local CLI environment**, so effective tool access, network calls, and logging depend on your local CLI settings and provider policies. If headless execution blocks an interactive approval prompt, Moonstone retries once with stricter read-only flags and appends a transparent notice naming the skipped tools.
   - **Ordered Comparison & Context Boundaries**: In sequential mode, whether subsequent Bots see earlier Bots' replies is strictly governed by the **Share Group Context** toggle; clicking **Stop/Cancel** immediately clears any unstarted queued Bots as well as cancelling the active turn.
5. **Third-Party Trademarks & Terms**: `Codex`, `Antigravity`, `Grok`, `OpenCode`, `DeepSeek`, and related marks belong to their respective owners. Moonstone is an independent client with no affiliation or endorsement. Use only accounts, keys, models, and extensions you are authorized to access under each provider's terms.

---

## Local Development & Packaging

```bash
# 1. Install frontend dependencies (run after user confirmation)
npm install

# 2. Launch Tauri 2 + Vite desktop development mode
npm run tauri:dev

# 3. Run TypeScript type-check and frontend production build
npm run build

# 4. Run Rust / SQLite backend unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# 5. Build native Windows / macOS installer bundles
npm run tauri:build
```

## License

Released under the [MIT License](./LICENSE).
