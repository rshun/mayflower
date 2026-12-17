<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import type { PresetModalTarget } from "@/components/PromptPresetModal.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type {
  BotConfig,
  PeerReplyContextPolicy,
  ProjectItem,
  RequirementItem,
  RequirementStatus,
} from "@/types/workbench";
import { dmChatId } from "@/utils/id";
import { projectIcon } from "@/utils/icons";
import { displayBotModeLabel } from "@/services/apiChat";
import IconPickerPopover from "@/components/IconPickerPopover.vue";
import { useI18n } from "@/i18n";

const emit = defineEmits<{
  (e: "open-bot-modal", bot?: BotConfig): void;
  (e: "open-bot-ops", botId: string): void;
  (e: "open-group-modal"): void;
  (e: "open-project-modal", project?: ProjectItem): void;
  (e: "open-import-projects", tab?: "scan" | "bundle"): void;
  (e: "open-settings"): void;
  (e: "open-preset-modal", target: PresetModalTarget): void;
}>();

const store = useWorkbenchStore();
const { t } = useI18n();
const scanningBots = ref(false);
const showArchivedProjects = ref<Record<string, boolean>>({});
const foldedBots = ref<Record<string, boolean>>({});
const collapsedProjects = ref<Record<string, boolean>>({});
const openProjectMenuId = ref<string | null>(null);
const confirmingDeleteProjId = ref<string | null>(null);
const confirmingDeleteReqId = ref<string | null>(null);

const iconPickerTarget = ref<
  | { kind: "project"; id: string }
  | { kind: "topic"; id: string }
  | { kind: "new-topic"; projectId: string }
  | null
>(null);

const creatingReqForProject = ref<string | null>(null);
const newReqTitle = ref("");
const newReqIcon = ref("💬");
const renamingReqId = ref<string | null>(null);
const renameReqTitle = ref("");

type SidebarContextMenuState =
  | { kind: "topic"; x: number; y: number; req: RequirementItem; isPrivate: boolean }
  | { kind: "group"; x: number; y: number };

const contextMenu = ref<SidebarContextMenuState | null>(null);
const contextMenuRef = ref<HTMLElement | null>(null);

function clampMenuCoords(x: number, y: number): { x: number; y: number } {
  if (typeof window === "undefined") return { x, y };
  return {
    x: Math.max(8, Math.min(x, window.innerWidth - 230)),
    y: Math.max(8, Math.min(y, window.innerHeight - 280)),
  };
}

function openTopicContextMenu(ev: MouseEvent, req: RequirementItem, isPrivate: boolean): void {
  const pos = clampMenuCoords(ev.clientX, ev.clientY);
  contextMenu.value = { kind: "topic", x: pos.x, y: pos.y, req, isPrivate };
}

function openGroupContextMenu(ev: MouseEvent): void {
  const pos = clampMenuCoords(ev.clientX, ev.clientY);
  contextMenu.value = { kind: "group", x: pos.x, y: pos.y };
}

function closeContextMenu(): void {
  contextMenu.value = null;
}

function handleGlobalMouseDown(ev: MouseEvent): void {
  if (!contextMenu.value) return;
  const el = contextMenuRef.value;
  if (el && ev.target instanceof Node && el.contains(ev.target)) return;
  closeContextMenu();
}

function handleGlobalKeydown(ev: KeyboardEvent): void {
  if (ev.key === "Escape" && contextMenu.value) {
    closeContextMenu();
  }
}

