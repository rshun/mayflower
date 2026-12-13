<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import { formatBytes } from "@/utils/id";

interface SlashCommandItem {
  name: string;
  args?: string;
  icon: string;
  desc: string;
  groupOnly?: boolean;
  needsArg?: boolean;
}

const SLASH_COMMANDS: SlashCommandItem[] = [
  {
    name: "status",
    icon: "📊",
    desc: "查看运行状态、权限开关与 MCP 列表概览",
  },
  {
    name: "model",
    args: "[模型名 | all <模型名>]",
    icon: "🧠",
    desc: "查看或切换当前聊天/话题使用的模型",
  },
  {
    name: "new",
    args: "[备注]",
    icon: "✨",
    desc: "归档当前对话并开启新上下文（保留长期记忆）",
  },
  {
    name: "reset",
    icon: "♻️",
    desc: "清空当前会话上下文（长期记忆继续保留）",
  },
  {
    name: "group",
    args: "[on | off]",
    icon: "👥",
    desc: "查看群组状态或开启、暂停群聊",
    groupOnly: true,
  },
  {
    name: "continue",
    args: "[补充说明]",
    icon: "▶️",
    desc: "继续执行上一轮因耗时或轮数上限暂停的任务",
  },
  {
    name: "stop",
    icon: "⏹️",
    desc: "立即中断当前正在执行的对话或群组讨论",
  },
  {
    name: "preset",
    args: "[use <名称> | off]",
    icon: "🎭",
    desc: "切换代码评审官、架构师、极简汇报、双语精译等预设",
  },
  {
    name: "usage",
    icon: "📈",
    desc: "查看订阅剩余额度与最近一轮 Token 消耗",
  },
  {
    name: "quota",
    icon: "🔋",
    desc: "查看订阅剩余额度窗口",
  },
  {
    name: "mcp",
    args: "[doctor | add | del]",
    icon: "🔌",
    desc: "查看、诊断或管理 MCP 服务",
  },
  {
    name: "dir",
    icon: "📂",
    desc: "查看或管理当前会话可读写目录",
  },
  {
    name: "project",
    args: "[use <别名> | add]",
    icon: "🧭",
    desc: "预先登记或按话题一键切换项目工作区",
  },
  {
    name: "memory",
    icon: "💡",
    desc: "查看或管理跨会话长期记忆",
  },
  {
    name: "bg",
    args: "<任务指令 | list>",
    icon: "⚙️",
    desc: "后台异步运行长耗时 Agent 任务（跑完自动推送）",
    needsArg: true,
  },
  {
    name: "sessions",
    args: "[会话编号]",
    icon: "🗂️",
    desc: "查看历史会话并支持一键跨会话接力",
  },
  {
    name: "task",
    args: "<定时任务描述 | list>",
    icon: "⏰",
    desc: "创建或管理定时任务（支持立即试跑/暂停/恢复）",
    needsArg: true,
  },
  {
    name: "shell",
    args: "[on | off]",
    icon: "💻",
    desc: "查看或开关服务器命令执行权限",
  },
  {
    name: "audit",
    args: "[today | export]",
    icon: "🛡️",
    desc: "查看或导出写文件、命令与权限变更审计记录",
  },
  {
    name: "export",
    args: "[会话编号]",
    icon: "📤",
    desc: "将当前会话导出为脱敏 Markdown 文件",
  },
  {
    name: "help",
    icon: "❓",
    desc: "显示完整命令帮助说明",
  },
];

const store = useWorkbenchStore();
const composerWrapRef = ref<HTMLElement | null>(null);
const textareaRef = ref<HTMLTextAreaElement | null>(null);
const fileInputRef = ref<HTMLInputElement | null>(null);

const inputText = ref("");
const stagedFiles = ref<File[]>([]);
const isDragging = ref(false);
const isSending = ref(false);

const plusMenuOpen = ref(false);
const manualCmdMenuOpen = ref(false);
const slashDismissed = ref(false);
const selectedCmdIndex = ref(0);
const selectedMentionIndex = ref(0);

// Strict IME composition tracking for stable Chinese input focus & Enter handling
const isComposing = ref(false);
let lastCompositionEndAt = 0;

