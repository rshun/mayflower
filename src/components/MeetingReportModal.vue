<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "@/i18n";
import { useWorkbenchStore } from "@/stores/workbench";
import { findActiveContextAnchor } from "@/services/contextPipeline";
import { displayBotModeLabel } from "@/services/apiChat";

const store = useWorkbenchStore();
const { t } = useI18n();

const writerBotId = ref("");
const mode = ref<"meeting_report" | "compact">("meeting_report");
const useAsAnchor = ref(true);
const keepRecentCount = ref<number>(0);
const bgDraft = ref("");

const reportModal = computed(() => store.meetingReportModalState);
const bgModal = computed(() => store.bgAppendModalState);

const availableWriterBots = computed(() => {
  const pool = store.chatBots.filter((b) => Boolean(b.api));
  if (pool.length > 0) return pool;
  return store.bots.filter((b) => Boolean(b.api));
});

const targetMessageCount = computed(() => {
  const st = reportModal.value;
  if (!st) return 0;
  const list = (store.messagesByChat[st.chatId] || []).filter((m) => !m.deletedAt);
  if (st.messageIds && st.messageIds.length > 0) {
    const idSet = new Set(st.messageIds);
    return list.filter(
      (m) => m.kind !== "context_divider" && !m.excludeFromContext && idSet.has(m.id),
    ).length;
  }
  const { anchorIndex } = findActiveContextAnchor(list);
  return list
    .slice(anchorIndex + 1)
    .filter((m) => m.kind !== "context_divider" && !m.excludeFromContext && m.text.trim()).length;
});

watch(reportModal, (st) => {
  if (!st?.open) return;
  const pool = availableWriterBots.value;
  if (!writerBotId.value || !pool.some((b) => b.id === writerBotId.value)) {
    const online = pool.find((b) => store.botRuntime[b.id]?.status === "online") || pool[0];
    writerBotId.value = online?.id || "";
  }
  mode.value = "meeting_report";
  useAsAnchor.value = true;
  keepRecentCount.value = 0;
});

watch(bgModal, (val) => {
  if (val) {
    bgDraft.value = val.content;
  }
});

async function handleGenerate(): Promise<void> {
  const st = reportModal.value;
  if (!st || !writerBotId.value || store.generatingMeetingReport) return;
  await store.generateMeetingReport({
    chatId: st.chatId,
    writerBotId: writerBotId.value,
    mode: mode.value,
    useAsAnchor: useAsAnchor.value,
    keepRecentCount: keepRecentCount.value,
    messageIds: st.messageIds,
  });
}

async function handleConfirmBgAppend(): Promise<void> {
  await store.confirmAppendToProjectBg(bgDraft.value);
}

