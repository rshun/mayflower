<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ProjectItem } from "@/types/workbench";
import {
  displayBotModeLabel,
  displayBotModelLabel,
  isDirect,
  isDirectModelDefault,
  validateDirectModel,
} from "@/services/apiChat";
import { listApiModels } from "@/utils/nativeBridge";

const emit = defineEmits<{
  (e: "toggle-search"): void;
  (e: "open-project-modal", project: ProjectItem): void;
  (e: "open-quick-switch"): void;
}>();

const store = useWorkbenchStore();
const modelPickerOpen = ref(false);
const modelPickerWrapRef = ref<HTMLElement | null>(null);
const aiFilterOpen = ref(false);
const aiFilterWrapRef = ref<HTMLElement | null>(null);
const customModelInput = ref("");
const refreshingModels = ref(false);
const modelPickerError = ref<string | null>(null);

const activeApiBot = computed(() => (store.activeBot?.api ? store.activeBot : null));
const activeBotModels = computed(() => activeApiBot.value?.api?.cachedModels ?? []);

const filterableBots = computed(() => {
  const counts = new Map<string, number>();
  const metaMap = new Map<string, { id: string; name: string; avatar?: string; color?: string }>();
  for (const m of store.activeMessages) {
    if (m.senderType === "bot" && m.botId) {
      counts.set(m.botId, (counts.get(m.botId) || 0) + 1);
      if (!metaMap.has(m.botId)) {
        metaMap.set(m.botId, {
          id: m.botId,
          name: m.senderName || "Bot",
          avatar: m.senderAvatar,
          color: m.senderColor,
        });
      }
    }
  }
  const ordered: Array<{ id: string; name: string; avatar?: string; color?: string; count: number }> = [];
  const seen = new Set<string>();
  for (const b of store.chatBots) {
    if (!store.isPrivate || (counts.get(b.id) || 0) > 0) {
      seen.add(b.id);
      ordered.push({
        id: b.id,
        name: b.name,
        avatar: b.avatar,
        color: b.color,
        count: counts.get(b.id) || 0,
      });
    }
  }
  for (const [id, meta] of metaMap.entries()) {
    if (!seen.has(id)) {
      ordered.push({ ...meta, count: counts.get(id) || 0 });
    }
  }
  return ordered;
});

const showAiFilter = computed(
  () =>
    Boolean(store.activeTarget) &&
    filterableBots.value.length > 0 &&
    (!store.isPrivate || filterableBots.value.some((b) => b.count > 0)),
);

const isAiFilterActive = computed(() => store.aiFilterBotIds.length > 0);

const aiFilterButtonLabel = computed(() => {
  if (!isAiFilterActive.value) return "👁 只看 AI";
  const firstId = store.aiFilterBotIds[0];
  const firstName = filterableBots.value.find((b) => b.id === firstId)?.name || "AI";
  return store.aiFilterBotIds.length === 1
    ? `👁 只看: ${firstName}`
    : `👁 只看: ${firstName} +${store.aiFilterBotIds.length - 1}`;
});

watch(
  () => store.activeChatId,
  () => {
    modelPickerOpen.value = false;
    aiFilterOpen.value = false;
  },
);

function toggleModelPicker(): void {
  modelPickerOpen.value = !modelPickerOpen.value;
  aiFilterOpen.value = false;
  modelPickerError.value = null;
  if (modelPickerOpen.value && activeApiBot.value?.api) {
    const api = activeApiBot.value.api;
    customModelInput.value = isDirect(api.provider) && isDirectModelDefault(api.model) ? "" : api.model;
  }
}

function toggleAiFilterMenu(): void {
  aiFilterOpen.value = !aiFilterOpen.value;
  modelPickerOpen.value = false;
}

async function applyModelChoice(nextModel: string): Promise<void> {
  const bot = activeApiBot.value;
  if (!bot?.api) return;
  if (isDirect(bot.api.provider)) {
    const err = validateDirectModel(nextModel);
    if (err) {
      modelPickerError.value = err;
      return;
    }
  } else if (!nextModel.trim()) {
    modelPickerError.value = "请输入模型 ID";
    return;
  }
  await store.updateBotModel(bot.id, nextModel);
  modelPickerOpen.value = false;
  modelPickerError.value = null;
  store.showToast(
    `已切换 ${bot.name} 模型为：${isDirect(bot.api.provider) && isDirectModelDefault(nextModel) ? "CLI 默认模型" : nextModel.trim()}`,
  );
}