const isGroupChat = computed(() => store.activeTarget?.kind === "requirement" && !store.isPrivate);
const drafts = new Map<string, { text: string; files: File[] }>();
const selectedGroupBotIds = ref<string[]>([]);

function toggleGroupTargetBot(botId: string): void {
  const idx = selectedGroupBotIds.value.indexOf(botId);
  if (idx >= 0) {
    selectedGroupBotIds.value.splice(idx, 1);
  } else {
    selectedGroupBotIds.value.push(botId);
  }
}

function selectAllGroupTargets(): void {
  if (selectedGroupBotIds.value.length === store.groupBots.length) {
    selectedGroupBotIds.value = [];
  } else {
    selectedGroupBotIds.value = store.groupBots.map((b) => b.id);
  }
}

watch(
  () => store.groupBots.map((b) => b.id).join(","),
  () => {
    const valid = new Set(store.groupBots.map((b) => b.id));
    selectedGroupBotIds.value = selectedGroupBotIds.value.filter((id) => valid.has(id));
  },
);

watch(
  () => store.composerPrefillText,
  (payload) => {
    if (!payload) return;
    inputText.value = payload.text;
    void nextTick(() => {
      const el = textareaRef.value;
      if (el) {
        el.focus();
        el.setSelectionRange(inputText.value.length, inputText.value.length);
      }
    });
  },
);

watch(() => store.activeChatId, (id, previous) => {
  if (previous && (inputText.value || stagedFiles.value.length)) {
    drafts.set(previous, { text: inputText.value, files: stagedFiles.value });
  }
  const draft = drafts.get(id);
  drafts.delete(id);
  inputText.value = draft?.text ?? "";
  stagedFiles.value = draft?.files ?? [];
  manualCmdMenuOpen.value = false;
  plusMenuOpen.value = false;
});

// Detect typing `/...` at start of input (single token without spaces yet)
const typedSlashMatch = computed(() => inputText.value.match(/^\/([a-zA-Z0-9_-]*)$/));

const slashQuery = computed(() => {
  if (typedSlashMatch.value) {
    return (typedSlashMatch.value[1] || "").toLowerCase();
  }
  return "";
});

const filteredCommands = computed<SlashCommandItem[]>(() => {
  if (store.activeBot?.api) return [];
  const q = slashQuery.value;
  return SLASH_COMMANDS.filter((cmd) => {
    if (cmd.groupOnly && !isGroupChat.value) return false;
    if (!q) return true;
    return cmd.name.toLowerCase().includes(q) || cmd.desc.toLowerCase().includes(q);
  });
});

const showCommandPalette = computed(() => {
  if (manualCmdMenuOpen.value) {
    return filteredCommands.value.length > 0;
  }
  if (typedSlashMatch.value && !slashDismissed.value) {
    return filteredCommands.value.length > 0;
  }
  return false;
});

const showMentionMenu = computed(() => {
  if (!isGroupChat.value || showCommandPalette.value) return false;
  return /(^|\s)@([a-zA-Z0-9_.-]*)$/.test(inputText.value);
});

const mentionQuery = computed(() => {
  const m = inputText.value.match(/(^|\s)@([a-zA-Z0-9_.-]*)$/);
  return (m?.[2] || "").toLowerCase();
});

const mentionCandidates = computed(() => {
  if (!showMentionMenu.value) return [];
  const q = mentionQuery.value;
  return store.groupBots.filter((b) => {
    const handle = (store.botRuntime[b.id]?.botHandle || b.name).toLowerCase();
    return !q || handle.includes(q) || b.name.toLowerCase().includes(q);
  });
});

watch(inputText, (val) => {
  slashDismissed.value = false;
  selectedCmdIndex.value = 0;
  selectedMentionIndex.value = 0;
  if (val.length > 0 && !val.startsWith("/")) {
    manualCmdMenuOpen.value = false;
  }
});

function togglePlusMenu(): void {
  plusMenuOpen.value = !plusMenuOpen.value;
  if (plusMenuOpen.value) {
    manualCmdMenuOpen.value = false;
  }
}

