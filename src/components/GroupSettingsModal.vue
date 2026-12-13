<script setup lang="ts">
import { ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { displayBotModeLabel } from "@/services/apiChat";
import { useWorkbenchStore } from "@/stores/workbench";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const selectedBotIds = ref<string[]>([]);

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      selectedBotIds.value = [...store.group.botIds];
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
  });
  store.showToast("已更新群组成员");
  emit("close");
}
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal">
      <div class="mf-modal-header">
        <h3>👥 {{ store.group.name }} — 群组成员</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label>选择群组成员</label>
          <div class="mf-bot-check-list">
            <label v-for="bot in store.bots" :key="bot.id" class="mf-bot-check-item">
              <input
                type="checkbox"
                :checked="selectedBotIds.includes(bot.id)"
                @change="toggleBot(bot.id)"
              />
              <span><BotAvatar :bot-id="bot.id" /> {{ bot.name }}</span>
              <span v-if="bot.api" class="mf-muted">{{ displayBotModeLabel(bot.api) }} · @{{ bot.api.handle }}</span>
              <span v-else class="mf-muted">
                (:{{ bot.port }} · {{ store.botRuntime[bot.id]?.status === "online" ? "在线" : "离线" }})
              </span>
            </label>
          </div>
        </div>

        <p class="mf-muted">在群聊中 @点名指定 Bot 回复。直连和 API Bot 仅收到点名它的文字、引用及与它的近期对话。</p>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">取消</button>
        <button type="button" class="mf-btn primary" @click="handleSave">保存并同步</button>
      </div>
    </div>
  </div>
</template>
