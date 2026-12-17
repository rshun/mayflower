<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { useI18n } from "@/i18n";
import { useWorkbenchStore } from "@/stores/workbench";
import type {
  CloudSyncCandidate,
  ColorPalette,
  DetectedExtensionPathItem,
  McpServerSummary,
  McpSourceEntry,
  ThemeMode,
  UsageLedgerSummary,
  UsageTotals,
} from "@/types/workbench";
import { THEME_PALETTES } from "@/utils/icons";
import {
  detectCloudSyncDirsNative,
  getUsageLedgerSummaryNative,
  pickLocalDirectory,
  pickMcpConfigFileNative,
} from "@/utils/nativeBridge";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();
const { t } = useI18n();
const activeTab = ref<"general" | "skills" | "mcp" | "usage" | "sync">("general");
const newSkillsDirInput = ref("");
const skillSearch = ref("");
const customMcpPathInput = ref("");
const customMcpLabelInput = ref("");
const customMcpFormat = ref<"auto" | "json" | "toml">("auto");
const probingServer = reactive<Record<string, boolean>>({});
const expandedMcpTools = reactive<Record<string, boolean>>({});
const zoomPercentDraft = ref<string>("100");
const fontSizeDraft = ref<string>("14");

// Usage stats tab state (FR-OBS-01)
const usageRangeDays = ref<number | undefined>(30);
const loadingUsage = ref(false);
const usageError = ref("");
const usageSummary = ref<UsageLedgerSummary | null>(null);
const priceDraftModel = ref("");
const priceDraftInput = ref("0");
const priceDraftCached = ref("0");
const priceDraftOutput = ref("0");

// Cloud Sync tab state (FR-SYNC-01)
const syncDirDraft = ref("");
const syncDevRootsDraft = ref("");
const syncCandidates = ref<CloudSyncCandidate[]>([]);
const detectingCloudDirs = ref(false);
const syncPassphraseDraft = ref("");
const syncActionNotice = ref("");

watch(
  () => [props.open, activeTab.value] as const,
  ([isOpen, tab]) => {
    if (!isOpen || tab !== "sync") return;
    syncDirDraft.value = store.syncConfig.syncDir || "";
    syncDevRootsDraft.value = (store.syncConfig.devRoots || []).join("\n");
    syncActionNotice.value = "";
  },
  { immediate: true },
);

async function handleDetectCloudDirs(): Promise<void> {
  detectingCloudDirs.value = true;
  syncActionNotice.value = "";
  try {
    syncCandidates.value = await detectCloudSyncDirsNative();
    if (syncCandidates.value.length === 0) {
      syncActionNotice.value = "未自动发现 Dropbox / OneDrive 目录，请点击右侧手动选择文件夹";
    }
  } finally {
    detectingCloudDirs.value = false;
  }
}

async function handlePickSyncDir(): Promise<void> {
  const dir = await pickLocalDirectory();
  if (!dir) return;
  syncDirDraft.value = dir;
  await store.configureSync({ syncDir: dir });
}

async function saveSyncFolderAndRoots(): Promise<void> {
  const roots = syncDevRootsDraft.value
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);
  await store.configureSync({ syncDir: syncDirDraft.value.trim(), devRoots: roots });
  syncActionNotice.value = "✅ 已保存同步目录与本机开发根目录配置";
}

