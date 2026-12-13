<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { SYSTEM_PROMPT_PRESETS } from "@/services/apiChat";
import { useWorkbenchStore } from "@/stores/workbench";

export type PresetModalTarget =
  | { scope: "topic"; chatId: string; title: string }
  | { scope: "group"; title: string };

const props = defineProps<{ open: boolean; target: PresetModalTarget | null }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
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
          🎭 {{ target.scope === "group" ? `群组预设 · ${target.title}` : `话题预设 · ${target.title}` }}
        </h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div v-if="target.scope === 'group'" class="mf-ops-hint-box">
          保存后将作为默认群组的共享 System Prompt，并同步应用到群组下所有已有及新建话题。
        </div>

        <div class="mf-field">
          <label>快捷角色预设</label>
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
          <label for="preset-custom-input">自定义 System Prompt（留空表示不使用）</label>
          <textarea
            id="preset-custom-input"
            v-model="draft"
            rows="5"
            class="mf-textarea-field"
            placeholder="输入系统提示词，例如角色定位、输出格式要求、语言风格…"
          />
        </div>
      </div>

      <div class="mf-modal-footer">
        <button type="button" class="mf-btn" @click="applyPrompt('')">清空</button>
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">取消</button>
        <button type="button" class="mf-btn primary" @click="applyPrompt(draft)">保存生效</button>
      </div>
    </div>
  </div>
</template>