function toggleSlashMenu(): void {
  manualCmdMenuOpen.value = !manualCmdMenuOpen.value;
  plusMenuOpen.value = false;
  slashDismissed.value = false;
  selectedCmdIndex.value = 0;
  if (manualCmdMenuOpen.value) {
    textareaRef.value?.focus();
  }
}

function applyCommandToInput(cmd: SlashCommandItem): void {
  const suffix = cmd.args ? " " : "";
  inputText.value = `/${cmd.name}${suffix}`;
  manualCmdMenuOpen.value = false;
  slashDismissed.value = true;
  plusMenuOpen.value = false;
  void nextTick(() => {
    const el = textareaRef.value;
    if (el) {
      el.focus();
      el.setSelectionRange(inputText.value.length, inputText.value.length);
    }
  });
}

async function quickSendCommand(cmd: SlashCommandItem): Promise<void> {
  if (cmd.needsArg) {
    applyCommandToInput(cmd);
    return;
  }
  inputText.value = `/${cmd.name}`;
  manualCmdMenuOpen.value = false;
  slashDismissed.value = true;
  plusMenuOpen.value = false;
  await submit(false);
}

function insertCodeFence(): void {
  plusMenuOpen.value = false;
  const el = textareaRef.value;
  const fence = "```\n\n```";
  if (!el) {
    inputText.value = inputText.value ? `${inputText.value}\n${fence}` : fence;
    return;
  }
  const start = el.selectionStart ?? inputText.value.length;
  const end = el.selectionEnd ?? inputText.value.length;
  const before = inputText.value.slice(0, start);
  const selected = inputText.value.slice(start, end);
  const after = inputText.value.slice(end);
  const block = `\`\`\`\n${selected}\n\`\`\``;
  inputText.value = `${before}${block}${after}`;
  const cursorPos = before.length + 4 + selected.length;
  void nextTick(() => {
    el.focus();
    el.setSelectionRange(cursorPos, cursorPos);
  });
}

function startAtMentionFromMenu(): void {
  plusMenuOpen.value = false;
  const needsSpace = inputText.value.length > 0 && !/\s$/.test(inputText.value);
  inputText.value = `${inputText.value}${needsSpace ? " " : ""}@`;
  void nextTick(() => {
    const el = textareaRef.value;
    if (el) {
      el.focus();
      el.setSelectionRange(inputText.value.length, inputText.value.length);
    }
  });
}

function clearDraft(): void {
  plusMenuOpen.value = false;
  inputText.value = "";
  stagedFiles.value = [];
  store.replyDraft = null;
  textareaRef.value?.focus();
}

function insertMention(botId: string): void {
  const bot = store.bots.find((b) => b.id === botId);
  if (!bot) return;
  const handle = store.botRuntime[bot.id]?.botHandle || bot.name.toLowerCase();
  inputText.value = inputText.value.replace(/(^|\s)@([a-zA-Z0-9_.-]*)$/, `$1@${handle} `);
  textareaRef.value?.focus();
}

function handleCompositionStart(): void {
  isComposing.value = true;
}

function handleCompositionEnd(): void {
  isComposing.value = false;
  lastCompositionEndAt = Date.now();
}

