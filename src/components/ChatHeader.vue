<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ColorPalette, ProjectItem, ThemeMode } from "@/types/workbench";
import {
  displayBotModeLabel,
  displayBotModelLabel,
  isDirect,
  isDirectModelDefault,
  SYSTEM_PROMPT_PRESETS,
  validateDirectModel,
} from "@/services/apiChat";
import { listApiModels } from "@/utils/nativeBridge";
import { THEME_PALETTES } from "@/utils/icons";

const emit = defineEmits<{
  (e: "toggle-search"): void;
  (e: "open-group-modal"): void;
  (e: "open-project-modal", project: ProjectItem): void;
  (e: "open-quick-switch"): void;
}>();

const store = useWorkbenchStore();
const paletteOpen = ref(false);
const paletteWrapRef = ref<HTMLElement | null>(null);
const modelPickerOpen = ref(false);
const modelPickerWrapRef = ref<HTMLElement | null>(null);
const presetPickerOpen = ref(false);
const presetPickerWrapRef = ref<HTMLElement | null>(null);
const customPromptDraft = ref("");
const customModelInput = ref("");
const refreshingModels = ref(false);
const modelPickerError = ref<string | null>(null);

const activePaletteMeta = computed(
  () => THEME_PALETTES.find((p) => p.id === store.colorPalette) || THEME_PALETTES[0],
);

const activeApiBot = computed(() => (store.activeBot?.api ? store.activeBot : null));

const activeBotModels = computed(() => activeApiBot.value?.api?.cachedModels ?? []);

const hasApiTargets = computed(() => {
  if (store.activeBot?.api) return true;
  if (store.activeTarget?.kind === "requirement" && !store.isPrivate) {
    return store.groupBots.some((b) => Boolean(b.api));
  }
  return false;
});

const currentChatPrompt = computed(() =>
  store.activeChatId ? store.chatSystemPrompts[store.activeChatId] || "" : "",
);

const projectBgEnabled = computed(() =>
  Boolean(store.activeChatId && store.includeProjectBgByChat[store.activeChatId]),
);

const groupContextShared = computed(() => store.isGroupContextShared(store.activeChatId));

watch(
  () => store.activeChatId,
  () => {
    modelPickerOpen.value = false;
    presetPickerOpen.value = false;
    paletteOpen.value = false;
  },
);

async function switchTheme(mode: ThemeMode): Promise<void> {
  if (store.themeMode === mode) return;
  await store.setThemeMode(mode);
}

async function selectPalette(id: ColorPalette): Promise<void> {
  paletteOpen.value = false;
  if (store.colorPalette === id) return;
  await store.setColorPalette(id);
}

function toggleModelPicker(): void {
  modelPickerOpen.value = !modelPickerOpen.value;
  presetPickerOpen.value = false;
  modelPickerError.value = null;
  if (modelPickerOpen.value && activeApiBot.value?.api) {
    const api = activeApiBot.value.api;
    customModelInput.value = isDirect(api.provider) && isDirectModelDefault(api.model) ? "" : api.model;
  }
}

function togglePresetPicker(): void {
  presetPickerOpen.value = !presetPickerOpen.value;
  modelPickerOpen.value = false;
  if (presetPickerOpen.value) {
    customPromptDraft.value = currentChatPrompt.value;
  }
}

