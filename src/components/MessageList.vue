<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import {
  filterChatMessagesByBots,
  formatUsageSummary,
  isDirect,
  splitAttachmentTextBlocks,
  stripAttachmentTextBlocks,
} from "@/services/apiChat";
import type { BotConfig, ChatMessage } from "@/types/workbench";
import { copyCodeFromButton, renderMarkdown, renderStreamingMarkdown } from "@/utils/markdown";
import { formatBytes, formatTime } from "@/utils/id";

const store = useWorkbenchStore();
const containerRef = ref<HTMLElement | null>(null);
const stickToBottom = ref(true);
const nowTick = ref(Date.now());
let tickTimer: number | null = null;
let resizeObserver: ResizeObserver | null = null;
let scrollRafId: number | null = null;

// Virtualized window slicing for long chats with anti-jitter bottom anchoring
const WINDOW_SIZE = 120;
const visibleStart = ref(0);
const lastSelectedAnchorId = ref<string | null>(null);
const batchConfirmKind = ref<"selected" | "all" | null>(null);
const singleDeleteConfirmId = ref<string | null>(null);
const expandedDocKeys = ref<Record<string, boolean>>({});
const copiedDocKey = ref<string | null>(null);
let copiedDocTimer: number | null = null;
const showJumpTop = ref(false);
const filteredBotIds = ref<string[]>([]);
const includeUserInFilter = ref(false);

function isDocExpanded(key: string): boolean {
  return Boolean(expandedDocKeys.value[key]);
}

function toggleDocExpanded(key: string): void {
  expandedDocKeys.value = {
    ...expandedDocKeys.value,
    [key]: !expandedDocKeys.value[key],
  };
}

async function copyDocContent(key: string, content: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(content);
    copiedDocKey.value = key;
    if (copiedDocTimer !== null) window.clearTimeout(copiedDocTimer);
    copiedDocTimer = window.setTimeout(() => {
      if (copiedDocKey.value === key) copiedDocKey.value = null;
      copiedDocTimer = null;
    }, 1500);
  } catch {
    store.showToast("复制文档内容失败");
  }
}

const isFilterActive = computed(() => filteredBotIds.value.length > 0);
const filterableBots = computed(() => {
  const counts = new Map<string, number>();
  const metaMap = new Map<string, { id: string; name: string; avatar?: string; color?: string }>();
  for (const m of store.activeMessages) {
    if (m.senderType === "bot" && m.botId) {
      counts.set(m.botId, (counts.get(m.botId) || 0) + 1);
      if (!metaMap.has(m.botId)) {
        metaMap.set(m.botId, {
          id: m.botId,
          name: m.senderName || "Bot",
          avatar: m.senderAvatar,
          color: m.senderColor,
        });
      }
    }
  }
  const ordered: Array<{ id: string; name: string; avatar?: string; color?: string; count: number }> = [];
  const seen = new Set<string>();
  for (const b of store.chatBots) {
    if (!store.isPrivate || (counts.get(b.id) || 0) > 0) {
      seen.add(b.id);
      ordered.push({
        id: b.id,
        name: b.name,
        avatar: b.avatar,
        color: b.color,
        count: counts.get(b.id) || 0,
      });
    }
  }
  for (const [id, meta] of metaMap.entries()) {
    if (!seen.has(id)) {
      ordered.push({ ...meta, count: counts.get(id) || 0 });
    }
  }
  return ordered;
});
const showAiFilterBar = computed(
  () =>
    filterableBots.value.length > 0 &&
    (!store.isPrivate || filterableBots.value.some((b) => b.count > 0)),
);
const filteredMessages = computed(() =>
  filterChatMessagesByBots(store.activeMessages, filteredBotIds.value, {
    includeUser: includeUserInFilter.value,
  }),
);
const totalMessages = computed(() => filteredMessages.value.length);
const selectedSet = computed(() => new Set(store.selectedMessageIds));
const visibleSelectedCount = computed(() =>
  filteredMessages.value.reduce((n, m) => n + (selectedSet.value.has(m.id) ? 1 : 0), 0),
);
const isAllSelected = computed(
  () => totalMessages.value > 0 && visibleSelectedCount.value >= totalMessages.value,
);
const renderedMessages = computed(() => {
  const list = filteredMessages.value;
  if (list.length <= WINDOW_SIZE) return list;
  const start = Math.max(0, Math.min(visibleStart.value, list.length - WINDOW_SIZE));
  return list.slice(start);
});
const hasOlderHidden = computed(() => totalMessages.value > renderedMessages.value.length);