function handleKeydown(ev: KeyboardEvent): void {
  if (ev.key !== "Escape") return;
  if (bgModal.value) {
    store.closeAppendToProjectBg();
  } else if (reportModal.value?.open && !store.generatingMeetingReport) {
    store.closeMeetingReportModal();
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
  <!-- 1. Meeting Report / Compact Configuration Modal -->
  <div
    v-if="reportModal?.open"
    class="mf-modal-backdrop"
    @click.self="!store.generatingMeetingReport && store.closeMeetingReportModal()"
  >
    <div class="mf-modal">
      <div class="mf-modal-header">
        <div>
          <h3>{{ t("report.title") }}</h3>
          <div class="mf-ops-subtitle">
            汇总范围：{{
              reportModal.messageIds?.length
                ? `所选 ${targetMessageCount} 条消息`
                : `当前阶段有效对话（${targetMessageCount} 条，自动跳过已排除消息）`
            }}
          </div>
        </div>
        <button
          type="button"
          class="mf-icon-btn"
          :disabled="store.generatingMeetingReport"
          @click="store.closeMeetingReportModal()"
        >
          ✕
        </button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label for="report-writer-bot">选择执笔 AI（仅直连 / API Bot）</label>
          <select
            id="report-writer-bot"
            v-model="writerBotId"
            class="mf-input"
            :disabled="availableWriterBots.length === 0 || store.generatingMeetingReport"
          >
            <option v-if="availableWriterBots.length === 0" value="">暂无可用直连 / API Bot</option>
            <option v-for="b in availableWriterBots" :key="b.id" :value="b.id">
              {{ b.avatar || "🤖" }} {{ b.name }} ({{ b.api ? displayBotModeLabel(b.api) : "" }} ·
              {{ store.botRuntime[b.id]?.status === "online" ? "在线" : "未就绪" }})
            </option>
          </select>
        </div>

        <div class="mf-field">
          <label>输出格式模板</label>
          <div class="mf-ext-toggles">
            <label class="mf-checkbox-line">
              <input v-model="mode" type="radio" value="meeting_report" />
              <span>
                <strong>📋 会议报告（6 段精简，推荐）</strong> — 议题、TL;DR、各 AI 精华贡献、共识与分歧、风险、行动清单（可导出与沉淀项目背景）
              </span>
            </label>
            <label class="mf-checkbox-line">
              <input v-model="mode" type="radio" value="compact" />
              <span>
                <strong>🗜 极简压缩（4 段技术摘要）</strong> — 目标约束、已确认决策、涉及文件符号、待办问题（极致省 Token）
              </span>
            </label>
          </div>
        </div>

        <div class="mf-field">
          <label class="mf-checkbox-line">
            <input v-model="useAsAnchor" type="checkbox" />
            <span>
              <strong>⚓ 设为新上下文锚点</strong>（勾选后，后续对话仅发送此报告正文与之后的新增轮次；也可在生成后随时一键开关）
            </span>
          </label>
        </div>

        <div v-if="useAsAnchor && !reportModal.messageIds?.length" class="mf-field">
          <label for="report-keep-recent">锚点后额外保留最近原文条数</label>
          <select id="report-keep-recent" v-model.number="keepRecentCount" class="mf-input">
            <option :value="0">0 条（仅保留报告正文作为全新起点，推荐）</option>
            <option :value="1">保留最近 1 条原文在锚点之后</option>
            <option :value="2">保留最近 2 条原文在锚点之后</option>
          </select>
        </div>

        <div class="mf-ops-hint-box">
          若包含其他 AI 的讨论内容且目标模型为外部 / 直连模型，点击生成时会触发「外发二次确认」护栏；生成后可直接编辑、导出 <code>.md</code> 或一键切换锚点状态。
        </div>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button
          type="button"
          class="mf-btn"
          :disabled="store.generatingMeetingReport"
          @click="store.closeMeetingReportModal()"
        >
          取消
        </button>
        <button
          type="button"
          class="mf-btn primary"
          :disabled="
            store.generatingMeetingReport || !writerBotId || targetMessageCount === 0
          "
          @click="handleGenerate"
        >
          {{ store.generatingMeetingReport ? "⏳ 正在提炼报告…" : "✨ 立即生成" }}
        </button>
      </div>
    </div>
  </div>

  <!-- 2. Editable Preview Modal for Appending Report to Project Background -->
  <div
    v-if="bgModal"
    class="mf-modal-backdrop"
    @click.self="store.closeAppendToProjectBg()"
  >
    <div class="mf-modal mf-modal-wide">
      <div class="mf-modal-header">
        <div>
          <h3>📌 沉淀到项目背景 · {{ bgModal.projectName }}</h3>
          <div class="mf-ops-subtitle">
            请审阅或精简内容，确认后将追加到当前项目背景说明末尾（不会覆盖已有背景）
          </div>
        </div>
        <button type="button" class="mf-icon-btn" @click="store.closeAppendToProjectBg()">✕</button>
      </div>

      <div class="mf-modal-body">
        <textarea
          v-model="bgDraft"
          rows="14"
          class="mf-textarea-field"
          placeholder="编辑需要沉淀进项目背景的结论…"
        />
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="store.closeAppendToProjectBg()">取消</button>
        <button
          type="button"
          class="mf-btn primary"
          :disabled="!bgDraft.trim()"
          @click="handleConfirmBgAppend"
        >
          确认追加到项目背景
        </button>
      </div>
    </div>
  </div>
</template>
