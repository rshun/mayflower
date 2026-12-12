<script setup lang="ts">
import { computed } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";

const store = useWorkbenchStore();

const info = computed(() => store.appUpdateInfo);
const progress = computed(() => store.appUpdateProgress);

function formatBytes(bytes?: number | null): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function formatDate(iso?: string): string {
  if (!iso) return "";
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return "";
  return dt.toLocaleString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

const progressPercentText = computed(() => {
  if (!progress.value) return "0%";
  return `${Math.round(Math.min(100, Math.max(0, progress.value.percent)))}%`;
});

const progressByteSummary = computed(() => {
  const p = progress.value;
  if (!p || p.downloaded_bytes <= 0) return "";
  if (p.total_bytes > 0) {
    return `${formatBytes(p.downloaded_bytes)} / ${formatBytes(p.total_bytes)}`;
  }
  return formatBytes(p.downloaded_bytes);
});

function handleBackdropClick(): void {
  if (!store.installingAppUpdate) {
    store.closeAppUpdateModal();
  }
}
</script>

<template>
  <div
    v-if="store.appUpdateModalOpen && info"
    class="mf-modal-backdrop"
    @click.self="handleBackdropClick"
  >
    <div class="mf-modal mf-modal-wide">
      <div class="mf-modal-header">
        <div class="mf-update-header-title">
          <span class="mf-update-icon-badge">⬆</span>
          <div>
            <h3>发现新版本 Mayflower v{{ info.latest_version }}</h3>
            <div class="mf-ops-subtitle">
              <span>当前版本 v{{ info.current_version }}</span>
              <span v-if="formatDate(info.published_at)">
                · 发布于 {{ formatDate(info.published_at) }}
              </span>
            </div>
          </div>
        </div>
        <button
          type="button"
          class="mf-icon-btn"
          :disabled="store.installingAppUpdate"
          title="关闭"
          @click="store.closeAppUpdateModal()"
        >
          ✕
        </button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-update-summary-card">
          <div class="mf-update-ver-flow">
            <span class="mf-ver-badge">v{{ info.current_version }}</span>
            <span class="mf-update-arrow">→</span>
            <span class="mf-ver-badge update">v{{ info.latest_version }} 最新正式版</span>
            <span v-if="info.sha256" class="mf-ver-badge ok" :title="`SHA-256: ${info.sha256}`">
              ✓ SHA-256 校验保护
            </span>
          </div>
          <div v-if="info.asset_name" class="mf-update-asset-meta">
            <span>更新包：<code>{{ info.asset_name }}</code></span>
            <span v-if="formatBytes(info.asset_size)">（{{ formatBytes(info.asset_size) }}）</span>
          </div>
          <div class="mf-muted" style="font-size: 11.5px">
            升级过程会自动保留本地所有聊天记录、Bot 配置、项目与话题数据。
          </div>
        </div>

        <div class="mf-field">
          <div class="mf-update-notes-head">
            <span>版本更新说明</span>
            <button
              type="button"
              class="mf-link-btn"
              @click="store.openAppReleasePage()"
            >
              在 GitHub 查看发布页 ↗
            </button>
          </div>
          <pre class="mf-update-notes-box">{{
            info.release_notes?.trim() || `${info.release_name || "新版本"} 正式发布，包含功能优化与体验改进。`
          }}</pre>
        </div>

        <div v-if="store.installingAppUpdate || progress" class="mf-update-progress-card">
          <div class="mf-update-progress-top">
            <span class="mf-update-phase-msg">
              {{ progress?.message || "正在准备更新…" }}
            </span>
            <span class="mf-update-pct">
              <template v-if="progressByteSummary">{{ progressByteSummary }} · </template>
              {{ progressPercentText }}
            </span>
          </div>
          <div class="mf-update-bar-track">
            <div
              class="mf-update-bar-fill"
              :style="{ width: `${Math.min(100, Math.max(2, progress?.percent || 2))}%` }"
            />
          </div>
        </div>

        <div v-if="store.appUpdateError" class="mf-ops-alert error">
          <div>❌ {{ store.appUpdateError }}</div>
          <div style="margin-top: 6px">
            <button type="button" class="mf-mini-btn" @click="store.openAppReleasePage()">
              前往 GitHub Release 手动下载安装包 ↗
            </button>
          </div>
        </div>
      </div>

      <div class="mf-modal-footer">
        <button
          type="button"
          class="mf-mini-btn"
          :disabled="store.installingAppUpdate"
          @click="store.openAppReleasePage()"
        >
          GitHub 发布页
        </button>
        <div class="mf-spacer" />
        <button
          type="button"
          class="mf-btn"
          :disabled="store.installingAppUpdate"
          @click="store.closeAppUpdateModal()"
        >
          稍后更新
        </button>
        <button
          type="button"
          class="mf-btn primary"
          :disabled="store.installingAppUpdate"
          @click="store.startAppAutoUpdate()"
        >
          {{
            store.installingAppUpdate
              ? "正在自动更新…"
              : info.can_auto_install
                ? "⬆ 立即自动更新"
                : "前往下载新版本 ↗"
          }}
        </button>
      </div>
    </div>
  </div>
</template>
