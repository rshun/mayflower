<script setup lang="ts">
import { useWorkbenchStore } from "@/stores/workbench";

const store = useWorkbenchStore();
</script>

<template>
  <div
    v-if="store.lightboxImageUrl"
    class="mf-lightbox"
    @click.self="store.lightboxImageUrl = null"
  >
    <button
      type="button"
      class="mf-lightbox-close"
      title="关闭预览"
      @click="store.lightboxImageUrl = null"
    >
      ✕
    </button>
    <img :src="store.lightboxImageUrl" alt="大图预览" class="mf-lightbox-img" />
  </div>
</template>
