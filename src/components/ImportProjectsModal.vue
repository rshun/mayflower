<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import {
  dedupeProjectName,
  extractRepoHint,
  parseTransferBundle,
  type ParsedProjectImport,
} from "@/services/transfer";
import type { DiscoveredAiProject } from "@/types/workbench";
import { isTauriRuntime, pickAndReadJsonDocument, pickLocalDirectory } from "@/utils/nativeBridge";

const props = defineProps<{ open: boolean; initialTab?: "scan" | "bundle" }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();

const modalTab = ref<"scan" | "bundle">("scan");
const loading = ref(false);
const importing = ref(false);
const filterQuery = ref("");
const extraScanDir = ref("");
const allowWrite = ref(true);
const discovered = ref<DiscoveredAiProject[]>([]);
const selectedPaths = ref<Set<string>>(new Set());

// Project JSON bundle import state
const bundleFilePath = ref("");
const bundleError = ref("");
const parsedBundle = ref<ParsedProjectImport | null>(null);
const nameMode = ref<"auto_rename" | "custom">("auto_rename");
const customProjectName = ref("");
const bundleWorkDir = ref("");
const bundleAllowWrite = ref(true);
const matchingRepoDir = ref(false);

function normalizeDir(dir: string): string {
  return dir.trim().replace(/[\\/]+$/, "").toLowerCase();
}

const existingDirSet = computed(() => {
  return new Set(
    store.scopedProjects
      .map((p) => normalizeDir(p.workDir))
      .filter((k) => k.length > 0),
  );
});

function isAlreadyImported(item: DiscoveredAiProject): boolean {
  return existingDirSet.value.has(normalizeDir(item.work_dir));
}

const filteredItems = computed(() => {
  const q = filterQuery.value.trim().toLowerCase();
  if (!q) return discovered.value;
  return discovered.value.filter(
    (item) =>
      item.name.toLowerCase().includes(q) ||
      item.work_dir.toLowerCase().includes(q) ||
      item.sources.some((s) => s.toLowerCase().includes(q)) ||
      item.stack_tags.some((t) => t.toLowerCase().includes(q)),
  );
});

const selectableFilteredItems = computed(() =>
  filteredItems.value.filter((item) => !isAlreadyImported(item)),
);

const selectedCount = computed(() => selectedPaths.value.size);

const existingProjectNames = computed(() => store.scopedProjects.map((p) => p.name));

const hasBundleNameConflict = computed(() => {
  if (!parsedBundle.value) return false;
  const target = parsedBundle.value.project.name.trim().toLowerCase();
  return existingProjectNames.value.some((n) => n.trim().toLowerCase() === target);
});

const autoRenamedProjectName = computed(() => {
  if (!parsedBundle.value) return "";
  return dedupeProjectName(parsedBundle.value.project.name, existingProjectNames.value);
});

const resolvedBundleProjectName = computed(() => {
  if (!parsedBundle.value) return "";
  if (hasBundleNameConflict.value && nameMode.value === "auto_rename") {
    return autoRenamedProjectName.value;
  }
  return customProjectName.value.trim() || autoRenamedProjectName.value;
});

const bundleTotalMessages = computed(() => {
  if (!parsedBundle.value) return 0;
  return parsedBundle.value.topics.reduce((sum, t) => sum + t.messages.length, 0);
});

async function runScan(customDir?: string): Promise<void> {
  loading.value = true;
  try {
    const list = await store.scanLocalAiProjects(customDir ?? (extraScanDir.value || undefined));
    discovered.value = list;
    // Keep only valid unimported selections
    const nextSel = new Set<string>();
    for (const item of list) {
      const key = normalizeDir(item.work_dir);
      if (selectedPaths.value.has(key) && !existingDirSet.value.has(key)) {
        nextSel.add(key);
      }
    }
    selectedPaths.value = nextSel;
  } catch (err) {
    store.showToast(`❌ 扫描本机 AI 项目失败：${err instanceof Error ? err.message : "读取异常"}`);
  } finally {
    loading.value = false;
  }
}

async function pickWorkspaceParent(): Promise<void> {
  const dir = await pickLocalDirectory();
  if (!dir) return;
  extraScanDir.value = dir;
  await runScan(dir);
}

