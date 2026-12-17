<script setup lang="ts">
import { ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useI18n } from "@/i18n";
import { displayBotModeLabel } from "@/services/apiChat";
import { useWorkbenchStore } from "@/stores/workbench";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const { t } = useI18n();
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
        <h3>{{ t("groupModal.title", { name: store.group.name }) }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label>{{ t("groupModal.label") }}</label>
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
                (:{{ bot.port }} · {{ store.botRuntime[bot.id]?.status === "online" ? t("sidebar.botOnline") : t("sidebar.botOffline") }})
              </span>
            </label>
          </div>
        </div>

        <p class="mf-muted">{{ t("groupModal.hint") }}</p>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">{{ t("common.cancel") }}</button>
        <button type="button" class="mf-btn primary" @click="handleSave">{{ t("groupModal.save") }}</button>
      </div>
    </div>
  </div>
</template>
