<script setup lang="ts">
import { ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { GroupMode } from "@/types/workbench";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const selectedBotIds = ref<string[]>([]);
const mode = ref<GroupMode>("roundtable");
const maxTurns = ref(4);

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      selectedBotIds.value = [...store.group.botIds];
      mode.value = store.group.mode;
      maxTurns.value = store.group.maxTurns;
    }
  },
  { immediate: true },
);

function toggleBot(botId: string): void {
  const idx = selectedBotIds.value.indexOf(botId);
  if (idx >= 0) {
    selectedBotIds.value.splice(idx, 1);
  } else {
    selectedBotIds.value.push(botId);
  }
}

async function handleSave(): Promise<void> {
  await store.updateGroupSettings({
    botIds: selectedBotIds.value,
    mode: mode.value,
    maxTurns: Number(maxTurns.value),
  });
  store.showToast("已更新默认群组成员与协同设置");
  emit("close");
}
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal">
      <div class="mf-modal-header">
        <h3>👥 {{ store.group.name }} — 成员与协同模式</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label>拉入群组的本地 Bot</label>
          <div class="mf-bot-check-list">
            <label v-for="bot in store.bots" :key="bot.id" class="mf-bot-check-item">
              <input
                type="checkbox"
                :checked="selectedBotIds.includes(bot.id)"
                @change="toggleBot(bot.id)"
              />
              <span>{{ bot.avatar }} {{ bot.name }}</span>
              <span class="mf-muted">
                (:{{ bot.port }} · {{ store.botRuntime[bot.id]?.status === "online" ? "在线" : "离线" }})
              </span>
            </label>
          </div>
        </div>

        <div class="mf-field">
          <label>群聊协同模式</label>
          <select v-model="mode" class="mf-input">
            <option value="roundtable">roundtable（智能圆桌：未 @ 时依次补充，有 @ 优先点名）</option>
            <option value="mention">mention（仅 @点名触发，或发 /discuss 开启全员圆桌）</option>
          </select>
        </div>

        <div class="mf-field">
          <label>每轮最大自动接力轮数 (1 ~ 12)</label>
          <input v-model.number="maxTurns" type="number" min="1" max="12" class="mf-input" />
        </div>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">取消</button>
        <button type="button" class="mf-btn primary" @click="handleSave">保存并同步</button>
      </div>
    </div>
  </div>
</template>