function toggleSelect(item: DiscoveredAiProject): void {
  if (isAlreadyImported(item)) return;
  const key = normalizeDir(item.work_dir);
  const next = new Set(selectedPaths.value);
  if (next.has(key)) {
    next.delete(key);
  } else {
    next.add(key);
  }
  selectedPaths.value = next;
}

function selectAllAvailable(): void {
  const next = new Set(selectedPaths.value);
  for (const item of selectableFilteredItems.value) {
    next.add(normalizeDir(item.work_dir));
  }
  selectedPaths.value = next;
}

function clearSelection(): void {
  selectedPaths.value = new Set();
}

async function pickBundleFile(): Promise<void> {
  bundleError.value = "";
  try {
    const picked = await pickAndReadJsonDocument("选择 Mayflower 项目导出包 (.json)");
    if (!picked) return;
    bundleFilePath.value = picked.path;
    const parsed = parseTransferBundle(picked.content);
    if (parsed.kind !== "project") {
      parsedBundle.value = null;
      bundleError.value =
        "所选文件是单个「话题导出包 (mayflower.topic_export.v1)」，请在侧边栏目标项目菜单（⋯ → 📥 导入话题）中导入。";
      return;
    }
    parsedBundle.value = parsed;
    const conflict = store.scopedProjects.some(
      (p) => p.name.trim().toLowerCase() === parsed.project.name.trim().toLowerCase(),
    );
    nameMode.value = conflict ? "auto_rename" : "custom";
    customProjectName.value = conflict
      ? dedupeProjectName(parsed.project.name, existingProjectNames.value)
      : parsed.project.name;
    bundleWorkDir.value = "";
    bundleAllowWrite.value = true;
  } catch (err) {
    parsedBundle.value = null;
    bundleError.value = err instanceof Error ? err.message : "读取或解析项目导出包失败";
  }
}

async function pickBundleWorkDir(): Promise<void> {
  const dir = await pickLocalDirectory();
  if (dir) {
    bundleWorkDir.value = dir;
  }
}

async function autoMatchRepoDir(): Promise<void> {
  const hint = parsedBundle.value?.project.repoHint?.trim().toLowerCase();
  if (!hint || matchingRepoDir.value) return;
  matchingRepoDir.value = true;
  try {
    const list =
      discovered.value.length > 0
        ? discovered.value
        : await store.scanLocalAiProjects(extraScanDir.value || undefined);
    if (discovered.value.length === 0) {
      discovered.value = list;
    }
    const matched = list.find((item) => extractRepoHint(item.work_dir).toLowerCase() === hint);
    if (matched) {
      bundleWorkDir.value = matched.work_dir;
      store.showToast(`✅ 已匹配本机目录：${matched.work_dir}`);
    } else {
      store.showToast(`未自动找到名为「${parsedBundle.value?.project.repoHint}」的本机目录，请手动选择或先留空导入`);
    }
  } finally {
    matchingRepoDir.value = false;
  }
}

async function handleImport(): Promise<void> {
  if (importing.value) return;
  if (modalTab.value === "bundle") {
    if (!parsedBundle.value) return;
    importing.value = true;
    try {
      await store.importProjectBundle(parsedBundle.value, {
        scope: store.projectScope,
        projectName: resolvedBundleProjectName.value,
        workDir: bundleWorkDir.value,
        allowWrite: bundleAllowWrite.value,
      });
      emit("close");
    } finally {
      importing.value = false;
    }
    return;
  }
  if (selectedPaths.value.size === 0) return;
  importing.value = true;
  try {
    const chosen = discovered.value.filter((item) =>
      selectedPaths.value.has(normalizeDir(item.work_dir)),
    );
    await store.importDiscoveredAiProjects(chosen, allowWrite.value);
    emit("close");
  } finally {
    importing.value = false;
  }
}