async function applyPromptPreset(prompt: string): Promise<void> {
  if (!store.activeChatId) return;
  await store.setChatSystemPrompt(store.activeChatId, prompt);
  customPromptDraft.value = prompt;
  presetPickerOpen.value = false;
  store.showToast(prompt.trim() ? "🎭 已更新当前会话 System Prompt 预设" : "已清除当前会话 System Prompt");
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
  if (paletteOpen.value) {
    const el = paletteWrapRef.value;
    if (el && ev.target instanceof Node && !el.contains(ev.target)) {
      paletteOpen.value = false;
    }
  }
  if (modelPickerOpen.value) {
    const el = modelPickerWrapRef.value;
    if (el && ev.target instanceof Node && !el.contains(ev.target)) {
      modelPickerOpen.value = false;
    }
  }
  if (presetPickerOpen.value) {
    const el = presetPickerWrapRef.value;
    if (el && ev.target instanceof Node && !el.contains(ev.target)) {
      presetPickerOpen.value = false;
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
          <span v-if="store.activeProject.workDir" class="mf-dir-chip" :title="store.activeProject.workDir">
            目录：{{ store.activeProject.workDir }}（支持 @ 读文件）
          </span>
          <span v-else class="mf-dir-chip warn">未绑定项目目录（点击项目名配置）</span>
        </div>
        <div v-else class="mf-header-sub">
          <span v-if="store.activeProject.workDir" class="mf-dir-chip" :title="store.activeProject.workDir">
            目录：{{ store.activeProject.workDir }}
          </span>
          <span v-else class="mf-dir-chip warn">未绑定项目目录（点击项目名配置）</span>
          <span class="mf-dir-chip">
            可写边界：{{
              store.activeProject.writeDirs.length > 0
                ? `${store.activeProject.writeDirs.length} 个目录`
                : "仅只读"
            }}
          </span>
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

      <template v-if="store.activeTarget && hasApiTargets">
        <button
          type="button"
          class="mf-header-btn"
          title="插入上下文分隔线（保留历史记录，但之后只从此处开始发送上下文）"
          @click="store.insertContextDivider()"
        >
          🧹 新上下文
        </button>

        <div ref="presetPickerWrapRef" class="mf-model-picker-wrap">
          <button
            type="button"
            class="mf-header-btn"
            :class="{ active: Boolean(currentChatPrompt) }"
            title="为当前会话设置 System Prompt 角色预设"
            @click="togglePresetPicker"
          >
            {{ currentChatPrompt ? "🎭 预设已启用" : "🎭 预设" }}
          </button>
          <div v-if="presetPickerOpen" class="mf-model-popover mf-preset-popover">
            <div class="mf-model-popover-head">
              <span>当前会话 System Prompt</span>
            </div>
            <div class="mf-model-popover-list">
              <button
                v-for="preset in SYSTEM_PROMPT_PRESETS"
                :key="preset.id"
                type="button"
                class="mf-model-option"
                :class="{ active: currentChatPrompt === preset.prompt }"
                @click="applyPromptPreset(preset.prompt)"
              >
                {{ preset.label }}
              </button>
            </div>
            <textarea
              v-model="customPromptDraft"
              rows="3"
              class="mf-input mf-preset-textarea"
              placeholder="输入自定义 System Prompt（留空表示不使用）"
            />
            <div class="mf-model-popover-head">
              <button type="button" class="mf-mini-btn" @click="applyPromptPreset('')">清空</button>
              <button type="button" class="mf-mini-btn" @click="applyPromptPreset(customPromptDraft)">
                保存生效
              </button>
            </div>
          </div>
        </div>

        <button
          v-if="store.activeTarget.kind === 'requirement' && store.activeProject?.background?.trim()"
          type="button"
          class="mf-header-btn"
          :class="{ active: projectBgEnabled }"
          title="提问时是否将当前项目的「背景说明」自动附带给 API / 直连模型"
          @click="store.toggleChatProjectBackground(store.activeChatId)"
        >
          {{ projectBgEnabled ? "📎 项目背景: 开" : "📎 项目背景: 关" }}
        </button>

        <button
          v-if="!store.isPrivate"
          type="button"
          class="mf-header-btn"
          :class="{ active: groupContextShared }"
          title="开启后，群聊中被 @ 的 Bot 可自动看到本话题其他 Bot 的回复与已发送文档，无需重复引用；关闭则严格隔离各 Bot 历史"
          @click="store.toggleChatGroupContext(store.activeChatId)"
        >
          {{ groupContextShared ? "🔗 共享群上下文: 开" : "🔒 共享群上下文: 关" }}
        </button>
      </template>

      <template v-if="store.activeTarget?.kind === 'requirement' && store.activeProject">
        <button
          type="button"
          class="mf-header-btn"
          title="将当前工作项目与话题记录导出为 JSON"
          @click="store.exportProjectToJson(store.activeProject.id)"
        >
          📤 导出 JSON
        </button>

        <button v-if="!store.isPrivate" type="button" class="mf-header-btn" @click="emit('open-group-modal')">
          群内 Bot ({{ store.groupBots.length }})
        </button>
      </template>

      <button
        v-if="store.activeTarget && (store.activeMessages.length > 0 || store.isSelectingMessages)"
        type="button"
        class="mf-header-btn"
        :class="{ active: store.isSelectingMessages }"
        :title="store.isSelectingMessages ? '退出消息多选模式' : '多选并批量删除本地聊天记录'"
        @click="store.toggleMessageSelectMode()"
      >
        {{ store.isSelectingMessages ? `✕ 退出多选 (${store.selectedMessageIds.length})` : "☑ 多选删除" }}
      </button>

      <!-- 6-Palette Color Theme Switcher -->
      <div ref="paletteWrapRef" class="mf-palette-wrap">
        <button
          type="button"
          class="mf-header-btn"
          style="display: inline-flex; align-items: center; gap: 6px"
          title="切换主题配色风格"
          @click="paletteOpen = !paletteOpen"
        >
          <span class="mf-palette-dot" :style="{ backgroundColor: activePaletteMeta.swatch }" />
          <span>{{ activePaletteMeta.name }}</span>
        </button>

        <div v-if="paletteOpen" class="mf-palette-popover">
          <div class="mf-palette-title">🎨 选择界面主题配色</div>
          <button
            v-for="pal in THEME_PALETTES"
            :key="pal.id"
            type="button"
            class="mf-palette-option"
            :class="{ active: store.colorPalette === pal.id }"
            @click="selectPalette(pal.id)"
          >
            <span class="mf-palette-swatch" :style="{ backgroundColor: pal.swatch }" />
            <div>
              <div class="mf-palette-name">{{ pal.name }}</div>
              <div class="mf-palette-desc">{{ pal.desc }}</div>
            </div>
          </button>
        </div>
      </div>

      <!-- UI Zoom Switcher -->
      <div class="mf-theme-switch mf-zoom-control" role="group" aria-label="界面缩放设置">
        <button
          type="button"
          title="缩小界面 (Ctrl+-)"
          @click="store.adjustUiZoom(-0.05)"
        >
          A-
        </button>
        <button
          type="button"
          :class="{ active: store.uiZoomMode === 'auto' }"
          :title="
            store.uiZoomMode === 'auto'
              ? `当前为最大化/大屏自动缩放 (${Math.round(store.effectiveUiZoom * 100)}%)，点击或 Ctrl+0 重新适配`
              : `当前为手动缩放 (${Math.round(store.effectiveUiZoom * 100)}%)，点击或 Ctrl+0 恢复自动适配`
          "
          @click="store.resetUiZoomAuto()"
        >
          {{ Math.round(store.effectiveUiZoom * 100) }}%
        </button>
        <button
          type="button"
          title="放大界面 (Ctrl++)"
          @click="store.adjustUiZoom(0.05)"
        >
          A+
        </button>
      </div>

      <!-- Light / Soft-Dark / System (Auto) Brightness Switcher -->
      <div class="mf-theme-switch" role="group" aria-label="界面明暗外观设置">
        <button
          type="button"
          :class="{ active: store.themeMode === 'light' }"
          title="明亮模式"
          @click="switchTheme('light')"
        >
          ☀ 明
        </button>
        <button
          type="button"
          :class="{ active: store.themeMode === 'dark' }"
          title="柔和暗色模式"
          @click="switchTheme('dark')"
        >
          🌙 暗
        </button>
        <button
          type="button"
          :class="{ active: store.themeMode === 'system' }"
          title="自动跟随系统明暗设置"
          @click="switchTheme('system')"
        >
          🖥 自动
        </button>
      </div>

      <button
        type="button"
        class="mf-header-btn"
        :class="{ active: store.desktopNotifications }"
        :title="
          store.desktopNotifications
            ? 'Windows 消息推送已开启：后台或非当前会话收到新回复时推送系统通知（点击关闭）'
            : 'Windows 消息推送默认关闭（点击开启后台新回复系统通知）'
        "
        @click="store.toggleDesktopNotifications()"
      >
        {{ store.desktopNotifications ? "🔔 推送开" : "🔕 推送关" }}
      </button>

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
