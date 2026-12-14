<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { BotConfig, ProjectFileEntry } from "@/types/workbench";
import { formatBytes } from "@/utils/id";
import { listProjectFilesNative } from "@/utils/nativeBridge";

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
const cursorPos = ref(0);
const stagedFiles = ref<File[]>([]);
const stagedProjectFiles = ref<ProjectFileEntry[]>([]);
const projectFileResults = ref<ProjectFileEntry[]>([]);
const loadingProjectFiles = ref(false);
const isDragging = ref(false);
const isSending = ref(false);
let fileSearchTimer: number | null = null;
let fileSearchSeq = 0;

const plusMenuOpen = ref(false);
const manualCmdMenuOpen = ref(false);
const skillMenuOpen = ref(false);
const skillSearchQuery = ref("");
const slashDismissed = ref(false);
const selectedCmdIndex = ref(0);
const selectedMentionIndex = ref(0);

// Strict IME composition tracking for stable Chinese input focus & Enter handling
const isComposing = ref(false);
let lastCompositionEndAt = 0;

const isGroupChat = computed(() => store.activeTarget?.kind === "requirement" && !store.isPrivate);
const activeWorkDir = computed(() =>
  store.activeTarget?.kind === "requirement" ? store.activeProject?.workDir?.trim() || "" : "",
);
const drafts = new Map<
  string,
  { text: string; files: File[]; projectFiles: ProjectFileEntry[]; skillNames: string[] }
>();
const selectedGroupBotIds = ref<string[]>([]);
const selectedSkillNames = ref<string[]>([]);

const enabledSkills = computed(() => store.skills.filter((s) => s.enabled));
const filteredSkills = computed(() => {
  const q = skillSearchQuery.value.trim().toLowerCase();
  if (!q) return enabledSkills.value;
  return enabledSkills.value.filter(
    (s) => s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q),
  );
});

function toggleSkillMenu(): void {
  skillMenuOpen.value = !skillMenuOpen.value;
  if (skillMenuOpen.value) {
    plusMenuOpen.value = false;
    manualCmdMenuOpen.value = false;
    skillSearchQuery.value = "";
  }
}

function toggleSkillSelection(name: string): void {
  const idx = selectedSkillNames.value.indexOf(name);
  if (idx >= 0) {
    selectedSkillNames.value.splice(idx, 1);
  } else {
    selectedSkillNames.value.push(name);
  }
}

function removeSelectedSkill(index: number): void {
  selectedSkillNames.value.splice(index, 1);
}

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

function selectedGroupOrder(botId: string): number {
  return selectedGroupBotIds.value.indexOf(botId);
}

const selectedOrderSummary = computed(() =>
  selectedGroupBotIds.value
    .map((id, idx) => `${idx + 1}. ${store.groupBots.find((b) => b.id === id)?.name || id}`)
    .join(" → "),
);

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
  if (
    previous &&
    (inputText.value ||
      stagedFiles.value.length ||
      stagedProjectFiles.value.length ||
      selectedSkillNames.value.length)
  ) {
    drafts.set(previous, {
      text: inputText.value,
      files: stagedFiles.value,
      projectFiles: stagedProjectFiles.value,
      skillNames: selectedSkillNames.value,
    });
  }
  const draft = drafts.get(id);
  drafts.delete(id);
  inputText.value = draft?.text ?? "";
  cursorPos.value = inputText.value.length;
  stagedFiles.value = draft?.files ?? [];
  stagedProjectFiles.value = draft?.projectFiles ?? [];
  selectedSkillNames.value = draft?.skillNames ?? [];
  projectFileResults.value = [];
  manualCmdMenuOpen.value = false;
  plusMenuOpen.value = false;
  skillMenuOpen.value = false;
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

type MentionItem =
  | { kind: "bot"; key: string; bot: BotConfig }
  | { kind: "file"; key: string; file: ProjectFileEntry };

function syncCursor(): void {
  const el = textareaRef.value;
  cursorPos.value = el ? (el.selectionStart ?? inputText.value.length) : inputText.value.length;
}