function switchTab(tab: "scan" | "bundle"): void {
  modalTab.value = tab;
  if (tab === "scan" && discovered.value.length === 0 && !loading.value) {
    void runScan();
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      modalTab.value = props.initialTab || "scan";
      filterQuery.value = "";
      selectedPaths.value = new Set();
      bundleFilePath.value = "";
      bundleError.value = "";
      parsedBundle.value = null;
      customProjectName.value = "";
      bundleWorkDir.value = "";
      bundleAllowWrite.value = true;
      if (modalTab.value === "scan") {
        void runScan();
      }
    }
  },
  { immediate: true },
);
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal mf-modal-ops">
      <div class="mf-modal-header">
        <div>
          <h3>📥 导入工作项目到{{ store.isPrivate ? store.activeBot?.name + " 私聊" : store.group.name }}</h3>
          <div class="mf-ops-subtitle">
            支持扫描本机 Claude / Codex / 代码目录，或导入跨平台项目包（.json）
          </div>
        </div>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-settings-tabs" role="tablist" aria-label="导入方式">
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: modalTab === 'scan' }"
          @click="switchTab('scan')"
        >
          🔍 扫描本机 AI 项目
        </button>
        <button
          type="button"
          class="mf-settings-tab"
          :class="{ active: modalTab === 'bundle' }"
          @click="switchTab('bundle')"
        >
          📦 导入项目包 (.json)
        </button>
      </div>

      <div v-if="modalTab === 'scan'" class="mf-modal-body">
        <div class="mf-import-toolbar">
          <input
            v-model="filterQuery"
            type="text"
            class="mf-input"
            style="flex: 1; min-width: 190px"
            placeholder="搜索项目名、路径、来源或技术栈…"
          />
          <button type="button" class="mf-btn" :disabled="loading" @click="pickWorkspaceParent">
            📂 扫描代码总目录…
          </button>
          <button type="button" class="mf-mini-btn" :disabled="loading" @click="runScan()">
            {{ loading ? "扫描中…" : "↻ 重新扫描" }}
          </button>
        </div>

        <div v-if="extraScanDir" class="mf-ops-meta-path">
          附加扫描目录：<code>{{ extraScanDir }}</code>
        </div>

        <div v-if="discovered.length > 0" class="mf-import-toolbar">
          <span class="mf-muted">
            共发现 {{ discovered.length }} 个项目（当前筛选 {{ filteredItems.length }} 个，已选 {{ selectedCount }} 个）
          </span>
          <div style="display: flex; gap: 6px">
            <button
              type="button"
              class="mf-mini-btn"
              :disabled="selectableFilteredItems.length === 0"
              @click="selectAllAvailable"
            >
              全选可导入
            </button>
            <button
              type="button"
              class="mf-mini-btn"
              :disabled="selectedCount === 0"
              @click="clearSelection"
            >
              清空选择
            </button>
          </div>
        </div>

        <div v-if="loading" class="mf-muted-center">正在扫描本机 AI 工具历史与工作区目录…</div>
        <div v-else-if="!isTauriRuntime()" class="mf-ops-hint-box">
          浏览器预览模式无法直接读取本机 <code>~/.claude</code> 与 <code>~/.codex</code> 目录，请在 Tauri 桌面端中使用。
        </div>
        <div v-else-if="filteredItems.length === 0" class="mf-muted-center">
          暂未发现匹配的本地项目，可点击上方「📂 扫描代码总目录…」选择你的开发根目录（如 <code>C:\Dev</code>）。
        </div>

        <div v-else class="mf-import-list">
          <div
            v-for="item in filteredItems"
            :key="item.work_dir"
            class="mf-import-card"
            :class="{ exists: isAlreadyImported(item) }"
            @click="toggleSelect(item)"
          >
            <input
              type="checkbox"
              :checked="isAlreadyImported(item) || selectedPaths.has(normalizeDir(item.work_dir))"
              :disabled="isAlreadyImported(item)"
              style="margin-top: 6px"
              @click.stop="toggleSelect(item)"
            />
            <span class="mf-import-icon">{{ item.icon }}</span>
            <div class="mf-import-info">
              <div class="mf-import-title-row">
                <span class="mf-import-name">{{ item.name }}</span>
                <span v-for="src in item.sources" :key="src" class="mf-source-badge">
                  {{ src }}
                </span>
                <span v-for="tag in item.stack_tags" :key="tag" class="mf-stack-tag">
                  {{ tag }}
                </span>
                <span v-if="isAlreadyImported(item)" class="mf-ver-badge ok">已在工作台中</span>
              </div>
              <div class="mf-import-path" :title="item.work_dir">{{ item.work_dir }}</div>
            </div>
          </div>
        </div>

        <label class="mf-checkbox-line">
          <input v-model="allowWrite" type="checkbox" />
          <span>同时将导入项目的根目录加入“可写目录边界”（取消勾选则默认以只读模式导入）</span>
        </label>
      </div>

      <div v-else class="mf-modal-body">
        <div class="mf-import-toolbar">
          <button type="button" class="mf-btn primary" @click="pickBundleFile">
            📂 选择项目导出包 (.json)…
          </button>
          <span v-if="bundleFilePath" class="mf-ops-meta-path" style="flex: 1">
            已选文件：<code>{{ bundleFilePath }}</code>
          </span>
        </div>

        <div v-if="bundleError" class="mf-model-popover-err">{{ bundleError }}</div>

        <div v-if="parsedBundle" class="mf-bundle-preview">
          <div class="mf-ext-card mf-mcp-card">
            <div class="mf-ext-card-title">
              <span>{{ parsedBundle.project.icon || "📁" }}</span>
              <strong>{{ parsedBundle.project.name }}</strong>
              <span class="mf-ext-scope-badge">
                {{ parsedBundle.schema === "mayflower.project_export.v2" ? "v2 完整包" : "v1 兼容包" }}
              </span>
              <span v-if="parsedBundle.project.repoHint" class="mf-ext-scope-badge project">
                仓库提示：{{ parsedBundle.project.repoHint }}
              </span>
            </div>
            <div class="mf-ext-card-sub">
              包含 {{ parsedBundle.topics.length }} 个话题 · {{ bundleTotalMessages }} 条消息
              <span v-if="parsedBundle.settings.projectModelOverrides">
                · 含 {{ Object.keys(parsedBundle.settings.projectModelOverrides).length }} 项项目模型覆盖
              </span>
            </div>
          </div>

          <div v-if="hasBundleNameConflict" class="mf-field">
            <label>当前作用域已存在同名项目「{{ parsedBundle.project.name }}」，请选择导入名称策略：</label>
            <div class="mf-import-toolbar">
              <label class="mf-checkbox-line">
                <input v-model="nameMode" type="radio" value="auto_rename" />
                <span>保留两者（自动重命名为「{{ autoRenamedProjectName }}」）</span>
              </label>
              <label class="mf-checkbox-line">
                <input v-model="nameMode" type="radio" value="custom" />
                <span>新建独立项目（自定义名称）</span>
              </label>
            </div>
          </div>

          <div v-if="!hasBundleNameConflict || nameMode === 'custom'" class="mf-field">
            <label>导入后的项目名称</label>
            <input v-model="customProjectName" type="text" class="mf-input" placeholder="输入项目名称" />
          </div>

          <div class="mf-field">
            <div class="mf-label-row">
              <label>绑定本机代码目录（可选；导入后也可随时在侧边栏点击 📍 绑定）</label>
              <button
                v-if="parsedBundle.project.repoHint"
                type="button"
                class="mf-mini-btn"
                :disabled="matchingRepoDir"
                @click="autoMatchRepoDir"
              >
                {{ matchingRepoDir ? "匹配中…" : `🔍 按「${parsedBundle.project.repoHint}」匹配` }}
              </button>
            </div>
            <div class="mf-input-with-btn">
              <input
                v-model="bundleWorkDir"
                type="text"
                class="mf-input"
                placeholder="可留空，或选择本机对应仓库目录以立即启用 @文件 与写锁"
              />
              <button type="button" class="mf-btn" @click="pickBundleWorkDir">选择目录</button>
            </div>
          </div>

          <label v-if="bundleWorkDir.trim()" class="mf-checkbox-line">
            <input v-model="bundleAllowWrite" type="checkbox" />
            <span>同时将该本机目录加入“可写目录边界”</span>
          </label>
        </div>

        <div v-else-if="!bundleError" class="mf-ops-hint-box">
          支持跨平台导入从 Windows 或 macOS 导出的 <code>mayflower.project_export.v2</code> / <code>v1</code> 项目包：自动还原话题、消息与模型覆盖，按 Bot Handle 对齐归属，并避开原机绝对路径差异。
        </div>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">取消</button>
        <button
          v-if="modalTab === 'scan'"
          type="button"
          class="mf-btn primary"
          :disabled="importing || selectedCount === 0"
          @click="handleImport"
        >
          {{ importing ? "导入中…" : `导入所选项目 (${selectedCount})` }}
        </button>
        <button
          v-else
          type="button"
          class="mf-btn primary"
          :disabled="importing || !parsedBundle"
          @click="handleImport"
        >
          {{ importing ? "导入中…" : "导入项目包" }}
        </button>
      </div>
    </div>
  </div>
</template>
