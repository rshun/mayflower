<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ColorPalette, ThemeMode } from "@/types/workbench";
import { THEME_PALETTES } from "@/utils/icons";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();

async function switchTheme(mode: ThemeMode): Promise<void> {
  if (store.themeMode === mode) return;
  await store.setThemeMode(mode);
}

async function selectPalette(id: ColorPalette): Promise<void> {
  if (store.colorPalette === id) return;
  await store.setColorPalette(id);
}

function handleKeydown(ev: KeyboardEvent): void {
  if (props.open && ev.key === "Escape") {
    emit("close");
  }
}

onMounted(() => {
  document.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener("keydown", handleKeydown);
});
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal mf-settings-modal">
      <div class="mf-modal-header">
        <h3>⚙️ 工作台设置</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body mf-settings-body">
        <!-- 1. Light / Dark / System -->
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">明暗外观</div>
              <div class="mf-muted">切换明亮、柔和暗色或自动跟随系统</div>
            </div>
            <div class="mf-theme-switch" role="group" aria-label="界面明暗外观设置">
              <button
                type="button"
                :class="{ active: store.themeMode === 'light' }"
                @click="switchTheme('light')"
              >
                ☀ 明
              </button>
              <button
                type="button"
                :class="{ active: store.themeMode === 'dark' }"
                @click="switchTheme('dark')"
              >
                🌙 暗
              </button>
              <button
                type="button"
                :class="{ active: store.themeMode === 'system' }"
                @click="switchTheme('system')"
              >
                🖥 自动
              </button>
            </div>
          </div>
        </section>

        <!-- 2. Theme Color Palette -->
        <section class="mf-settings-section">
          <div class="mf-settings-section-title">主题配色</div>
          <div class="mf-settings-palette-grid">
            <button
              v-for="pal in THEME_PALETTES"
              :key="pal.id"
              type="button"
              class="mf-settings-palette-card"
              :class="{ active: store.colorPalette === pal.id }"
              @click="selectPalette(pal.id)"
            >
              <span class="mf-palette-swatch" :style="{ backgroundColor: pal.swatch }" />
              <div class="mf-settings-palette-info">
                <div class="mf-palette-name">{{ pal.name }}</div>
                <div class="mf-palette-desc">{{ pal.desc }}</div>
              </div>
            </button>
          </div>
        </section>

        <!-- 3. Font Size & UI Zoom -->
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">字体大小与界面缩放</div>
              <div class="mf-muted">支持快捷键 Ctrl++ / Ctrl+- / Ctrl+0 随时调节</div>
            </div>
            <div class="mf-theme-switch mf-zoom-control" role="group" aria-label="界面缩放设置">
              <button type="button" title="缩小 (Ctrl+-)" @click="store.adjustUiZoom(-0.05)">
                A-
              </button>
              <button
                type="button"
                :class="{ active: store.uiZoomMode === 'auto' }"
                :title="
                  store.uiZoomMode === 'auto'
                    ? '当前为自动适配缩放，点击重新校准'
                    : '点击恢复自动适配'
                "
                @click="store.resetUiZoomAuto()"
              >
                {{ Math.round(store.effectiveUiZoom * 100) }}%{{ store.uiZoomMode === "auto" ? " · 自动" : "" }}
              </button>
              <button type="button" title="放大 (Ctrl++)" @click="store.adjustUiZoom(0.05)">
                A+
              </button>
            </div>
          </div>
        </section>

        <!-- 4. Desktop Push Notifications -->
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">消息推送通知</div>
              <div class="mf-muted">窗口处于后台或收到非当前会话新回复时推送系统通知</div>
            </div>
            <button
              type="button"
              class="mf-btn"
              :class="{ primary: store.desktopNotifications }"
              @click="store.toggleDesktopNotifications()"
            >
              {{ store.desktopNotifications ? "🔔 已开启" : "🔕 已关闭" }}
            </button>
          </div>
        </section>

        <!-- 5. App Updates -->
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">应用版本与自动更新</div>
              <div class="mf-muted">
                当前版本 v{{ store.appVersion }} ·
                {{ store.autoCheckUpdates ? "启动时及定期自动检查新版本" : "仅手动点击时检查 GitHub Releases" }}
              </div>
            </div>
            <div class="mf-settings-actions-inline">
              <button
                type="button"
                class="mf-btn"
                :class="{ primary: store.autoCheckUpdates }"
                @click="store.toggleAutoCheckUpdates()"
              >
                {{ store.autoCheckUpdates ? "自动查更新: 开" : "自动查更新: 关" }}
              </button>
              <button
                v-if="store.appUpdateInfo?.update_available"
                type="button"
                class="mf-btn primary"
                @click="
                  emit('close');
                  store.openAppUpdateModal();
                "
              >
                ⬆ 更新至 v{{ store.appUpdateInfo.latest_version }}
              </button>
              <button
                v-else
                type="button"
                class="mf-btn"
                :disabled="store.checkingAppUpdate"
                @click="store.checkAppUpdate({ silent: false })"
              >
                {{
                  store.checkingAppUpdate
                    ? "检查中…"
                    : store.appUpdateLastStatus === "latest"
                      ? "✓ 已是最新"
                      : "🔍 检查更新"
                }}
              </button>
            </div>
          </div>
        </section>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn primary" @click="emit('close')">完成</button>
      </div>
    </div>
  </div>
</template>
