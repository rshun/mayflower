<script setup lang="ts">
import { computed } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";

const props = defineProps<{ botId?: string; fallback?: string; color?: string }>();
const store = useWorkbenchStore();
const bot = computed(() => store.bots.find((item) => item.id === props.botId));
</script>

<template>
  <span
    class="mf-bot-avatar"
    :style="{ backgroundColor: bot?.color || color || '#4f8cff' }"
  >
    {{ bot?.avatar || fallback || "🤖" }}
    <slot />
  </span>
</template>