function handleKeydown(ev: KeyboardEvent): void {
  // Never intercept keys while CJK IME is composing (handles Safari/WebView2 keyCode 229)
  if (
    ev.isComposing ||
    isComposing.value ||
    ev.keyCode === 229 ||
    Date.now() - lastCompositionEndAt < 40
  ) {
    return;
  }

  if (ev.key === "Escape") {
    if (showCommandPalette.value || plusMenuOpen.value || mentionCandidates.value.length > 0) {
      ev.preventDefault();
      manualCmdMenuOpen.value = false;
      plusMenuOpen.value = false;
      slashDismissed.value = true;
      return;
    }
  }

  // Slash Command Palette keyboard navigation (TG / Discord style)
  if (showCommandPalette.value && filteredCommands.value.length > 0) {
    const len = filteredCommands.value.length;
    if (ev.key === "ArrowDown") {
      ev.preventDefault();
      selectedCmdIndex.value = (selectedCmdIndex.value + 1) % len;
      return;
    }
    if (ev.key === "ArrowUp") {
      ev.preventDefault();
      selectedCmdIndex.value = (selectedCmdIndex.value - 1 + len) % len;
      return;
    }
    if (ev.key === "Tab") {
      ev.preventDefault();
      applyCommandToInput(filteredCommands.value[selectedCmdIndex.value]);
      return;
    }
    if (ev.key === "Enter" && !ev.shiftKey) {
      ev.preventDefault();
      const chosen = filteredCommands.value[selectedCmdIndex.value];
      const exactTyped = inputText.value.trim().toLowerCase() === `/${chosen.name}`;
      if (chosen.needsArg || !exactTyped) {
        applyCommandToInput(chosen);
      } else {
        void quickSendCommand(chosen);
      }
      return;
    }
  }

  // @Mention Popup keyboard navigation
  if (mentionCandidates.value.length > 0) {
    const len = mentionCandidates.value.length;
    if (ev.key === "ArrowDown") {
      ev.preventDefault();
      selectedMentionIndex.value = (selectedMentionIndex.value + 1) % len;
      return;
    }
    if (ev.key === "ArrowUp") {
      ev.preventDefault();
      selectedMentionIndex.value = (selectedMentionIndex.value - 1 + len) % len;
      return;
    }
    if (ev.key === "Tab" || (ev.key === "Enter" && !ev.shiftKey)) {
      ev.preventDefault();
      insertMention(mentionCandidates.value[selectedMentionIndex.value].id);
      return;
    }
  }

  if (ev.key === "Enter" && !ev.shiftKey) {
    ev.preventDefault();
    void submit(false);
  }
}

function handleFileSelect(ev: Event): void {
  plusMenuOpen.value = false;
  const input = ev.target as HTMLInputElement;
  if (!input.files) return;
  appendFiles(Array.from(input.files));
  input.value = "";
}

function handleDrop(ev: DragEvent): void {
  isDragging.value = false;
  const files = ev.dataTransfer?.files;
  if (files && files.length > 0) {
    appendFiles(Array.from(files));
  }
}

function handlePaste(ev: ClipboardEvent): void {
  const items = ev.clipboardData?.files;
  if (items && items.length > 0) {
    appendFiles(Array.from(items));
  }
}

function appendFiles(incoming: File[]): void {
  for (const f of incoming) {
    if (stagedFiles.value.length >= 10) break;
    stagedFiles.value.push(f);
  }
}

function removeStagedFile(index: number): void {
  stagedFiles.value.splice(index, 1);
}

async function submit(forceLockOverride = false): Promise<void> {
  if (isSending.value) return;
  const chatId = store.activeChatId;
  const text = inputText.value.trim();
  if (!text && stagedFiles.value.length === 0) return;
  isSending.value = true;
  manualCmdMenuOpen.value = false;
  plusMenuOpen.value = false;
  try {
    const clearComposer = () => {
      if (chatId !== store.activeChatId) {
        drafts.delete(chatId);
      } else {
        inputText.value = "";
        stagedFiles.value = [];
        textareaRef.value?.focus();
      }
    };
    const ok = await store.sendChatMessage(text, [...stagedFiles.value], forceLockOverride, {
      onConfirmed: clearComposer,
      explicitTargetBotIds:
        isGroupChat.value && selectedGroupBotIds.value.length > 0
          ? [...selectedGroupBotIds.value]
          : undefined,
    });
    if (ok) {
      clearComposer();
    }
  } finally {
    isSending.value = false;
  }
}

function handleOutsideMouseDown(ev: MouseEvent): void {
  const root = composerWrapRef.value;
  if (!root) return;
  if (ev.target instanceof Node && !root.contains(ev.target)) {
    plusMenuOpen.value = false;
    manualCmdMenuOpen.value = false;
  }
}

onMounted(() => {
  document.addEventListener("mousedown", handleOutsideMouseDown);
});

onBeforeUnmount(() => {
  document.removeEventListener("mousedown", handleOutsideMouseDown);
});
</script>

