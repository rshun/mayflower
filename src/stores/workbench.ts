import { defineStore } from "pinia";
import { computed, reactive, ref } from "vue";
import type {
  ActiveChatTarget,
  ActiveProgress,
  AttachmentMeta,
  BotConfig,
  BotMetaResponse,
  BotRuntimeState,
  ChatMessage,
  ConnectionStatus,
  DefaultGroupConfig,
  DesktopEventEnvelope,
  GroupMode,
  InlineButton,
  PersistedWorkbenchState,
  ProjectExportBundle,
  ProjectExportTopicEntry,
  ProjectItem,
  ProjectWriteLock,
  ReplyQuote,
  RequirementItem,
  RequirementStatus,
  ThemeMode,
} from "@/types/workbench";
import {
  createId,
  createIdempotencyKey,
  dmChatId,
  requirementChatId,
} from "@/utils/id";
import {
  acquireProjectWriteLock,
  exportJsonDocument,
  getBotCursor,
  getProjectWriteLocks,
  loadMessagesForChat,
  loadWorkbenchState,
  openAttachmentNative,
  openProjectFileNative,
  persistMessage,
  releaseProjectWriteLock,
  saveWorkbenchState,
  sendNativeNotification,
  setBotCursor,
} from "@/utils/nativeBridge";
import { BotConnection } from "@/services/botClient";

function createInitialState(): PersistedWorkbenchState {
  const now = new Date().toISOString();
  const codexId = "bot_codex";
  const agyId = "bot_antigravity";
  const projId = "proj_default";
  const reqId = "req_initial";
  return {
    themeMode: "system",
    bots: [
      {
        id: codexId,
        name: "Codex",
        avatar: "⚡",
        color: "#10a37f",
        host: "127.0.0.1",
        port: 18791,
        token: "your_codex_desktop_token_here",
        enabled: false,
      },
      {
        id: agyId,
        name: "Antigravity",
        avatar: "🚀",
        color: "#4f8cff",
        host: "127.0.0.1",
        port: 18792,
        token: "your_antigravity_desktop_token_here",
        enabled: false,
      },
    ],
    group: {
      id: "default",
      name: "默认群组",
      botIds: [codexId, agyId],
      mode: "roundtable",
      maxTurns: 4,
    },
    projects: [
      {
        id: projId,
        groupId: "default",
        name: "默认工作项目",
        icon: "🧭",
        workDir: "",
        background: "在此填写项目技术栈、目录规范与背景说明，本项目下所有“话题”自动继承。",
        writeDirs: [],
        archived: false,
        createdAt: now,
        updatedAt: now,
      },
    ],
    requirements: [
      {
        id: reqId,
        projectId: projId,
        groupId: "default",
        title: "话题 A",
        icon: "💬",
        status: "active",
        chatId: requirementChatId("default", projId, reqId),
        createdAt: now,
        updatedAt: now,
      },
    ],
    unreadByChat: {},
    activeTarget: {
      kind: "requirement",
      groupId: "default",
      projectId: projId,
      requirementId: reqId,
      chatId: requirementChatId("default", projId, reqId),
    },
  };
}

