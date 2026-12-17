<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { BotConfig, ProjectItem } from "@/types/workbench";
import Sidebar from "@/components/Sidebar.vue";
import ChatHeader from "@/components/ChatHeader.vue";
import MessageList from "@/components/MessageList.vue";
import Composer from "@/components/Composer.vue";
import SearchDrawer from "@/components/SearchDrawer.vue";
import BotModal from "@/components/BotModal.vue";
import BotOpsModal from "@/components/BotOpsModal.vue";
import GroupSettingsModal from "@/components/GroupSettingsModal.vue";
import ProjectModal from "@/components/ProjectModal.vue";
import ImportProjectsModal from "@/components/ImportProjectsModal.vue";
import LightboxModal from "@/components/LightboxModal.vue";
import AppUpdateModal from "@/components/AppUpdateModal.vue";
import ExternalSendConfirmModal from "@/components/ExternalSendConfirmModal.vue";
import QuickSwitchModal from "@/components/QuickSwitchModal.vue";
import SettingsModal from "@/components/SettingsModal.vue";
import PromptPresetModal, { type PresetModalTarget } from "@/components/PromptPresetModal.vue";
import AppContextMenu from "@/components/AppContextMenu.vue";
import MeetingReportModal from "@/components/MeetingReportModal.vue";
import JudgeModal from "@/components/JudgeModal.vue";

const store = useWorkbenchStore();

const searchOpen = ref(false);
const botModalOpen = ref(false);
const editingBot = ref<BotConfig | null>(null);
const opsBotId = ref<string | null>(null);
const groupModalOpen = ref(false);
const projectModalOpen = ref(false);
const editingProject = ref<ProjectItem | null>(null);
const importModalOpen = ref(false);
const importModalTab = ref<"scan" | "bundle">("scan");
const quickSwitchOpen = ref(false);

function openImportProjects(tab?: "scan" | "bundle"): void {
  importModalTab.value = tab || "scan";
  importModalOpen.value = true;
}
const settingsModalOpen = ref(false);
const presetModalTarget = ref<PresetModalTarget | null>(null);

function openBotModal(bot?: BotConfig): void {
  editingBot.value = bot || null;
  botModalOpen.value = true;
}

function openBotOps(botId: string): void {
  botModalOpen.value = false;
  opsBotId.value = botId;
}

function openProjectModal(project?: ProjectItem): void {
  editingProject.value = project || null;
  projectModalOpen.value = true;
}

function handleGlobalKeydown(ev: KeyboardEvent): void {
  if (!(ev.ctrlKey || ev.metaKey)) return;
  const key = ev.key.toLowerCase();
  if (key === "k") {
    ev.preventDefault();
    quickSwitchOpen.value = !quickSwitchOpen.value;
    return;
  }
  if (key === "=" || key === "+" || ev.code === "NumpadAdd") {
    ev.preventDefault();
    void store.adjustUiZoom(0.05);
    return;
  }
  if (key === "-" || ev.code === "NumpadSubtract") {
    ev.preventDefault();
    void store.adjustUiZoom(-0.05);
    return;
  }
  if (key === "0" || ev.code === "Numpad0") {
    ev.preventDefault();
    void store.resetUiZoomAuto();
  }
}

onMounted(() => {
  void store.bootstrap();
  document.addEventListener("keydown", handleGlobalKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener("keydown", handleGlobalKeydown);
});
</script>

<template>
  <div class="mf-shell">
    <Sidebar
      @open-bot-modal="openBotModal"
      @open-bot-ops="openBotOps"
      @open-group-modal="groupModalOpen = true"
      @open-project-modal="openProjectModal"
      @open-import-projects="openImportProjects"
      @open-settings="settingsModalOpen = true"
      @open-preset-modal="(t) => (presetModalTarget = t)"
    />

    <main class="mf-main">
      <ChatHeader
        @toggle-search="searchOpen = !searchOpen"
        @open-project-modal="openProjectModal"
        @open-quick-switch="quickSwitchOpen = true"
      />

      <div class="mf-workspace-body">
        <div class="mf-chat-column">
          <MessageList
            @open-bot-modal="openBotModal()"
            @open-project-modal="openProjectModal()"
            @open-import-projects="openImportProjects()"
          />
          <Composer />
        </div>
        <SearchDrawer :open="searchOpen" @close="searchOpen = false" />
      </div>
    </main>

    <BotModal
      :open="botModalOpen"
      :editing-bot="editingBot"
      @close="botModalOpen = false"
      @open-ops="openBotOps"
    />
    <BotOpsModal
      :open="Boolean(opsBotId)"
      :bot-id="opsBotId"
      @close="opsBotId = null"
      @open-edit="
        (b) => {
          opsBotId = null;
          openBotModal(b);
        }
      "
    />
    <GroupSettingsModal :open="groupModalOpen" @close="groupModalOpen = false" />
    <ProjectModal
      :open="projectModalOpen"
      :editing-project="editingProject"
      @close="projectModalOpen = false"
    />
    <ImportProjectsModal
      :open="importModalOpen"
      :initial-tab="importModalTab"
      @close="importModalOpen = false"
    />
    <LightboxModal />
    <AppUpdateModal />
    <ExternalSendConfirmModal />
    <QuickSwitchModal :open="quickSwitchOpen" @close="quickSwitchOpen = false" />
    <SettingsModal :open="settingsModalOpen" @close="settingsModalOpen = false" />
    <PromptPresetModal
      :open="Boolean(presetModalTarget)"
      :target="presetModalTarget"
      @close="presetModalTarget = null"
    />
    <MeetingReportModal />
    <JudgeModal />

    <div v-if="store.toastMessage" class="mf-toast">{{ store.toastMessage }}</div>
    <AppContextMenu />
  </div>
</template>
