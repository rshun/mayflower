# Mayflower — 跨平台多 Bot 桌面工作台

[English](./README.md) | **简体中文**

基于 **Tauri 2 + Vue 3 + TypeScript** 构建的跨平台桌面客户端（支持 **Windows / macOS**），免注册第三方 IM，本机直连多个 `agent-bot` 实例，提供现代化轻 3D 界面、类 Telegram / Discord 交互体验，以及「默认群组 → 工作项目 → 话题」三级结构化研发工作流。

---

## 核心特性

- **现代轻 3D 视觉、6 套主题配色与明/暗/自动三态模式**
  - 顶部栏一键切换 **明亮**、**柔和暗色（久看不压抑）** 与 **跟随系统（自动）** 三态亮度，并内置 **6 套精选配色主题**（五月花海蓝、松林翡翠、琥珀暖砂、樱雾玫瑰、星云紫晶、极简石墨）。
  - 采用克制柔和的立体浮雕层次、微高光内描边与自适应明暗主题的代码块语法高亮。
- **本地 `agent-bot` 零配置自动发现与实例运维控制台**
  - 启动时（或点击侧边栏 `🔍 扫描本机`）自动读取 `%LOCALAPPDATA%\AgentBot\instances.json`（Windows）或 `~/.local/share/agent-bot-instances/instances.json`（macOS / Linux），并由 Rust 后端在本地安全读取各实例 `.env` 中的 `DESKTOP_TOKEN` 与端口，免手动填口令即可接入。
  - **界面一键运维**：支持离线实例后台无黑框拉起（`CREATE_NO_WINDOW`）、在线优雅停机与平滑重启、免管理员权限切换开机自启动、一键触发 `/mcp` 列表与握手诊断、弹窗实时查看 `bot.log` 尾部日志，以及在线检查并一键原子升级 `agent-bot` 核心与底层引擎 CLI。
- **本地多 Bot 直连与隔离私聊**
  - 支持添加/编辑/删除本地 `127.0.0.1` `agent-bot` 实例（名称、Emoji 头像、主题色、端口、认证 Token），支持一键测速与在线状态实时展示。
  - 单 Bot 1v1 私聊与群组话题上下文完全隔离。
- **「默认群组 → 工作项目 → 话题」三级工作区**
  - **读取并批量导入本机 AI 项目**：点击侧边栏 `📥 导入` 可自动扫描本机 **Claude Code**（`~/.claude/projects`）、**Codex**（`~/.codex`）及任意指定开发总目录下的既有项目，自动识别技术栈与 AI 规则文件并支持勾选批量导入。
  - **72+ 分类图标库**：工作项目与下属话题均支持 4 大分类共 72 个精选图标 + 任意 Emoji 自定义输入，6 列自适应面板不越界。
  - **项目归档、删除与导出 JSON**：支持一键归档/恢复、带二次确认的项目与话题移除（仅清理工作台记录，绝不触碰本机磁盘代码目录），或将整个工作项目及脱敏历史会话导出为 `.json` 文件。
  - **多 Bot 协同模式**：支持切换 `roundtable`（智能圆桌依次补充）与 `mention`（仅 `@点名` 或发 `/discuss` 触发圆桌）。
  - **目录边界与并发写锁**：项目级绑定本机工作目录、共享背景说明及可写目录白名单，并提供同项目多话题并发写文件互斥锁与冲突接管提醒。
- **Telegram / Discord 风格输入框菜单与高可靠性**
  - **`/` 斜杠命令菜单与 `＋` 快捷动作菜单**：输入 `/` 或点击输入框左下角 `/ 菜单` 即可呼出 `agent-bot` 完整指令面板（支持关键词过滤、`↑`/`↓`/`Tab`/`Enter`/`Esc` 键盘导航及 `↵ 发送` 一键执行）；点击 `＋` 可快捷上传图片/文件、插入 Markdown 代码块、`@点名` 群内 Bot 或发起 `/discuss` 圆桌讨论。
  - 支持 Markdown 渲染、代码一键复制、引用回复、本地 SQLite WAL 持久化与历史消息关键词搜索。
  - 桌面端零限流实时进度卡片（明确区分 `正在取消` 与 `已取消`）、Inline Buttons 幂等防抖回调、拖拽/粘贴发送附件、休眠唤醒 `seq_id` 自动增量补拉与中文输入法（IME）组字稳定保护。

---

## 生成 `DESKTOP_TOKEN` 与配对 `agent-bot`

`DESKTOP_TOKEN` 无需向任何第三方平台申请，由你在本机生成一串高强度随机密钥，用于保护本地 `127.0.0.1` 上的 `agent-bot` 桌面接口。

### 1. 生成 64 位随机十六进制 Token（任选其一）

```powershell
# Windows PowerShell（系统密码学安全随机数）
$b = New-Object byte[] 32; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); ($b | ForEach-Object { $_.ToString("x2") }) -join ""
```

```bash
# Python（Windows / macOS / Linux 通用）
python -c "import secrets; print(secrets.token_hex(32))"

# Node.js
node -e "console.log(require('crypto').randomBytes(32).toString('hex'))"

# OpenSSL（macOS / Linux）
openssl rand -hex 32
```

### 2. 配套 `agent-bot` 启动示例（Codex + Antigravity 双实例联调）

> 以下配置仅使用占位符，请替换为本机生成的随机 Token 与实际路径，切勿将真实凭据提交到仓库。

**实例 1：Codex（端口 `18791`）**

```env
BOT_ENGINE=codex
DESKTOP_LISTEN=127.0.0.1:18791
DESKTOP_TOKEN=your_codex_desktop_token_here
DESKTOP_BOT_NAME=Codex
DESKTOP_BOT_HANDLE=codex
DATA_DIR=./data-codex
GROUP_BUS_DIR=./shared-group-bus
```

**实例 2：Antigravity（端口 `18792`）**

```env
BOT_ENGINE=antigravity
DESKTOP_LISTEN=127.0.0.1:18792
DESKTOP_TOKEN=your_antigravity_desktop_token_here
DESKTOP_BOT_NAME=Antigravity
DESKTOP_BOT_HANDLE=antigravity
DATA_DIR=./data-antigravity
GROUP_BUS_DIR=./shared-group-bus
```

启动 `agent-bot` 后，在 Mayflower 左侧添加或编辑对应 Bot 实例，填入相同端口与 `DESKTOP_TOKEN`，点击 **「测试连接」** 验证通过后保存即可。

---

## 本地开发与打包

```bash
# 1. 安装前端依赖（需用户确认后执行）
npm install

# 2. 启动桌面端开发模式（Tauri 2 + Vite）
npm run tauri:dev

# 3. 仅运行 TypeScript 类型检查与前端构建
npm run build

# 4. 运行 Rust / SQLite 后端单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 5. 打包 Windows / macOS 原生安装包
npm run tauri:build
```

## 开源许可

本项目基于 [MIT License](./LICENSE) 开源。
