# Moonstone — 跨平台多 Bot 桌面工作台

[English](./README.md) | **简体中文**

基于 **Tauri 2 + Vue 3 + TypeScript** 构建的跨平台桌面客户端（原名 *Mayflower*，支持 **Windows / macOS**），免注册第三方 IM，本机直连多个 `agent-bot` 实例，提供现代化轻 3D 界面、类 Telegram / Discord 交互体验，以及「默认群组 → 工作项目 → 话题」三级结构化研发工作流。

> **旧版 Mayflower 无损自动迁移**：首次启动 Moonstone 时，会自动以**只复制、不删除旧文件**的方式迁移历史 SQLite 数据库（`dev.mayflower.workbench/mayflower.db` → `dev.moonstone.workbench/moonstone.db`，通过 `VACUUM INTO` 合并 WAL）、加密密钥（Windows DPAPI 重加密；macOS Keychain 按需懒回退）、用量账本与 `~/.mayflower` 扩展目录至 `~/.moonstone`，同时向下兼容历史 `mayflower.*` 导出包与同步数据。

---

## 核心特性

- **现代轻 3D 视觉、6 套主题配色与明/暗/自动三态模式**
  - 顶部栏一键切换 **明亮**、**柔和暗色（久看不压抑）** 与 **跟随系统（自动）** 三态亮度，并内置 **6 套精选配色主题**（月光石蓝、松林翡翠、琥珀暖砂、樱雾玫瑰、星云紫晶、极简石墨）。
  - 采用克制柔和的立体浮雕层次、微高光内描边与自适应明暗主题的代码块语法高亮。
- **本地 `agent-bot` 按需发现与实例运维控制台**
  - 启动时不自动读取本地实例；点击侧边栏 `🔍 扫描本机` 时才手动读取 `%LOCALAPPDATA%\AgentBot\instances.json`（Windows）或 `~/.local/share/agent-bot-instances/instances.json`（macOS / Linux），并由 Rust 后端在本地安全读取各实例 `.env` 中的 `DESKTOP_TOKEN` 与端口，免手动填口令即可接入。
  - **界面一键运维**：支持离线实例后台无黑框拉起（`CREATE_NO_WINDOW`）、在线优雅停机与平滑重启、免管理员权限切换开机自启动、一键触发 `/mcp` 列表与握手诊断、弹窗实时查看 `bot.log` 尾部日志，以及在线检查并一键原子升级 `agent-bot` 核心与底层引擎 CLI。
- **本地多 Bot 直连与隔离私聊**
  - 支持添加/编辑/删除本地 `127.0.0.1` `agent-bot` 实例（名称、Emoji 头像、主题色、端口、认证 Token），支持一键测速与在线状态实时展示。
  - 单 Bot 1v1 私聊与群组话题上下文完全隔离。
- **「默认群组 → 工作项目 → 话题」三级工作区**
  - **读取并批量导入本机 AI 项目**：点击侧边栏 `📥 导入` 可自动扫描本机 **Claude Code**（`~/.claude/projects`）、**Codex**（`~/.codex`）及任意指定开发总目录下的既有项目，自动识别技术栈与 AI 规则文件并支持勾选批量导入。
  - **72+ 分类图标库**：工作项目与下属话题均支持 4 大分类共 72 个精选图标 + 任意 Emoji 自定义输入，6 列自适应面板不越界。
  - **项目归档、删除与导出 JSON**：支持一键归档/恢复、带二次确认的项目与话题移除（仅清理工作台记录，绝不触碰本机磁盘代码目录），或将整个工作项目及脱敏历史会话导出为 `.json` 文件。
- **多 Bot 协同与接入方式**：
  - 支持接入本地 `127.0.0.1` `agent-bot` 实例，群聊支持 `@点名` 以及输入框上方多选排序对比（默认按勾选顺序 `1 → 2 → 3` 依次回复，也可切换为并发对比）。
  - **可折叠「Bot 私聊」分组**：侧边栏支持一键折叠/展开所有 Bot 私聊列表并汇总未读角标，直达默认群组与工作项目。
  - **本机官方 CLI 直连**：支持调用本机已登录的官方 CLI（`Codex`、`Antigravity`、`Grok`、`OpenCode`），支持流式输出、思考过程折叠、耗时与 Token 统计、模型切换与枚举；当无交互只读模式拦截未预授权的 Skill/MCP 工具审批时，不跳过权限，而是自动切换纯只读降级重试并透明说明。
  - **OpenAI 兼容 & DeepSeek API**：支持界面输入 API 密钥（系统原生加密保存，不落明文）及自定义 Base URL、SSE 流式逐字渲染、推理思考折叠、`/models` 拉取与切换，同时兼容环境变量模式。
  - **项目与话题级模型覆盖、群聊气泡配色**：支持按「话题 > 项目 > Bot 默认」三级优先级为私聊与群聊项目/话题独立指定模型；群聊中自动为不同 Bot 的消息气泡与进度卡片叠加柔和区分底色（自适应明/暗主题与 6 套配色）。
  - **通用目录 Skill & MCP 扩展**：通过 `~/.moonstone/extensions.json` 指针配置通用 `skills/` 目录列表（预设关联 `~/.gemini/config/skills`、`~/.agents/skills`、`~/.moonstone/skills` 并自动扫描项目 `.agents/skills`）与标准 `mcp_config.json`（支持一键指向 `~/.gemini/config/mcp_config.json`），支持输入框按需挂载 Skill、Stdio / Streamable HTTP MCP 服务探测及 HTTP API Bot 自动工具调用闭环（敏感 `env`/`headers` 仅保留在 Rust 后端，前端脱敏）。
  - **效率与工作流增强**：支持消息区按一个或多个 AI 筛选回复、「回到顶部 / 回到底部」快捷悬浮按钮、双栏宽屏项目背景编辑器、「🧹 新上下文」分隔线、会话/Bot 级 System Prompt 角色预设、项目话题按需带入项目背景、文本/代码/日志与图片附件（Vision + Codex `-i`）、一键重答/换 Bot 重答/编辑重发，以及 `Ctrl+K` / `Cmd+K` 全局快速跳转。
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

