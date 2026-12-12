<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ChatMessage } from "@/types/workbench";
import { copyCodeFromButton, renderMarkdown } from "@/utils/markdown";
import { formatBytes, formatTime } from "@/utils/id";

const store = useWorkbenchStore();
const containerRef = ref<HTMLElement | null>(null);
const stickToBottom = ref(true);
const nowTick = ref(Date.now());
let tickTimer: number | null = null;
let resizeObserver: ResizeObserver | null = null;

// Virtualized window slicing for long chats with anti-jitter bottom anchoring
const WINDOW_SIZE = 120;
const visibleStart = ref(0);

const totalMessages = computed(() => store.activeMessages.length);
const renderedMessages = computed(() => {
  const list = store.activeMessages;
  if (list.length <= WINDOW_SIZE) return list;
  const start = Math.max(0, Math.min(visibleStart.value, list.length - WINDOW_SIZE));
  return list.slice(start);
});
const hasOlderHidden = computed(() => totalMessages.value > renderedMessages.value.length);

function syncWindowToBottom(): void {
  visibleStart.value = Math.max(0, store.activeMessages.length - WINDOW_SIZE);
}

function loadOlderWindow(): void {
  const el = containerRef.value;
  const prevHeight = el?.scrollHeight || 0;
  visibleStart.value = Math.max(0, visibleStart.value - 80);
  void nextTick(() => {
    if (el) {
      el.scrollTop = el.scrollHeight - prevHeight;
    }
  });
}

function scrollToBottom(force = false): void {
  const el = containerRef.value;
  if (!el) return;
  if (force || stickToBottom.value) {
    el.scrollTop = el.scrollHeight;
  }
}

function handleScroll(): void {
  const el = containerRef.value;
  if (!el) return;
  const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
  stickToBottom.value = distFromBottom < 72;
  if (el.scrollTop < 120 && hasOlderHidden.value) {
    loadOlderWindow();
  }
}

function handleContentClick(ev: MouseEvent): void {
  const target = ev.target as HTMLElement | null;
  if (!target) return;
  const copyBtn = target.closest(".mf-copy-btn") as HTMLElement | null;
  if (copyBtn) {
    void copyCodeFromButton(copyBtn);
  }
}

function startReply(msg: ChatMessage): void {
  store.replyDraft = {
    messageId: msg.id,
    senderName: msg.senderName,
    excerpt: msg.text.replace(/\s+/g, " ").slice(0, 140) || "[附件消息]",
  };
}

function formatElapsed(startedAt: number): string {
  const secs = Math.max(1, Math.floor((nowTick.value - startedAt) / 1000));
  if (secs < 60) return `${secs}s`;
  return `${Math.floor(secs / 60)}m${secs % 60}s`;
}

function isButtonPending(msg: ChatMessage, command: string): boolean {
  return Boolean(store.pendingButtonKeys[`${msg.id}:${command}`]);
}

watch(
  () => store.activeChatId,
  async () => {
    stickToBottom.value = true;
    syncWindowToBottom();
    await nextTick();
    scrollToBottom(true);
  },
);

watch(
  () => [store.activeMessages.length, store.activeProgressList.length],
  async () => {
    if (stickToBottom.value) {
      syncWindowToBottom();
      await nextTick();
      scrollToBottom(true);
    }
  },
);

watch(
  () => store.highlightedMessageId,
  async (msgId) => {
    if (!msgId) return;
    const idx = store.activeMessages.findIndex((m) => m.id === msgId);
    if (idx >= 0 && idx < visibleStart.value) {
      visibleStart.value = Math.max(0, idx - 10);
    }
    await nextTick();
    const node = containerRef.value?.querySelector(`[data-msg-id="${msgId}"]`);
    node?.scrollIntoView({ behavior: "smooth", block: "center" });
  },
);

onMounted(() => {
  syncWindowToBottom();
  void nextTick(() => scrollToBottom(true));
  tickTimer = window.setInterval(() => {
    nowTick.value = Date.now();
  }, 1000);
  if (containerRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => {
      if (stickToBottom.value) {
        scrollToBottom(true);
      }
    });
    resizeObserver.observe(containerRef.value);
  }
});

onBeforeUnmount(() => {
  if (tickTimer !== null) window.clearInterval(tickTimer);
  resizeObserver?.disconnect();
});
</script>

