<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ApiProfile, BotConfig } from "@/types/workbench";
import { apiProfileError, directEngines, isDirect } from "@/services/apiChat";
import { checkApiProfile } from "@/utils/nativeBridge";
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
const mode = ref<"local" | ApiProfile["provider"]>("local");
const direct = computed(() => isDirect(mode.value));
const keyEnv = ref("");
const model = ref("");
const handle = ref("");
const profile = computed<ApiProfile | undefined>(() => mode.value === "local" ? undefined : {
  provider: mode.value,
  keyEnv: keyEnv.value.trim(),
  model: model.value.trim(),
  handle: handle.value.trim().toLowerCase(),
});

function applyPreset(): void {
  testResult.value = null;
  if (isDirect(mode.value)) {
    name.value = directEngines[mode.value];
    avatar.value = "🤖";
    model.value = "CLI 默认模型";
    keyEnv.value = "";
    handle.value = mode.value + "-cli";
    return;
  }
  const deepseek = mode.value === "deepseek";
  name.value = deepseek ? "DeepSeek" : "";
  avatar.value = deepseek ? "🐋" : "🤖";
  model.value = deepseek ? "deepseek-flash" : "";
  keyEnv.value = deepseek ? "DEEPSEEK_API_KEY" : "MY_AI_API_KEY";
  handle.value = deepseek ? "deepseek" : "";
}

function validateApi(api: ApiProfile): string {
  const error = apiProfileError(api);
  if (error) return error;
  const duplicate = store.bots.some((b) => b.id !== props.editingBot?.id &&
    (b.api?.handle || store.botRuntime[b.id]?.botHandle || b.name).toLowerCase() === api.handle);
  return duplicate ? "点名标识已被其他 Bot 使用" : "";
}

watch(
  () => [props.open, props.editingBot],
  () => {
    testResult.value = null;
    const api = props.editingBot?.api;
    mode.value = api?.provider ?? "local";
    keyEnv.value = api?.keyEnv ?? "";
    model.value = api?.model ?? "";
    handle.value = api?.handle ?? "";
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
    if (profile.value) {
      const error = validateApi(profile.value);
      if (error) throw new Error(error);
      await checkApiProfile(profile.value);
      testResult.value = direct.value ? "已找到本机 CLI。首次发送时验证登录和模型权限。" : "环境变量和地址格式有效。未联网，首次发送时验证密钥和模型。";
      return;
    }
    const { meta, latencyMs } = await probeBotMeta({
      host: "127.0.0.1",
      port: Number(port.value),
      token: token.value.trim(),
    });
    testResult.value = `✅ 连接成功：${meta.display_name} (${meta.engine} ${meta.version})，延迟 ${latencyMs}ms`;
  } catch (err) {
    testResult.value = err instanceof Error ? err.message : String(err);
  } finally {
    testing.value = false;
  }
}

async function handleSubmit(): Promise<void> {
  if (!name.value.trim() || (!profile.value && !token.value.trim())) {
    testResult.value = profile.value ? "请填写 Bot 名称" : "请填写 Bot 名称与认证 Token。";
    return;
  }
  if (profile.value) {
    testResult.value = validateApi(profile.value);
    if (testResult.value) return;
  }
  await store.saveBot({
    id: props.editingBot?.id,
    name: name.value.trim(),
    avatar: avatar.value.trim() || "🤖",
    color: color.value || "#4f8cff",
    host: "127.0.0.1",
    port: profile.value ? 0 : Number(port.value),
    token: profile.value ? "" : token.value.trim(),
    api: profile.value,
    engine: direct.value ? mode.value : props.editingBot?.engine,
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
        <h3>{{ editingBot ? "编辑 Bot" : "添加 Bot" }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label for="bot-provider">接入方式</label>
          <select id="bot-provider" v-model="mode" class="mf-input" :disabled="!!editingBot" @change="applyPreset">
            <option value="local">本地 agent-bot</option>
            <option v-for="(label, id) in directEngines" :key="id" :value="id">本地直连 · {{ label }}</option>
            <option value="compatible">API · 自定义 OpenAI 兼容接口</option>
            <option value="deepseek">API · DeepSeek 官方预设</option>
          </select>
        </div>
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
          <div v-if="profile" class="mf-field">
            <label>群聊点名标识（不含 @）</label>
            <input v-model="handle" class="mf-input" placeholder="例如 analyst" />
          </div>
          <div v-else class="mf-field">
            <label>本机端口 (127.0.0.1)</label>
            <input v-model.number="port" type="number" min="1024" max="65535" class="mf-input" />
          </div>
        </div>

        <div v-if="direct" class="mf-ops-hint-box">
          请先在本机官方 CLI 登录并设置默认模型。私聊直接发送，群聊仅在 @点名时发送。
          CLI 使用独立工作目录，接收文字、引用及本话题近期对话，可能联网、保存记录或产生费用。工具权限也受本机 CLI 设置影响。
          请仅使用本人获授权的账号、模型和扩展，遵守对应服务商条款。
        </div>
        <template v-else-if="profile">
          <div class="mf-field">
            <label>模型 ID</label>
            <input v-model="model" class="mf-input" placeholder="填写服务商提供的模型 ID" />
          </div>
          <div class="mf-field">
            <label>密钥环境变量名（不要输入密钥）</label>
            <input v-model="keyEnv" class="mf-input" :disabled="mode === 'deepseek' || !!editingBot"
              autocomplete="off" placeholder="MY_AI_API_KEY" />
          </div>
          <div class="mf-ops-hint-box">
            <template v-if="mode === 'compatible'">
              用本机环境变量 <code>{{ keyEnv.trim().replace(/_API_KEY$/, "") }}_BASE_URL</code>
              指定接口根地址，例如 https://api.example.com/v1。自动补全 /chat/completions。
            </template>
            <template v-else>使用 https://api.deepseek.com 官方接口。</template>
            设置环境变量后重新启动 Mayflower。私聊直接发送，群聊仅在 @点名时发送。
            服务商会收到文字、引用和本话题中与该 Bot 的近期对话，可能产生费用。不会发送附件或自动读取项目文件。
          </div>
        </template>
        <div v-else class="mf-field">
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
          <span>{{ profile ? "启用 Bot" : "启用自动连接" }}</span>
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
          v-if="editingBot && !profile"
          type="button"
          class="mf-btn"
          @click="emit('open-ops', editingBot.id)"
        >
          🛠 运维 / 日志 / 更新
        </button>
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" :disabled="testing" @click="testConnection">
          {{ testing ? "检查中…" : profile ? "检查环境" : "测试连接" }}
        </button>
        <button type="button" class="mf-btn primary" @click="handleSubmit">保存</button>
      </div>
    </div>
  </div>
</template>
