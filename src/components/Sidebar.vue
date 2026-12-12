<script setup lang="ts">
import { computed, ref } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { BotConfig, ProjectItem, RequirementItem, RequirementStatus } from "@/types/workbench";
import { dmChatId } from "@/utils/id";

const emit = defineEmits<{
  (e: "open-bot-modal", bot?: BotConfig): void;
  (e: "open-group-modal"): void;
  (e: "open-project-modal", project?: ProjectItem): void;
}>();

const store = useWorkbenchStore();
const showArchivedProjects = ref(false);
const collapsedProjects = ref<Record<string, boolean>>({});
const creatingReqForProject = ref<string | null>(null);
const newReqTitle = ref("");
const renamingReqId = ref<string | null>(null);
const renameReqTitle = ref("");

const visibleProjects = computed(() =>
  store.projects.filter((p) => (showArchivedProjects.value ? true : !p.archived)),
);

function reqsForProject(projectId: string): RequirementItem[] {
  return store.requirements.filter((r) => r.projectId === projectId);
}

function toggleProjectCollapse(projectId: string): void {
  collapsedProjects.value[projectId] = !collapsedProjects.value[projectId];
}

function botStatusDotClass(botId: string): string {
  const st = store.botRuntime[botId]?.status || "offline";
  return `status-dot status-${st}`;
}

function botStatusLabel(botId: string): string {
  const rt = store.botRuntime[botId];
  if (!rt || rt.status === "offline") return "离线";
  if (rt.status === "connecting") return "连接中";
  if (rt.status === "error") return "异常";
  return rt.engine ? `${rt.engine} · 在线` : "在线";
}

function startCreateRequirement(projectId: string): void {
  collapsedProjects.value[projectId] = false;
  creatingReqForProject.value = projectId;
  newReqTitle.value = "";
}

async function confirmCreateRequirement(projectId: string): Promise<void> {
  const title = newReqTitle.value.trim();
  if (!title) {
    creatingReqForProject.value = null;
    return;
  }
  const req = await store.createRequirement(projectId, title);
  creatingReqForProject.value = null;
  newReqTitle.value = "";
  await store.selectRequirement(req.id);
}

function startRenameReq(req: RequirementItem): void {
  renamingReqId.value = req.id;
  renameReqTitle.value = req.title;
}

async function confirmRenameReq(reqId: string): Promise<void> {
  if (renameReqTitle.value.trim()) {
    await store.updateRequirement(reqId, { title: renameReqTitle.value.trim() });
  }
  renamingReqId.value = null;
}

function cycleRequirementStatus(req: RequirementItem): void {
  const order: RequirementStatus[] = ["active", "done", "archived"];
  const next = order[(order.indexOf(req.status) + 1) % order.length];
  void store.updateRequirement(req.id, { status: next });
}

function statusBadgeLabel(status: RequirementStatus): string {
  if (status === "done") return "已完成";
  if (status === "archived") return "归档";
  return "进行中";
}
</script>

