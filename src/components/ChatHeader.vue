<script setup lang="ts">
import { useWorkbenchStore } from "@/stores/workbench";
import type { GroupMode, ProjectItem, ThemeMode } from "@/types/workbench";

const emit = defineEmits<{
  (e: "toggle-search"): void;
  (e: "open-group-modal"): void;
  (e: "open-project-modal", project: ProjectItem): void;
}>();

const store = useWorkbenchStore();

async function switchMode(mode: GroupMode): Promise<void> {
  if (store.group.mode === mode) return;
  await store.updateGroupSettings({ mode });
  store.showToast(mode === "roundtable" ? "已切换为智能圆桌协同模式" : "已切换为仅 @点名触发模式");
}

async function switchTheme(mode: ThemeMode): Promise<void> {
  if (store.themeMode === mode) return;
  await store.setThemeMode(mode);
}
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
            title="点击打开项目设置、归档或导出 JSON"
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

      <!-- Light / Soft-Dark / System (Auto) Theme Switcher -->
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