启动 `agent-bot` 后，在 Moonstone 左侧添加或编辑对应 Bot 实例，填入相同端口与 `DESKTOP_TOKEN`，点击 **「测试连接」** 验证通过后保存即可。

---

## 隐私、安全与合规披露

1. **纯本机直连、无第三方中转**：Moonstone 是纯本地桌面客户端。API 模式由本机直接向你填写的 HTTPS 接口（或本机回环 `http://127.0.0.1` / `localhost`）发起请求；本机 CLI 直连模式由 Rust 后端直接以子进程方式调用你本机已安装的官方 CLI，绝不经过任何 Moonstone 中转服务器。
2. **API 密钥保护与最小隔离**：
   - 界面输入的 API 密钥与本地 `agent-bot` 的 `DESKTOP_TOKEN` 均通过操作系统原生凭据能力保护（Windows 使用 DPAPI `CryptProtectData` 加密后存放于应用数据目录 `secrets/`，其中外部密钥与本地令牌采用独立命名空间隔离；macOS 通过 `/usr/bin/security -i` 写入系统 Keychain），绝不以明文写入 `localStorage`、SQLite、JSON 导出或日志；删除 Bot 时同步清理对应密钥。
   - 侧边栏底部提供「自动查更新: 开/关」与手动「检查更新」按钮；关闭自动查更新后仅在手动点击时访问 GitHub Releases。
   - 兼容保留环境变量模式（`*_API_KEY` / `*_BASE_URL`）。发起请求时密钥仅通过系统 `curl` 的标准输入传递，不出现在命令行参数中；启动本机直连 CLI 子进程时会自动清理与当前 CLI 无关的 `*_API_KEY` / `*_BASE_URL` 环境变量，防止跨 Bot 密钥泄露。
   - 修改兼容接口 Base URL 时若已存在加密密钥，界面会强制二次确认，防止密钥误发至未受信任地址。
3. **外发内容、首次确认与计费风险**：
   - 外部 API 与直连 CLI 模式下，Moonstone 仅发送当前用户文字、显式引用以及**本话题中与该 Bot 相关的近期对话**，不会发送附件、不会主动扫描项目目录，也不会将无关群聊历史外发给未被 `@点名` 的 Bot。
   - 首次向外部 API / 直连 Bot 发送消息前会弹窗确认（可按 Bot 记住），群聊中引用其他 Bot 回复后再发给外部/直连模型时每次都会再次显式提醒。
   - 外部模型调用可能产生费用或被服务商留存日志；点击「中断」仅立即终止本机等待并杀死本地子进程，**无法保证远端服务立即停止生成或停费**。
4. **本机直连 CLI 权限边界**：
   - 直连 CLI 在项目绑定的只读工作目录（未绑定时为 Moonstone 独立临时目录）中以只读 / `plan` 模式运行（`codex --sandbox read-only`、`agy --mode plan --sandbox`、`grok --permission-mode plan`、`opencode --agent plan`），**不绕过权限审批，也不开放项目写入权限**。
   - 为兼顾可用性，直连 CLI **允许按你本机 CLI 的全局配置复用已安装的只读 Skill 与 MCP 工具**，实际联网、工具能力及记录留存仍受本机 CLI 自身配置与服务商策略约束。当无交互后台模式无法弹窗审批某工具时，Moonstone 会自动以更收敛的纯只读参数（如屏蔽会触发审批的斜杠 Skill/扩展工具）重试一次并在回复末尾标注被跳过的工具名称。
   - **顺序/并发多选对比与上下文边界**：群聊顺序对比模式下，后续 AI 是否可见前序 AI 的回复严格受顶部「🔗 共享群上下文」开关控制；点击「⏹ 中断」会立即取消尚未开始的排队队列，并中止当前等待。
5. **第三方品牌与条款声明**：`Codex`、`Antigravity`、`Grok`、`OpenCode`、`DeepSeek` 等名称与服务归各自权利人所有，Moonstone 与其无隶属或背书关系。请仅使用本人合法获授权的账号、密钥、模型与扩展，并遵守对应服务商的使用条款。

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
