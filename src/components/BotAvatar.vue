<script lang="ts">
import codex from "@/assets/bots/codex.svg";
import antigravity from "@/assets/bots/antigravity.svg";
import grok from "@/assets/bots/grok.svg";
import opencode from "@/assets/bots/opencode.svg";
import claude from "@/assets/bots/claude.svg";

// Lobe Icons (MIT), lobehub/lobe-icons@c71762f. See assets/bots/LICENSE.
const logos = new Map([
  ["codex", codex], ["antigravity", antigravity], ["agy", antigravity],
  ["grok", grok], ["opencode", opencode], ["claude", claude],
]);
</script>

<script setup lang="ts">
import { computed } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";

const props = defineProps<{ botId?: string; fallback?: string; color?: string }>();
const store = useWorkbenchStore();
const bot = computed(() => store.bots.find((item) => item.id === props.botId));
const logo = computed(() => {
  if (!props.botId) return;
  const engine = store.botRuntime[props.botId]?.engine || bot.value?.engine;
  if (engine) return logos.get(engine.trim().toLowerCase());
  return logos.get(props.botId.replace(/^bot_/, "")) || logos.get(bot.value?.name.trim().toLowerCase() || "");
});
</script>

<template>
  <span
    class="mf-bot-avatar"
    :style="{ backgroundColor: logo ? '#fff' : bot?.color || color || '#4f8cff' }"
  >
    <img v-if="logo" :src="logo" alt="" draggable="false" />
    <template v-else>{{ bot?.avatar || fallback || "🤖" }}</template>
    <slot />
  </span>
</template>