async function refreshActiveBotModels(): Promise<void> {
  const bot = activeApiBot.value;
  if (!bot?.api || refreshingModels.value) return;
  refreshingModels.value = true;
  modelPickerError.value = null;
  try {
    const models = await listApiModels(bot.api);
    await store.updateBotModel(bot.id, bot.api.model, models);
    if (models.length === 0) {
      modelPickerError.value = isDirect(bot.api.provider)
        ? "当前 CLI 暂不支持枚举模型，可手动输入或留空用默认模型"
        : "接口未返回可用模型列表，请手动输入模型 ID";
    }
  } catch (err) {
    modelPickerError.value = err instanceof Error ? err.message : String(err);
  } finally {
    refreshingModels.value = false;
  }
}

function handleOutsideClick(ev: MouseEvent): void {
  if (modelPickerOpen.value) {
    const el = modelPickerWrapRef.value;
    if (el && ev.target instanceof Node && !el.contains(ev.target)) {
      modelPickerOpen.value = false;
    }
  }
  if (aiFilterOpen.value) {
    const el = aiFilterWrapRef.value;
    if (el && ev.target instanceof Node && !el.contains(ev.target)) {
      aiFilterOpen.value = false;
    }
  }
}

onMounted(() => {
  document.addEventListener("mousedown", handleOutsideClick);
});

onBeforeUnmount(() => {
  document.removeEventListener("mousedown", handleOutsideClick);
});
</script>

