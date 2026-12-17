<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n, type I18nKey } from "@/i18n";
import { ICON_CATEGORIES } from "@/utils/icons";

const ICON_CAT_KEY: Record<string, I18nKey> = {
  dev: "iconCat.dev",
  ai: "iconCat.ai",
  topic: "iconCat.topic",
  ops: "iconCat.ops",
  mood: "iconCat.mood",
  hands: "iconCat.hands",
  business: "iconCat.business",
  finance: "iconCat.finance",
  shopping: "iconCat.shopping",
  animals: "iconCat.animals",
  nature: "iconCat.nature",
  food: "iconCat.food",
  travel: "iconCat.travel",
  fun: "iconCat.fun",
};
const { t } = useI18n();

const props = withDefaults(
  defineProps<{
    title: string;
    selected: string;
    defaultCategory?: string;
    singleIcon?: boolean;
  }>(),
  {
    defaultCategory: "dev",
  },
);

const emit = defineEmits<{
  (e: "select", icon: string): void;
  (e: "close"): void;
}>();

const activeCatId = ref(
  ICON_CATEGORIES.find((cat) => cat.icons.includes(props.selected))?.id ?? props.defaultCategory,
);
const customIcon = ref("");

const currentIcons = computed(() => {
  const found = ICON_CATEGORIES.find((c) => c.id === activeCatId.value);
  return found ? found.icons : ICON_CATEGORIES[0].icons;
});

function applyCustom(): void {
  const val = customIcon.value.trim();
  if (!val) return;
  emit("select", val);
  customIcon.value = "";
}
</script>

<template>
  <div class="mf-icon-picker-popover" @click.stop @mousedown.stop>
    <div class="mf-icon-picker-title">
      <span>{{ title }}</span>
      <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
    </div>

    <div class="mf-icon-cat-tabs">
      <button
        v-for="cat in ICON_CATEGORIES"
        :key="cat.id"
        type="button"
        class="mf-icon-cat-tab"
        :class="{ active: activeCatId === cat.id }"
        @click="activeCatId = cat.id"
      >
        {{ ICON_CAT_KEY[cat.id] ? t(ICON_CAT_KEY[cat.id]) : cat.label }}
      </button>
    </div>

    <div class="mf-icon-grid">
      <button
        v-for="ic in currentIcons"
        :key="ic"
        type="button"
        class="mf-icon-choice"
        :class="{ selected: selected === ic }"
        @click="emit('select', ic)"
      >
        {{ ic }}
      </button>
    </div>

    <div class="mf-icon-custom-row">
      <input
        v-model="customIcon"
        type="text"
        :maxlength="singleIcon ? undefined : 4"
        class="mf-icon-custom-input"
        :placeholder="t('iconPicker.customPlaceholder')"
        @keydown.enter.prevent="applyCustom"
      />
      <button type="button" class="mf-mini-btn" @click="applyCustom">{{ t("common.apply") }}</button>
    </div>
  </div>
</template>