onMounted(() => {
  document.addEventListener("mousedown", handleGlobalMouseDown);
  document.addEventListener("keydown", handleGlobalKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener("mousedown", handleGlobalMouseDown);
  document.removeEventListener("keydown", handleGlobalKeydown);
});

const botSections = computed(() =>
  store.bots.map((bot) => {
    const scope = dmChatId(bot.id);
    const allProjects = store.projects.filter((p) => p.groupId === scope);
    return {
      bot,
      scope,
      projects: allProjects.filter((p) => !p.archived || showArchivedProjects.value[scope]),
      hasArchived: allProjects.some((p) => p.archived),
    };
  }),
);

const groupSection = computed(() => {
  const scope = store.group.id;
  const allProjects = store.projects.filter((p) => p.groupId === scope);
  return {
    bot: null as BotConfig | null,
    scope,
    projects: allProjects.filter((p) => !p.archived || showArchivedProjects.value[scope]),
    hasArchived: allProjects.some((p) => p.archived),
  };
});

const visibleSections = computed(() =>
  store.dmGroupFolded ? [groupSection.value] : [...botSections.value, groupSection.value],
);

const totalPrivateUnread = computed(() =>
  store.bots.reduce((sum, bot) => sum + privateUnread(bot.id), 0),
);

const groupTotalUnread = computed(() => {
  const gid = store.group.id;
  return store.requirements.reduce(
    (sum, r) => sum + (r.groupId === gid ? store.unreadByChat[r.chatId] || 0 : 0),
    store.unreadByChat[gid] || 0,
  );
});

async function openInScope(
  scope: string,
  action: "new" | "import",
  project?: ProjectItem,
  importTab: "scan" | "bundle" = "scan",
) {
  if (store.projectScope !== scope) {
    if (scope.startsWith("dm:")) await store.selectDM(scope.slice(3));
    else await store.selectProjectHome(scope);
  }
  if (store.projectScope !== scope) return;
  if (action === "import") emit("open-import-projects", importTab);
  else emit("open-project-modal", project);
}

function reqsForProject(projectId: string): RequirementItem[] {
  return store.requirements.filter((r) => r.projectId === projectId);
}

function privateUnread(botId: string): number {
  const scope = dmChatId(botId);
  return store.requirements.reduce(
    (sum, r) => sum + (r.groupId === scope ? store.unreadByChat[r.chatId] || 0 : 0),
    store.unreadByChat[scope] || 0,
  );
}

function handleProjectHeaderClick(projectId: string): void {
  toggleProjectCollapse(projectId);
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  iconPickerTarget.value = null;
}

function toggleProjectCollapse(projectId: string): void {
  collapsedProjects.value[projectId] = !collapsedProjects.value[projectId];
}

function toggleProjectMenu(projectId: string): void {
  if (openProjectMenuId.value === projectId) {
    openProjectMenuId.value = null;
    confirmingDeleteProjId.value = null;
  } else {
    openProjectMenuId.value = projectId;
    confirmingDeleteProjId.value = null;
  }
  iconPickerTarget.value = null;
}

function toggleProjectIconPicker(projectId: string): void {
  if (iconPickerTarget.value?.kind === "project" && iconPickerTarget.value.id === projectId) {
    iconPickerTarget.value = null;
  } else {
    iconPickerTarget.value = { kind: "project", id: projectId };
  }
}

function toggleTopicIconPicker(reqId: string): void {
  if (iconPickerTarget.value?.kind === "topic" && iconPickerTarget.value.id === reqId) {
    iconPickerTarget.value = null;
  } else {
    iconPickerTarget.value = { kind: "topic", id: reqId };
  }
}

async function selectProjectIcon(projectId: string, icon: string): Promise<void> {
  if (projectIcon(icon) !== icon) {
    store.showToast("项目图标只能填写一个字符或 Emoji");
    return;
  }
  await store.updateProjectIcon(projectId, icon);
  iconPickerTarget.value = null;
}

async function selectTopicIcon(reqId: string, icon: string): Promise<void> {
  await store.updateRequirement(reqId, { icon });
  iconPickerTarget.value = null;
}

async function openTopicMeetingReport(reqId: string, chatId: string): Promise<void> {
  closeContextMenu();
  await store.selectRequirement(reqId);
  store.openMeetingReportModal({ chatId });
}

async function handleArchiveProject(proj: ProjectItem): Promise<void> {
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  await store.toggleProjectArchive(proj.id);
}

async function handleExportProject(proj: ProjectItem): Promise<void> {
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  await store.exportProjectToJson(proj.id);
}

async function handleImportTopicToProject(proj: ProjectItem): Promise<void> {
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  await store.importTopicFromJson(proj.id);
}

async function handleBindProjectDir(proj: ProjectItem): Promise<void> {
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  await store.bindProjectWorkDir(proj.id);
}

function peerPolicyShortLabel(pol: PeerReplyContextPolicy): string {
  if (pol === "full") return "完整原文";
  if (pol === "latest_only") return "仅最近一轮";
  return "智能跟进";
}

function nextPeerPolicy(cur: PeerReplyContextPolicy): PeerReplyContextPolicy {
  if (cur === "compact") return "full";
  if (cur === "full") return "latest_only";
  return "compact";
}

async function confirmDeleteProject(projectId: string): Promise<void> {
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  await store.deleteProject(projectId);
}

async function confirmDeleteRequirement(reqId: string): Promise<void> {
  confirmingDeleteReqId.value = null;
  await store.deleteRequirement(reqId);
}

function botStatusDotClass(botId: string): string {
  const st = store.botRuntime[botId]?.status || "offline";
  return `status-dot status-${st}`;
}

function botStatusLabel(botId: string): string {
  const bot = store.bots.find((b) => b.id === botId);
  const rt = store.botRuntime[botId];
  if (bot?.api) {
    if (!bot.enabled) return "已停用";
    if (rt?.status === "error") return rt.lastError || "请检查接入配置";
    return `@${bot.api.handle} · ${rt?.status === "online" ? bot.api.model : "检查中…"}`;
  }
  const managedSuffix = bot?.exePath ? (bot.autoStart ? " · 自启" : " · 托管") : "";
  if (!rt || rt.status === "offline") return `离线${managedSuffix}`;
  if (rt.status === "connecting") return "连接中…";
  if (rt.status === "error") return `异常${managedSuffix}`;
  const eng = rt.engine || bot?.engine;
  return eng ? `${eng} · 在线${managedSuffix}` : `在线${managedSuffix}`;
}

async function handleScanLocalBots(): Promise<void> {
  if (scanningBots.value) return;
  scanningBots.value = true;
  try {
    await store.syncDiscoveredLocalBots({ silent: false });
  } finally {
    scanningBots.value = false;
  }
}

function startCreateRequirement(projectId: string): void {
  collapsedProjects.value[projectId] = false;
  openProjectMenuId.value = null;
  confirmingDeleteProjId.value = null;
  creatingReqForProject.value = projectId;
  newReqTitle.value = "";
  newReqIcon.value = "💬";
}

async function confirmCreateRequirement(projectId: string): Promise<void> {
  const title = newReqTitle.value.trim();
  if (!title) {
    creatingReqForProject.value = null;
    return;
  }
  const req = await store.createRequirement(projectId, title, newReqIcon.value);
  creatingReqForProject.value = null;
  newReqTitle.value = "";
  iconPickerTarget.value = null;
  await store.selectRequirement(req.id);
}

function startRenameReq(req: RequirementItem): void {
  confirmingDeleteReqId.value = null;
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
        <span class="mf-brand-emblem" title="Mayflower 五月花号工作台">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M12 3v11M12 4.2c3.8 1.4 6.2 4.3 6.6 8.3H12M12 6.2C9.2 7.4 7.3 9.5 6.8 12.5H12"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
            <path
              d="M4.5 15.2h15l-2.1 3.6H6.8l-2.3-3.6Z"
              fill="currentColor"
              fill-opacity="0.26"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linejoin="round"
            />
            <path
              d="M4 20.5c2 .8 4-.8 6 0s4-.8 6 0 2.7-.4 4-.2"
              stroke="currentColor"
              stroke-width="1.5"
              stroke-linecap="round"
            />
          </svg>
        </span>
        <span>Mayflower</span>
        <button
          type="button"
          class="mf-badge-v1 clickable"
          :disabled="store.checkingAppUpdate"
          :title="
            store.checkingAppUpdate
              ? '正在检查新版本…'
              : `当前版本 v${store.appVersion}（点击检查更新）`
          "
          @click="store.checkAppUpdate({ silent: false })"
        >
          {{ store.checkingAppUpdate ? "检查中…" : `V${store.appVersion}` }}
        </button>
        <button
          v-if="store.appUpdateInfo?.update_available"
          type="button"
          class="mf-update-pill"
          :title="`发现新版本 v${store.appUpdateInfo.latest_version}，点击查看详情并一键自动更新`"
          @click="store.openAppUpdateModal()"
        >
          ⬆ 有更新
        </button>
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

    <!-- Section 1: Direct Bot Instances (1-on-1 isolated DM & Auto-Discovery) -->
    <div class="mf-section mf-section-grow">
      <div class="mf-section-header">
        <button
          type="button"
          class="mf-section-collapse-toggle"
          :aria-expanded="!store.dmGroupFolded"
          title="点击折叠或展开所有 Bot 私聊"
          @click="store.toggleDmGroupFolded()"
        >
          <span class="mf-section-chevron">{{ store.dmGroupFolded ? "▸" : "▾" }}</span>
          <span>Bot 私聊</span>
          <span class="mf-section-count">({{ store.bots.length }})</span>
          <span v-if="store.dmGroupFolded && totalPrivateUnread > 0" class="mf-unread-pill">
            {{ totalPrivateUnread }}
          </span>
        </button>
        <div class="mf-header-actions">
          <button
            type="button"
            class="mf-mini-btn"
            :disabled="scanningBots"
            title="扫描本机 AgentBot 实例清单（自动同步端口与 Token）"
            @click="handleScanLocalBots"
          >
            {{ scanningBots ? "扫描中…" : "🔍 扫描本机" }}
          </button>
          <button type="button" class="mf-mini-btn" @click="emit('open-bot-modal')">+ 添加</button>
        </div>
      </div>
      <div class="mf-conversations">
      <section
        v-for="{ bot, scope, projects, hasArchived } in visibleSections"
        :key="scope"
        :class="{ 'mf-group-section': !bot, 'is-top': !bot && store.dmGroupFolded }"
      >
        <div v-if="bot"
          class="mf-bot-row"
          :class="{
            active: store.activeBot?.id === bot.id,
          }"
          @click="store.selectDM(bot.id)"
        >
          <button class="mf-collapse-btn" type="button" :aria-expanded="!foldedBots[scope]"
            :aria-label="bot.name + ' 私聊项目'" @click.stop="foldedBots[scope] = !foldedBots[scope]">
            {{ foldedBots[scope] ? "▸" : "▾" }}
          </button>
          <BotAvatar class="mf-avatar" :bot-id="bot.id">
            <span :class="botStatusDotClass(bot.id)" />
          </BotAvatar>
          <div class="mf-bot-info">
            <div class="mf-bot-name-row">
              <span class="mf-bot-name">{{ bot.name }}</span>
              <span class="mf-bot-port">{{ bot.api ? displayBotModeLabel(bot.api) : ":" + bot.port }}</span>
            </div>
            <div class="mf-bot-sub" :title="botStatusLabel(bot.id)">{{ botStatusLabel(bot.id) }}</div>
          </div>
          <span v-if="privateUnread(bot.id)" class="mf-unread-pill">
            {{ privateUnread(bot.id) }}
          </span>
          <div class="mf-bot-row-actions" @click.stop>
            <button
              v-if="
                bot.exePath &&
                bot.dir &&
                (!store.botRuntime[bot.id] ||
                  store.botRuntime[bot.id].status === 'offline' ||
                  store.botRuntime[bot.id].status === 'error')
              "
              type="button"
              class="mf-row-action start"
              title="一键无窗口启动该本地 Bot"
              @click="store.startManagedBot(bot.id)"
            >
              ▶
            </button>
            <button
              v-if="!bot.api"
              type="button"
              class="mf-row-action"
              title="实例运维（启停 / 自启动 / 在线更新 / 查看日志）"
              @click="emit('open-bot-ops', bot.id)"
            >
              🛠
            </button>
            <button
              type="button"
              class="mf-row-action"
              title="编辑 Bot 连接与外观"
              @click="emit('open-bot-modal', bot)"
            >
              ⚙
            </button>
          </div>
        </div>
      <div v-if="!bot || !foldedBots[scope]" :class="{ 'mf-private-projects': bot }">
      <div
        class="mf-section-header"
        :class="{ clickable: !bot }"
        :title="!bot ? '左击展开/收起群聊项目，右击打开群聊设置菜单' : undefined"
        @click="!bot && store.toggleGroupFolded()"
        @contextmenu.prevent="!bot && openGroupContextMenu($event)"
      >
        <span v-if="bot" class="mf-group-name">私聊项目</span>
        <span v-else class="mf-group-title">
          <span class="mf-section-chevron">{{ store.groupFolded ? "▸" : "▾" }}</span>
          <span class="mf-group-name" :title="store.group.name">👥 {{ store.group.name }}</span>
          <span v-if="store.groupFolded && groupTotalUnread > 0" class="mf-unread-pill">
            {{ groupTotalUnread }}
          </span>
        </span>
        <div class="mf-header-actions" @click.stop>
          <button
            v-if="bot"
            type="button"
            class="mf-mini-btn"
            title="扫描本机 AI 项目或导入项目包 (.json)"
            @click.stop="openInScope(scope, 'import', undefined, 'scan')"
          >
            📥 导入
          </button>
          <button
            type="button"
            class="mf-mini-btn"
            title="新建工作项目"
            @click.stop="openInScope(scope, 'new')"
          >
            + 项目
          </button>
        </div>
      </div>

      <div v-if="bot || !store.groupFolded" class="mf-tree">
        <div v-if="!bot" class="mf-project-import-bar">
          <button
            type="button"
            class="mf-mini-btn"
            title="扫描本机 Claude / Codex / 代码目录并导入项目"
            @click="openInScope(scope, 'import', undefined, 'scan')"
          >
            🔍 扫描本机项目
          </button>
          <button
            type="button"
            class="mf-mini-btn"
            title="从跨平台导出的 .json 项目包创建项目"
            @click="openInScope(scope, 'import', undefined, 'bundle')"
          >
            📦 导入项目包
          </button>
        </div>
        <div v-for="proj in projects" :key="proj.id" class="mf-project-node">
          <div
            class="mf-project-header"
            :class="{ 'menu-open': openProjectMenuId === proj.id }"
            title="左击展开/收起话题，右击或点击右侧 ⋯ 打开项目菜单"
            @click="handleProjectHeaderClick(proj.id)"
            @contextmenu.prevent="toggleProjectMenu(proj.id)"
          >
            <span
              class="mf-chevron"
              title="折叠/展开话题列表"
              @click.stop="toggleProjectCollapse(proj.id)"
            >
              {{ collapsedProjects[proj.id] ? "▸" : "▾" }}
            </span>
            <button
              type="button"
              class="mf-item-icon-btn"
              title="点击更换项目图标"
              @click.stop="toggleProjectIconPicker(proj.id)"
            >
              {{ projectIcon(proj.icon) }}
            </button>
            <span class="mf-project-name" :class="{ archived: proj.archived }">
              {{ proj.name }}
            </span>
            <button
              v-if="!proj.workDir && proj.repoHint"
              type="button"
              class="mf-row-action mf-bind-dir-btn"
              :title="`绑定本机目录（原仓库：${proj.repoHint}）`"
              @click.stop="handleBindProjectDir(proj)"
            >
              📍
            </button>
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
                title="新建话题"
                @click="startCreateRequirement(proj.id)"
              >
                +
              </button>
              <button
                type="button"
                class="mf-row-action"
                title="项目操作菜单（归档 / 导出 JSON / 删除 / 设置）"
                @click="toggleProjectMenu(proj.id)"
              >
                ⋯
              </button>
            </div>
          </div>

          <!-- Project icon picker -->
          <IconPickerPopover
            v-if="iconPickerTarget?.kind === 'project' && iconPickerTarget.id === proj.id"
            title="选择项目图标"
            :selected="projectIcon(proj.icon)"
            single-icon
            default-category="dev"
            @select="(ic) => selectProjectIcon(proj.id, ic)"
            @close="iconPickerTarget = null"
          />

          <!-- Project Click Action Popover (Archive, Export JSON, Delete, New Topic, Settings) -->
          <div v-if="openProjectMenuId === proj.id" class="mf-project-menu-popover" @click.stop>
            <button
              type="button"
              class="mf-proj-menu-item"
              @click="startCreateRequirement(proj.id)"
            >
              <span>➕</span>
              <span>新建话题</span>
            </button>
            <button
              type="button"
              class="mf-proj-menu-item"
              @click="handleImportTopicToProject(proj)"
            >
              <span>📥</span>
              <span>导入话题</span>
            </button>
            <button
              type="button"
              class="mf-proj-menu-item"
              @click="handleExportProject(proj)"
            >
              <span>📤</span>
              <span>导出项目 JSON</span>
            </button>
            <button
              v-if="!proj.workDir"
              type="button"
              class="mf-proj-menu-item"
              @click="handleBindProjectDir(proj)"
            >
              <span>📍</span>
              <span>绑定本机目录</span>
            </button>
            <button
              type="button"
              class="mf-proj-menu-item warn"
              @click="handleArchiveProject(proj)"
            >
              <span>{{ proj.archived ? "↩" : "📦" }}</span>
              <span>{{ proj.archived ? "取消归档" : "归档项目" }}</span>
            </button>
            <button
              type="button"
              class="mf-proj-menu-item"
              @click="
                openProjectMenuId = null;
                confirmingDeleteProjId = null;
                openInScope(scope, 'new', proj);
              "
            >
              <span>⚙️</span>
              <span>项目设置</span>
            </button>

            <div v-if="confirmingDeleteProjId === proj.id" class="mf-confirm-strip">
              <span>删除项目及话题记录？（不删本机文件）</span>
              <div class="mf-confirm-actions">
                <button
                  type="button"
                  class="mf-mini-btn"
                  @click="confirmingDeleteProjId = null"
                >
                  取消
                </button>
                <button
                  type="button"
                  class="mf-mini-btn danger"
                  @click="confirmDeleteProject(proj.id)"
                >
                  确认删除
                </button>
              </div>
            </div>
            <button
              v-else
              type="button"
              class="mf-proj-menu-item danger"
              style="grid-column: 1 / -1"
              @click="confirmingDeleteProjId = proj.id"
            >
              <span>🗑️</span>
              <span>删除工作项目</span>
            </button>
          </div>

          <div v-if="!collapsedProjects[proj.id]" class="mf-req-list">
            <div v-if="creatingReqForProject === proj.id" class="mf-inline-input-row">
              <button
                type="button"
                class="mf-item-icon-btn topic"
                title="选择新话题图标"
                @mousedown.prevent
                @click.stop="
                  iconPickerTarget =
                    iconPickerTarget?.kind === 'new-topic'
                      ? null
                      : { kind: 'new-topic', projectId: proj.id }
                "
              >
                {{ newReqIcon }}
              </button>
              <input
                v-model="newReqTitle"
                type="text"
                class="mf-inline-input"
                placeholder="输入话题标题，回车创建…"
                autofocus
                @keydown.enter.prevent="confirmCreateRequirement(proj.id)"
                @keydown.esc="creatingReqForProject = null"
              />
              <button
                type="button"
                class="mf-mini-btn"
                @mousedown.prevent="confirmCreateRequirement(proj.id)"
              >
                确定
              </button>
            </div>

            <IconPickerPopover
              v-if="
                creatingReqForProject === proj.id &&
                iconPickerTarget?.kind === 'new-topic' &&
                iconPickerTarget.projectId === proj.id
              "
              title="选择新话题图标"
              :selected="newReqIcon"
              default-category="topic"
              @select="
                (ic) => {
                  newReqIcon = ic;
                  iconPickerTarget = null;
                }
              "
              @close="iconPickerTarget = null"
            />

            <template v-for="req in reqsForProject(proj.id)" :key="req.id">
              <div
                class="mf-req-row"
                :class="{
                  active:
                    store.activeTarget?.kind === 'requirement' &&
                    store.activeTarget.requirementId === req.id,
                }"
                title="点击打开话题 · 右键菜单：新上下文 / 预设 / 项目背景 / 共享上下文 / 导出 JSON"
                @click="store.selectRequirement(req.id)"
                @contextmenu.prevent="openTopicContextMenu($event, req, Boolean(bot))"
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
                <template v-else-if="confirmingDeleteReqId === req.id">
                  <span class="mf-req-title" style="color: var(--danger-text); font-weight: 600">
                    确认删除「{{ req.title }}」？
                  </span>
                  <button
                    type="button"
                    class="mf-mini-btn"
                    style="padding: 1px 6px; font-size: 11px"
                    @click.stop="confirmingDeleteReqId = null"
                  >
                    取消
                  </button>
                  <button
                    type="button"
                    class="mf-mini-btn danger"
                    style="padding: 1px 6px; font-size: 11px"
                    @click.stop="confirmDeleteRequirement(req.id)"
                  >
                    删除
                  </button>
                </template>
                <template v-else>
                  <button
                    type="button"
                    class="mf-item-icon-btn topic"
                    title="点击更换话题图标"
                    @click.stop="toggleTopicIconPicker(req.id)"
                  >
                    {{ req.icon || "💬" }}
                  </button>
                  <span
                    class="mf-req-title"
                    title="双击重命名话题"
                    @dblclick.stop="startRenameReq(req)"
                  >
                    {{ req.title }}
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
                  <button
                    type="button"
                    class="mf-row-action mf-req-export-btn"
                    title="导出该话题 JSON"
                    @click.stop="store.exportTopicToJson(req.id)"
                  >
                    📤
                  </button>
                  <button
                    type="button"
                    class="mf-row-action mf-req-del-btn"
                    title="删除该话题"
                    @click.stop="confirmingDeleteReqId = req.id"
                  >
                    🗑
                  </button>
                </template>
              </div>

              <!-- Topic icon picker -->
              <IconPickerPopover
                v-if="iconPickerTarget?.kind === 'topic' && iconPickerTarget.id === req.id"
                title="更换话题图标"
                :selected="req.icon || '💬'"
                default-category="topic"
                @select="(ic) => selectTopicIcon(req.id, ic)"
                @close="iconPickerTarget = null"
              />
            </template>
          </div>
        </div>

        <label v-if="hasArchived" class="mf-archive-toggle">
          <input v-model="showArchivedProjects[scope]" type="checkbox" />
          <span>显示已归档项目</span>
        </label>
      </div>
      </div>
      </section>
      </div>
    </div>

    <div class="mf-sidebar-footer">
      <button
        v-if="store.syncConfig.enabled"
        type="button"
        class="mf-sync-pill"
        :class="`sync-${store.syncStatus}`"
        :title="store.syncStatusMessage || store.syncConfig.lastSyncedAt || t('sync.syncNowBtn')"
        @click="store.syncNow('manual')"
      >
        {{
          store.syncStatus === "syncing"
            ? t("sidebar.syncSyncing")
            : store.syncStatus === "warning"
              ? t("sidebar.syncWarning")
              : store.syncStatus === "error"
                ? t("sidebar.syncError")
                : t("sidebar.syncSynced")
        }}
      </button>
      <button
        type="button"
        class="mf-settings-trigger-btn"
        title="设置（主题配色 / 字体大小 / 明暗外观 / 自动更新 / 推送通知）"
        @click="emit('open-settings')"
      >
        <span>⚙️ {{ t("sidebar.settings") }}</span>
        <span
          v-if="store.appUpdateInfo?.update_available"
          class="mf-update-dot"
          :title="`发现新版本 v${store.appUpdateInfo.latest_version}`"
        />
      </button>
      <span class="mf-sidebar-ver">v{{ store.appVersion }}</span>
    </div>

    <!-- Topic & Group Right-Click Context Menu -->
    <Teleport to="body">
      <div
        v-if="contextMenu"
        ref="contextMenuRef"
        class="mf-context-menu"
        :style="{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }"
        @click.stop
      >
        <template v-if="contextMenu.kind === 'topic'">
          <div class="mf-context-menu-head">
            {{ contextMenu.req.icon || "💬" }} {{ contextMenu.req.title }}
          </div>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.insertContextDivider(contextMenu.req.chatId);
              closeContextMenu();
            "
          >
            <span>🧹 新上下文</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.selectRequirement(contextMenu.req.id).then(() => store.requestOpenTopicModelPicker());
              closeContextMenu();
            "
          >
            <span>🧠 话题模型</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              emit('open-preset-modal', {
                scope: 'topic',
                chatId: contextMenu.req.chatId,
                title: contextMenu.req.title,
              });
              closeContextMenu();
            "
          >
            <span>🎭 预设</span>
            <span class="mf-context-menu-state">
              {{ store.chatSystemPrompts[contextMenu.req.chatId]?.trim() ? "已设" : "默认" }}
            </span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.toggleChatProjectBackground(contextMenu.req.chatId);
              closeContextMenu();
            "
          >
            <span>📎 项目背景</span>
            <span class="mf-context-menu-state">
              {{ store.isChatProjectBackgroundEnabled(contextMenu.req.chatId) ? "开" : "关" }}
            </span>
          </button>
          <button
            v-if="!contextMenu.isPrivate"
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.toggleChatGroupContext(contextMenu.req.chatId);
              closeContextMenu();
            "
          >
            <span>🔗 共享群上下文</span>
            <span class="mf-context-menu-state">
              {{ store.isGroupContextShared(contextMenu.req.chatId) ? "开" : "关" }}
            </span>
          </button>
          <button
            v-if="!contextMenu.isPrivate && store.isGroupContextShared(contextMenu.req.chatId)"
            type="button"
            class="mf-context-menu-item"
            title="点击循环切换：智能跟进 / 完整原文 / 仅最近一轮"
            @click="
              void store.setPeerReplyPolicy(
                contextMenu.req.chatId,
                nextPeerPolicy(store.getEffectivePeerReplyPolicy(contextMenu.req.chatId)),
              );
              closeContextMenu();
            "
          >
            <span>🧭 他方历史策略</span>
            <span class="mf-context-menu-state">
              {{ peerPolicyShortLabel(store.getEffectivePeerReplyPolicy(contextMenu.req.chatId)) }}
            </span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="void openTopicMeetingReport(contextMenu.req.id, contextMenu.req.chatId)"
          >
            <span>{{ t("sidebar.menu.topicReport") }}</span>
          </button>
          <div class="mf-context-menu-sep" />
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.exportTopicToMarkdown(contextMenu.req.id);
              closeContextMenu();
            "
          >
            <span>{{ t("sidebar.menu.topicExportMd") }}</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.exportTopicToJson(contextMenu.req.id);
              closeContextMenu();
            "
          >
            <span>📤 导出话题 JSON</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.importTopicFromJson(contextMenu.req.projectId);
              closeContextMenu();
            "
          >
            <span>📥 导入话题到此项目</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.exportProjectToJson(contextMenu.req.projectId);
              closeContextMenu();
            "
          >
            <span>📦 导出所属项目 JSON</span>
          </button>
          <button
            v-if="!contextMenu.isPrivate"
            type="button"
            class="mf-context-menu-item"
            @click="
              emit('open-group-modal');
              closeContextMenu();
            "
          >
            <span>👥 群内 Bot</span>
            <span class="mf-context-menu-state">{{ store.groupBots.length }}</span>
          </button>
        </template>

        <template v-else>
          <div class="mf-context-menu-head">👥 {{ store.group.name }}</div>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              emit('open-preset-modal', { scope: 'group', title: store.group.name });
              closeContextMenu();
            "
          >
            <span>🎭 预设</span>
            <span class="mf-context-menu-state">
              {{ store.chatSystemPrompts[store.group.id]?.trim() ? "已设" : "默认" }}
            </span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.toggleGroupProjectBackground();
              closeContextMenu();
            "
          >
            <span>📎 项目背景</span>
            <span class="mf-context-menu-state">
              {{ store.includeProjectBgByChat[store.group.id] ? "开" : "关" }}
            </span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.toggleGroupShareContext();
              closeContextMenu();
            "
          >
            <span>🔗 共享群上下文</span>
            <span class="mf-context-menu-state">
              {{ store.shareGroupContextByChat[store.group.id] !== false ? "开" : "关" }}
            </span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            title="点击循环切换默认他方历史策略：智能跟进 / 完整原文 / 仅最近一轮"
            @click="
              void store.setPeerReplyPolicy(
                'global',
                nextPeerPolicy(store.peerReplyContextPolicy),
              );
              closeContextMenu();
            "
          >
            <span>🧭 他方历史策略</span>
            <span class="mf-context-menu-state">
              {{ peerPolicyShortLabel(store.peerReplyContextPolicy) }}
            </span>
          </button>
          <div class="mf-context-menu-sep" />
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              emit('open-import-projects', 'bundle');
              closeContextMenu();
            "
          >
            <span>📦 导入项目包 (.json)</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              emit('open-import-projects', 'scan');
              closeContextMenu();
            "
          >
            <span>🔍 扫描本机 AI 项目</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              void store.exportGroupProjectsToJson();
              closeContextMenu();
            "
          >
            <span>📤 导出项目 JSON</span>
          </button>
          <button
            type="button"
            class="mf-context-menu-item"
            @click="
              emit('open-group-modal');
              closeContextMenu();
            "
          >
            <span>👥 群内 Bot</span>
            <span class="mf-context-menu-state">{{ store.groupBots.length }}</span>
          </button>
        </template>
      </div>
    </Teleport>
  </aside>
</template>