<template>
  <div
    ref="composerWrapRef"
    class="mf-composer-wrap"
    :class="{ dragging: isDragging }"
    @dragover.prevent="isDragging = true"
    @dragleave.self="isDragging = false"
    @drop.prevent="handleDrop"
  >
    <!-- Lock conflict override prompt -->
    <div v-if="store.lockConflictNotice" class="mf-lock-conflict-bar">
      <span>
        ⚠️ 项目写锁正被「{{ store.lockConflictNotice.holder.requirement_title }}」占用，强行并发写文件可能导致冲突。
      </span>
      <div class="mf-lock-conflict-actions">
        <button type="button" class="mf-mini-btn" @click="store.lockConflictNotice = null">
          取消
        </button>
        <button type="button" class="mf-mini-btn danger" @click="submit(true)">
          强制接管并发送
        </button>
      </div>
    </div>

    <!-- Group multi-bot concurrent selector -->
    <div v-if="isGroupChat && store.groupBots.length > 0" class="mf-multi-target-bar">
      <span class="mf-multi-target-label">并发对比：</span>
      <button
        v-for="b in store.groupBots"
        :key="b.id"
        type="button"
        class="mf-target-chip"
        :class="{ active: selectedGroupBotIds.includes(b.id) }"
        :title="`点击切换是否同时发送给 ${b.name}`"
        @click="toggleGroupTargetBot(b.id)"
      >
        <BotAvatar :bot-id="b.id" />
        <span>{{ b.name }}</span>
      </button>
      <button type="button" class="mf-mini-btn" @click="selectAllGroupTargets">
        {{ selectedGroupBotIds.length === store.groupBots.length ? "清空" : "全选" }}
      </button>
    </div>

    <!-- Reply Quote Bar -->
    <div v-if="store.replyDraft" class="mf-reply-bar">
      <div class="mf-reply-bar-body">
        <span class="mf-reply-bar-label">引用 {{ store.replyDraft.senderName }}：</span>
        <span class="mf-reply-bar-text">{{ store.replyDraft.excerpt }}</span>
      </div>
      <button type="button" class="mf-icon-btn" @click="store.replyDraft = null">✕</button>
    </div>

    <!-- Staged Files / Images -->
    <div v-if="stagedFiles.length > 0" class="mf-staged-strip">
      <div v-for="(file, idx) in stagedFiles" :key="`${file.name}_${idx}`" class="mf-staged-chip">
        <span>{{ file.type.startsWith("image/") ? "🖼" : "📎" }} {{ file.name }}</span>
        <span class="mf-staged-size">{{ formatBytes(file.size) }}</span>
        <button type="button" class="mf-staged-del" @click="removeStagedFile(idx)">✕</button>
      </div>
    </div>

    <!-- Discord-style `+` Quick Action Menu -->
    <div v-if="plusMenuOpen" class="mf-floating-menu mf-plus-menu">
      <button type="button" class="mf-plus-item" @click="fileInputRef?.click()">
        <span class="mf-plus-icon">🖼️</span>
        <div>
          <div class="mf-plus-label">上传图片或文件</div>
          <div class="mf-plus-hint">支持多选、拖拽或剪贴板粘贴</div>
        </div>
      </button>

      <button type="button" class="mf-plus-item" @click="insertCodeFence">
        <span class="mf-plus-icon">💻</span>
        <div>
          <div class="mf-plus-label">插入代码块</div>
          <div class="mf-plus-hint">添加 Markdown 代码围栏</div>
        </div>
      </button>

      <button v-if="isGroupChat" type="button" class="mf-plus-item" @click="startAtMentionFromMenu">
        <span class="mf-plus-icon">@</span>
        <div>
          <div class="mf-plus-label">@点名群内 Bot</div>
          <div class="mf-plus-hint">指定回复的 Bot</div>
        </div>
      </button>

      <button
        v-if="inputText || stagedFiles.length > 0 || store.replyDraft"
        type="button"
        class="mf-plus-item"
        @click="clearDraft"
      >
        <span class="mf-plus-icon">🧹</span>
        <div>
          <div class="mf-plus-label">清空当前输入</div>
          <div class="mf-plus-hint">移除草稿文字、引用与待发附件</div>
        </div>
      </button>
    </div>

    <!-- Telegram / Discord Style `/` Slash Command Palette -->
    <div v-if="showCommandPalette" class="mf-floating-menu mf-cmd-palette">
      <div class="mf-cmd-palette-header">
        <span>⚡ Bot 快捷指令菜单 ({{ filteredCommands.length }})</span>
        <span class="mf-cmd-kbd-hint">↑↓ 选择 · Tab 填入 · Esc 关闭</span>
      </div>
      <div class="mf-cmd-list">
        <div
          v-for="(cmd, idx) in filteredCommands"
          :key="cmd.name"
          class="mf-cmd-item"
          :class="{ selected: idx === selectedCmdIndex }"
          @mouseenter="selectedCmdIndex = idx"
          @mousedown.prevent="applyCommandToInput(cmd)"
        >
          <div class="mf-cmd-main">
            <span class="mf-cmd-icon">{{ cmd.icon }}</span>
            <div class="mf-cmd-text">
              <div class="mf-cmd-title-line">
                <span class="mf-cmd-name">/{{ cmd.name }}</span>
                <span v-if="cmd.args" class="mf-cmd-args">{{ cmd.args }}</span>
              </div>
              <div class="mf-cmd-desc">{{ cmd.desc }}</div>
            </div>
          </div>
          <button
            v-if="!cmd.needsArg"
            type="button"
            class="mf-cmd-quick-send"
            title="直接发送执行该命令"
            @mousedown.stop.prevent="quickSendCommand(cmd)"
          >
            ↵ 发送
          </button>
        </div>
      </div>
    </div>

    <!-- @Mention Autocomplete -->
    <div v-if="mentionCandidates.length > 0" class="mf-floating-menu mf-mention-popup">
      <button
        v-for="(b, idx) in mentionCandidates"
        :key="b.id"
        type="button"
        class="mf-mention-item"
        :class="{ selected: idx === selectedMentionIndex }"
        @mouseenter="selectedMentionIndex = idx"
        @mousedown.prevent="insertMention(b.id)"
      >
        <span><BotAvatar :bot-id="b.id" /> {{ b.name }}</span>
        <span class="mf-mention-handle">@{{ store.botRuntime[b.id]?.botHandle || b.name.toLowerCase() }}</span>
      </button>
    </div>

    <div class="mf-composer-row">
      <input
        ref="fileInputRef"
        type="file"
        multiple
        class="mf-hidden-input"
        @change="handleFileSelect"
      />

      <div class="mf-composer-tools">
        <button
          type="button"
          class="mf-tool-btn"
          :class="{ active: plusMenuOpen }"
          title="附件与快捷动作菜单（图片/文件、代码块、@点名）"
          @click="togglePlusMenu"
        >
          ＋
        </button>

        <button
          v-if="!store.activeBot?.api"
          type="button"
          class="mf-tool-btn"
          :class="{ active: showCommandPalette }"
          title="打开 Bot 斜杠命令菜单（也可直接输入 / 触发）"
          @click="toggleSlashMenu"
        >
          <span class="mf-slash-glyph">/</span>
          <span>菜单</span>
        </button>
      </div>

      <textarea
        ref="textareaRef"
        v-model="inputText"
        class="mf-textarea"
        rows="2"
        :placeholder="
          store.activeBot?.api
            ? '输入文字、拖拽或粘贴图片/代码文件发送给模型，Shift+Enter 换行'
            : isGroupChat
            ? '输入消息（输入 / 呼出指令菜单，@ 点名或上方勾选 Bot 并发对比，Enter 发送）'
            : '输入私聊消息（输入 / 呼出指令菜单，Enter 发送，Shift+Enter 换行）'
        "
        @compositionstart="handleCompositionStart"
        @compositionend="handleCompositionEnd"
        @keydown="handleKeydown"
        @paste="handlePaste"
      />

      <button
        v-if="store.activeProgressList.length > 0"
        type="button"
        class="mf-send-btn stop"
        :disabled="store.activeCancelPhase === 'cancelling'"
        @click="store.cancelActiveExecution()"
      >
        {{ store.activeCancelPhase === "cancelling" ? "取消中…" : "中断" }}
      </button>
      <button
        type="button"
        class="mf-send-btn"
        :disabled="isSending || (!inputText.trim() && stagedFiles.length === 0)"
        @click="submit(false)"
      >
        发送
      </button>
    </div>

    <div v-if="isDragging" class="mf-drop-overlay">松开鼠标即可添加图片或文件附件</div>
  </div>
</template>