export const useWorkbenchStore = defineStore("workbench", () => {
  const themeMode = ref<ThemeMode>("system");
  const systemPrefersDark = ref<boolean>(
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : false,
  );
  const bots = ref<BotConfig[]>([]);
  const botRuntime = reactive<Record<string, BotRuntimeState>>({});
  const group = ref<DefaultGroupConfig>({
    id: "default",
    name: "默认群组",
    botIds: [],
    mode: "roundtable",
    maxTurns: 4,
  });
  const projects = ref<ProjectItem[]>([]);
  const requirements = ref<RequirementItem[]>([]);
  const unreadByChat = reactive<Record<string, number>>({});
  const activeTarget = ref<ActiveChatTarget | null>(null);

  const messagesByChat = reactive<Record<string, ChatMessage[]>>({});
  const progressByKey = reactive<Record<string, ActiveProgress>>({});
  const cancelPhaseByChat = reactive<Record<string, "idle" | "cancelling" | "cancelled">>({});
  const projectLocks = reactive<Record<string, ProjectWriteLock>>({});
  const lockConflictNotice = ref<{ projectId: string; holder: ProjectWriteLock } | null>(null);

  const replyDraft = ref<ReplyQuote | null>(null);
  const highlightedMessageId = ref<string | null>(null);
  const lightboxImageUrl = ref<string | null>(null);
  const toastMessage = ref<string | null>(null);

  const pendingButtonKeys = reactive<Record<string, boolean>>({});
  const seenBotSeqs = new Set<string>();
  const connections = new Map<string, BotConnection>();
  let initialized = false;
  let toastTimer: number | null = null;

  function showToast(msg: string, durationMs = 3200): void {
    toastMessage.value = msg;
    if (toastTimer !== null) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toastMessage.value = null;
      toastTimer = null;
    }, durationMs);
  }

  const resolvedTheme = computed<"light" | "dark">(() => {
    if (themeMode.value === "system") {
      return systemPrefersDark.value ? "dark" : "light";
    }
    return themeMode.value;
  });

  function applyThemeToDom(): void {
    if (typeof document === "undefined") return;
    const resolved = resolvedTheme.value;
    document.documentElement.setAttribute("data-theme", resolved);
    document.documentElement.style.colorScheme = resolved;
  }

  async function setThemeMode(mode: ThemeMode): Promise<void> {
    themeMode.value = mode;
    applyThemeToDom();
    await saveState();
  }

  const activeChatId = computed(() => activeTarget.value?.chatId || "");

  const activeBot = computed(() => {
    const target = activeTarget.value;
    if (!target || target.kind !== "dm") return null;
    return bots.value.find((b) => b.id === target.botId) || null;
  });

  const activeRequirement = computed(() => {
    const target = activeTarget.value;
    if (!target || target.kind !== "requirement") return null;
    return requirements.value.find((r) => r.id === target.requirementId) || null;
  });

  const activeProject = computed(() => {
    const target = activeTarget.value;
    if (!target || target.kind !== "requirement") return null;
    return projects.value.find((p) => p.id === target.projectId) || null;
  });

  const activeMessages = computed<ChatMessage[]>(() => {
    const cid = activeChatId.value;
    if (!cid) return [];
    return messagesByChat[cid] || [];
  });

  const activeProgressList = computed<ActiveProgress[]>(() => {
    const cid = activeChatId.value;
    if (!cid) return [];
    return Object.values(progressByKey)
      .filter((p) => p.chatId === cid)
      .sort((a, b) => a.startedAt - b.startedAt);
  });

  const activeCancelPhase = computed(() => {
    const cid = activeChatId.value;
    if (!cid) return "idle";
    return cancelPhaseByChat[cid] || "idle";
  });

  const groupBots = computed(() => {
    const allowed = new Set(group.value.botIds);
    return bots.value.filter((b) => allowed.has(b.id));
  });

  const activeProjectForeignLock = computed<ProjectWriteLock | null>(() => {
    const proj = activeProject.value;
    const req = activeRequirement.value;
    if (!proj || !req) return null;
    const lock = projectLocks[proj.id];
    if (lock && lock.requirement_id !== req.id) {
      return lock;
    }
    return null;
  });

  async function saveState(): Promise<void> {
    const snapshot: PersistedWorkbenchState = {
      themeMode: themeMode.value,
      bots: bots.value,
      group: group.value,
      projects: projects.value,
      requirements: requirements.value,
      unreadByChat: { ...unreadByChat },
      activeTarget: activeTarget.value,
    };
    await saveWorkbenchState(snapshot);
  }

  function ensureRuntime(botId: string): BotRuntimeState {
    if (!botRuntime[botId]) {
      botRuntime[botId] = { status: "offline", lastSeqId: 0 };
    }
    return botRuntime[botId];
  }

  async function bootstrap(): Promise<void> {
    if (initialized) return;
    initialized = true;

    applyThemeToDom();
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      const mql = window.matchMedia("(prefers-color-scheme: dark)");
      systemPrefersDark.value = mql.matches;
      const onSchemeChange = (ev: MediaQueryListEvent) => {
        systemPrefersDark.value = ev.matches;
        applyThemeToDom();
      };
      mql.addEventListener("change", onSchemeChange);
    }

    const loaded = (await loadWorkbenchState()) || createInitialState();
    if (loaded.themeMode === "light" || loaded.themeMode === "dark" || loaded.themeMode === "system") {
      themeMode.value = loaded.themeMode;
    } else {
      themeMode.value = "system";
    }
    applyThemeToDom();

    bots.value = loaded.bots;
    group.value = loaded.group;
    projects.value = loaded.projects.map((p) => ({
      ...p,
      icon: p.icon || "📁",
    }));
    requirements.value = loaded.requirements.map((r) => ({
      ...r,
      icon: r.icon || "💬",
    }));
    Object.assign(unreadByChat, loaded.unreadByChat || {});
    activeTarget.value = loaded.activeTarget;

    // Load persisted seq_id watermarks before opening WebSocket connections
    for (const bot of bots.value) {
      const rt = ensureRuntime(bot.id);
      rt.lastSeqId = await getBotCursor(bot.id);
    }

    // Load persisted messages for current chat
    if (activeTarget.value) {
      await loadChatHistory(activeTarget.value.chatId);
    }

    // Load any active project write locks
    const locks = await getProjectWriteLocks();
    for (const l of locks) {
      projectLocks[l.project_id] = l;
    }

    // Start connections for all configured bots
    for (const bot of bots.value) {
      ensureBotConnection(bot);
    }

    // Wake-from-sleep & network recovery catch-up hooks
    window.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "visible") {
        void syncAllConnections();
      }
    });
    window.addEventListener("online", () => {
      void syncAllConnections();
    });
  }

  function ensureBotConnection(bot: BotConfig): BotConnection {
    const existing = connections.get(bot.id);
    if (existing) {
      existing.updateConfig(bot);
      return existing;
    }
    ensureRuntime(bot.id);
    const conn = new BotConnection(bot, {
      onStatusChange: (botId: string, status: ConnectionStatus, error?: string) => {
        const rt = ensureRuntime(botId);
        rt.status = status;
        rt.lastError = error;
        if (status === "online" && activeTarget.value?.kind === "requirement") {
          void syncRequirementContext(activeTarget.value.requirementId, [botId]);
        }
      },
      onMeta: (botId: string, meta: BotMetaResponse, latencyMs: number) => {
        const rt = ensureRuntime(botId);
        rt.agentId = meta.agent_id;
        rt.displayName = meta.display_name;
        rt.botHandle = meta.bot_handle;
        rt.engine = meta.engine;
        rt.version = meta.version;
        rt.groupBusEnabled = meta.group_bus_enabled;
        if (latencyMs > 0) rt.latencyMs = latencyMs;
      },
      onEvent: (botId: string, ev: DesktopEventEnvelope) => {
        void handleBotEvent(botId, ev);
      },
      getLastSeq: (botId: string) => ensureRuntime(botId).lastSeqId,
    });
    connections.set(bot.id, conn);
    if (bot.enabled) {
      conn.connect();
    }
    return conn;
  }

  async function syncAllConnections(): Promise<void> {
    for (const conn of connections.values()) {
      await conn.syncNow();
    }
  }

  async function loadChatHistory(chatId: string): Promise<void> {
    if (!chatId) return;
    const rows = await loadMessagesForChat(chatId, 500);
    messagesByChat[chatId] = rows;
    for (const m of rows) {
      if (m.botId && m.seqId) {
        seenBotSeqs.add(`${m.botId}:${m.seqId}`);
      }
    }
  }

  async function selectDM(botId: string): Promise<void> {
    const cid = dmChatId(botId);
    activeTarget.value = { kind: "dm", botId, chatId: cid };
    unreadByChat[cid] = 0;
    replyDraft.value = null;
    lockConflictNotice.value = null;
    await loadChatHistory(cid);
    await saveState();
  }

  async function selectRequirement(requirementId: string): Promise<void> {
    const req = requirements.value.find((r) => r.id === requirementId);
    if (!req) return;
    activeTarget.value = {
      kind: "requirement",
      groupId: req.groupId,
      projectId: req.projectId,
      requirementId: req.id,
      chatId: req.chatId,
    };
    unreadByChat[req.chatId] = 0;
    replyDraft.value = null;
    lockConflictNotice.value = null;
    await loadChatHistory(req.chatId);
    await saveState();
    void syncRequirementContext(req.id);
  }

  async function navigateToChatId(chatId: string, highlightMsgId?: string): Promise<void> {
    if (chatId.startsWith("dm:")) {
      const botId = chatId.slice(3);
      if (bots.value.some((b) => b.id === botId)) {
        await selectDM(botId);
      }
    } else {
      const req = requirements.value.find((r) => r.chatId === chatId);
      if (req) {
        await selectRequirement(req.id);
      }
    }
    if (highlightMsgId) {
      highlightedMessageId.value = highlightMsgId;
      window.setTimeout(() => {
        if (highlightedMessageId.value === highlightMsgId) {
          highlightedMessageId.value = null;
        }
      }, 2800);
    }
  }

  async function appendAndPersistMessage(msg: ChatMessage): Promise<void> {
    if (!messagesByChat[msg.chatId]) {
      messagesByChat[msg.chatId] = await loadMessagesForChat(msg.chatId, 500);
    }
    const list = messagesByChat[msg.chatId];
    if (msg.botId && msg.seqId && list.some((m) => m.botId === msg.botId && m.seqId === msg.seqId)) {
      return;
    }
    const existingIdx = list.findIndex((m) => m.id === msg.id);
    if (existingIdx >= 0) {
      list[existingIdx] = msg;
    } else {
      list.push(msg);
    }
    await persistMessage(msg);
  }

  async function handleBotEvent(botId: string, ev: DesktopEventEnvelope): Promise<void> {
    const rt = ensureRuntime(botId);
    const dedupKey = `${botId}:${ev.seq_id}`;
    if (ev.seq_id > 0 && seenBotSeqs.has(dedupKey)) {
      return;
    }
    if (ev.seq_id > 0) {
      seenBotSeqs.add(dedupKey);
      if (ev.seq_id > rt.lastSeqId) {
        rt.lastSeqId = ev.seq_id;
        void setBotCursor(botId, ev.seq_id);
      }
    }

    const bot = bots.value.find((b) => b.id === botId);
    const p = ev.payload || {};
    const chatId = ev.chat_id || String(p.chat_id || "");
    if (!chatId) return;

    const senderName = String(p.display_name || bot?.name || botId);

    switch (ev.type) {
      case "progress_start": {
        const progressId = String(p.progress_id || createId("prog"));
        cancelPhaseByChat[chatId] = "idle";
        progressByKey[`${botId}:${progressId}`] = {
          progressId,
          chatId,
          botId,
          displayName: senderName,
          text: String(p.text || "处理中…"),
          startedAt: Date.now(),
          updatedAt: Date.now(),
          cancelPhase: "idle",
        };
        break;
      }
      case "progress_update": {
        const progressId = String(p.progress_id || "");
        const key = `${botId}:${progressId}`;
        const cur = progressByKey[key];
        if (cur) {
          cur.text = String(p.text || cur.text);
          cur.updatedAt = Date.now();
        } else {
          progressByKey[key] = {
            progressId,
            chatId,
            botId,
            displayName: senderName,
            text: String(p.text || "正在处理…"),
            startedAt: Date.now(),
            updatedAt: Date.now(),
            cancelPhase: "idle",
          };
        }
        break;
      }
      case "progress_finish": {
        const progressId = String(p.progress_id || "");
        delete progressByKey[`${botId}:${progressId}`];
        cancelPhaseByChat[chatId] = "idle";
        const msg: ChatMessage = {
          id: String(p.message_id || `${botId}_seq_${ev.seq_id}`),
          chatId,
          botId,
          seqId: ev.seq_id,
          senderType: "bot",
          senderName,
          senderAvatar: bot?.avatar || "🤖",
          senderColor: bot?.color || "#4f8cff",
          text: String(p.text || ""),
          createdAt: ev.created_at || new Date().toISOString(),
        };
        await appendAndPersistMessage(msg);
        await maybeReleaseProjectLock(chatId);
        notifyIfInactive(chatId, senderName, msg.text);
        break;
      }
      case "progress_delete": {
        const progressId = String(p.progress_id || "");
        delete progressByKey[`${botId}:${progressId}`];
        await maybeReleaseProjectLock(chatId);
        break;
      }
      case "cancel_status": {
        const status = String(p.status || "cancelled");
        if (status === "cancelling") {
          cancelPhaseByChat[chatId] = "cancelling";
          for (const prog of Object.values(progressByKey)) {
            if (prog.chatId === chatId && prog.botId === botId) {
              prog.cancelPhase = "cancelling";
            }
          }
        } else if (status === "cancelled") {
          cancelPhaseByChat[chatId] = "cancelled";
          for (const [k, prog] of Object.entries(progressByKey)) {
            if (prog.chatId === chatId && prog.botId === botId) {
              delete progressByKey[k];
            }
          }
          await maybeReleaseProjectLock(chatId);
          window.setTimeout(() => {
            if (cancelPhaseByChat[chatId] === "cancelled") {
              cancelPhaseByChat[chatId] = "idle";
            }
          }, 3000);
        }
        break;
      }
      case "message": {
        const rawButtons = Array.isArray(p.buttons) ? (p.buttons as InlineButton[][]) : undefined;
        const msg: ChatMessage = {
          id: String(p.message_id || `${botId}_seq_${ev.seq_id}`),
          chatId,
          botId,
          seqId: ev.seq_id,
          senderType: "bot",
          senderName,
          senderAvatar: bot?.avatar || "🤖",
          senderColor: bot?.color || "#4f8cff",
          text: String(p.text || ""),
          buttons: rawButtons,
          createdAt: ev.created_at || new Date().toISOString(),
        };
        await appendAndPersistMessage(msg);
        await maybeReleaseProjectLock(chatId);
        notifyIfInactive(chatId, senderName, msg.text);
        break;
      }
      case "file": {
        const att = p.attachment as AttachmentMeta | undefined;
        if (att) {
          att.botId = botId;
        }
        const msg: ChatMessage = {
          id: String(p.message_id || `${botId}_file_${ev.seq_id}`),
          chatId,
          botId,
          seqId: ev.seq_id,
          senderType: "bot",
          senderName,
          senderAvatar: bot?.avatar || "🤖",
          senderColor: bot?.color || "#4f8cff",
          text: String(p.caption || ""),
          attachments: att ? [att] : undefined,
          createdAt: ev.created_at || new Date().toISOString(),
        };
        await appendAndPersistMessage(msg);
        notifyIfInactive(chatId, senderName, att ? `[文件] ${att.name}` : "发送了一个文件");
        break;
      }
      case "reaction": {
        const targetMsgId = String(p.message_id || "");
        const emoji = String(p.emoji || "");
        const list = messagesByChat[chatId] || [];
        const found = list.find((m) => m.id === targetMsgId);
        if (found && emoji) {
          if (!found.reactions) found.reactions = [];
          if (!found.reactions.some((r) => r.botId === botId && r.emoji === emoji)) {
            found.reactions.push({ emoji, botId });
            await persistMessage(found);
          }
        }
        break;
      }
      default:
        break;
    }
  }

  function notifyIfInactive(chatId: string, senderName: string, body: string): void {
    const isCurrentVisible = activeChatId.value === chatId && document.visibilityState === "visible";
    if (!isCurrentVisible) {
      unreadByChat[chatId] = (unreadByChat[chatId] || 0) + 1;
      void saveState();

      let scopeLabel = senderName;
      const req = requirements.value.find((r) => r.chatId === chatId);
      if (req) {
        const proj = projects.value.find((p) => p.id === req.projectId);
        scopeLabel = `${group.value.name} / ${proj?.name || "项目"} / ${req.title} · ${senderName}`;
      }
      const preview = body.replace(/\s+/g, " ").slice(0, 120);
      void sendNativeNotification(scopeLabel, preview, () => {
        void navigateToChatId(chatId);
      });
    }
  }

  async function maybeReleaseProjectLock(chatId: string): Promise<void> {
    const req = requirements.value.find((r) => r.chatId === chatId);
    if (!req) return;
    const stillRunning = Object.values(progressByKey).some((p) => p.chatId === chatId);
    if (!stillRunning) {
      await releaseProjectWriteLock(req.projectId, req.id);
      if (projectLocks[req.projectId]?.requirement_id === req.id) {
        delete projectLocks[req.projectId];
      }
    }
  }

  function extractMentions(text: string): string[] {
    const found = new Set<string>();
    const re = /@([a-zA-Z0-9_.-]{2,64})/g;
    let match: RegExpExecArray | null;
    while ((match = re.exec(text)) !== null) {
      found.add(match[1].toLowerCase());
    }
    return Array.from(found);
  }

  async function sendChatMessage(
    rawText: string,
    stagedFiles: File[] = [],
    forceLockOverride = false,
  ): Promise<boolean> {
    const target = activeTarget.value;
    if (!target) return false;
    const text = rawText.trim();
    if (!text && stagedFiles.length === 0) return false;

    const targetBots: BotConfig[] =
      target.kind === "dm"
        ? bots.value.filter((b) => b.id === target.botId)
        : groupBots.value;

    const onlineBots = targetBots.filter((b) => ensureRuntime(b.id).status === "online");
    if (onlineBots.length === 0) {
      showToast("当前会话没有在线的 Bot，请先检查本地 agent-bot 是否已启动并启用连接。");
      return false;
    }

    // Project-level write lock check for concurrent requirements in the same project
    if (target.kind === "requirement") {
      const proj = activeProject.value;
      const req = activeRequirement.value;
      if (proj && req && proj.writeDirs.length > 0) {
        const res = await acquireProjectWriteLock(proj.id, req.id, req.title, forceLockOverride);
        if (!res.acquired && res.holder) {
          projectLocks[proj.id] = res.holder;
          lockConflictNotice.value = { projectId: proj.id, holder: res.holder };
          showToast(`项目「${proj.name}」正被「${res.holder.requirement_title}」占用写锁，请等待或手动强制接管。`, 4500);
          return false;
        }
        if (res.holder) {
          projectLocks[proj.id] = res.holder;
        }
        lockConflictNotice.value = null;
      }
    }

    const messageId = createId("umsg");
    const replyQuote = replyDraft.value ? { ...replyDraft.value } : undefined;
    replyDraft.value = null;
    const mentions = extractMentions(text);

    // Upload staged files per target bot & retain first preview metadata for local bubble
    const attachmentsByBot = new Map<string, string[]>();
    let displayAttachments: AttachmentMeta[] | undefined;

    if (stagedFiles.length > 0) {
      for (const bot of onlineBots) {
        const conn = connections.get(bot.id);
        if (!conn) continue;
        const ids: string[] = [];
        const metas: AttachmentMeta[] = [];
        for (const f of stagedFiles) {
          const meta = await conn.uploadAttachment(f);
          ids.push(meta.attachment_id);
          metas.push(meta);
        }
        attachmentsByBot.set(bot.id, ids);
        if (!displayAttachments) {
          displayAttachments = metas;
        }
      }
    }

    const localMsg: ChatMessage = {
      id: messageId,
      chatId: target.chatId,
      senderType: "user",
      senderName: "你",
      text,
      replyTo: replyQuote,
      attachments: displayAttachments,
      createdAt: new Date().toISOString(),
    };
    await appendAndPersistMessage(localMsg);

    // Ensure requirement context is synced before first turn
    if (target.kind === "requirement") {
      await syncRequirementContext(target.requirementId);
    }

    const results = await Promise.allSettled(
      onlineBots.map(async (bot) => {
        const conn = connections.get(bot.id);
        if (!conn) return;
        await conn.sendMessage({
          chat_id: target.chatId,
          message_id: messageId,
          idempotency_key: `send:${target.chatId}:${messageId}:${bot.id}`,
          sender_name: "你",
          is_group: target.kind === "requirement",
          text,
          reply_to_text: replyQuote?.excerpt,
          mentions,
          attachment_ids: attachmentsByBot.get(bot.id),
        });
      }),
    );

    const failed = results.filter((r) => r.status === "rejected");
    if (failed.length === onlineBots.length) {
      showToast("消息发送失败，请检查本地 Bot 连接状态。");
      return false;
    }
    return true;
  }

  async function clickInlineButton(msg: ChatMessage, btn: InlineButton): Promise<void> {
    if (!msg.botId) return;
    const guardKey = `${msg.id}:${btn.command}`;
    if (pendingButtonKeys[guardKey]) return;

    const conn = connections.get(msg.botId);
    if (!conn || ensureRuntime(msg.botId).status !== "online") {
      showToast("该按钮对应的 Bot 当前离线，无法执行。");
      return;
    }

    pendingButtonKeys[guardKey] = true;
    const idemKey = createIdempotencyKey("btn");
    const isGroup = msg.chatId.startsWith("grp:");
    try {
      await conn.sendMessage({
        chat_id: msg.chatId,
        message_id: createId("cb"),
        idempotency_key: idemKey,
        sender_name: "你",
        is_group: isGroup,
        text: btn.command,
        direct_bot_callback: true,
      });
    } catch (err) {
      showToast(err instanceof Error ? err.message : "按钮回调失败");
    } finally {
      window.setTimeout(() => {
        delete pendingButtonKeys[guardKey];
      }, 650);
    }
  }

  async function cancelActiveExecution(): Promise<void> {
    const target = activeTarget.value;
    if (!target) return;
    cancelPhaseByChat[target.chatId] = "cancelling";
    for (const prog of Object.values(progressByKey)) {
      if (prog.chatId === target.chatId) {
        prog.cancelPhase = "cancelling";
      }
    }
    const targetBots =
      target.kind === "dm"
        ? bots.value.filter((b) => b.id === target.botId)
        : groupBots.value;

    await Promise.allSettled(
      targetBots
        .filter((b) => ensureRuntime(b.id).status === "online")
        .map((b) => connections.get(b.id)?.cancelChat(target.chatId, target.kind === "requirement")),
    );
  }

  async function syncRequirementContext(requirementId: string, onlyBotIds?: string[]): Promise<void> {
    const req = requirements.value.find((r) => r.id === requirementId);
    if (!req) return;
    const proj = projects.value.find((p) => p.id === req.projectId);
    if (!proj) return;

    const memberSet = new Set(group.value.botIds);
    const list = onlyBotIds
      ? bots.value.filter((b) => onlyBotIds.includes(b.id))
      : bots.value;

    await Promise.allSettled(
      list
        .filter((b) => ensureRuntime(b.id).status === "online")
        .map((b) => {
          const conn = connections.get(b.id);
          if (!conn) return Promise.resolve();
          return conn.syncContext(req.chatId, {
            project_id: proj.id,
            project_name: proj.name,
            work_dir: proj.workDir,
            background: proj.background,
            write_dirs: proj.writeDirs,
            is_group: true,
            group_member: memberSet.has(b.id),
            group_enabled: true,
            group_mode: group.value.mode,
            group_max_turns: group.value.maxTurns,
          });
        }),
    );
  }

  // --- Bot CRUD ---
  async function saveBot(input: Omit<BotConfig, "id"> & { id?: string }): Promise<void> {
    if (input.id) {
      const idx = bots.value.findIndex((b) => b.id === input.id);
      if (idx >= 0) {
        bots.value[idx] = { ...input, id: input.id, host: "127.0.0.1" };
        ensureBotConnection(bots.value[idx]);
      }
    } else {
      const created: BotConfig = {
        ...input,
        id: createId("bot"),
        host: "127.0.0.1",
      };
      bots.value.push(created);
      if (!group.value.botIds.includes(created.id)) {
        group.value.botIds.push(created.id);
      }
      ensureBotConnection(created);
    }
    await saveState();
  }

  async function deleteBot(botId: string): Promise<void> {
    const conn = connections.get(botId);
    if (conn) {
      conn.disconnect(true);
      connections.delete(botId);
    }
    delete botRuntime[botId];
    bots.value = bots.value.filter((b) => b.id !== botId);
    group.value.botIds = group.value.botIds.filter((id) => id !== botId);
    if (activeTarget.value?.kind === "dm" && activeTarget.value.botId === botId) {
      activeTarget.value = null;
    }
    await saveState();
  }

  // --- Default Group settings ---
  async function updateGroupSettings(patch: {
    botIds?: string[];
    mode?: GroupMode;
    maxTurns?: number;
  }): Promise<void> {
    if (patch.botIds) group.value.botIds = [...patch.botIds];
    if (patch.mode) group.value.mode = patch.mode;
    if (typeof patch.maxTurns === "number") {
      group.value.maxTurns = Math.min(12, Math.max(1, patch.maxTurns));
    }
    await saveState();
    if (activeRequirement.value) {
      await syncRequirementContext(activeRequirement.value.id);
    }
  }

  // --- Project CRUD ---
  async function saveProject(input: {
    id?: string;
    name: string;
    icon?: string;
    workDir: string;
    background: string;
    writeDirs: string[];
    archived?: boolean;
  }): Promise<ProjectItem> {
    const now = new Date().toISOString();
    let saved: ProjectItem;
    if (input.id) {
      const idx = projects.value.findIndex((p) => p.id === input.id);
      if (idx < 0) throw new Error("Project not found");
      saved = {
        ...projects.value[idx],
        name: input.name.trim(),
        icon: (input.icon ?? projects.value[idx].icon ?? "📁").trim() || "📁",
        workDir: input.workDir.trim(),
        background: input.background.trim(),
        writeDirs: input.writeDirs.map((d) => d.trim()).filter(Boolean),
        archived: input.archived ?? projects.value[idx].archived,
        updatedAt: now,
      };
      projects.value[idx] = saved;
    } else {
      saved = {
        id: createId("proj"),
        groupId: group.value.id,
        name: input.name.trim(),
        icon: (input.icon || "📁").trim() || "📁",
        workDir: input.workDir.trim(),
        background: input.background.trim(),
        writeDirs: input.writeDirs.map((d) => d.trim()).filter(Boolean),
        archived: false,
        createdAt: now,
        updatedAt: now,
      };
      projects.value.push(saved);
      // Create an initial topic automatically for convenience
      const initialReq = await createRequirement(saved.id, "默认话题", "💬");
      await selectRequirement(initialReq.id);
    }
    await saveState();

    // Sync updated project context to all requirements of this project
    const reqs = requirements.value.filter((r) => r.projectId === saved.id);
    for (const r of reqs) {
      void syncRequirementContext(r.id);
    }
    return saved;
  }

  async function updateProjectIcon(projectId: string, icon: string): Promise<void> {
    const proj = projects.value.find((p) => p.id === projectId);
    if (!proj) return;
    proj.icon = icon.trim() || "📁";
    proj.updatedAt = new Date().toISOString();
    await saveState();
  }

  async function toggleProjectArchive(projectId: string): Promise<void> {
    const proj = projects.value.find((p) => p.id === projectId);
    if (!proj) return;
    proj.archived = !proj.archived;
    proj.updatedAt = new Date().toISOString();
    if (
      proj.archived &&
      activeTarget.value?.kind === "requirement" &&
      activeTarget.value.projectId === projectId
    ) {
      const nextActiveProj = projects.value.find((p) => !p.archived && p.id !== projectId);
      const fallbackReq = nextActiveProj
        ? requirements.value.find((r) => r.projectId === nextActiveProj.id)
        : undefined;
      if (fallbackReq) {
        await selectRequirement(fallbackReq.id);
      }
    }
    await saveState();
    showToast(
      proj.archived
        ? `📦 已归档工作项目「${proj.name}」（可在左下角开启“显示已归档项目”查看或恢复）`
        : `↩ 已取消归档工作项目「${proj.name}」`,
    );
  }

  async function exportProjectToJson(projectId: string): Promise<void> {
    const proj = projects.value.find((p) => p.id === projectId);
    if (!proj) return;
    try {
      const projReqs = requirements.value.filter((r) => r.projectId === projectId);
      const topicEntries: ProjectExportTopicEntry[] = [];
      let totalMessages = 0;

      for (const req of projReqs) {
        const persisted = await loadMessagesForChat(req.chatId, 2000);
        const rawList = persisted.length > 0 ? persisted : messagesByChat[req.chatId] || [];
        // Strip any query string token from attachment URLs to keep exported JSON 100% credential-free
        const sanitized = rawList.map((m) => ({
          ...m,
          attachments: m.attachments?.map((att) => ({
            ...att,
            url: att.url ? att.url.replace(/([?&])token=[^&]+(&?)/g, "$1").replace(/[?&]$/, "") : att.url,
          })),
        }));
        totalMessages += sanitized.length;
        topicEntries.push({
          topic: { ...req, icon: req.icon || "💬" },
          messageCount: sanitized.length,
          messages: sanitized,
        });
      }

      const bundle: ProjectExportBundle = {
        schema: "mayflower.project_export.v1",
        exportedAt: new Date().toISOString(),
        project: { ...proj, icon: proj.icon || "📁" },
        topicCount: topicEntries.length,
        totalMessages,
        topics: topicEntries,
      };

      const safeSlug =
        proj.name
          .trim()
          .replace(/[<>:"/\\|?*\x00-\x1F]+/g, "-")
          .replace(/\s+/g, "-")
          .slice(0, 48) || "project";
      const dateTag = new Date().toISOString().slice(0, 10).replace(/-/g, "");
      const defaultName = `mayflower-${safeSlug}-${dateTag}.json`;
      const savedPath = await exportJsonDocument(defaultName, JSON.stringify(bundle, null, 2));
      if (savedPath) {
        showToast(`✅ 已导出项目「${proj.name}」JSON：${savedPath}`, 4200);
      }
    } catch (err) {
      showToast(`❌ 导出失败：${err instanceof Error ? err.message : "写入 JSON 失败"}`);
    }
  }

  // --- Requirement / Topic CRUD ---
  async function createRequirement(
    projectId: string,
    title: string,
    icon = "💬",
  ): Promise<RequirementItem> {
    const proj = projects.value.find((p) => p.id === projectId);
    if (!proj) throw new Error("Project not found");
    const now = new Date().toISOString();
    const id = createId("req");
    const req: RequirementItem = {
      id,
      projectId,
      groupId: proj.groupId,
      title: title.trim() || "新话题",
      icon: icon.trim() || "💬",
      status: "active",
      chatId: requirementChatId(proj.groupId, projectId, id),
      createdAt: now,
      updatedAt: now,
    };
    requirements.value.push(req);
    await saveState();
    return req;
  }

  async function updateRequirement(
    requirementId: string,
    patch: { title?: string; status?: RequirementStatus; icon?: string },
  ): Promise<void> {
    const req = requirements.value.find((r) => r.id === requirementId);
    if (!req) return;
    if (patch.title !== undefined && patch.title.trim()) {
      req.title = patch.title.trim();
    }
    if (patch.status) {
      req.status = patch.status;
    }
    if (patch.icon !== undefined && patch.icon.trim()) {
      req.icon = patch.icon.trim();
    }
    req.updatedAt = new Date().toISOString();
    await saveState();
  }

  // --- Attachment / File helpers ---
  function getAttachmentPreviewUrl(att: AttachmentMeta): string {
    if (!att.botId) return "";
    const conn = connections.get(att.botId);
    return conn ? conn.attachmentPreviewUrl(att.attachment_id) : "";
  }

  async function openAttachmentOrProjectFile(att: AttachmentMeta): Promise<void> {
    try {
      if (att.project_ref) {
        const proj = projects.value.find((p) => p.id === att.project_ref?.project_id);
        if (proj?.workDir) {
          await openProjectFileNative(proj.workDir, att.project_ref.rel_path);
          return;
        }
      }
      if (att.botId) {
        const conn = connections.get(att.botId);
        if (conn) {
          const blob = await conn.fetchAttachmentBlob(att.attachment_id);
          await openAttachmentNative(att.attachment_id, att.name, blob);
          return;
        }
      }
      showToast("无法打开该文件：对应 Bot 未连接。");
    } catch (err) {
      showToast(err instanceof Error ? err.message : "打开文件失败");
    }
  }

  return {
    themeMode,
    resolvedTheme,
    bots,
    botRuntime,
    group,
    projects,
    requirements,
    unreadByChat,
    activeTarget,
    activeChatId,
    activeBot,
    activeRequirement,
    activeProject,
    activeMessages,
    activeProgressList,
    activeCancelPhase,
    groupBots,
    projectLocks,
    activeProjectForeignLock,
    lockConflictNotice,
    replyDraft,
    highlightedMessageId,
    lightboxImageUrl,
    toastMessage,
    pendingButtonKeys,
    bootstrap,
    setThemeMode,
    syncAllConnections,
    selectDM,
    selectRequirement,
    navigateToChatId,
    sendChatMessage,
    clickInlineButton,
    cancelActiveExecution,
    syncRequirementContext,
    saveBot,
    deleteBot,
    updateGroupSettings,
    saveProject,
    updateProjectIcon,
    toggleProjectArchive,
    exportProjectToJson,
    createRequirement,
    updateRequirement,
    getAttachmentPreviewUrl,
    openAttachmentOrProjectFile,
    showToast,
  };
});
