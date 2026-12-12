<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ColorPalette, GroupMode, ProjectItem, ThemeMode } from "@/types/workbench";
import { THEME_PALETTES } from "@/utils/icons";

const emit = defineEmits<{
  (e: "toggle-search"): void;
  (e: "open-group-modal"): void;
  (e: "open-project-modal", project: ProjectItem): void;
}>();

const store = useWorkbenchStore();
const paletteOpen = ref(false);
const paletteWrapRef = ref<HTMLElement | null>(null);

const activePaletteMeta = computed(
  () => THEME_PALETTES.find((p) => p.id === store.colorPalette) || THEME_PALETTES[0],
);

async function switchMode(mode: GroupMode): Promise<void> {
  if (store.group.mode === mode) return;
  await store.updateGroupSettings({ mode });
  store.showToast(mode === "roundtable" ? "已切换为智能圆桌协同模式" : "已切换为仅 @点名触发模式");
}

async function switchTheme(mode: ThemeMode): Promise<void> {
  if (store.themeMode === mode) return;
  await store.setThemeMode(mode);
}

async function selectPalette(id: ColorPalette): Promise<void> {
  paletteOpen.value = false;
  if (store.colorPalette === id) return;
  await store.setColorPalette(id);
}

function handleOutsideClick(ev: MouseEvent): void {
  if (!paletteOpen.value) return;
  const el = paletteWrapRef.value;
  if (el && ev.target instanceof Node && !el.contains(ev.target)) {
    paletteOpen.value = false;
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
          <span class="mf-crumb-main">{{ store.activeBot.avatar }} {{ store.activeBot.name }}</span>
          <span class="mf-pill-subtle">127.0.0.1:{{ store.activeBot.port }}</span>
        </div>
        <div class="mf-header-sub">独立私聊上下文，与群组及其他 Bot 完全隔离</div>
      </template>

      <template
        v-else-if="
          store.activeTarget?.kind === 'requirement' && store.activeProject && store.activeRequirement
        "
      >
        <div class="mf-breadcrumb">
          <span class="mf-crumb-muted">{{ store.group.name }}</span>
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
        </div>
        <div class="mf-header-sub">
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
      <template v-if="store.activeTarget?.kind === 'dm' && store.activeBot">
        <button
          type="button"
          class="mf-header-btn"
          title="归档或重置当前 Bot 的 CLI 会话上下文（发送 /new，解决登录切换后旧 session 失效等问题）"
          @click="store.resetActiveDmSession()"
        >
          🔄 新会话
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

        <div class="mf-mode-switch" title="切换群聊协同模式">
          <button
            type="button"
            :class="{ active: store.group.mode === 'roundtable' }"
            @click="switchMode('roundtable')"
          >
            圆桌
          </button>
          <button
            type="button"
            :class="{ active: store.group.mode === 'mention' }"
            @click="switchMode('mention')"
          >
            @点名
          </button>
        </div>

        <button type="button" class="mf-header-btn" @click="emit('open-group-modal')">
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
