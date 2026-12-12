<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ProjectItem } from "@/types/workbench";
import { pickLocalDirectory } from "@/utils/nativeBridge";
import { ICON_CATEGORIES, projectIcon } from "@/utils/icons";

const props = defineProps<{ open: boolean; editingProject?: ProjectItem | null }>();
const emit = defineEmits<{ (e: "close"): void }>();

const store = useWorkbenchStore();

const name = ref("");
const nameInput = ref<HTMLInputElement | null>(null);
const icon = ref("📁");
const activeIconCat = ref("dev");
const workDir = ref("");
const background = ref("");
const writeDirsText = ref("");
const archived = ref(false);
const confirmingDelete = ref(false);

const categoryIcons = computed(() => {
  const found = ICON_CATEGORIES.find((c) => c.id === activeIconCat.value);
  return found ? found.icons : ICON_CATEGORIES[0].icons;
});

watch(
  () => [props.open, props.editingProject],
  () => {
    confirmingDelete.value = false;
    if (props.editingProject) {
      name.value = props.editingProject.name;
      icon.value = projectIcon(props.editingProject.icon);
      workDir.value = props.editingProject.workDir;
      background.value = props.editingProject.background;
      writeDirsText.value = props.editingProject.writeDirs.join("\n");
      archived.value = props.editingProject.archived;
    } else {
      name.value = "";
      icon.value = "🧭";
      workDir.value = "";
      background.value = "";
      writeDirsText.value = "";
      archived.value = false;
    }
    activeIconCat.value = ICON_CATEGORIES.find((cat) => cat.icons.includes(icon.value))?.id ?? "dev";
    if (props.open) nextTick(() => nameInput.value?.focus());
  },
  { immediate: true },
);

async function browseWorkDir(): Promise<void> {
  const picked = await pickLocalDirectory();
  if (picked) {
    workDir.value = picked;
    if (!writeDirsText.value.trim()) {
      writeDirsText.value = picked;
    }
  } else {
    store.showToast("当前环境不支持系统目录选择器，请手动填写本机绝对路径。");
  }
}

function addWorkDirToWritable(): void {
  const dir = workDir.value.trim();
  if (!dir) return;
  const lines = writeDirsText.value
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  if (!lines.includes(dir)) {
    lines.push(dir);
    writeDirsText.value = lines.join("\n");
  }
}

async function handleExport(): Promise<void> {
  if (!props.editingProject) return;
  await store.exportProjectToJson(props.editingProject.id);
}

async function handleQuickArchiveToggle(): Promise<void> {
  if (!props.editingProject) return;
  await store.toggleProjectArchive(props.editingProject.id);
  emit("close");
}

async function handleDeleteProject(): Promise<void> {
  if (!props.editingProject) return;
  if (!confirmingDelete.value) {
    confirmingDelete.value = true;
    return;
  }
  await store.deleteProject(props.editingProject.id);
  emit("close");
}

async function handleSave(): Promise<void> {
  if (icon.value.trim() && projectIcon(icon.value) !== icon.value.trim()) {
    store.showToast("项目图标只能填写一个字符或 Emoji");
    return;
  }
  if (!name.value.trim()) {
    store.showToast("请输入项目名称");
    return;
  }
  const writeDirs = writeDirsText.value
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  await store.saveProject({
    id: props.editingProject?.id,
    name: name.value.trim(),
    icon: icon.value.trim() || "📁",
    workDir: workDir.value.trim(),
    background: background.value.trim(),
    writeDirs,
    archived: archived.value,
  });
  store.showToast(props.editingProject ? "项目设置已更新" : "已新建工作项目");
  emit("close");
}
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal mf-modal-wide">
      <div class="mf-modal-header">
        <h3>{{ editingProject ? "工作项目设置" : "新建工作项目" }} · {{ store.isPrivate ? store.activeBot?.name + " 私聊" : store.group.name }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label for="project-name">项目图标与名称</label>
          <div class="mf-project-title-row">
            <input
              v-model="icon"
              type="text"
              aria-label="项目图标"
              @focus="($event.target as HTMLInputElement).select()"
              class="mf-input mf-project-icon-input"
              title="输入任意 Emoji 或从下方分类选择"
            />
            <input
              id="project-name"
              v-model="name"
              type="text"
              class="mf-input"
              placeholder="项目名称，例如 mayflower-app"
              ref="nameInput"
            />
          </div>

          <div class="mf-icon-cat-tabs" style="margin-top: 4px; margin-bottom: 2px">
            <button
              v-for="cat in ICON_CATEGORIES"
              :key="cat.id"
              type="button"
              class="mf-icon-cat-tab"
              :class="{ active: activeIconCat === cat.id }"
              @click="activeIconCat = cat.id"
            >
              {{ cat.label }}
            </button>
          </div>
          <div class="mf-modal-icon-strip">
            <button
              v-for="ic in categoryIcons"
              :key="ic"
              type="button"
              class="mf-icon-choice"
              :class="{ selected: icon === ic }"
              style="width: 30px"
              @click="icon = ic"
            >
              {{ ic }}
            </button>
          </div>
        </div>

        <div class="mf-field">
          <label>绑定本机工作目录（作为本项目文件相对路径根目录）</label>
          <div class="mf-input-with-btn">
            <input
              v-model="workDir"
              type="text"
              class="mf-input"
              placeholder="绝对路径，例如 /Users/you/src/project 或 C:\\src\\project"
            />
            <button type="button" class="mf-btn" @click="browseWorkDir">选择目录</button>
          </div>
        </div>

        <div class="mf-field">
          <div class="mf-label-row">
            <label>项目级可写目录边界（每行一个绝对路径，留空表示仅只读）</label>
            <button type="button" class="mf-mini-btn" @click="addWorkDirToWritable">
              + 将工作目录加入可写边界
            </button>
          </div>
          <textarea
            v-model="writeDirsText"
            rows="3"
            class="mf-textarea-field"
            placeholder="仅列入此名单的目录允许 Bot 写入，不同项目之间完全隔离"
          />
        </div>

        <div class="mf-field">
          <label>项目级背景说明（本项目下所有“话题”自动继承）</label>
          <textarea
            v-model="background"
            rows="4"
            class="mf-textarea-field"
            placeholder="填写架构约定、代码风格、开发分支规范等共享上下文…"
          />
        </div>

        <label v-if="editingProject" class="mf-checkbox-line">
          <input v-model="archived" type="checkbox" />
          <span>归档该项目</span>
        </label>
      </div>

      <div class="mf-modal-footer">
        <template v-if="editingProject">
          <button type="button" class="mf-btn" @click="handleExport">📤 导出 JSON</button>
          <button type="button" class="mf-btn" @click="handleQuickArchiveToggle">
            {{ editingProject.archived ? "↩ 取消归档" : "📦 归档" }}
          </button>
          <button type="button" class="mf-btn danger" @click="handleDeleteProject">
            {{ confirmingDelete ? "⚠️ 确认删除项目（不删磁盘文件）" : "🗑 删除" }}
          </button>
        </template>
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">取消</button>
        <button type="button" class="mf-btn primary" @click="handleSave">保存</button>
      </div>
    </div>
  </div>
</template>
