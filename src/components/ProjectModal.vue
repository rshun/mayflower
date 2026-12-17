<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { BotConfig, ProjectItem } from "@/types/workbench";
import { listApiModels, pickLocalDirectory } from "@/utils/nativeBridge";
import { ICON_CATEGORIES, projectIcon } from "@/utils/icons";
import { displayBotModelLabel, isDirect, isDirectModelDefault, validateDirectModel } from "@/services/apiChat";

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
const projectModelDrafts = reactive<Record<string, string>>({});
const refreshingBotModels = reactive<Record<string, boolean>>({});
const MODEL_INHERIT = "__inherit__";

const targetScope = computed(() => props.editingProject?.groupId ?? store.projectScope);
const scopedApiBots = computed<BotConfig[]>(() => {
  if (targetScope.value.startsWith("dm:")) {
    const botId = targetScope.value.slice(3);
    const bot = store.bots.find((b) => b.id === botId);
    return bot?.api ? [bot] : [];
  }
  return store.groupBots.filter((b) => Boolean(b.api));
});

const categoryIcons = computed(() => {
  const found = ICON_CATEGORIES.find((c) => c.id === activeIconCat.value);
  return found ? found.icons : ICON_CATEGORIES[0].icons;
});

const bgCharCount = computed(() => background.value.length);
const bgLineCount = computed(() => (background.value ? background.value.split(/\r?\n/).length : 0));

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
    for (const k of Object.keys(projectModelDrafts)) {
      delete projectModelDrafts[k];
    }
    const existingOverrides = props.editingProject
      ? store.projectModelOverrides[props.editingProject.id] || {}
      : {};
    for (const bot of scopedApiBots.value) {
      if (Object.prototype.hasOwnProperty.call(existingOverrides, bot.id)) {
        projectModelDrafts[bot.id] = existingOverrides[bot.id] ?? "";
      } else {
        projectModelDrafts[bot.id] = MODEL_INHERIT;
      }
    }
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

