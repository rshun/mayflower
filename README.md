# Mayflower — Cross-Platform Multi-Bot Desktop Workbench

**English** | [简体中文](./README.zh-CN.md)

**Mayflower** is a modern, tactile cross-platform desktop workbench built with **Tauri 2 + Vue 3 + TypeScript** (supporting **Windows** and **macOS**). It connects directly to multiple local `agent-bot` instances over `127.0.0.1` without requiring any third-party IM registration, offering a Telegram/Discord-inspired experience and a structured **"Default Group → Work Project → Topic"** engineering workflow.

---

## Key Features

- **Modern Tactile 3D Interface & Adaptive Themes**
  - Switch seamlessly between **Light**, **Soft Dark** (twilight slate-navy, gentle on the eyes), and **System (Auto)** appearance modes.
  - Subtle layered 3D elevation, inner rim highlights, and theme-adaptive code syntax highlighting.
- **Direct Local Multi-Bot Connections & Isolated 1-on-1 DMs**
  - Add, edit, or remove local `127.0.0.1` `agent-bot` instances (name, emoji avatar, theme color, port, `DESKTOP_TOKEN`) with live online/offline status and latency probing.
  - 1-on-1 Direct Messages are completely isolated from group topics and other bots.
- **Structured "Default Group → Work Project → Topic" Workspace**
  - **Custom Icons**: Assign custom icons to both Work Projects and Topics with 1-click quick icon pickers.
  - **Project Archive & JSON Export**: Click any project to archive/unarchive it or export the entire project (metadata, topics, and credential-scrubbed chat history) to a portable `.json` file.
  - **Collaboration Modes**: Switch the group between `roundtable` (multi-bot sequential relay) and `mention` (`@bot` targeted replies or `/discuss` roundtables).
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

Start your `agent-bot` instance(s), open **Mayflower**, add or edit each Bot with the matching port and `DESKTOP_TOKEN`, click **Test Connection**, and save.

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
