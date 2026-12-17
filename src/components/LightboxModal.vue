<script setup lang="ts">
import { useI18n } from "@/i18n";
import { useWorkbenchStore } from "@/stores/workbench";

const store = useWorkbenchStore();
const { t } = useI18n();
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
      :title="t('lightbox.closeTitle')"
      @click="store.lightboxImageUrl = null"
    >
      ✕
    </button>
    <img :src="store.lightboxImageUrl" :alt="t('lightbox.alt')" class="mf-lightbox-img" />
  </div>
</template>