<template>
  <header class="mf-chat-header">
    <div class="mf-header-left">
      <template v-if="store.activeTarget?.kind === 'dm' && store.activeBot">
        <div class="mf-breadcrumb">
          <span class="mf-crumb-muted">私聊</span>
          <span class="mf-crumb-sep">/</span>
          <span class="mf-crumb-main"><BotAvatar :bot-id="store.activeBot.id" /> {{ store.activeBot.name }}</span>
          <div v-if="store.activeBot.api" ref="modelPickerWrapRef" class="mf-model-picker-wrap">
            <button
              type="button"
              class="mf-pill-subtle clickable"
              title="点击切换当前 Bot 使用的模型"
              @click="toggleModelPicker"
            >
              {{ displayBotModeLabel(store.activeBot.api) }} · {{ displayBotModelLabel(store.activeBot.api) }} ▾
            </button>
            <div v-if="modelPickerOpen" class="mf-model-popover">
              <div class="mf-model-popover-head">
                <span>切换模型</span>
                <button
                  v-if="store.activeBot.api.provider !== 'codex'"
                  type="button"
                  class="mf-mini-btn"
                  :disabled="refreshingModels"
                  @click="refreshActiveBotModels"
                >
                  {{ refreshingModels ? "刷新中…" : "↻ 刷新列表" }}
                </button>
              </div>
              <div class="mf-model-popover-custom">
                <input
                  v-model="customModelInput"
                  class="mf-input"
                  :placeholder="isDirect(store.activeBot.api.provider) ? '留空用 CLI 默认模型' : '输入模型 ID'"
                  @keydown.enter.prevent="applyModelChoice(customModelInput)"
                />
                <button type="button" class="mf-mini-btn" @click="applyModelChoice(customModelInput)">
                  应用
                </button>
              </div>
              <div v-if="modelPickerError" class="mf-model-popover-err">{{ modelPickerError }}</div>
              <div class="mf-model-popover-list">
                <button
                  v-if="isDirect(store.activeBot.api.provider)"
                  type="button"
                  class="mf-model-option"
                  :class="{ active: isDirectModelDefault(store.activeBot.api.model) }"
                  @click="applyModelChoice('')"
                >
                  CLI 默认模型
                </button>
                <button
                  v-for="m in activeBotModels"
                  :key="m"
                  type="button"
                  class="mf-model-option"
                  :class="{ active: store.activeBot.api.model === m }"
                  @click="applyModelChoice(m)"
                >
                  {{ m }}
                </button>
              </div>
            </div>
          </div>
          <span v-else class="mf-pill-subtle">127.0.0.1:{{ store.activeBot.port }}</span>
        </div>
        <div v-if="store.activeBot.api" class="mf-header-sub">
          {{
            isDirect(store.activeBot.api.provider)
              ? "本机 CLI 只读/Plan 模式（可复用全局 Skill/MCP），可能联网或消耗额度"
              : "文字与所选附件会发送至模型服务商，可能产生费用"
          }}
        </div>
        <div v-else class="mf-header-sub">独立私聊上下文，与群组及其他 Bot 完全隔离</div>
      </template>

      <template
        v-else-if="
          store.activeTarget?.kind === 'requirement' && store.activeProject && store.activeRequirement
        "
      >
        <div class="mf-breadcrumb">
          <span class="mf-crumb-muted">
            {{ store.isPrivate ? (store.activeBot?.name || "Bot") + " · 私聊" : store.group.name }}
          </span>
          <span class="mf-crumb-sep">/</span>
          <button
            type="button"
            class="mf-crumb-link"
            title="点击打开项目设置、归档、删除或导出 JSON"
            @click="emit('open-project-modal', store.activeProject)"
          >
            {{ store.activeProject.icon || "📁" }} {{ store.activeProject.name }}
          </button>
          <span class="mf-crumb-sep">/</span>
          <span class="mf-crumb-main">
            {{ store.activeRequirement.icon || "💬" }} {{ store.activeRequirement.title }}
          </span>
          <div v-if="store.activeBot?.api" ref="modelPickerWrapRef" class="mf-model-picker-wrap">
            <button
              type="button"
              class="mf-pill-subtle clickable"
              title="点击切换当前 Bot 使用的模型"
              @click="toggleModelPicker"
            >
              {{ displayBotModeLabel(store.activeBot.api) }} · {{ displayBotModelLabel(store.activeBot.api) }} ▾
            </button>
            <div v-if="modelPickerOpen" class="mf-model-popover">
              <div class="mf-model-popover-head">
                <span>切换模型</span>
                <button
                  v-if="store.activeBot.api.provider !== 'codex'"
                  type="button"
                  class="mf-mini-btn"
                  :disabled="refreshingModels"
                  @click="refreshActiveBotModels"
                >
                  {{ refreshingModels ? "刷新中…" : "↻ 刷新列表" }}
                </button>
              </div>
              <div class="mf-model-popover-custom">
                <input
                  v-model="customModelInput"
                  class="mf-input"
                  :placeholder="isDirect(store.activeBot.api.provider) ? '留空用 CLI 默认模型' : '输入模型 ID'"
                  @keydown.enter.prevent="applyModelChoice(customModelInput)"
                />
                <button type="button" class="mf-mini-btn" @click="applyModelChoice(customModelInput)">
                  应用
                </button>
              </div>
              <div v-if="modelPickerError" class="mf-model-popover-err">{{ modelPickerError }}</div>
              <div class="mf-model-popover-list">
                <button
                  v-if="isDirect(store.activeBot.api.provider)"
                  type="button"
                  class="mf-model-option"
                  :class="{ active: isDirectModelDefault(store.activeBot.api.model) }"
                  @click="applyModelChoice('')"
                >
                  CLI 默认模型
                </button>
                <button
                  v-for="m in activeBotModels"
                  :key="m"
                  type="button"
                  class="mf-model-option"
                  :class="{ active: store.activeBot.api.model === m }"
                  @click="applyModelChoice(m)"
                >
                  {{ m }}
                </button>
              </div>
            </div>
          </div>
        </div>
        <div v-if="store.activeBot?.api" class="mf-header-sub">
          <span>{{ displayBotModeLabel(store.activeBot.api) }} · {{ displayBotModelLabel(store.activeBot.api) }} · 仅发送本话题近期对话</span>
        </div>
      </template>

      <template v-else>
        <div class="mf-breadcrumb">
          <span class="mf-crumb-main">请选择左侧私聊或工作项目话题</span>
        </div>
      </template>
    </div>

    <div class="mf-header-right">
      <template v-if="store.isPrivate && store.activeBot && !store.activeBot.api">
        <button
          type="button"
          class="mf-header-btn"
          title="归档或重置当前 Bot 的 CLI 会话上下文（发送 /new，解决登录切换后旧 session 失效等问题）"
          @click="store.resetActiveDmSession()"
        >
          🔄 新会话
        </button>
      </template>

      <!-- Non-floating AI Filter Dropdown (Item 4) -->
      <div v-if="showAiFilter" ref="aiFilterWrapRef" class="mf-ai-filter-header-wrap">
        <button
          type="button"
          class="mf-header-btn"
          :class="{ active: isAiFilterActive }"
          title="筛选只看某一个或多个 AI 的回复"
          @click="toggleAiFilterMenu"
        >
          {{ aiFilterButtonLabel }} ▾
        </button>
        <button
          v-if="isAiFilterActive"
          type="button"
          class="mf-header-btn mf-filter-clear-btn"
          title="清除 AI 筛选，显示全部消息"
          @click="store.resetAiFilter()"
        >
          ✕
        </button>

        <div v-if="aiFilterOpen" class="mf-model-popover mf-ai-filter-popover">
          <div class="mf-model-popover-head">
            <span>筛选 AI 回复（可多选）</span>
            <button
              v-if="isAiFilterActive"
              type="button"
              class="mf-mini-btn"
              @click="store.resetAiFilter()"
            >
              全部
            </button>
          </div>
          <div class="mf-model-popover-list">
            <button
              type="button"
              class="mf-model-option mf-ai-filter-option"
              :class="{ active: !isAiFilterActive }"
              @click="store.resetAiFilter()"
            >
              <span>{{ !isAiFilterActive ? "✓" : "" }}</span>
              <span class="mf-ai-filter-opt-name">全部消息</span>
              <span class="mf-ai-filter-count">{{ store.activeMessages.length }}</span>
            </button>
            <button
              v-for="fb in filterableBots"
              :key="fb.id"
              type="button"
              class="mf-model-option mf-ai-filter-option"
              :class="{ active: store.aiFilterBotIds.includes(fb.id) }"
              @click="store.toggleAiFilterBot(fb.id)"
            >
              <span class="mf-ai-filter-check">
                {{ store.aiFilterBotIds.includes(fb.id) ? "✓" : "" }}
              </span>
              <BotAvatar :bot-id="fb.id" :fallback="fb.avatar" :color="fb.color" />
              <span class="mf-ai-filter-opt-name">{{ fb.name }}</span>
              <span class="mf-ai-filter-count">{{ fb.count }}</span>
            </button>
          </div>
          <div v-if="isAiFilterActive" class="mf-ai-filter-popover-foot">
            <button
              type="button"
              class="mf-mini-btn"
              :class="{ active: store.aiFilterIncludeUser }"
              @click="store.toggleAiFilterIncludeUser()"
            >
              {{ store.aiFilterIncludeUser ? "✓ 含我的提问" : "含我的提问" }}
            </button>
            <button type="button" class="mf-mini-btn" @click="store.resetAiFilter()">
              重置筛选
            </button>
          </div>
        </div>
      </div>

      <button
        type="button"
        class="mf-header-btn"
        title="快速跳转 Bot / 项目 / 话题 (Ctrl+K)"
        @click="emit('open-quick-switch')"
      >
        ⌘K 跳转
      </button>

      <button type="button" class="mf-header-btn" title="搜索本地历史消息" @click="emit('toggle-search')">
        🔍 搜索
      </button>
    </div>
  </header>

  <!-- Project Write Mutex Warning Banner -->
  <div v-if="store.activeProjectForeignLock" class="mf-lock-banner">
    <span>
      🔒 项目「{{ store.activeProject?.name }}」当前写锁被话题「{{
        store.activeProjectForeignLock.requirement_title
      }}」占用，为防止并发写文件冲突，本话题发送涉及写入的任务时将提示互斥保护。
    </span>
    <button
      type="button"
      class="mf-mini-btn"
      @click="store.selectRequirement(store.activeProjectForeignLock.requirement_id)"
    >
      查看占用话题
    </button>
  </div>
</template>
