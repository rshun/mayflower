<script setup lang="ts">
import { computed, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { BotConfig } from "@/types/workbench";
import {
  displayBotModeLabel,
  displayBotModelLabel,
  effectiveAuthMode,
  isDirect,
} from "@/services/apiChat";

const store = useWorkbenchStore();
const pending = computed(() => store.pendingExternalSend);
const rememberBots = ref(true);

watch(pending, (val) => {
  if (val) {
    rememberBots.value = true;
  }
});

function destinationSummary(bot: BotConfig): string {
  const api = bot.api;
  if (!api) return "";
  if (isDirect(api.provider)) {
    return `本机 CLI 直连（只读/Plan 边界，可复用全局 Skill/MCP）· 模型：${displayBotModelLabel(api)}`;
  }
  const host =
    api.provider === "deepseek"
      ? "https://api.deepseek.com"
      : api.baseUrl?.trim() ||
        (effectiveAuthMode(api) === "env" && api.keyEnv
          ? `环境变量 ${api.keyEnv.replace(/_API_KEY$/, "")}_BASE_URL`
          : "自定义兼容接口");
  return `HTTPS API 直连（${host}）· 模型：${displayBotModelLabel(api)}`;
}

async function handleConfirm(): Promise<void> {
  await store.confirmPendingExternalSend(rememberBots.value);
}
</script>

<template>
  <div
    v-if="pending"
    class="mf-modal-backdrop"
    @click.self="store.cancelPendingExternalSend()"
  >
    <div class="mf-modal">
      <div class="mf-modal-header">
        <h3>
          {{
            pending.crossBotQuote && pending.firstTimeBots.length === 0
              ? "⚠ 群聊跨 Bot 引用外发提醒"
              : "🔒 外发与计费确认"
          }}
        </h3>
        <button type="button" class="mf-icon-btn" @click="store.cancelPendingExternalSend()">
          ✕
        </button>
      </div>

      <div class="mf-modal-body">
        <div v-if="pending.customAction" class="mf-danger-confirm-box">
          <strong>{{ pending.customAction.title }}：</strong>
          <div style="margin-top: 4px">{{ pending.customAction.summaryText }}</div>
        </div>

        <div v-if="pending.crossBotQuote" class="mf-danger-confirm-box">
          <strong>跨 Bot 引用提醒：</strong>你正在群聊中引用「{{
            pending.crossBotQuote.senderName
          }}」的回复并发送给其他外部/直连模型。请确认引用内容不含敏感凭据或私有信息：
          <div class="mf-quote-preview">{{ pending.crossBotQuote.excerpt }}</div>
        </div>

        <div class="mf-field">
          <label>
            {{
              pending.bots.length > 1 && pending.dispatchMode === "sequential"
                ? "本次将按以下顺序依次接收消息的外部 / 直连 Bot"
                : "本次将接收消息的外部 / 直连 Bot"
            }}
          </label>
          <div class="mf-ext-bot-list">
            <div v-for="(bot, idx) in pending.bots" :key="bot.id" class="mf-ext-bot-item">
              <div class="mf-ext-bot-head">
                <span
                  v-if="pending.bots.length > 1 && pending.dispatchMode === 'sequential'"
                  class="mf-target-order"
                >
                  {{ idx + 1 }}
                </span>
                <BotAvatar :bot-id="bot.id" />
                <strong>{{ bot.name }}</strong>
                <span class="mf-pill-subtle">{{ bot.api ? displayBotModeLabel(bot.api) : "" }}</span>
              </div>
              <div class="mf-muted">{{ destinationSummary(bot) }}</div>
            </div>
          </div>
        </div>

        <div class="mf-ops-hint-box">
          Mayflower 仅由本机直接发送本次文字、显式引用、你附带的文件/项目文档以及本话题近期对话（群聊开启「共享群上下文」时包含同话题其他 Bot 的回复；顺序模式下后续 Bot 将按该开关决定是否参考前序 Bot 回复，点击「中断」会立即取消尚未开始的队列；不经过第三方中转服务器，也不会擅自读取未引用文件）。
          外部模型调用可能产生费用或被服务商留存日志；中断本地等待不保证远端立即停费。
        </div>

        <label v-if="pending.firstTimeBots.length > 0" class="mf-checkbox-line">
          <input v-model="rememberBots" type="checkbox" />
          <span>记住以上首次确认的 Bot，后续普通发送不再弹窗（群聊跨 Bot 引用仍会提醒）</span>
        </label>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="store.cancelPendingExternalSend()">
          取消
        </button>
        <button type="button" class="mf-btn primary" @click="handleConfirm">
          确认发送
        </button>
      </div>
    </div>
  </div>
</template>