function pruneHiddenSelection(): void {
  if (!store.isSelectingMessages || !isFilterActive.value) return;
  const visibleIds = new Set(filteredMessages.value.map((m) => m.id));
  const hiddenSelected = store.selectedMessageIds.filter((id) => !visibleIds.has(id));
  if (hiddenSelected.length > 0) {
    store.setMessagesSelected(hiddenSelected, false);
  }
}

function toggleFilterBot(botId: string): void {
  const idx = filteredBotIds.value.indexOf(botId);
  if (idx >= 0) {
    filteredBotIds.value = filteredBotIds.value.filter((id) => id !== botId);
  } else {
    filteredBotIds.value = [...filteredBotIds.value, botId];
  }
  pruneHiddenSelection();
}

function resetAiFilter(): void {
  filteredBotIds.value = [];
  includeUserInFilter.value = false;
  pruneHiddenSelection();
}

function syncWindowToBottom(): void {
  visibleStart.value = Math.max(0, filteredMessages.value.length - WINDOW_SIZE);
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

async function scrollToTop(): Promise<void> {
  stickToBottom.value = false;
  if (visibleStart.value > 0) {
    visibleStart.value = 0;
    await nextTick();
  }
  const el = containerRef.value;
  if (!el) return;
  el.scrollTo({ top: 0, behavior: "smooth" });
}

function scheduleScrollToBottom(): void {
  if (scrollRafId !== null || typeof window === "undefined") return;
  scrollRafId = window.requestAnimationFrame(() => {
    scrollRafId = null;
    scrollToBottom(true);
  });
}

function handleScroll(): void {
  const el = containerRef.value;
  if (!el) return;
  const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
  stickToBottom.value = distFromBottom < 72;
  showJumpTop.value = el.scrollTop > 240 || hasOlderHidden.value;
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

function startMultiSelectFrom(msg: ChatMessage): void {
  singleDeleteConfirmId.value = null;
  batchConfirmKind.value = null;
  lastSelectedAnchorId.value = msg.id;
  store.enterMessageSelectMode(msg.id);
}

function handleMessageRowClick(ev: MouseEvent, msg: ChatMessage): void {
  if (!store.isSelectingMessages) return;
  const target = ev.target as HTMLElement | null;
  if (target?.closest("a, .mf-copy-btn")) return;
  ev.preventDefault();
  ev.stopPropagation();
  batchConfirmKind.value = null;

  const all = filteredMessages.value;
  if (ev.shiftKey && lastSelectedAnchorId.value) {
    const anchorIdx = all.findIndex((m) => m.id === lastSelectedAnchorId.value);
    const curIdx = all.findIndex((m) => m.id === msg.id);
    if (anchorIdx >= 0 && curIdx >= 0) {
      const [from, to] = anchorIdx <= curIdx ? [anchorIdx, curIdx] : [curIdx, anchorIdx];
      const rangeIds = all.slice(from, to + 1).map((m) => m.id);
      store.setMessagesSelected(rangeIds, true);
      lastSelectedAnchorId.value = msg.id;
      return;
    }
  }

  store.toggleMessageSelected(msg.id);
  lastSelectedAnchorId.value = msg.id;
}

function toggleSelectAll(): void {
  batchConfirmKind.value = null;
  const visibleIds = filteredMessages.value.map((m) => m.id);
  if (isAllSelected.value) {
    store.setMessagesSelected(visibleIds, false);
  } else {
    store.setMessagesSelected(visibleIds, true);
  }
}

async function confirmBatchDelete(): Promise<void> {
  const mode = batchConfirmKind.value;
  batchConfirmKind.value = null;
  if (mode === "all") {
    await store.clearActiveChatMessages();
  } else if (mode === "selected") {
    await store.deleteSelectedMessages();
  }
}

async function confirmSingleDelete(msgId: string): Promise<void> {
  singleDeleteConfirmId.value = null;
  if (!store.activeChatId) return;
  await store.deleteMessagesByIds(store.activeChatId, [msgId]);
}

function formatElapsed(startedAt: number): string {
  const secs = Math.max(1, Math.floor((nowTick.value - startedAt) / 1000));
  if (secs < 60) return `${secs}s`;
  return `${Math.floor(secs / 60)}m${secs % 60}s`;
}

function isButtonPending(msg: ChatMessage, command: string): boolean {
  return Boolean(store.pendingButtonKeys[`${msg.id}:${command}`]);
}

function isApiBotMessage(msg: ChatMessage): boolean {
  return msg.senderType === "bot" && Boolean(msg.botId && store.bots.some((b) => b.id === msg.botId && b.api));
}

function otherApiBotsForMsg(msg: ChatMessage): BotConfig[] {
  return store.chatBots.filter((b) => b.api && b.id !== msg.botId);
}

function handleSwitchBotRegenerate(msgId: string, ev: Event): void {
  const select = ev.target as HTMLSelectElement;
  const targetBotId = select.value;
  select.value = "";
  if (targetBotId) {
    void store.regenerateBotMessage(msgId, targetBotId);
  }
}

watch(
  () => store.activeChatId,
  async () => {
    batchConfirmKind.value = null;
    singleDeleteConfirmId.value = null;
    lastSelectedAnchorId.value = null;
    expandedDocKeys.value = {};
    filteredBotIds.value = [];
    includeUserInFilter.value = false;
    showJumpTop.value = false;
    stickToBottom.value = true;
    syncWindowToBottom();
    await nextTick();
    scrollToBottom(true);
  },
);

watch(
  () => [filteredBotIds.value.join(","), includeUserInFilter.value] as const,
  async () => {
    pruneHiddenSelection();
    syncWindowToBottom();
    await nextTick();
    if (stickToBottom.value) {
      scrollToBottom(true);
    }
    const el = containerRef.value;
    showJumpTop.value = Boolean(el && (el.scrollTop > 240 || hasOlderHidden.value));
  },
);

watch(
  () => store.isSelectingMessages,
  (selecting) => {
    if (!selecting) {
      batchConfirmKind.value = null;
      lastSelectedAnchorId.value = null;
    } else {
      singleDeleteConfirmId.value = null;
    }
  },
);

watch(
  () => [
    filteredMessages.value.length,
    store.activeProgressList.length,
    store.activeProgressList
      .map((p) => `${p.streamingText?.length || 0}:${p.streamingReasoning?.length || 0}`)
      .join(","),
  ],
  async () => {
    if (stickToBottom.value) {
      syncWindowToBottom();
      await nextTick();
      scheduleScrollToBottom();
    }
  },
);

watch(
  () => store.highlightedMessageId,
  async (msgId) => {
    if (!msgId) return;
    if (
      store.activeMessages.some((m) => m.id === msgId) &&
      !filteredMessages.value.some((m) => m.id === msgId)
    ) {
      resetAiFilter();
    }
    const idx = filteredMessages.value.findIndex((m) => m.id === msgId);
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
    if (store.activeProgressList.length > 0) {
      nowTick.value = Date.now();
    }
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
  if (scrollRafId !== null) window.cancelAnimationFrame(scrollRafId);
  if (copiedDocTimer !== null) window.clearTimeout(copiedDocTimer);
  resizeObserver?.disconnect();
});
</script>

<template>
  <div ref="containerRef" class="mf-message-list" @scroll="handleScroll" @click="handleContentClick">
    <!-- Sticky Multi-Select Batch Deletion Bar -->
    <div v-if="store.isSelectingMessages" class="mf-multiselect-bar" @click.stop>
      <div class="mf-multiselect-info">
        <span class="mf-multiselect-badge">
          已选 {{ store.selectedMessageIds.length }} / {{ totalMessages }} 条
        </span>
        <span class="mf-multiselect-hint">
          {{ isFilterActive ? `当前筛选可见 ${totalMessages} 条 · 仅可勾选可见消息` : "点击消息勾选，按住 Shift 点击可连选区间" }}
        </span>
      </div>

      <div v-if="batchConfirmKind" class="mf-multiselect-actions">
        <span class="mf-multiselect-confirm-text">
          {{
            batchConfirmKind === "all"
              ? `确认清空全部 ${totalMessages} 条本地消息？`
              : `确认删除已选的 ${store.selectedMessageIds.length} 条消息？`
          }}
        </span>
        <button type="button" class="mf-mini-btn" @click="batchConfirmKind = null">取消</button>
        <button type="button" class="mf-mini-btn danger" @click="confirmBatchDelete">
          确认删除
        </button>
      </div>

      <div v-else class="mf-multiselect-actions">
        <button type="button" class="mf-mini-btn" @click="toggleSelectAll">
          {{ isAllSelected ? "取消全选" : "全选" }}
        </button>
        <button
          type="button"
          class="mf-mini-btn"
          :disabled="totalMessages === 0 || isFilterActive"
          :title="isFilterActive ? '请先取消 AI 筛选后再清空全部消息' : '一键清空当前会话所有本地记录'"
          @click="batchConfirmKind = 'all'"
        >
          🧹 清空全部
        </button>
        <button
          type="button"
          class="mf-mini-btn danger"
          :disabled="store.selectedMessageIds.length === 0"
          @click="batchConfirmKind = 'selected'"
        >
          🗑 删除所选 ({{ store.selectedMessageIds.length }})
        </button>
        <button type="button" class="mf-mini-btn" @click="store.exitMessageSelectMode()">
          完成
        </button>
      </div>
    </div>

    <!-- Sticky AI Reply Filter Bar -->
    <div v-if="showAiFilterBar && !store.isSelectingMessages" class="mf-ai-filter-bar" @click.stop>
      <span class="mf-ai-filter-label">只看 AI：</span>
      <button
        type="button"
        class="mf-ai-filter-chip"
        :class="{ active: !isFilterActive }"
        @click="resetAiFilter"
      >
        全部 ({{ store.activeMessages.length }})
      </button>
      <button
        v-for="fb in filterableBots"
        :key="fb.id"
        type="button"
        class="mf-ai-filter-chip"
        :class="{ active: filteredBotIds.includes(fb.id) }"
        :title="`筛选只看 ${fb.name} 的回复（支持多选）`"
        @click="toggleFilterBot(fb.id)"
      >
        <BotAvatar :bot-id="fb.id" :fallback="fb.avatar" :color="fb.color" />
        <span>{{ fb.name }}</span>
        <span class="mf-ai-filter-count">{{ fb.count }}</span>
      </button>
      <button
        v-if="isFilterActive"
        type="button"
        class="mf-ai-filter-chip"
        :class="{ active: includeUserInFilter }"
        title="切换是否同时显示自己的提问"
        @click="includeUserInFilter = !includeUserInFilter"
      >
        含我的提问
      </button>
      <button v-if="isFilterActive" type="button" class="mf-mini-btn" @click="resetAiFilter">
        重置
      </button>
    </div>

    <div v-if="hasOlderHidden" class="mf-load-older">
      <button type="button" class="mf-mini-btn" @click="loadOlderWindow">加载更早消息</button>
    </div>

    <div v-if="renderedMessages.length === 0 && store.activeProgressList.length === 0 && isFilterActive" class="mf-empty-chat">
      <div class="mf-empty-title">当前筛选的 AI 暂无回复</div>
      <div class="mf-empty-sub">可以切换其他 AI 芯片、勾选「含我的提问」，或恢复查看全部消息。</div>
      <button type="button" class="mf-btn primary" @click="resetAiFilter">显示全部消息</button>
    </div>

    <div v-else-if="renderedMessages.length === 0 && store.activeProgressList.length === 0" class="mf-empty-chat">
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
      <div v-if="store.activeBot?.api" class="mf-empty-sub">
        直接输入文字与 {{ store.activeBot.name }} 对话。Mayflower 发送本话题的近期对话和引用。{{ isDirect(store.activeBot.api.provider) ? "本机 CLI 在只读/Plan 边界下运行（已绑定项目目录时可读该项目文件），并支持 @ 读取当前目录文件。" : "API 模式支持通过 @ 或附件上传主动读取当前项目目录文件（默认排除 .env/密钥等敏感文件）。" }}
      </div>
      <div v-else class="mf-empty-sub">
        输入 <code>/</code> 或点击左下角命令菜单快速调用 Bot 指令；支持拖拽图片/文件，在群聊中用 <code>@点名</code> 指定回复的 Bot。
      </div>
    </div>

    <div
      v-for="msg in renderedMessages"
      :key="msg.id"
      :data-msg-id="msg.id"
      class="mf-msg-row"
      :class="[
        `mf-msg-${msg.senderType}`,
        {
          'mf-msg-divider-row': msg.kind === 'context_divider',
          highlighted: store.highlightedMessageId === msg.id,
          'select-mode': store.isSelectingMessages,
          selected: store.isSelectingMessages && selectedSet.has(msg.id),
        },
      ]"
      @click="handleMessageRowClick($event, msg)"
    >
      <template v-if="msg.kind === 'context_divider'">
        <div class="mf-context-divider">
          <span class="mf-context-divider-line" />
          <span class="mf-context-divider-label">🧹 {{ msg.text }}</span>
          <button
            v-if="!store.isSelectingMessages"
            type="button"
            class="mf-msg-action-btn"
            title="移除此分隔线"
            @click.stop="confirmSingleDelete(msg.id)"
          >
            ✕
          </button>
          <span class="mf-context-divider-line" />
        </div>
      </template>

      <template v-else>
      <button
        v-if="store.isSelectingMessages"
        type="button"
        class="mf-msg-checkbox"
        :class="{ checked: selectedSet.has(msg.id) }"
        :aria-checked="selectedSet.has(msg.id)"
        role="checkbox"
        title="勾选/取消勾选该条消息（Shift+点击连选）"
        @click.stop="handleMessageRowClick($event, msg)"
      >
        <span v-if="selectedSet.has(msg.id)">✓</span>
      </button>

      <BotAvatar
        v-if="msg.senderType === 'bot'"
        class="mf-msg-avatar"
        :bot-id="msg.botId"
        :fallback="msg.senderAvatar"
        :color="msg.senderColor"
      />

      <div class="mf-bubble">
        <div class="mf-bubble-meta">
          <span class="mf-sender-name">{{ msg.senderName }}</span>
          <span class="mf-msg-time">{{ formatTime(msg.createdAt) }}</span>

          <template v-if="!store.isSelectingMessages">
            <template v-if="singleDeleteConfirmId === msg.id">
              <span class="mf-bubble-actions" @click.stop>
                <span class="mf-msg-del-prompt">删除此条？</span>
                <button
                  type="button"
                  class="mf-msg-action-btn"
                  @click.stop="singleDeleteConfirmId = null"
                >
                  取消
                </button>
                <button
                  type="button"
                  class="mf-msg-action-btn danger"
                  @click.stop="confirmSingleDelete(msg.id)"
                >
                  确认
                </button>
              </span>
            </template>
            <span v-else class="mf-bubble-actions">
              <button
                type="button"
                class="mf-msg-action-btn"
                title="引用回复"
                @click.stop="startReply(msg)"
              >
                ↩ 回复
              </button>
              <button
                v-if="msg.senderType === 'user' && msg.text"
                type="button"
                class="mf-msg-action-btn"
                title="回填到输入框修改重发"
                @click.stop="store.prefillComposer(stripAttachmentTextBlocks(msg.text))"
              >
                ✏️ 重发
              </button>
              <button
                v-if="isApiBotMessage(msg)"
                type="button"
                class="mf-msg-action-btn"
                title="用当前 Bot 重新生成回复"
                @click.stop="store.regenerateBotMessage(msg.id)"
              >
                ↻ 重答
              </button>
              <select
                v-if="isApiBotMessage(msg) && otherApiBotsForMsg(msg).length > 0"
                class="mf-msg-action-select"
                title="换一个 Bot 重新回答该问题"
                @click.stop
                @change="handleSwitchBotRegenerate(msg.id, $event)"
              >
                <option value="">🔀 换 Bot</option>
                <option v-for="ob in otherApiBotsForMsg(msg)" :key="ob.id" :value="ob.id">
                  {{ ob.name }}
                </option>
              </select>
              <button
                type="button"
                class="mf-msg-action-btn"
                title="多选批量删除消息"
                @click.stop="startMultiSelectFrom(msg)"
              >
                ☑ 多选
              </button>
              <button
                type="button"
                class="mf-msg-action-btn"
                title="删除此条消息"
                @click.stop="singleDeleteConfirmId = msg.id"
              >
                🗑
              </button>
            </span>
          </template>
        </div>

        <div v-if="msg.replyTo" class="mf-quote-box">
          <div class="mf-quote-sender">{{ msg.replyTo.senderName }}</div>
          <div class="mf-quote-text">{{ msg.replyTo.excerpt }}</div>
        </div>

        <details v-if="msg.reasoning" class="mf-reasoning-box">
          <summary>💭 思考过程（{{ msg.reasoning.length }} 字）</summary>
          <!-- eslint-disable-next-line vue/no-v-html -->
          <div class="mf-markdown mf-reasoning-body" v-html="renderMarkdown(msg.reasoning)" />
        </details>

        <template v-if="msg.text">
          <template v-for="(seg, segIdx) in splitAttachmentTextBlocks(msg.text)" :key="`${msg.id}_seg_${segIdx}`">
            <!-- eslint-disable-next-line vue/no-v-html -->
            <div v-if="seg.kind === 'text'" class="mf-markdown" v-html="renderMarkdown(seg.content)" />
            <div v-else class="mf-doc-preview-card" @click.stop>
              <div class="mf-doc-preview-head">
                <span class="mf-doc-preview-title" :title="seg.name">📄 {{ seg.name }}</span>
                <div class="mf-doc-preview-actions">
                  <span class="mf-doc-preview-meta">共 {{ seg.totalLines }} 行</span>
                  <button
                    type="button"
                    class="mf-doc-preview-btn"
                    @click.stop="copyDocContent(`${msg.id}:${segIdx}`, seg.content)"
                  >
                    {{ copiedDocKey === `${msg.id}:${segIdx}` ? "已复制" : "复制" }}
                  </button>
                  <button
                    v-if="seg.truncated"
                    type="button"
                    class="mf-doc-preview-btn"
                    @click.stop="toggleDocExpanded(`${msg.id}:${segIdx}`)"
                  >
                    {{ isDocExpanded(`${msg.id}:${segIdx}`) ? "收起" : `展开全文 (+${seg.hiddenLines} 行)` }}
                  </button>
                </div>
              </div>
              <pre
                class="mf-doc-preview-body"
                :class="{ expanded: isDocExpanded(`${msg.id}:${segIdx}`) }"
              ><code>{{ isDocExpanded(`${msg.id}:${segIdx}`) ? seg.content : seg.preview }}</code></pre>
              <button
                v-if="seg.truncated && !isDocExpanded(`${msg.id}:${segIdx}`)"
                type="button"
                class="mf-doc-preview-more"
                @click.stop="toggleDocExpanded(`${msg.id}:${segIdx}`)"
              >
                … 已折叠剩余 {{ seg.hiddenLines }} 行，点击展开全部
              </button>
            </div>
          </template>
        </template>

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

        <div v-if="msg.usage || msg.durationMs || msg.modelName" class="mf-usage-meta">
          {{ formatUsageSummary(msg.usage, msg.durationMs, msg.modelName) }}
        </div>
      </div>
      </template>
    </div>

    <!-- Real-time Progress & Streaming Cards -->
    <div v-for="prog in store.activeProgressList" :key="prog.progressId" class="mf-progress-card">
      <div class="mf-progress-top">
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

      <details v-if="prog.streamingReasoning" class="mf-reasoning-box" open>
        <summary>💭 思考中（{{ prog.streamingReasoning.length }} 字）</summary>
        <!-- eslint-disable-next-line vue/no-v-html -->
        <div class="mf-markdown mf-reasoning-body" v-html="renderStreamingMarkdown(prog.streamingReasoning)" />
      </details>

      <div v-if="prog.streamingText" class="mf-stream-preview">
        <!-- eslint-disable-next-line vue/no-v-html -->
        <div class="mf-markdown" v-html="renderStreamingMarkdown(prog.streamingText)" />
        <span class="mf-stream-cursor">▍</span>
      </div>
    </div>

    <!-- Explicit Cancelled State Banner -->
    <div v-if="store.activeCancelPhase === 'cancelled'" class="mf-cancelled-pill">
      ⏹ 已取消当前执行
    </div>

    <!-- Floating jump controls (back to top / jump to bottom) -->
    <div
      v-if="(showJumpTop || !stickToBottom) && renderedMessages.length > 0"
      class="mf-jump-controls"
      @click.stop
    >
      <button
        v-if="showJumpTop"
        type="button"
        class="mf-jump-btn secondary"
        title="回到当前会话顶部"
        @click="scrollToTop"
      >
        ↑ 回到顶部
      </button>
      <button
        v-if="!stickToBottom"
        type="button"
        class="mf-jump-btn"
        title="回到底部最新消息"
        @click="scrollToBottom(true)"
      >
        ↓ 回到底部
      </button>
    </div>
  </div>
</template>