<template>
  <aside class="mf-sidebar">
    <div class="mf-brand">
      <div class="mf-brand-title">
        <span class="mf-brand-icon">⛵</span>
        <span>Mayflower</span>
        <span class="mf-badge-v1">V1</span>
      </div>
      <button
        type="button"
        class="mf-icon-btn"
        title="手动同步重连所有 Bot"
        @click="store.syncAllConnections()"
      >
        ↻
      </button>
    </div>

    <!-- Section 1: Direct Bot Instances (1-on-1 isolated DM) -->
    <div class="mf-section">
      <div class="mf-section-header">
        <span>本地 Bot 私聊</span>
        <button type="button" class="mf-mini-btn" @click="emit('open-bot-modal')">+ 添加</button>
      </div>
      <div class="mf-list">
        <div
          v-for="bot in store.bots"
          :key="bot.id"
          class="mf-bot-row"
          :class="{
            active: store.activeTarget?.kind === 'dm' && store.activeTarget.botId === bot.id,
          }"
          @click="store.selectDM(bot.id)"
        >
          <div class="mf-avatar" :style="{ backgroundColor: bot.color }">
            {{ bot.avatar || "🤖" }}
            <span :class="botStatusDotClass(bot.id)" />
          </div>
          <div class="mf-bot-info">
            <div class="mf-bot-name-row">
              <span class="mf-bot-name">{{ bot.name }}</span>
              <span class="mf-bot-port">:{{ bot.port }}</span>
            </div>
            <div class="mf-bot-sub">{{ botStatusLabel(bot.id) }}</div>
          </div>
          <span v-if="store.unreadByChat[dmChatId(bot.id)]" class="mf-unread-pill">
            {{ store.unreadByChat[dmChatId(bot.id)] }}
          </span>
          <button
            type="button"
            class="mf-row-action"
            title="编辑 Bot 连接"
            @click.stop="emit('open-bot-modal', bot)"
          >
            ⚙
          </button>
        </div>
      </div>
    </div>

    <!-- Section 2: Default Group -> Projects -> Requirements -->
    <div class="mf-section mf-section-grow">
      <div class="mf-section-header">
        <span class="mf-group-title">
          👥 {{ store.group.name }}
          <span class="mf-mode-chip">{{ store.group.mode === "roundtable" ? "圆桌" : "@点名" }}</span>
        </span>
        <div class="mf-header-actions">
          <button
            type="button"
            class="mf-mini-btn"
            title="管理群成员与模式"
            @click="emit('open-group-modal')"
          >
            成员({{ store.groupBots.length }})
          </button>
          <button
            type="button"
            class="mf-mini-btn"
            title="新建项目"
            @click="emit('open-project-modal')"
          >
            + 项目
          </button>
        </div>
      </div>

      <div class="mf-tree">
        <div v-for="proj in visibleProjects" :key="proj.id" class="mf-project-node">
          <div class="mf-project-header" @click="toggleProjectCollapse(proj.id)">
            <span class="mf-chevron">{{ collapsedProjects[proj.id] ? "▸" : "▾" }}</span>
            <span class="mf-project-name" :class="{ archived: proj.archived }">
              📁 {{ proj.name }}
            </span>
            <span
              v-if="store.projectLocks[proj.id]"
              class="mf-lock-dot"
              :title="`写锁占用中：${store.projectLocks[proj.id].requirement_title}`"
            >
              🔒
            </span>
            <div class="mf-project-actions" @click.stop>
              <button
                type="button"
                class="mf-row-action"
                title="新建要求"
                @click="startCreateRequirement(proj.id)"
              >
                +
              </button>
              <button
                type="button"
                class="mf-row-action"
                title="项目设置"
                @click="emit('open-project-modal', proj)"
              >
                ⚙
              </button>
            </div>
          </div>

          <div v-if="!collapsedProjects[proj.id]" class="mf-req-list">
            <div v-if="creatingReqForProject === proj.id" class="mf-inline-input-row">
              <input
                v-model="newReqTitle"
                type="text"
                class="mf-inline-input"
                placeholder="输入要求标题，回车创建…"
                autofocus
                @keydown.enter.prevent="confirmCreateRequirement(proj.id)"
                @keydown.esc="creatingReqForProject = null"
                @blur="confirmCreateRequirement(proj.id)"
              />
            </div>

            <div
              v-for="req in reqsForProject(proj.id)"
              :key="req.id"
              class="mf-req-row"
              :class="{
                active:
                  store.activeTarget?.kind === 'requirement' &&
                  store.activeTarget.requirementId === req.id,
              }"
              @click="store.selectRequirement(req.id)"
            >
              <template v-if="renamingReqId === req.id">
                <input
                  v-model="renameReqTitle"
                  type="text"
                  class="mf-inline-input"
                  autofocus
                  @click.stop
                  @keydown.enter.prevent="confirmRenameReq(req.id)"
                  @keydown.esc="renamingReqId = null"
                  @blur="confirmRenameReq(req.id)"
                />
              </template>
              <template v-else>
                <span class="mf-req-title" @dblclick.stop="startRenameReq(req)">
                  # {{ req.title }}
                </span>
                <button
                  type="button"
                  class="mf-req-status"
                  :class="`req-${req.status}`"
                  title="点击切换状态（进行中 / 已完成 / 归档）"
                  @click.stop="cycleRequirementStatus(req)"
                >
                  {{ statusBadgeLabel(req.status) }}
                </button>
                <span v-if="store.unreadByChat[req.chatId]" class="mf-unread-pill">
                  {{ store.unreadByChat[req.chatId] }}
                </span>
              </template>
            </div>
          </div>
        </div>

        <label class="mf-archive-toggle">
          <input v-model="showArchivedProjects" type="checkbox" />
          <span>显示已归档项目</span>
        </label>
      </div>
    </div>
  </aside>
</template>
