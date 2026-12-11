# Mayflower — 跨平台多 Bot 桌面工作台（V1）

基于 **Tauri 2 + Vue 3 + TypeScript** 构建的跨平台桌面客户端（支持 Windows / macOS），免注册第三方 IM，本机直连多个 `agent-bot` 实例，提供类 Telegram 交互体验与「默认群组 → 项目 → 要求」三级结构化研发工作流。

## 核心特性（V1）

- **本地多 Bot 直连与隔离私聊**：支持添加/编辑/删除本地 `127.0.0.1` `agent-bot` 实例（名称、头像、端口、认证 Token），实时显示在线/离线状态；单 Bot 1v1 私聊与群组上下文完全隔离。
- **「默认群组 → 项目 → 要求」三级工作区**：
  - 默认群组支持勾选群内 Bot 成员，切换 `roundtable`（智能圆桌）与 `mention`（`@点名`）模式。
  - 项目级绑定本机工作目录、共享背景说明及可写目录边界，并提供同项目多要求并发写文件互斥锁与冲突提醒。
  - 每个“要求”在底层映射独立 `ChatID`，对话历史、长期记忆、引擎会话完全隔离。
- **类 Telegram 交互与可靠性**：
  - Markdown 渲染、代码块语法高亮与一键复制、引用回复、本地 SQLite 持久化与关键词搜索。
  - 实时进度刷新（桌面端移除 3 秒限流）与主动中断（明确区分 `正在取消` 与 `已取消`）。
  - Inline Buttons 回调携带 `DirectBotCallback` 与唯一幂等键，仅命中所属 Bot、防重复点击。
  - 支持拖拽发送图片/文件、图片缩略图与大图预览、文件一键打开；项目文件采用「项目 ID + 相对路径」，聊天附件采用独立附件 ID。
  - 断线/休眠唤醒基于 `seq_id` 自动增量补拉并去重，支持系统原生通知与中文输入法组字稳定保护。

## 配套 `agent-bot` 启动示例（Codex + Antigravity 双实例联调）

> 以下配置仅使用占位符，请替换为本机实际路径与高强度随机 Token，切勿将真实凭据提交到仓库。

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

## 安装依赖与本地开发

```bash
# 1. 安装前端依赖（需用户确认后执行）
npm install

# 2. 启动桌面端开发模式（Tauri 2 + Vite）
npm run tauri:dev

# 3. 仅运行 TypeScript 类型检查与前端构建
npm run build

# 4. 打包 Windows / macOS 安装包
npm run tauri:build
```
