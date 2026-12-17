<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "@/i18n";
import { SYSTEM_PROMPT_PRESETS } from "@/services/apiChat";
import { useWorkbenchStore } from "@/stores/workbench";

export type PresetModalTarget =
  | { scope: "topic"; chatId: string; title: string }
  | { scope: "group"; title: string };

const props = defineProps<{ open: boolean; target: PresetModalTarget | null }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const { t } = useI18n();
const draft = ref("");

const currentPrompt = computed(() => {
  if (!props.target) return "";
  if (props.target.scope === "group") {
    return store.chatSystemPrompts[store.group.id] || "";
  }
  return store.chatSystemPrompts[props.target.chatId] || "";
});

watch(
  () => [props.open, props.target] as const,
  ([isOpen]) => {
    if (isOpen) {
      draft.value = currentPrompt.value;
    }
  },
  { immediate: true },
);

async function applyPrompt(prompt: string): Promise<void> {
  if (!props.target) return;
  if (props.target.scope === "group") {
    await store.setGroupSystemPrompt(prompt);
    store.showToast(
      prompt.trim()
        ? `🎭 已为「${props.target.title}」及下属话题应用预设`
        : `已清除「${props.target.title}」的群组预设`,
    );
  } else {
    await store.setChatSystemPrompt(props.target.chatId, prompt);
    store.showToast(
      prompt.trim() ? "🎭 已更新该话题的 System Prompt 预设" : "已清除该话题的 System Prompt",
    );
  }
  emit("close");
}
</script>

<template>
  <div v-if="open && target" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal">
      <div class="mf-modal-header">
        <h3>
          {{
            target.scope === "group"
              ? t("presetModal.groupTitle", { title: target.title })
              : t("presetModal.topicTitle", { title: target.title })
          }}
        </h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div v-if="target.scope === 'group'" class="mf-ops-hint-box">
          {{ t("presetModal.groupHint") }}
        </div>

        <div class="mf-field">
          <label>{{ t("presetModal.quickLabel") }}</label>
          <div class="mf-preset-grid">
            <button
              v-for="preset in SYSTEM_PROMPT_PRESETS"
              :key="preset.id"
              type="button"
              class="mf-model-option"
              :class="{ active: currentPrompt === preset.prompt }"
              @click="applyPrompt(preset.prompt)"
            >
              {{ preset.label }}
            </button>
          </div>
        </div>

        <div class="mf-field">
          <label for="preset-custom-input">{{ t("presetModal.customLabel") }}</label>
          <textarea
            id="preset-custom-input"
            v-model="draft"
            rows="5"
            class="mf-textarea-field"
            :placeholder="t('presetModal.customPlaceholder')"
          />
        </div>
      </div>

      <div class="mf-modal-footer">
        <button type="button" class="mf-btn" @click="applyPrompt('')">{{ t("common.clearAll") }}</button>
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">{{ t("common.cancel") }}</button>
        <button type="button" class="mf-btn primary" @click="applyPrompt(draft)">{{ t("common.saveEffective") }}</button>
      </div>
    </div>
  </div>
</template>