async function refreshProjectBotModels(bot: BotConfig): Promise<void> {
  if (!bot.api || refreshingBotModels[bot.id]) return;
  refreshingBotModels[bot.id] = true;
  try {
    const models = await listApiModels(bot.api);
    await store.updateBotCachedModels(bot.id, models);
    if (models.length === 0) {
      store.showToast(
        bot.api.provider === "codex"
          ? "未找到本机 Codex 模型缓存，请先运行一次 codex 或手动输入模型 ID"
          : "未返回可用模型列表，可手动输入模型 ID",
      );
    }
  } catch (err) {
    store.showToast(err instanceof Error ? err.message : String(err));
  } finally {
    refreshingBotModels[bot.id] = false;
  }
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
  for (const bot of scopedApiBots.value) {
    if (!bot.api) continue;
    const draft = projectModelDrafts[bot.id] ?? MODEL_INHERIT;
    if (draft !== MODEL_INHERIT && isDirect(bot.api.provider)) {
      const err = validateDirectModel(draft);
      if (err) {
        store.showToast(`${bot.name}：${err}`);
        return;
      }
    }
  }
  const writeDirs = writeDirsText.value
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  const saved = await store.saveProject({
    id: props.editingProject?.id,
    name: name.value.trim(),
    icon: icon.value.trim() || "📁",
    workDir: workDir.value.trim(),
    background: background.value.trim(),
    writeDirs,
    archived: archived.value,
  });
  for (const bot of scopedApiBots.value) {
    if (!bot.api) continue;
    const draft = projectModelDrafts[bot.id] ?? MODEL_INHERIT;
    if (draft === MODEL_INHERIT) {
      await store.setProjectBotModel(saved.id, bot.id, null);
    } else if (isDirect(bot.api.provider) || draft.trim()) {
      await store.setProjectBotModel(saved.id, bot.id, draft);
    }
  }
  store.showToast(props.editingProject ? "项目设置已更新" : "已新建工作项目");
  emit("close");
}
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal mf-modal-project">
      <div class="mf-modal-header">
        <h3>{{ editingProject ? "工作项目设置" : "新建工作项目" }} · {{ store.isPrivate ? store.activeBot?.name + " 私聊" : store.group.name }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body mf-project-modal-body">
        <div class="mf-project-modal-grid">
          <div class="mf-project-col-left">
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
              <div v-if="!workDir.trim() && editingProject?.repoHint" class="mf-muted">
                原导出仓库名：<code>{{ editingProject.repoHint }}</code>，请选择本机对应目录以启用 <code>@文件</code> 与写锁。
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
              <div class="mf-label-row">
                <label>🧠 项目级默认模型（本项目下所有话题继承）</label>
              </div>
              <div v-if="scopedApiBots.length > 0" class="mf-project-models-list">
                <div v-for="bot in scopedApiBots" :key="bot.id" class="mf-project-model-row">
                  <div class="mf-project-model-bot">
                    <BotAvatar :bot-id="bot.id" />
                    <span>{{ bot.name }}</span>
                  </div>
                  <div class="mf-project-model-controls">
                    <select
                      :value="
                        projectModelDrafts[bot.id] === MODEL_INHERIT
                          ? MODEL_INHERIT
                          : isDirect(bot.api!.provider) && isDirectModelDefault(projectModelDrafts[bot.id])
                            ? ''
                            : (bot.api?.cachedModels ?? []).includes(projectModelDrafts[bot.id] || '')
                              ? projectModelDrafts[bot.id]
                              : '__custom__'
                      "
                      class="mf-input mf-project-model-select"
                      @change="
                        (ev) => {
                          const v = (ev.target as HTMLSelectElement).value;
                          if (v !== '__custom__') {
                            projectModelDrafts[bot.id] = v;
                          } else if (projectModelDrafts[bot.id] === MODEL_INHERIT) {
                            projectModelDrafts[bot.id] = bot.api?.model || '';
                          }
                        }
                      "
                    >
                      <option :value="MODEL_INHERIT">
                        跟随 Bot 默认（{{ displayBotModelLabel(bot.api!) }}）
                      </option>
                      <option v-if="isDirect(bot.api!.provider)" value="">CLI 默认模型</option>
                      <option
                        v-for="m in bot.api?.cachedModels ?? []"
                        :key="m"
                        :value="m"
                      >
                        {{ m }}
                      </option>
                      <option value="__custom__">自定义模型 ID…</option>
                    </select>
                    <input
                      v-if="projectModelDrafts[bot.id] !== MODEL_INHERIT"
                      v-model="projectModelDrafts[bot.id]"
                      type="text"
                      class="mf-input mf-project-model-input"
                      :placeholder="isDirect(bot.api!.provider) ? '留空用 CLI 默认模型' : '输入模型 ID'"
                    />
                    <button
                      type="button"
                      class="mf-mini-btn"
                      :disabled="refreshingBotModels[bot.id]"
                      title="刷新可用模型列表"
                      @click="refreshProjectBotModels(bot)"
                    >
                      {{ refreshingBotModels[bot.id] ? "…" : "↻" }}
                    </button>
                  </div>
                </div>
              </div>
              <div v-else class="mf-muted">
                当前作用域暂无直连/API Bot（本地托管 agent-bot 请在对话中通过 /model 指令切换模型）。
              </div>
            </div>

            <label v-if="editingProject" class="mf-checkbox-line">
              <input v-model="archived" type="checkbox" />
              <span>归档该项目</span>
            </label>
          </div>

          <div class="mf-project-col-right">
            <div class="mf-field mf-project-bg-field">
              <div class="mf-label-row">
                <label for="project-bg-input">项目级背景说明（本项目下所有“话题”自动继承）</label>
                <span class="mf-muted">{{ bgLineCount }} 行 · {{ bgCharCount }} 字</span>
              </div>
              <textarea
                id="project-bg-input"
                v-model="background"
                class="mf-textarea-field mf-project-bg-textarea"
                placeholder="填写架构约定、代码风格、业务背景、开发分支规范或 Skill/MCP 约束等共享上下文…"
              />
              <div class="mf-muted">
                提示：在各话题顶部可通过「📎 项目背景: 开/关」按需控制是否随提问发送给模型。
              </div>
            </div>
          </div>
        </div>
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