async function handleSavePassphrase(): Promise<void> {
  const raw = syncPassphraseDraft.value;
  if (raw.length < 8) {
    syncActionNotice.value = "⚠ 同步口令长度至少为 8 个字符";
    return;
  }
  try {
    await store.setSyncPassphrase(raw);
    syncPassphraseDraft.value = "";
    syncActionNotice.value = "✅ 已加密保存同步口令并启用端到端加密";
  } catch (err) {
    syncActionNotice.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleClearPassphrase(): Promise<void> {
  try {
    await store.clearSyncPassphrase();
    syncActionNotice.value = "已清除本机保存的同步加密口令";
  } catch (err) {
    syncActionNotice.value = err instanceof Error ? err.message : String(err);
  }
}

const filteredSkills = computed(() => {
  const q = skillSearch.value.trim().toLowerCase();
  if (!q) return store.skills;
  return store.skills.filter(
    (s) =>
      s.name.toLowerCase().includes(q) ||
      s.description.toLowerCase().includes(q) ||
      s.sourceDir.toLowerCase().includes(q),
  );
});

const detectedSkillDirs = computed(() =>
  store.detectedExtensionPaths.items.filter((i) => i.kind === "skills_dir"),
);

const detectedMcpFiles = computed(() =>
  store.detectedExtensionPaths.items.filter((i) => i.kind === "mcp_file"),
);

const configuredMcpSources = computed<McpSourceEntry[]>(() => {
  const list = store.extensionsConfig.mcpSources;
  if (list && list.length > 0) return list;
  if (store.extensionsConfig.mcpConfigPath.trim()) {
    return [
      {
        id: "mayflower",
        label: "Mayflower 默认",
        path: store.extensionsConfig.mcpConfigPath,
        format: "auto",
        enabled: true,
      },
    ];
  }
  return [];
});

const groupedMcpServers = computed(() => {
  const groups = new Map<
    string,
    { sourceId: string; sourceLabel: string; sourcePath: string; servers: McpServerSummary[] }
  >();
  for (const srv of store.mcpServers) {
    let g = groups.get(srv.sourceId);
    if (!g) {
      g = {
        sourceId: srv.sourceId,
        sourceLabel: srv.sourceLabel || srv.sourceId,
        sourcePath: srv.sourcePath,
        servers: [],
      };
      groups.set(srv.sourceId, g);
    }
    g.servers.push(srv);
  }
  return Array.from(groups.values());
});

const hasMcpConflicts = computed(() => store.mcpServers.some((s) => s.conflict));

async function refreshUsageSummary(days = usageRangeDays.value): Promise<void> {
  usageRangeDays.value = days;
  loadingUsage.value = true;
  usageError.value = "";
  try {
    usageSummary.value = await getUsageLedgerSummaryNative(days);
  } catch (err) {
    usageError.value = err instanceof Error ? err.message : typeof err === "string" ? err : "读取用量失败";
  } finally {
    loadingUsage.value = false;
  }
}

function estimateBucketCost(model: string, totals: UsageTotals): number {
  const price = store.usageUnitPrices[model];
  if (!price) return 0;
  return (
    (totals.inputTokens / 1_000_000) * (price.inputPer1M || 0) +
    (totals.cachedInputTokens / 1_000_000) * (price.cachedInputPer1M || 0) +
    (totals.outputTokens / 1_000_000) * (price.outputPer1M || 0)
  );
}

const totalEstimatedCost = computed(() => {
  if (!usageSummary.value) return 0;
  return usageSummary.value.byModel.reduce(
    (sum, b) => sum + estimateBucketCost(b.model, b.totals),
    0,
  );
});

const usageCacheHitRate = computed(() => {
  const t = usageSummary.value?.totals;
  if (!t) return 0;
  const totalIn = t.inputTokens + t.cachedInputTokens;
  return totalIn > 0 ? Math.round((t.cachedInputTokens / totalIn) * 100) : 0;
});

const maxDailyTokens = computed(() => {
  if (!usageSummary.value || usageSummary.value.byDay.length === 0) return 1;
  return Math.max(1, ...usageSummary.value.byDay.map((d) => d.totals.totalTokens));
});

function formatCompactNum(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

function channelDisplayName(ch: string): string {
  if (ch === "direct_api") return "API 直连";
  if (ch === "subscription") return "本机 CLI 订阅";
  if (ch === "litellm") return "LiteLLM 代理";
  return "其他";
}

function startEditModelPrice(model: string): void {
  priceDraftModel.value = model;
  const cur = store.usageUnitPrices[model];
  priceDraftInput.value = String(cur?.inputPer1M ?? 0);
  priceDraftCached.value = String(cur?.cachedInputPer1M ?? 0);
  priceDraftOutput.value = String(cur?.outputPer1M ?? 0);
}

async function saveModelPrice(): Promise<void> {
  if (!priceDraftModel.value.trim()) return;
  await store.setUsageUnitPrice(priceDraftModel.value, {
    inputPer1M: Number(priceDraftInput.value) || 0,
    cachedInputPer1M: Number(priceDraftCached.value) || 0,
    outputPer1M: Number(priceDraftOutput.value) || 0,
  });
  store.showToast(`已保存模型「${priceDraftModel.value}」单价配置`);
  priceDraftModel.value = "";
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      zoomPercentDraft.value = String(Math.round(store.effectiveUiZoom * 100));
      fontSizeDraft.value = String(store.messageFontSize);
      void store.refreshExtensions(store.activeProject?.workDir);
      if (activeTab.value === "usage") {
        void refreshUsageSummary();
      }
    }
  },
);

watch(activeTab, (tab) => {
  if (tab === "usage" && props.open) {
    void refreshUsageSummary();
  }
});

watch(
  () => store.effectiveUiZoom,
  (zoom) => {
    zoomPercentDraft.value = String(Math.round(zoom * 100));
  },
);

watch(
  () => store.messageFontSize,
  (px) => {
    fontSizeDraft.value = String(px);
  },
);

async function commitZoomInput(): Promise<void> {
  const parsed = Number(zoomPercentDraft.value.trim());
  if (!Number.isFinite(parsed)) {
    zoomPercentDraft.value = String(Math.round(store.effectiveUiZoom * 100));
    return;
  }
  await store.setManualUiZoomPercent(parsed);
  zoomPercentDraft.value = String(Math.round(store.effectiveUiZoom * 100));
}

async function commitFontSizeInput(): Promise<void> {
  const parsed = Number(fontSizeDraft.value.trim());
  if (!Number.isFinite(parsed)) {
    fontSizeDraft.value = String(store.messageFontSize);
    return;
  }
  await store.setMessageFontSize(parsed);
  fontSizeDraft.value = String(store.messageFontSize);
}

async function switchTheme(mode: ThemeMode): Promise<void> {
  if (store.themeMode === mode) return;
  await store.setThemeMode(mode);
}

async function selectPalette(id: ColorPalette): Promise<void> {
  if (store.colorPalette === id) return;
  await store.setColorPalette(id);
}

async function addSkillsDir(rawDir?: string): Promise<void> {
  const dir = (rawDir ?? newSkillsDirInput.value).trim();
  if (!dir) return;
  const existing = store.extensionsConfig.skillsDirs;
  if (existing.some((d) => d.trim().toLowerCase() === dir.toLowerCase())) {
    store.showToast("该 Skills 目录已在列表中");
    return;
  }
  await store.saveExtensionsConfig({
    ...store.extensionsConfig,
    skillsDirs: [...existing, dir],
  });
  if (!rawDir) newSkillsDirInput.value = "";
  store.showToast(`已添加 Skills 目录：${dir}`);
}

async function browseAndAddSkillsDir(): Promise<void> {
  const picked = await pickLocalDirectory();
  if (picked) {
    await addSkillsDir(picked);
  } else {
    store.showToast("当前环境不支持目录选择器，请手动填写路径");
  }
}

async function removeSkillsDir(dir: string): Promise<void> {
  await store.saveExtensionsConfig({
    ...store.extensionsConfig,
    skillsDirs: store.extensionsConfig.skillsDirs.filter((d) => d !== dir),
  });
}

async function toggleExtFlag(
  field: "autoInjectSkillIndex" | "includeProjectSkills" | "enableApiMcpTools",
): Promise<void> {
  await store.saveExtensionsConfig({
    ...store.extensionsConfig,
    [field]: !store.extensionsConfig[field],
  });
}

function findConfiguredSource(item: DetectedExtensionPathItem): McpSourceEntry | undefined {
  return configuredMcpSources.value.find(
    (s) =>
      s.path.trim().toLowerCase() === item.path.trim().toLowerCase() ||
      (item.sourceId && s.id === item.sourceId),
  );
}

async function togglePresetMcpSource(item: DetectedExtensionPathItem): Promise<void> {
  const existing = findConfiguredSource(item);
  if (existing) {
    await store.toggleMcpSourceEnabled(existing.id);
    store.showToast(
      existing.enabled ? `已暂停来源「${existing.label}」` : `已启用来源「${existing.label}」`,
    );
    return;
  }
  const cleanLabel = item.label.replace(/\s*MCP$/, "").trim() || item.label;
  await store.upsertMcpSource({
    id: item.sourceId || "custom",
    label: cleanLabel,
    path: item.path,
    format: item.format || "auto",
    enabled: true,
  });
  store.showToast(`已关联来源：${cleanLabel}`);
}

async function enableAllDetectedMcpSources(): Promise<void> {
  const existingPaths = new Set(
    configuredMcpSources.value.filter((s) => s.enabled).map((s) => s.path.trim().toLowerCase()),
  );
  const next = [...configuredMcpSources.value];
  let addedCount = 0;
  for (const item of detectedMcpFiles.value) {
    if (!item.exists) continue;
    const pathLower = item.path.trim().toLowerCase();
    const matchIdx = next.findIndex(
      (s) => s.path.trim().toLowerCase() === pathLower || (item.sourceId && s.id === item.sourceId),
    );
    if (matchIdx >= 0) {
      if (!next[matchIdx].enabled) {
        next[matchIdx] = { ...next[matchIdx], enabled: true };
        addedCount += 1;
      }
    } else if (!existingPaths.has(pathLower)) {
      next.push({
        id: item.sourceId || "custom",
        label: item.label.replace(/\s*MCP$/, "").trim() || item.label,
        path: item.path,
        format: item.format || "auto",
        enabled: true,
      });
      existingPaths.add(pathLower);
      addedCount += 1;
    }
  }
  if (addedCount === 0) {
    store.showToast("所有已存在的常用 Agent MCP 来源均已启用");
    return;
  }
  await store.saveExtensionsConfig({
    ...store.extensionsConfig,
    mcpSources: next,
  });
  store.showToast(`✅ 已关联并启用 ${addedCount} 个本机 MCP 来源`);
}

async function addCustomMcpSource(): Promise<void> {
  const nextPath = customMcpPathInput.value.trim();
  if (!nextPath) {
    store.showToast("MCP 配置文件路径不能为空");
    return;
  }
  const baseName = nextPath.split(/[\\/]/).filter(Boolean).pop() || "custom";
  const label = customMcpLabelInput.value.trim() || `自定义 (${baseName})`;
  const inferredId = `custom-${baseName.replace(/\.[^.]+$/, "").replace(/[^a-zA-Z0-9_-]/g, "-").toLowerCase() || "src"}`;
  await store.upsertMcpSource({
    id: inferredId,
    label,
    path: nextPath,
    format: customMcpFormat.value,
    enabled: true,
  });
  customMcpPathInput.value = "";
  customMcpLabelInput.value = "";
  store.showToast(`已添加 MCP 来源：${label}`);
}

async function browseMcpConfigFile(): Promise<void> {
  const picked = await pickMcpConfigFileNative();
  if (picked) {
    customMcpPathInput.value = picked;
    if (picked.toLowerCase().endsWith(".toml")) {
      customMcpFormat.value = "toml";
    } else if (picked.toLowerCase().endsWith(".json")) {
      customMcpFormat.value = "json";
    }
  } else {
    store.showToast("当前环境不支持文件选择器，请手动填写路径");
  }
}

async function handleProbeMcp(srv: McpServerSummary): Promise<void> {
  if (probingServer[srv.key]) return;
  probingServer[srv.key] = true;
  try {
    const res = await store.probeMcpServer(srv.key);
    if (res.ok) {
      expandedMcpTools[srv.key] = true;
      store.showToast(
        `✅ ${srv.sourceLabel} / ${srv.name} 可用：发现 ${res.tools.length} 个工具 (${res.latencyMs}ms)`,
      );
    } else {
      store.showToast(`❌ ${srv.name} 探测失败：${res.error || "连接异常"}`, 4500);
    }
  } catch (err) {
    store.showToast(err instanceof Error ? err.message : String(err), 4500);
  } finally {
    probingServer[srv.key] = false;
  }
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
        <h3>⚙️ {{ t("settings.title") }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-settings-tabs" role="tablist" aria-label="设置分类">
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: activeTab === 'general' }"
          @click="activeTab = 'general'"
        >
          {{ t("settings.tabGeneral") }}
        </button>
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: activeTab === 'skills' }"
          @click="activeTab = 'skills'"
        >
          🧩 Skills ({{ store.skills.filter((s) => s.enabled).length }})
        </button>
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: activeTab === 'mcp' }"
          @click="activeTab = 'mcp'"
        >
          🔌 MCP ({{ store.mcpServers.filter((s) => s.enabled && !s.configError).length }})
        </button>
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: activeTab === 'usage' }"
          @click="activeTab = 'usage'"
        >
          {{ t("settings.tabUsage") }}
        </button>
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: activeTab === 'sync' }"
          @click="activeTab = 'sync'"
        >
          {{ t("settings.tabSync") }}
        </button>
      </div>

      <div v-if="activeTab === 'general'" class="mf-modal-body mf-settings-body">
        <!-- 0. Language (FR-I18N-01) -->
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">{{ t("settings.languageLabel") }}</div>
              <div class="mf-muted">{{ t("settings.languageHint") }}</div>
            </div>
            <div class="mf-theme-switch mf-lang-switch" role="group" aria-label="Interface Language">
              <button
                type="button"
                :class="{ active: store.uiLocale === 'zh-CN' }"
                @click="store.setUiLocale('zh-CN')"
              >
                {{ t("settings.languageZh") }}
              </button>
              <button
                type="button"
                :class="{ active: store.uiLocale === 'en' }"
                @click="store.setUiLocale('en')"
              >
                {{ t("settings.languageEn") }}
              </button>
            </div>
          </div>
        </section>

        <!-- 1. Light / Dark / System -->
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">{{ t("settings.themeMode") }}</div>
              <div class="mf-muted">切换明亮、柔和暗色或自动跟随系统</div>
            </div>
            <div class="mf-theme-switch" role="group" aria-label="界面明暗外观设置">
              <button
                type="button"
                :class="{ active: store.themeMode === 'light' }"
                @click="switchTheme('light')"
              >
                {{ t("settings.themeLight") }}
              </button>
              <button
                type="button"
                :class="{ active: store.themeMode === 'dark' }"
                @click="switchTheme('dark')"
              >
                {{ t("settings.themeDark") }}
              </button>
              <button
                type="button"
                :class="{ active: store.themeMode === 'system' }"
                @click="switchTheme('system')"
              >
                {{ t("settings.themeSystem") }}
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
              <div class="mf-settings-section-title">界面缩放比例（%）</div>
              <div class="mf-muted">范围 85–150%，支持手工输入或 Ctrl++ / Ctrl+- / Ctrl+0</div>
            </div>
            <div class="mf-theme-switch mf-zoom-control" role="group" aria-label="界面缩放设置">
              <button type="button" title="缩小 (Ctrl+-)" @click="store.adjustUiZoom(-0.05)">
                A-
              </button>
              <label class="mf-zoom-input-wrap" title="输入 85–150 后按回车或失焦生效">
                <input
                  v-model="zoomPercentDraft"
                  type="number"
                  min="85"
                  max="150"
                  step="5"
                  class="mf-zoom-number-input"
                  aria-label="界面缩放百分比"
                  @keydown.enter.prevent="commitZoomInput"
                  @blur="commitZoomInput"
                />
                <span class="mf-zoom-unit">%</span>
              </label>
              <button type="button" title="放大 (Ctrl++)" @click="store.adjustUiZoom(0.05)">
                A+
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
                自动
              </button>
            </div>
          </div>

          <div class="mf-settings-row mf-settings-row-sub">
            <div>
              <div class="mf-settings-section-title">消息正文字号（px）</div>
              <div class="mf-muted">范围 12–24px，作用于消息内容与输入框</div>
            </div>
            <div class="mf-theme-switch mf-zoom-control" role="group" aria-label="消息正文字号设置">
              <button
                type="button"
                title="减小字号"
                @click="store.setMessageFontSize(store.messageFontSize - 1)"
              >
                -
              </button>
              <label class="mf-zoom-input-wrap" title="输入 12–24 后按回车或失焦生效">
                <input
                  v-model="fontSizeDraft"
                  type="number"
                  min="12"
                  max="24"
                  step="1"
                  class="mf-zoom-number-input"
                  aria-label="消息正文字号"
                  @keydown.enter.prevent="commitFontSizeInput"
                  @blur="commitFontSizeInput"
                />
                <span class="mf-zoom-unit">px</span>
              </label>
              <button
                type="button"
                title="增大字号"
                @click="store.setMessageFontSize(store.messageFontSize + 1)"
              >
                +
              </button>
              <button
                type="button"
                :class="{ active: store.messageFontSize === 14 }"
                title="恢复默认 14px"
                @click="store.setMessageFontSize(14)"
              >
                默认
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

      <!-- Tab 2: Skills -->
      <div v-else-if="activeTab === 'skills'" class="mf-modal-body mf-settings-body">
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">扩展指针配置</div>
              <div class="mf-muted">
                配置文件：<code>{{ store.detectedExtensionPaths.configPath }}</code>
              </div>
            </div>
            <div class="mf-settings-actions-inline">
              <button
                type="button"
                class="mf-mini-btn"
                @click="store.openExtensionPath('extensions_config')"
              >
                📂 打开配置
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="store.loadingExtensions"
                @click="store.refreshExtensions(store.activeProject?.workDir)"
              >
                {{ store.loadingExtensions ? "扫描中…" : "↻ 重新扫描" }}
              </button>
            </div>
          </div>

          <div class="mf-ext-toggles">
            <label class="mf-checkbox-line">
              <input
                type="checkbox"
                :checked="store.extensionsConfig.autoInjectSkillIndex"
                @change="toggleExtFlag('autoInjectSkillIndex')"
              />
              <span>自动在对话系统提示中注入已启用 Skill 索引（名称与简介，按需在输入框挂载全文）</span>
            </label>
            <label class="mf-checkbox-line">
              <input
                type="checkbox"
                :checked="store.extensionsConfig.includeProjectSkills"
                @change="toggleExtFlag('includeProjectSkills')"
              />
              <span>自动扫描当前项目目录下的 <code>.agents/skills</code> / <code>.agent/skills</code> / <code>.claude/skills</code></span>
            </label>
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-settings-section-title">通用 Skills 目录列表（支持 ~ 与符号链接）</div>
          <div class="mf-ext-dir-list">
            <div v-for="dir in store.extensionsConfig.skillsDirs" :key="dir" class="mf-ext-dir-row">
              <code class="mf-ext-dir-path">{{ dir }}</code>
              <div class="mf-settings-actions-inline">
                <button
                  type="button"
                  class="mf-mini-btn"
                  @click="store.openExtensionPath('skills_dir', dir)"
                >
                  打开
                </button>
                <button type="button" class="mf-mini-btn danger" @click="removeSkillsDir(dir)">
                  移除
                </button>
              </div>
            </div>
          </div>

          <div class="mf-inline-row" style="margin-top: 8px">
            <input
              v-model="newSkillsDirInput"
              type="text"
              class="mf-input"
              placeholder="输入目录路径，例如 ~/.gemini/config/skills 或 D:\shared\skills"
              @keydown.enter.prevent="addSkillsDir()"
            />
            <button type="button" class="mf-mini-btn" @click="browseAndAddSkillsDir">选择目录</button>
            <button type="button" class="mf-mini-btn primary" @click="addSkillsDir()">添加</button>
          </div>

          <div v-if="detectedSkillDirs.length > 0" class="mf-ext-presets">
            <span class="mf-muted">常用目录：</span>
            <button
              v-for="item in detectedSkillDirs"
              :key="item.path"
              type="button"
              class="mf-mini-btn"
              :title="`${item.resolvedPath} (${item.exists ? '已存在' : '暂未创建'})`"
              @click="addSkillsDir(item.path)"
            >
              + {{ item.label }} ({{ item.exists ? "✓" : "未建" }})
            </button>
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-label-row">
            <div class="mf-settings-section-title">已发现 Skills ({{ store.skills.length }})</div>
            <input
              v-model="skillSearch"
              type="text"
              class="mf-input mf-ext-search-input"
              placeholder="过滤 Skill…"
            />
          </div>
          <div v-if="filteredSkills.length > 0" class="mf-ext-cards-list">
            <div v-for="sk in filteredSkills" :key="`${sk.scope}:${sk.name}`" class="mf-ext-card">
              <div class="mf-ext-card-main">
                <div class="mf-ext-card-title">
                  <strong>{{ sk.name }}</strong>
                  <span class="mf-ext-scope-badge" :class="sk.scope">
                    {{ sk.scope === "project" ? "项目" : "全局" }}
                  </span>
                </div>
                <div class="mf-muted">{{ sk.description }}</div>
                <div class="mf-ext-card-sub">来源：<code>{{ sk.sourceDir }}</code></div>
              </div>
              <button
                type="button"
                class="mf-btn"
                :class="{ primary: sk.enabled }"
                @click="store.toggleSkillEnabled(sk.name)"
              >
                {{ sk.enabled ? "已启用" : "已停用" }}
              </button>
            </div>
          </div>
          <div v-else class="mf-muted">
            暂未发现匹配的 Skill（每个 Skill 目录下需包含 <code>SKILL.md</code>）。
          </div>
        </section>
      </div>

      <!-- Tab 3: MCP -->
      <div v-else-if="activeTab === 'mcp'" class="mf-modal-body mf-settings-body">
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">多 AI Agent MCP 来源聚合（JSON / TOML）</div>
              <div class="mf-muted">
                支持同时关联本机 Gemini / Codex / Claude / OpenCode / Mayflower 配置（只读聚合，绝不反向修改原文件）
              </div>
            </div>
            <div class="mf-settings-actions-inline">
              <button
                type="button"
                class="mf-mini-btn primary"
                :disabled="store.loadingExtensions || detectedMcpFiles.every((i) => !i.exists)"
                @click="enableAllDetectedMcpSources"
              >
                ✨ 一键关联已存在来源
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="store.loadingExtensions"
                @click="store.refreshExtensions(store.activeProject?.workDir)"
              >
                {{ store.loadingExtensions ? "刷新中…" : "↻ 刷新" }}
              </button>
            </div>
          </div>

          <div v-if="detectedMcpFiles.length > 0" class="mf-ext-presets">
            <span class="mf-muted">快速关联：</span>
            <button
              v-for="item in detectedMcpFiles"
              :key="item.path"
              type="button"
              class="mf-mini-btn"
              :class="{ primary: Boolean(findConfiguredSource(item)?.enabled) }"
              :title="`${item.resolvedPath} (${item.exists ? '已存在' : '暂不存在'})`"
              @click="togglePresetMcpSource(item)"
            >
              {{ findConfiguredSource(item)?.enabled ? "✓ " : "+ " }}{{ item.label }}
              ({{ item.exists ? "有文件" : "未建" }})
            </button>
          </div>

          <div v-if="configuredMcpSources.length > 0" class="mf-ext-dir-list" style="margin-top: 8px">
            <div v-for="src in configuredMcpSources" :key="src.id" class="mf-ext-dir-row">
              <label class="mf-checkbox-line" style="min-width: 0; flex: 1">
                <input
                  type="checkbox"
                  :checked="src.enabled"
                  @change="store.toggleMcpSourceEnabled(src.id)"
                />
                <strong style="white-space: nowrap">{{ src.label }}</strong>
                <span class="mf-ext-scope-badge">{{ src.format.toUpperCase() }}</span>
                <code class="mf-ext-dir-path" :title="src.path">{{ src.path }}</code>
              </label>
              <div class="mf-settings-actions-inline">
                <button
                  type="button"
                  class="mf-mini-btn"
                  @click="store.openExtensionPath('mcp_config', src.path)"
                >
                  📝 打开
                </button>
                <button
                  type="button"
                  class="mf-mini-btn danger"
                  :disabled="configuredMcpSources.length <= 1"
                  @click="store.removeMcpSource(src.id)"
                >
                  移除
                </button>
              </div>
            </div>
          </div>

          <div class="mf-inline-row" style="margin-top: 8px">
            <input
              v-model="customMcpLabelInput"
              type="text"
              class="mf-input"
              style="max-width: 140px"
              placeholder="来源别名（可选）"
            />
            <input
              v-model="customMcpPathInput"
              type="text"
              class="mf-input"
              placeholder="自定义 MCP 路径，如 ~/.codex/config.toml 或 D:\mcp\servers.json"
              @keydown.enter.prevent="addCustomMcpSource"
            />
            <select v-model="customMcpFormat" class="mf-input" style="max-width: 92px">
              <option value="auto">自动</option>
              <option value="json">JSON</option>
              <option value="toml">TOML</option>
            </select>
            <button type="button" class="mf-mini-btn" @click="browseMcpConfigFile">选择文件</button>
            <button type="button" class="mf-mini-btn primary" @click="addCustomMcpSource">添加</button>
          </div>

          <div class="mf-ext-toggles" style="margin-top: 8px">
            <label class="mf-checkbox-line">
              <input
                type="checkbox"
                :checked="store.extensionsConfig.enableApiMcpTools"
                @change="toggleExtFlag('enableApiMcpTools')"
              />
              <span>允许 HTTP API Bot 自动调用已启用的 MCP 工具（直连 CLI 默认沿用各自本机全局 MCP 配置）</span>
            </label>
          </div>
          <div class="mf-muted" style="margin-top: 4px">
            安全说明：配置文件中的 <code>env</code> 与 <code>headers</code> 明文仅在 Rust 后端本地执行时使用，界面只显示变量名，绝不上传前端或记录到日志。
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-label-row">
            <div class="mf-settings-section-title">
              按来源勾选 MCP 服务 (已启用 {{ store.mcpServers.filter((s) => s.enabled && !s.configError).length }} / {{ store.mcpServers.length }})
            </div>
            <span v-if="hasMcpConflicts" class="mf-ext-scope-badge warn">
              存在同名服务冲突（已自动注入来源前缀，也可点击「仅保留此源」互斥）
            </span>
          </div>

          <div v-if="groupedMcpServers.length > 0" class="mf-mcp-source-groups">
            <div v-for="grp in groupedMcpServers" :key="grp.sourceId" class="mf-mcp-source-group">
              <div class="mf-mcp-source-head">
                <div class="mf-mcp-source-title">
                  <strong>{{ grp.sourceLabel }}</strong>
                  <code class="mf-ext-dir-path">{{ grp.sourcePath }}</code>
                  <span class="mf-ext-scope-badge">
                    {{ grp.servers.filter((s) => s.enabled && !s.configError).length }} / {{ grp.servers.length }}
                  </span>
                </div>
                <div class="mf-settings-actions-inline">
                  <button
                    type="button"
                    class="mf-mini-btn"
                    @click="store.setMcpSourceAllEnabled(grp.sourceId, true)"
                  >
                    全选
                  </button>
                  <button
                    type="button"
                    class="mf-mini-btn"
                    @click="store.setMcpSourceAllEnabled(grp.sourceId, false)"
                  >
                    全不选
                  </button>
                </div>
              </div>

              <div class="mf-ext-cards-list mf-mcp-group-list">
                <div v-for="srv in grp.servers" :key="srv.key" class="mf-ext-card mf-mcp-card">
                  <div class="mf-mcp-card-top">
                    <div class="mf-ext-card-main">
                      <div class="mf-ext-card-title">
                        <strong>{{ srv.name }}</strong>
                        <span class="mf-ext-scope-badge">
                          {{ srv.transport === "http" ? "Streamable HTTP" : "Stdio" }}
                        </span>
                        <span v-if="srv.configDisabled" class="mf-ext-scope-badge warn">配置已禁用</span>
                        <span
                          v-if="srv.conflict"
                          class="mf-ext-scope-badge conflict"
                          :title="`与其他启用来源存在同名服务，调用工具时自动隔离为 mcp__${srv.effectiveToolPrefix}__...`"
                        >
                          ⚠️ 同名 · 前缀 {{ srv.effectiveToolPrefix }}
                        </span>
                      </div>
                      <div v-if="srv.commandPreview" class="mf-ext-card-sub">
                        命令：<code>{{ srv.commandPreview }}</code>
                      </div>
                      <div v-if="srv.urlPreview" class="mf-ext-card-sub">
                        地址：<code>{{ srv.urlPreview }}</code>
                      </div>
                      <div v-if="srv.envKeyNames.length > 0" class="mf-ext-card-sub">
                        环境变量键：<code>{{ srv.envKeyNames.join(", ") }}</code>
                      </div>
                      <div v-if="srv.headerKeyNames.length > 0" class="mf-ext-card-sub">
                        请求头键：<code>{{ srv.headerKeyNames.join(", ") }}</code>
                      </div>
                      <div v-if="srv.configError" class="mf-model-popover-err">{{ srv.configError }}</div>
                    </div>
                    <div class="mf-settings-actions-inline">
                      <button
                        v-if="srv.conflict"
                        type="button"
                        class="mf-mini-btn"
                        title="启用当前来源的此服务并自动停用其他来源的同名服务"
                        @click="store.keepOnlyMcpServer(srv.key)"
                      >
                        仅保留此源
                      </button>
                      <button
                        type="button"
                        class="mf-mini-btn"
                        :disabled="probingServer[srv.key] || Boolean(srv.configError)"
                        @click="handleProbeMcp(srv)"
                      >
                        {{ probingServer[srv.key] ? "探测中…" : "🔍 探测工具" }}
                      </button>
                      <button
                        type="button"
                        class="mf-btn"
                        :class="{ primary: srv.enabled }"
                        :disabled="srv.configDisabled || Boolean(srv.configError)"
                        @click="store.toggleMcpServerEnabled(srv.key)"
                      >
                        {{ srv.enabled ? "已启用" : "已停用" }}
                      </button>
                    </div>
                  </div>

                  <div v-if="store.mcpProbeResults[srv.key]" class="mf-mcp-probe-box">
                    <div class="mf-mcp-probe-head">
                      <span v-if="store.mcpProbeResults[srv.key].ok" class="mf-mcp-probe-ok">
                        ✓ 连接正常 · {{ store.mcpProbeResults[srv.key].tools.length }} 个工具 · {{ store.mcpProbeResults[srv.key].latencyMs }}ms
                      </span>
                      <span v-else class="mf-model-popover-err">
                        ✕ 探测失败：{{ store.mcpProbeResults[srv.key].error }}
                      </span>
                      <button
                        v-if="store.mcpProbeResults[srv.key].tools.length > 0"
                        type="button"
                        class="mf-mini-btn"
                        @click="expandedMcpTools[srv.key] = !expandedMcpTools[srv.key]"
                      >
                        {{ expandedMcpTools[srv.key] ? "收起工具" : "查看工具" }}
                      </button>
                    </div>
                    <div
                      v-if="expandedMcpTools[srv.key] && store.mcpProbeResults[srv.key].tools.length > 0"
                      class="mf-mcp-tools-list"
                    >
                      <div
                        v-for="tool in store.mcpProbeResults[srv.key].tools"
                        :key="tool.name"
                        class="mf-mcp-tool-item"
                      >
                        <code>{{ tool.name }}</code>
                        <span v-if="tool.description" class="mf-muted"> — {{ tool.description }}</span>
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
          <div v-else class="mf-muted">
            已启用来源中暂未发现 MCP 服务。可在上方快速关联 Gemini / Codex / Claude / OpenCode，或打开 Mayflower 默认 <code>mcp_config.json</code> 添加配置。
          </div>
        </section>
      </div>

      <!-- Tab 4: Usage Ledger Analytics (FR-OBS-01) -->
      <div v-else-if="activeTab === 'usage'" class="mf-modal-body mf-settings-body">
        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">Token 与费用统计（只读本地 usage_ledger.jsonl）</div>
              <div class="mf-muted">
                纯本地离线聚合，零外部联网；支持维护单价估算账单
              </div>
            </div>
            <div class="mf-settings-actions-inline">
              <button
                type="button"
                class="mf-mini-btn"
                :class="{ primary: usageRangeDays === 1 }"
                @click="refreshUsageSummary(1)"
              >
                近 24 小时
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :class="{ primary: usageRangeDays === 7 }"
                @click="refreshUsageSummary(7)"
              >
                近 7 天
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :class="{ primary: usageRangeDays === 30 }"
                @click="refreshUsageSummary(30)"
              >
                近 30 天
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :class="{ primary: usageRangeDays === undefined }"
                @click="refreshUsageSummary(undefined)"
              >
                全部
              </button>
            </div>
          </div>

          <div v-if="loadingUsage" class="mf-muted" style="margin-top: 8px">正在统计本地用量账本…</div>
          <div v-else-if="usageError" class="mf-model-popover-err" style="margin-top: 8px">
            {{ usageError }}
          </div>
          <template v-else-if="usageSummary">
            <div class="mf-usage-kpi-grid">
              <div class="mf-usage-kpi-card">
                <div class="mf-usage-kpi-label">请求次数</div>
                <div class="mf-usage-kpi-val">{{ usageSummary.totals.requests }}</div>
                <div class="mf-muted">{{ usageSummary.recordCount }} 条有效记录</div>
              </div>
              <div class="mf-usage-kpi-card">
                <div class="mf-usage-kpi-label">未命中新输入</div>
                <div class="mf-usage-kpi-val">{{ formatCompactNum(usageSummary.totals.inputTokens) }}</div>
                <div class="mf-muted">缓存命中 {{ formatCompactNum(usageSummary.totals.cachedInputTokens) }} ({{ usageCacheHitRate }}%)</div>
              </div>
              <div class="mf-usage-kpi-card">
                <div class="mf-usage-kpi-label">输出（含推理）</div>
                <div class="mf-usage-kpi-val">{{ formatCompactNum(usageSummary.totals.outputTokens) }}</div>
                <div class="mf-muted">推理 {{ formatCompactNum(usageSummary.totals.reasoningTokens) }} tok</div>
              </div>
              <div class="mf-usage-kpi-card">
                <div class="mf-usage-kpi-label">估算账单（按自设单价）</div>
                <div class="mf-usage-kpi-val">${{ totalEstimatedCost.toFixed(4) }}</div>
                <div class="mf-muted">总计 {{ formatCompactNum(usageSummary.totals.totalTokens) }} tok</div>
              </div>
            </div>

            <div v-if="usageSummary.byChannel.length > 0" class="mf-ext-presets" style="margin-top: 8px">
              <span class="mf-muted">渠道分布：</span>
              <span
                v-for="ch in usageSummary.byChannel"
                :key="ch.channel"
                class="mf-ext-scope-badge"
              >
                {{ channelDisplayName(ch.channel) }} · {{ ch.totals.requests }} 次 · {{ formatCompactNum(ch.totals.totalTokens) }} tok
              </span>
            </div>
          </template>
        </section>

        <section v-if="usageSummary && usageSummary.byDay.length > 0" class="mf-settings-section">
          <div class="mf-settings-section-title">按日消耗趋势</div>
          <div class="mf-usage-day-list">
            <div v-for="d in usageSummary.byDay.slice(-14)" :key="d.date" class="mf-usage-day-row">
              <code class="mf-usage-day-label">{{ d.date }}</code>
              <div class="mf-usage-bar-track">
                <div
                  class="mf-usage-bar-fill"
                  :style="{ width: `${Math.max(4, Math.round((d.totals.totalTokens / maxDailyTokens) * 100))}%` }"
                />
              </div>
              <span class="mf-muted" style="min-width: 96px; text-align: right">
                {{ formatCompactNum(d.totals.totalTokens) }} tok ({{ d.totals.requests }})
              </span>
            </div>
          </div>
        </section>

        <section v-if="usageSummary" class="mf-settings-section">
          <div class="mf-label-row">
            <div class="mf-settings-section-title">按 Provider / 模型明细（可设本地单价估算美元账单）</div>
            <span v-if="usageSummary.skippedLines > 0" class="mf-muted">
              已容错跳过 {{ usageSummary.skippedLines }} 条异常行
            </span>
          </div>

          <div v-if="priceDraftModel" class="mf-usage-price-editor">
            <div class="mf-settings-section-title">设置模型单价（美元 / 1M tokens）：<code>{{ priceDraftModel }}</code></div>
            <div class="mf-inline-row" style="margin-top: 6px">
              <label class="mf-muted">新输入 <input v-model="priceDraftInput" type="number" step="0.01" class="mf-input mf-usage-price-input" /></label>
              <label class="mf-muted">缓存命中 <input v-model="priceDraftCached" type="number" step="0.01" class="mf-input mf-usage-price-input" /></label>
              <label class="mf-muted">输出 <input v-model="priceDraftOutput" type="number" step="0.01" class="mf-input mf-usage-price-input" /></label>
              <button type="button" class="mf-mini-btn primary" @click="saveModelPrice">保存单价</button>
              <button type="button" class="mf-mini-btn" @click="priceDraftModel = ''">取消</button>
            </div>
          </div>

          <div v-if="usageSummary.byModel.length > 0" class="mf-usage-table-wrap">
            <table class="mf-usage-table">
              <thead>
                <tr>
                  <th>Provider / 模型</th>
                  <th>渠道</th>
                  <th>请求</th>
                  <th>输入 / 缓存</th>
                  <th>输出 / 推理</th>
                  <th>估费</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                <tr v-for="row in usageSummary.byModel" :key="`${row.provider}:${row.model}:${row.channel}`">
                  <td>
                    <strong>{{ row.provider }}</strong>
                    <div class="mf-muted"><code>{{ row.model }}</code></div>
                  </td>
                  <td>{{ channelDisplayName(row.channel) }}</td>
                  <td>{{ row.totals.requests }}</td>
                  <td>{{ formatCompactNum(row.totals.inputTokens) }} / {{ formatCompactNum(row.totals.cachedInputTokens) }}</td>
                  <td>{{ formatCompactNum(row.totals.outputTokens) }} / {{ formatCompactNum(row.totals.reasoningTokens) }}</td>
                  <td>${{ estimateBucketCost(row.model, row.totals).toFixed(4) }}</td>
                  <td>
                    <button type="button" class="mf-mini-btn" @click="startEditModelPrice(row.model)">
                      设单价
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-else class="mf-muted">
            当前时间范围内暂无 Token 用量记录（在对话使用 API 或 OpenCode / Antigravity 后会自动写入本地账本）。
          </div>
        </section>
      </div>

      <!-- 5. Cloud Sync Tab (FR-SYNC-01) -->
      <div v-else-if="activeTab === 'sync'" class="mf-modal-body mf-settings-body">
        <section class="mf-settings-section mf-sync-card">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">{{ t("sync.title") }}</div>
              <div class="mf-muted">{{ t("sync.subtitle") }}</div>
            </div>
            <button
              type="button"
              class="mf-btn"
              :class="{ primary: store.syncConfig.enabled }"
              @click="store.configureSync({ enabled: !store.syncConfig.enabled })"
            >
              {{ store.syncConfig.enabled ? t("common.enabled") : t("common.disabled") }}
            </button>
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-settings-section-title">{{ t("sync.dirLabel") }}</div>
          <div class="mf-inline-row" style="margin-top: 6px">
            <input
              v-model="syncDirDraft"
              type="text"
              class="mf-input"
              placeholder="C:\\Users\\...\\Dropbox\\MayflowerSync 或 /Users/.../OneDrive/MayflowerSync"
            />
            <button
              type="button"
              class="mf-mini-btn"
              :disabled="detectingCloudDirs"
              @click="handleDetectCloudDirs"
            >
              {{ detectingCloudDirs ? t("common.loading") : t("sync.detectBtn") }}
            </button>
            <button type="button" class="mf-mini-btn" @click="handlePickSyncDir">
              {{ t("sync.pickDirBtn") }}
            </button>
          </div>

          <div v-if="syncCandidates.length > 0" class="mf-sync-candidates">
            <button
              v-for="cand in syncCandidates"
              :key="cand.path"
              type="button"
              class="mf-mini-btn"
              @click="syncDirDraft = cand.path; void saveSyncFolderAndRoots()"
            >
              {{ cand.provider }}: {{ cand.path }}
            </button>
          </div>

          <div v-if="store.syncConfig.deviceId" class="mf-muted" style="margin-top: 6px; font-size: 12px">
            {{ t("sync.deviceIdLabel") }}：<code>{{ store.syncConfig.deviceId }}</code>
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-settings-section-title">{{ t("sync.devRootsLabel") }}</div>
          <textarea
            v-model="syncDevRootsDraft"
            rows="3"
            class="mf-input"
            style="margin-top: 6px"
            placeholder="C:\\Dev&#10;/Users/yourname/workspace"
          />
          <div class="mf-inline-row" style="margin-top: 8px; justify-content: flex-end">
            <button type="button" class="mf-mini-btn primary" @click="saveSyncFolderAndRoots">
              {{ t("common.save") }}
            </button>
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-settings-section-title">{{ t("sync.e2eeTitle") }}</div>
          <div class="mf-muted" style="margin: 4px 0 8px">{{ t("sync.e2eeDesc") }}</div>
          <div class="mf-muted" style="margin-bottom: 6px; font-size: 12px">
            {{ store.syncHasPassphrase ? t("sync.e2eeSaved") : t("sync.e2eeNotSet") }}
          </div>
          <div class="mf-inline-row">
            <input
              v-model="syncPassphraseDraft"
              type="password"
              class="mf-input"
              autocomplete="new-password"
              :placeholder="t('sync.e2eePlaceholder')"
            />
            <button type="button" class="mf-mini-btn primary" @click="handleSavePassphrase">
              {{ t("sync.e2eeSaveBtn") }}
            </button>
            <button
              v-if="store.syncHasPassphrase"
              type="button"
              class="mf-mini-btn danger"
              @click="handleClearPassphrase"
            >
              {{ t("sync.e2eeClearBtn") }}
            </button>
          </div>
        </section>

        <section class="mf-settings-section">
          <div class="mf-settings-row">
            <div>
              <div class="mf-settings-section-title">
                {{ t("sync.statusLabel") }} <code>{{ store.syncStatus }}</code>
              </div>
              <div v-if="store.syncConfig.lastSyncedAt" class="mf-muted" style="font-size: 12px">
                {{ t("sync.lastSynced") }} {{ store.syncConfig.lastSyncedAt }}
              </div>
              <div v-if="store.syncStatusMessage" class="mf-muted" style="font-size: 12px; color: var(--warning-text)">
                {{ store.syncStatusMessage }}
              </div>
              <div v-if="syncActionNotice" class="mf-muted" style="font-size: 12px; margin-top: 4px">
                {{ syncActionNotice }}
              </div>
            </div>
            <button
              type="button"
              class="mf-btn primary"
              :disabled="!store.syncConfig.enabled || store.syncStatus === 'syncing'"
              @click="store.syncNow('manual')"
            >
              {{ t("sync.syncNowBtn") }}
            </button>
          </div>
        </section>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn primary" @click="emit('close')">{{ t("common.close") }}</button>
      </div>
    </div>
  </div>
</template>