<template>
  <div ref="containerRef" class="mf-message-list" @scroll="handleScroll" @click="handleContentClick">
    <div v-if="hasOlderHidden" class="mf-load-older">
      <button type="button" class="mf-mini-btn" @click="loadOlderWindow">加载更早消息</button>
    </div>

    <div v-if="renderedMessages.length === 0 && store.activeProgressList.length === 0" class="mf-empty-chat">
      <div class="mf-empty-emblem">
        <svg width="30" height="30" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M12 3v11M12 4.2c3.8 1.4 6.2 4.3 6.6 8.3H12M12 6.2C9.2 7.4 7.3 9.5 6.8 12.5H12"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
          <path
            d="M4.5 15.2h15l-2.1 3.6H6.8l-2.3-3.6Z"
            fill="currentColor"
            fill-opacity="0.28"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linejoin="round"
          />
          <path
            d="M4 20.5c2 .8 4-.8 6 0s4-.8 6 0 2.7-.4 4-.2"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
          />
        </svg>
      </div>
      <div class="mf-empty-title">五月花工作台 · 准备就绪</div>
      <div class="mf-empty-sub">
        输入 <code>/</code> 或点击左下角命令菜单快速调用 Bot 指令；支持拖拽图片/文件，群聊支持 <code>@点名</code> 与多 Bot 智能圆桌接力。
      </div>
    </div>

    <div
      v-for="msg in renderedMessages"
      :key="msg.id"
      :data-msg-id="msg.id"
      class="mf-msg-row"
      :class="[
        `mf-msg-${msg.senderType}`,
        { highlighted: store.highlightedMessageId === msg.id },
      ]"
    >
      <div
        v-if="msg.senderType === 'bot'"
        class="mf-msg-avatar"
        :style="{ backgroundColor: msg.senderColor || '#4f8cff' }"
      >
        {{ msg.senderAvatar || "🤖" }}
      </div>

      <div class="mf-bubble">
        <div class="mf-bubble-meta">
          <span class="mf-sender-name">{{ msg.senderName }}</span>
          <span class="mf-msg-time">{{ formatTime(msg.createdAt) }}</span>
          <button type="button" class="mf-reply-btn" title="引用回复" @click="startReply(msg)">
            ↩ 回复
          </button>
        </div>

        <div v-if="msg.replyTo" class="mf-quote-box">
          <div class="mf-quote-sender">{{ msg.replyTo.senderName }}</div>
          <div class="mf-quote-text">{{ msg.replyTo.excerpt }}</div>
        </div>

        <!-- eslint-disable-next-line vue/no-v-html -->
        <div v-if="msg.text" class="mf-markdown" v-html="renderMarkdown(msg.text)" />

        <!-- Attachments / Images -->
        <div v-if="msg.attachments && msg.attachments.length > 0" class="mf-attachments">
          <div v-for="att in msg.attachments" :key="att.attachment_id" class="mf-attachment-item">
            <template v-if="att.is_image && store.getAttachmentPreviewUrl(att)">
              <img
                :src="store.getAttachmentPreviewUrl(att)"
                :alt="att.name"
                class="mf-img-thumb"
                loading="lazy"
                @click="store.lightboxImageUrl = store.getAttachmentPreviewUrl(att)"
              />
            </template>
            <div class="mf-file-card">
              <div class="mf-file-info">
                <div class="mf-file-name">{{ att.is_image ? "🖼" : "📎" }} {{ att.name }}</div>
                <div class="mf-file-meta">
                  <span>{{ formatBytes(att.size) }}</span>
                  <span v-if="att.project_ref" class="mf-ref-tag">
                    项目文件：{{ att.project_ref.rel_path }}
                  </span>
                  <span v-else class="mf-ref-tag">附件 ID：{{ att.attachment_id }}</span>
                </div>
              </div>
              <button
                type="button"
                class="mf-mini-btn"
                @click="store.openAttachmentOrProjectFile(att)"
              >
                打开
              </button>
            </div>
          </div>
        </div>

        <!-- Inline Buttons (DirectBotCallback + Idempotency Key) -->
        <div v-if="msg.buttons && msg.buttons.length > 0" class="mf-inline-buttons">
          <div v-for="(row, rIdx) in msg.buttons" :key="rIdx" class="mf-btn-row">
            <button
              v-for="(btn, bIdx) in row"
              :key="`${rIdx}_${bIdx}`"
              type="button"
              class="mf-inline-btn"
              :class="`btn-${btn.style || 'secondary'}`"
              :disabled="isButtonPending(msg, btn.command)"
              @click="store.clickInlineButton(msg, btn)"
            >
              {{ isButtonPending(msg, btn.command) ? "执行中…" : btn.label }}
            </button>
          </div>
        </div>

        <!-- Emoji Reactions -->
        <div v-if="msg.reactions && msg.reactions.length > 0" class="mf-reactions">
          <span v-for="(r, idx) in msg.reactions" :key="idx" class="mf-reaction-chip">
            {{ r.emoji }}
          </span>
        </div>
      </div>
    </div>

    <!-- Real-time Progress Cards (zero 3s throttle) -->
    <div v-for="prog in store.activeProgressList" :key="prog.progressId" class="mf-progress-card">
      <div class="mf-progress-left">
        <span class="mf-spinner" />
        <div>
          <div class="mf-progress-title">
            {{ prog.displayName }} ·
            <span v-if="prog.cancelPhase === 'cancelling'" class="mf-cancel-badge cancelling">
              正在取消…
            </span>
            <span v-else>{{ prog.text }}</span>
          </div>
          <div class="mf-progress-sub">实时进度 · 已运行 {{ formatElapsed(prog.startedAt) }}</div>
        </div>
      </div>
      <button
        type="button"
        class="mf-stop-btn"
        :disabled="prog.cancelPhase === 'cancelling'"
        @click="store.cancelActiveExecution()"
      >
        {{ prog.cancelPhase === "cancelling" ? "正在取消…" : "⏹ 中断" }}
      </button>
    </div>

    <!-- Explicit Cancelled State Banner -->
    <div v-if="store.activeCancelPhase === 'cancelled'" class="mf-cancelled-pill">
      ⏹ 已取消当前执行
    </div>

    <!-- Jump to bottom floating button -->
    <button
      v-if="!stickToBottom && renderedMessages.length > 0"
      type="button"
      class="mf-jump-bottom"
      @click="scrollToBottom(true)"
    >
      ↓ 回到底部
    </button>
  </div>
</template>
