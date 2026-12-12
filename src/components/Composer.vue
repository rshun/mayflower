<script setup lang="ts">
import { computed, ref } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import { formatBytes } from "@/utils/id";

const store = useWorkbenchStore();
const inputText = ref("");
const textareaRef = ref<HTMLTextAreaElement | null>(null);
const fileInputRef = ref<HTMLInputElement | null>(null);
const stagedFiles = ref<File[]>([]);
const isDragging = ref(false);
const isSending = ref(false);

// Strict IME composition tracking for stable Chinese input focus & Enter handling
const isComposing = ref(false);
let lastCompositionEndAt = 0;

const showMentionMenu = computed(() => {
  if (store.activeTarget?.kind !== "requirement") return false;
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
  // Never trigger send while Chinese/Japanese/Korean IME is composing (handles Safari/WebView2 keyCode 229)
  if (
    ev.isComposing ||
    isComposing.value ||
    ev.keyCode === 229 ||
    Date.now() - lastCompositionEndAt < 40
  ) {
    return;
  }
  if (ev.key === "Enter" && !ev.shiftKey) {
    ev.preventDefault();
    void submit(false);
  }
}

function handleFileSelect(ev: Event): void {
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
  const text = inputText.value.trim();
  if (!text && stagedFiles.value.length === 0) return;
  isSending.value = true;
  try {
    const ok = await store.sendChatMessage(text, [...stagedFiles.value], forceLockOverride);
    if (ok) {
      inputText.value = "";
      stagedFiles.value = [];
      // Preserve focus cleanly after send
      textareaRef.value?.focus();
    }
  } finally {
    isSending.value = false;
  }
}
</script>

<template>
  <div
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

    <!-- @Mention Autocomplete -->
    <div v-if="mentionCandidates.length > 0" class="mf-mention-popup">
      <button
        v-for="b in mentionCandidates"
        :key="b.id"
        type="button"
        class="mf-mention-item"
        @mousedown.prevent="insertMention(b.id)"
      >
        <span>{{ b.avatar }} {{ b.name }}</span>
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
      <button
        type="button"
        class="mf-attach-btn"
        title="添加图片或文件（也支持直接拖拽或粘贴）"
        @click="fileInputRef?.click()"
      >
        📎
      </button>

      <textarea
        ref="textareaRef"
        v-model="inputText"
        class="mf-textarea"
        rows="2"
        :placeholder="
          store.activeTarget?.kind === 'requirement'
            ? '输入消息（Enter 发送，Shift+Enter 换行，输入 @ 点名 Bot，支持拖拽图片/文件）'
            : '输入私聊消息（Enter 发送，Shift+Enter 换行，支持拖拽图片/文件）'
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