const mentionMatch = computed(() => {
  const pos = Math.min(cursorPos.value, inputText.value.length);
  const head = inputText.value.slice(0, pos);
  return head.match(/(^|[\s，。！？、：(\[「【])@([^\s@"'`<>()[\]{}，。！？、：；]*)$/);
});

const showMentionMenu = computed(() => {
  if (showCommandPalette.value) return false;
  if (!isGroupChat.value && !activeWorkDir.value) return false;
  return Boolean(mentionMatch.value);
});

const mentionQuery = computed(() => (mentionMatch.value?.[2] || "").toLowerCase());

const mentionBotCandidates = computed(() => {
  if (!showMentionMenu.value || !isGroupChat.value) return [];
  const q = mentionQuery.value;
  return store.groupBots.filter((b) => {
    const handle = (store.botRuntime[b.id]?.botHandle || b.name).toLowerCase();
    return !q || handle.includes(q) || b.name.toLowerCase().includes(q);
  });
});

const mentionItems = computed<MentionItem[]>(() => {
  if (!showMentionMenu.value) return [];
  const items: MentionItem[] = [];
  for (const bot of mentionBotCandidates.value) {
    items.push({ kind: "bot", key: `bot:${bot.id}`, bot });
  }
  if (activeWorkDir.value) {
    for (const file of projectFileResults.value) {
      items.push({ kind: "file", key: `file:${file.relPath}`, file });
    }
  }
  return items;
});

watch(
  [showMentionMenu, mentionQuery, activeWorkDir],
  ([open, query, workDir]) => {
    if (fileSearchTimer !== null) {
      window.clearTimeout(fileSearchTimer);
      fileSearchTimer = null;
    }
    if (!open || !workDir) {
      loadingProjectFiles.value = false;
      projectFileResults.value = [];
      return;
    }
    const seq = ++fileSearchSeq;
    loadingProjectFiles.value = true;
    fileSearchTimer = window.setTimeout(() => {
      fileSearchTimer = null;
      void listProjectFilesNative(workDir, query, 30)
        .then((rows) => {
          if (seq === fileSearchSeq) {
            projectFileResults.value = rows;
          }
        })
        .catch(() => {
          if (seq === fileSearchSeq) {
            projectFileResults.value = [];
          }
        })
        .finally(() => {
          if (seq === fileSearchSeq) {
            loadingProjectFiles.value = false;
          }
        });
    }, 90);
  },
  { immediate: true },
);

watch(inputText, (val) => {
  slashDismissed.value = false;
  selectedCmdIndex.value = 0;
  selectedMentionIndex.value = 0;
  if (val.length > 0 && !val.startsWith("/")) {
    manualCmdMenuOpen.value = false;
  }
  void nextTick(syncCursor);
});

function togglePlusMenu(): void {
  plusMenuOpen.value = !plusMenuOpen.value;
  if (plusMenuOpen.value) {
    manualCmdMenuOpen.value = false;
    skillMenuOpen.value = false;
  }
}

function toggleSlashMenu(): void {
  manualCmdMenuOpen.value = !manualCmdMenuOpen.value;
  plusMenuOpen.value = false;
  skillMenuOpen.value = false;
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
  cursorPos.value = inputText.value.length;
  void nextTick(() => {
    const el = textareaRef.value;
    if (el) {
      el.focus();
      el.setSelectionRange(inputText.value.length, inputText.value.length);
      syncCursor();
    }
  });
}

function clearDraft(): void {
  plusMenuOpen.value = false;
  skillMenuOpen.value = false;
  inputText.value = "";
  cursorPos.value = 0;
  stagedFiles.value = [];
  stagedProjectFiles.value = [];
  selectedSkillNames.value = [];
  store.replyDraft = null;
  textareaRef.value?.focus();
}

function replaceMentionAtCursor(replacement: string): void {
  const pos = Math.min(cursorPos.value, inputText.value.length);
  const head = inputText.value.slice(0, pos);
  const tail = inputText.value.slice(pos);
  const m = head.match(/(^|[\s，。！？、：(\[「【])@([^\s@"'`<>()[\]{}，。！？、：；]*)$/);
  if (!m) {
    const needsSpace = inputText.value.length > 0 && !/\s$/.test(inputText.value);
    inputText.value = `${inputText.value}${needsSpace ? " " : ""}${replacement} `;
    cursorPos.value = inputText.value.length;
  } else {
    const prefixEnd = head.length - m[2].length - 1;
    const nextHead = `${head.slice(0, prefixEnd)}${replacement} `;
    inputText.value = `${nextHead}${tail}`;
    cursorPos.value = nextHead.length;
  }
  const nextCaret = cursorPos.value;
  void nextTick(() => {
    const el = textareaRef.value;
    if (el) {
      el.focus();
      el.setSelectionRange(nextCaret, nextCaret);
    }
  });
}

function insertMention(botId: string): void {
  const bot = store.bots.find((b) => b.id === botId);
  if (!bot) return;
  const handle = store.botRuntime[bot.id]?.botHandle || bot.name.toLowerCase();
  replaceMentionAtCursor(`@${handle}`);
}

function insertProjectFileMention(file: ProjectFileEntry): void {
  replaceMentionAtCursor(`@${file.relPath}`);
  const exists = stagedProjectFiles.value.some(
    (f) => f.relPath.toLowerCase() === file.relPath.toLowerCase(),
  );
  if (exists) {
    store.showToast(`已引用项目文件：${file.relPath}`, 1600);
    return;
  }
  stagedProjectFiles.value.push(file);
}

function selectMentionItem(item: MentionItem): void {
  if (item.kind === "bot") {
    insertMention(item.bot.id);
  } else {
    insertProjectFileMention(item.file);
  }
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
    if (
      showCommandPalette.value ||
      plusMenuOpen.value ||
      skillMenuOpen.value ||
      mentionItems.value.length > 0
    ) {
      ev.preventDefault();
      manualCmdMenuOpen.value = false;
      plusMenuOpen.value = false;
      skillMenuOpen.value = false;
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

  // @Mention & Project File Popup keyboard navigation
  if (mentionItems.value.length > 0) {
    const len = mentionItems.value.length;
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
      selectMentionItem(mentionItems.value[selectedMentionIndex.value]);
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
  const skipped: string[] = [];
  for (const f of incoming) {
    if (stagedFiles.value.length >= 10) break;
    const dup = stagedFiles.value.some(
      (ex) => ex.name === f.name && ex.size === f.size && ex.lastModified === f.lastModified,
    );
    if (dup) {
      skipped.push(f.name);
      continue;
    }
    stagedFiles.value.push(f);
  }
  if (skipped.length > 0) {
    store.showToast(`已跳过重复文件：${skipped.join("、")}`, 2000);
  }
}

function removeStagedFile(index: number): void {
  stagedFiles.value.splice(index, 1);
}

function removeStagedProjectFile(index: number): void {
  stagedProjectFiles.value.splice(index, 1);
}

async function submit(forceLockOverride = false): Promise<void> {
  if (isSending.value) return;
  const chatId = store.activeChatId;
  const text = inputText.value.trim();
  if (!text && stagedFiles.value.length === 0 && stagedProjectFiles.value.length === 0) return;
  isSending.value = true;
  manualCmdMenuOpen.value = false;
  plusMenuOpen.value = false;
  skillMenuOpen.value = false;
  try {
    const clearComposer = () => {
      if (chatId !== store.activeChatId) {
        drafts.delete(chatId);
      } else {
        inputText.value = "";
        cursorPos.value = 0;
        stagedFiles.value = [];
        stagedProjectFiles.value = [];
        selectedSkillNames.value = [];
        textareaRef.value?.focus();
      }
    };
    const ok = await store.sendChatMessage(text, [...stagedFiles.value], forceLockOverride, {
      onConfirmed: clearComposer,
      stagedProjectFiles: [...stagedProjectFiles.value],
      activeSkillNames:
        selectedSkillNames.value.length > 0 ? [...selectedSkillNames.value] : undefined,
      explicitTargetBotIds:
        isGroupChat.value && selectedGroupBotIds.value.length > 0
          ? [...selectedGroupBotIds.value]
          : undefined,
      dispatchMode: store.multiBotDispatchMode,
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
    skillMenuOpen.value = false;
  }
}

onMounted(() => {
  document.addEventListener("mousedown", handleOutsideMouseDown);
});

onBeforeUnmount(() => {
  document.removeEventListener("mousedown", handleOutsideMouseDown);
  if (fileSearchTimer !== null) {
    window.clearTimeout(fileSearchTimer);
    fileSearchTimer = null;
  }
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

    <!-- Group multi-bot sequential / parallel selector -->
    <div v-if="isGroupChat && store.groupBots.length > 0" class="mf-multi-target-bar">
      <span class="mf-multi-target-label">多 AI 对比：</span>
      <div class="mf-dispatch-switch" role="group" aria-label="多 AI 回复顺序设置">
        <button
          type="button"
          :class="{ active: store.multiBotDispatchMode === 'sequential' }"
          title="按勾选序号 1 → 2 → 3 依次等待上一位回复后再触发下一位"
          @click="store.setMultiBotDispatchMode('sequential')"
        >
          🔢 顺序
        </button>
        <button
          type="button"
          :class="{ active: store.multiBotDispatchMode === 'parallel' }"
          title="同时并发发送给所有已勾选的 Bot"
          @click="store.setMultiBotDispatchMode('parallel')"
        >
          ⚡ 并发
        </button>
      </div>
      <button
        v-for="b in store.groupBots"
        :key="b.id"
        type="button"
        class="mf-target-chip"
        :class="{ active: selectedGroupOrder(b.id) >= 0 }"
        :title="`点击按先后顺序勾选/取消 ${b.name}`"
        @click="toggleGroupTargetBot(b.id)"
      >
        <span v-if="selectedGroupOrder(b.id) >= 0" class="mf-target-order">
          {{ selectedGroupOrder(b.id) + 1 }}
        </span>
        <BotAvatar :bot-id="b.id" />
        <span>{{ b.name }}</span>
      </button>
      <button type="button" class="mf-mini-btn" @click="selectAllGroupTargets">
        {{ selectedGroupBotIds.length === store.groupBots.length ? "清空" : "全选" }}
      </button>
      <span
        v-if="selectedGroupBotIds.length >= 2 && store.multiBotDispatchMode === 'sequential'"
        class="mf-multi-order-preview"
      >
        依次回复：{{ selectedOrderSummary }}
      </span>
    </div>

    <!-- Reply Quote Bar -->
    <div v-if="store.replyDraft" class="mf-reply-bar">
      <div class="mf-reply-bar-body">
        <span class="mf-reply-bar-label">引用 {{ store.replyDraft.senderName }}：</span>
        <span class="mf-reply-bar-text">{{ store.replyDraft.excerpt }}</span>
      </div>
      <button type="button" class="mf-icon-btn" @click="store.replyDraft = null">✕</button>
    </div>

    <!-- Staged Files / Images / Project Files / Active Skills -->
    <div
      v-if="stagedFiles.length > 0 || stagedProjectFiles.length > 0 || selectedSkillNames.length > 0"
      class="mf-staged-strip"
    >
      <div
        v-for="(skillName, idx) in selectedSkillNames"
        :key="`skill_${skillName}`"
        class="mf-staged-chip skill-chip"
        title="已挂载 Skill 指南（发送本条消息时注入全文）"
      >
        <span>🧩 {{ skillName }}</span>
        <button type="button" class="mf-staged-del" @click="removeSelectedSkill(idx)">✕</button>
      </div>
      <div v-for="(file, idx) in stagedFiles" :key="`${file.name}_${idx}`" class="mf-staged-chip">
        <span>{{ file.type.startsWith("image/") ? "🖼" : "📎" }} {{ file.name }}</span>
        <span class="mf-staged-size">{{ formatBytes(file.size) }}</span>
        <button type="button" class="mf-staged-del" @click="removeStagedFile(idx)">✕</button>
      </div>
      <div
        v-for="(pfile, idx) in stagedProjectFiles"
        :key="`pf_${pfile.relPath}`"
        class="mf-staged-chip project-file"
        :title="`来自当前项目目录：${pfile.relPath}`"
      >
        <span>{{ pfile.isImage ? "🖼" : "📄" }} {{ pfile.relPath }}</span>
        <span class="mf-staged-size">{{ formatBytes(pfile.size) }}</span>
        <button type="button" class="mf-staged-del" @click="removeStagedProjectFile(idx)">✕</button>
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

      <button v-if="isGroupChat || activeWorkDir" type="button" class="mf-plus-item" @click="startAtMentionFromMenu">
        <span class="mf-plus-icon">@</span>
        <div>
          <div class="mf-plus-label">{{ activeWorkDir ? "@ 引用项目文件或点名" : "@点名群内 Bot" }}</div>
          <div class="mf-plus-hint">{{ activeWorkDir ? "读取当前目录文件或指定群内 Bot" : "指定回复的 Bot" }}</div>
        </div>
      </button>

      <button
        v-if="inputText || stagedFiles.length > 0 || stagedProjectFiles.length > 0 || store.replyDraft"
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

    <!-- @Mention & Project File Autocomplete -->
    <div
      v-if="showMentionMenu && (mentionItems.length > 0 || loadingProjectFiles || activeWorkDir)"
      class="mf-floating-menu mf-mention-popup"
    >
      <div v-if="activeWorkDir" class="mf-mention-head">
        <span>📁 当前项目目录文件{{ isGroupChat ? " / 群内 Bot" : "" }}</span>
        <span class="mf-cmd-kbd-hint">{{ loadingProjectFiles ? "检索中…" : "↑↓ 选择 · Enter 填入" }}</span>
      </div>
      <div class="mf-mention-list">
        <button
          v-for="(item, idx) in mentionItems"
          :key="item.key"
          type="button"
          class="mf-mention-item"
          :class="{ selected: idx === selectedMentionIndex }"
          @mouseenter="selectedMentionIndex = idx"
          @mousedown.prevent="selectMentionItem(item)"
        >
          <template v-if="item.kind === 'bot'">
            <span><BotAvatar :bot-id="item.bot.id" /> {{ item.bot.name }}</span>
            <span class="mf-mention-handle">
              @{{ store.botRuntime[item.bot.id]?.botHandle || item.bot.name.toLowerCase() }}
            </span>
          </template>
          <template v-else>
            <span class="mf-mention-file-path">
              {{ item.file.isImage ? "🖼" : "📄" }} {{ item.file.relPath }}
            </span>
            <span class="mf-mention-handle">{{ formatBytes(item.file.size) }}</span>
          </template>
        </button>
        <div v-if="mentionItems.length === 0 && !loadingProjectFiles" class="mf-mention-empty">
          当前目录未匹配到可读取文件
        </div>
      </div>
    </div>

    <!-- Skill Picker Popover -->
    <div v-if="skillMenuOpen" class="mf-floating-menu mf-skill-picker-menu">
      <div class="mf-cmd-palette-header">
        <span>🧩 选择本轮激活的 Skill（已启用的 {{ enabledSkills.length }} 个）</span>
        <span class="mf-cmd-kbd-hint">可多选 · Esc 关闭</span>
      </div>
      <div class="mf-skill-picker-search">
        <input
          v-model="skillSearchQuery"
          type="text"
          class="mf-input"
          placeholder="搜索 Skill 名称或描述…"
          autofocus
        />
      </div>
      <div class="mf-skill-picker-list">
        <button
          v-for="sk in filteredSkills"
          :key="sk.name"
          type="button"
          class="mf-skill-picker-item"
          :class="{ active: selectedSkillNames.includes(sk.name) }"
          @click="toggleSkillSelection(sk.name)"
        >
          <span class="mf-ai-filter-check">
            {{ selectedSkillNames.includes(sk.name) ? "✓" : "" }}
          </span>
          <div class="mf-skill-picker-info">
            <div class="mf-skill-picker-name">
              <span>{{ sk.name }}</span>
              <span class="mf-ext-scope-badge" :class="sk.scope">
                {{ sk.scope === "project" ? "项目" : "全局" }}
              </span>
            </div>
            <div class="mf-skill-picker-desc">{{ sk.description }}</div>
          </div>
        </button>
        <div v-if="filteredSkills.length === 0" class="mf-mention-empty">
          未匹配到已启用的 Skill（可在 ⚙️ 设置 → Skills 中配置目录）
        </div>
      </div>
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
          v-if="enabledSkills.length > 0"
          type="button"
          class="mf-tool-btn"
          :class="{ active: skillMenuOpen || selectedSkillNames.length > 0 }"
          title="挂载 Skill 技能指南（来自通用目录与项目 .agents/skills）"
          @click="toggleSkillMenu"
        >
          <span>🧩</span>
          <span>{{ selectedSkillNames.length > 0 ? `Skill (${selectedSkillNames.length})` : "Skill" }}</span>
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
            ? activeWorkDir
              ? '输入问题，输入 @ 读取当前项目目录文件，或拖拽/粘贴图片与代码文件，Shift+Enter 换行'
              : '输入文字、拖拽或粘贴图片/代码文件发送给模型，Shift+Enter 换行'
            : isGroupChat
            ? activeWorkDir
              ? '输入消息（输入 / 呼出指令，@ 点名 Bot 或读取项目文件，上方可勾选并发对比）'
              : '输入消息（输入 / 呼出指令菜单，@ 点名或上方勾选 Bot 并发对比，Enter 发送）'
            : activeWorkDir
            ? '输入私聊消息（输入 / 呼出指令菜单，@ 读取当前项目文件，Enter 发送）'
            : '输入私聊消息（输入 / 呼出指令菜单，Enter 发送，Shift+Enter 换行）'
        "
        @compositionstart="handleCompositionStart"
        @compositionend="handleCompositionEnd"
        @input="syncCursor"
        @click="syncCursor"
        @keyup="syncCursor"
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
        :disabled="isSending || (!inputText.trim() && stagedFiles.length === 0 && stagedProjectFiles.length === 0)"
        @click="submit(false)"
      >
        发送
      </button>
    </div>

    <div v-if="isDragging" class="mf-drop-overlay">松开鼠标即可添加图片或文件附件</div>
  </div>
</template>
