<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { DiscoveredAiProject } from "@/types/workbench";
import { isTauriRuntime, pickLocalDirectory } from "@/utils/nativeBridge";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();

const loading = ref(false);
const importing = ref(false);
const filterQuery = ref("");
const extraScanDir = ref("");
const allowWrite = ref(true);
const discovered = ref<DiscoveredAiProject[]>([]);
const selectedPaths = ref<Set<string>>(new Set());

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

async function handleImport(): Promise<void> {
  if (importing.value || selectedPaths.value.size === 0) return;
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

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      filterQuery.value = "";
      selectedPaths.value = new Set();
      void runScan();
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
          <h3>📥 导入本机 AI 项目到{{ store.isPrivate ? store.activeBot?.name + " 私聊" : store.group.name }}</h3>
          <div class="mf-ops-subtitle">
            自动识别 Claude Code（~/.claude/projects）、Codex（~/.codex）及指定代码目录下的现有项目
          </div>
        </div>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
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

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">取消</button>
        <button
          type="button"
          class="mf-btn primary"
          :disabled="importing || selectedCount === 0"
          @click="handleImport"
        >
          {{ importing ? "导入中…" : `导入所选项目 (${selectedCount})` }}
        </button>
      </div>
    </div>
  </div>
</template>
