<script setup lang="ts">
import { ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { SearchHit } from "@/types/workbench";
import { searchPersistedMessages } from "@/utils/nativeBridge";
import { formatTime } from "@/utils/id";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const query = ref("");
const scopeCurrentOnly = ref(true);
const hits = ref<SearchHit[]>([]);
const searching = ref(false);

async function runSearch(): Promise<void> {
  const q = query.value.trim();
  if (!q) {
    hits.value = [];
    return;
  }
  searching.value = true;
  try {
    hits.value = await searchPersistedMessages(
      q,
      scopeCurrentOnly.value ? store.activeChatId : undefined,
      80,
    );
  } finally {
    searching.value = false;
  }
}

watch([query, scopeCurrentOnly], () => {
  void runSearch();
});

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen && query.value.trim()) {
      void runSearch();
    }
  },
);

async function jumpToHit(hit: SearchHit): Promise<void> {
  await store.navigateToChatId(hit.chat_id, hit.id);
}

function chatLabel(chatId: string): string {
  const req = store.requirements.find((r) => r.chatId === chatId);
  if (req) {
    const proj = store.projects.find((p) => p.id === req.projectId);
    const owner = store.bots.find((b) => `dm:${b.id}` === req.groupId);
    const prefix = owner ? `${owner.name} 私聊 / ` : "";
    return `${prefix}${proj?.name || "项目"} / ${req.title}`;
  }
  if (chatId.startsWith("dm:")) {
    const bot = store.bots.find((b) => b.id === chatId.slice(3));
    return `私聊 · ${bot?.name || chatId}`;
  }
  return chatId;
}
</script>

<template>
  <aside v-if="open" class="mf-search-drawer">
    <div class="mf-drawer-header">
      <span>🔍 历史消息搜索</span>
      <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
    </div>

    <div class="mf-drawer-controls">
      <input
        v-model="query"
        type="text"
        class="mf-input"
        placeholder="输入关键词搜索本地持久化消息…"
        autofocus
      />
      <label class="mf-checkbox-line">
        <input v-model="scopeCurrentOnly" type="checkbox" />
        <span>仅搜索当前会话</span>
      </label>
    </div>

    <div class="mf-search-results">
      <div v-if="searching" class="mf-muted-center">搜索中…</div>
      <div v-else-if="query.trim() && hits.length === 0" class="mf-muted-center">未找到匹配消息</div>
      <button
        v-for="hit in hits"
        :key="hit.id"
        type="button"
        class="mf-search-hit"
        @click="jumpToHit(hit)"
      >
        <div class="mf-hit-meta">
          <span class="mf-hit-sender">{{ hit.sender_name }}</span>
          <span class="mf-hit-chat">{{ chatLabel(hit.chat_id) }}</span>
          <span class="mf-hit-time">{{ formatTime(hit.created_at) }}</span>
        </div>
        <div class="mf-hit-text">{{ hit.text.slice(0, 180) }}</div>
      </button>
    </div>
  </aside>
</template>
