<script setup lang="ts">
import { ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { BotConfig } from "@/types/workbench";
import { probeBotMeta } from "@/services/botClient";

const props = defineProps<{ open: boolean; editingBot?: BotConfig | null }>();
const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-ops", botId: string): void;
}>();

const store = useWorkbenchStore();

const name = ref("");
const avatar = ref("🤖");
const color = ref("#4f8cff");
const port = ref(18791);
const token = ref("");
const enabled = ref(true);
const testResult = ref<string | null>(null);
const testing = ref(false);

watch(
  () => [props.open, props.editingBot],
  () => {
    testResult.value = null;
    if (props.editingBot) {
      name.value = props.editingBot.name;
      avatar.value = props.editingBot.avatar;
      color.value = props.editingBot.color;
      port.value = props.editingBot.port;
      token.value = props.editingBot.token;
      enabled.value = props.editingBot.enabled;
    } else {
      name.value = "";
      avatar.value = "🤖";
      color.value = "#4f8cff";
      port.value = 18791 + store.bots.length;
      token.value = "";
      enabled.value = true;
    }
  },
  { immediate: true },
);

async function testConnection(): Promise<void> {
  testing.value = true;
  testResult.value = null;
  try {
    const { meta, latencyMs } = await probeBotMeta({
      host: "127.0.0.1",
      port: Number(port.value),
      token: token.value.trim(),
    });
    testResult.value = `✅ 连接成功：${meta.display_name} (${meta.engine} ${meta.version})，延迟 ${latencyMs}ms`;
  } catch (err) {
    testResult.value = `❌ 连接失败：${err instanceof Error ? err.message : "请检查端口与 Token"}`;
  } finally {
    testing.value = false;
  }
}

async function handleSubmit(): Promise<void> {
  if (!name.value.trim() || !token.value.trim()) {
    testResult.value = "请填写 Bot 名称与认证 Token。";
    return;
  }
  await store.saveBot({
    id: props.editingBot?.id,
    name: name.value.trim(),
    avatar: avatar.value.trim() || "🤖",
    color: color.value || "#4f8cff",
    host: "127.0.0.1",
    port: Number(port.value),
    token: token.value.trim(),
    enabled: enabled.value,
  });
  emit("close");
}

async function handleDelete(): Promise<void> {
  if (!props.editingBot) return;
  await store.deleteBot(props.editingBot.id);
  emit("close");
}
</script>

<template>
  <div v-if="open" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal">
      <div class="mf-modal-header">
        <h3>{{ editingBot ? "编辑本地 Bot 实例" : "添加本地 Bot 实例" }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label>Bot 名称</label>
          <input v-model="name" type="text" class="mf-input" placeholder="例如 Codex / Antigravity" />
        </div>

        <div class="mf-field-grid">
          <div class="mf-field">
            <label>头像 Emoji</label>
            <input v-model="avatar" type="text" class="mf-input" maxlength="4" />
          </div>
          <div class="mf-field">
            <label>主题色</label>
            <input v-model="color" type="color" class="mf-input-color" />
          </div>
          <div class="mf-field">
            <label>本机端口 (127.0.0.1)</label>
            <input v-model.number="port" type="number" min="1024" max="65535" class="mf-input" />
          </div>
        </div>

        <div class="mf-field">
          <label>桌面通道认证 Token (DESKTOP_TOKEN)</label>
          <input
            v-model="token"
            type="password"
            class="mf-input"
            placeholder="填入该 agent-bot 实例配置的 DESKTOP_TOKEN"
          />
        </div>

        <label class="mf-checkbox-line">
          <input v-model="enabled" type="checkbox" />
          <span>启用自动连接</span>
        </label>

        <div v-if="editingBot?.exePath" class="mf-ops-hint-box">
          已绑定本地托管实例：<code>{{ editingBot.exePath }}</code>
        </div>

        <div v-if="testResult" class="mf-test-result">{{ testResult }}</div>
      </div>

      <div class="mf-modal-footer">
        <button v-if="editingBot" type="button" class="mf-btn danger" @click="handleDelete">
          删除
        </button>
        <button
          v-if="editingBot"
          type="button"
          class="mf-btn"
          @click="emit('open-ops', editingBot.id)"
        >
          🛠 运维 / 日志 / 更新
        </button>
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" :disabled="testing" @click="testConnection">
          {{ testing ? "测试中…" : "测试连接" }}
        </button>
        <button type="button" class="mf-btn primary" @click="handleSubmit">保存</button>
      </div>
    </div>
  </div>
</template>
