<script setup lang="ts">
import { ref, watch } from "vue";
import { useI18n } from "@/i18n";
import { useWorkbenchStore } from "@/stores/workbench";
import type { SearchHit } from "@/types/workbench";
import { searchPersistedMessages } from "@/utils/nativeBridge";
import { formatTime } from "@/utils/id";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const { t } = useI18n();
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
    const prefix = owner ? `${owner.name} / ` : "";
    return `${prefix}${proj?.name || t("common.project")} / ${req.title}`;
  }
  if (chatId.startsWith("dm:")) {
    const bot = store.bots.find((b) => b.id === chatId.slice(3));
    return `${t("header.privateBadge")} · ${bot?.name || chatId}`;
  }
  return chatId;
}
</script>

<template>
  <aside v-if="open" class="mf-search-drawer">
    <div class="mf-drawer-header">
      <span>{{ t("searchDrawer.title") }}</span>
      <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
    </div>

    <div class="mf-drawer-controls">
      <input
        v-model="query"
        type="text"
        class="mf-input"
        :placeholder="t('searchDrawer.placeholder')"
        autofocus
      />
      <label class="mf-checkbox-line">
        <input v-model="scopeCurrentOnly" type="checkbox" />
        <span>{{ t("searchDrawer.currentOnly") }}</span>
      </label>
    </div>

    <div class="mf-search-results">
      <div v-if="searching" class="mf-muted-center">{{ t("searchDrawer.searching") }}</div>
      <div v-else-if="query.trim() && hits.length === 0" class="mf-muted-center">{{ t("searchDrawer.empty") }}</div>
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
