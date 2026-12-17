<script setup lang="ts">
import { computed, ref, watch } from "vue";
import IconPickerPopover from "@/components/IconPickerPopover.vue";
import { useI18n } from "@/i18n";
import { useWorkbenchStore } from "@/stores/workbench";
import type { ApiProfile, BotConfig, LocalModelServiceInfo } from "@/types/workbench";
import {
  apiProfileError,
  directEngines,
  effectiveAuthMode,
  isDirect,
  isDirectModelDefault,
  isLocalModelProvider,
} from "@/services/apiChat";
import {
  checkApiProfile,
  deleteApiSecret,
  hasApiSecret,
  listApiModels,
  probeLocalModelServicesNative,
  saveApiSecret,
} from "@/utils/nativeBridge";
import { probeBotMeta } from "@/services/botClient";
import { createId } from "@/utils/id";

const props = defineProps<{ open: boolean; editingBot?: BotConfig | null }>();
const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-ops", botId: string): void;
}>();

const store = useWorkbenchStore();
const { t } = useI18n();

const name = ref("");
const avatar = ref("🤖");
const color = ref("#4f8cff");
const port = ref(18791);
const token = ref("");
const enabled = ref(true);
const testResult = ref<string | null>(null);
const testing = ref(false);
const fetchingModels = ref(false);
const avatarPickerOpen = ref(false);

const mode = ref<"local" | ApiProfile["provider"]>("local");
const direct = computed(() => isDirect(mode.value));
const isLocalModel = computed(() => isLocalModelProvider(mode.value));
const authMode = ref<"stored" | "env" | "none">("stored");
const thinkingBudget = ref<number | "">("");
const probingLocal = ref(false);
const localProbeServices = ref<LocalModelServiceInfo[]>([]);
const secretId = ref("");
const secretInput = ref("");
const hasSavedSecret = ref(false);
const tempSecretWritten = ref(false);
const baseUrl = ref("");
const initialBaseUrl = ref("");
const urlChangeConfirmed = ref(false);
const keyEnv = ref("");
const model = ref("");
const handle = ref("");
const candidateModels = ref<string[]>([]);
const systemPrompt = ref("");
const directMode = ref<"plan" | "build">("plan");
const initialDirectMode = ref<"plan" | "build">("plan");
const buildModeConfirmed = ref(false);

const baseUrlChangedWithSavedSecret = computed(
  () =>
    !!props.editingBot &&
    (mode.value === "compatible" || mode.value === "anthropic") &&
    authMode.value === "stored" &&
    hasSavedSecret.value &&
    baseUrl.value.trim() !== initialBaseUrl.value,
);

const profile = computed<ApiProfile | undefined>(() => {
  if (mode.value === "local") return undefined;
  if (isDirect(mode.value)) {
    return {
      provider: mode.value,
      keyEnv: "",
      model: isDirectModelDefault(model.value) ? "" : model.value.trim(),
      handle: handle.value.trim().toLowerCase(),
      cachedModels: candidateModels.value.length > 0 ? [...candidateModels.value] : undefined,
      systemPrompt: systemPrompt.value.trim() || undefined,
      directMode: mode.value === "opencode" ? directMode.value : undefined,
    };
  }
  const cleanBudget =
    mode.value === "anthropic" && typeof thinkingBudget.value === "number" && thinkingBudget.value >= 1024
      ? Math.round(thinkingBudget.value)
      : undefined;
  const resolvedBaseUrl =
    (mode.value === "compatible" ||
      mode.value === "anthropic" ||
      mode.value === "ollama" ||
      mode.value === "lmstudio") &&
    baseUrl.value.trim()
      ? baseUrl.value.trim()
      : undefined;
  return {
    provider: mode.value,
    authMode: authMode.value,
    secretId: authMode.value === "stored" ? secretId.value : undefined,
    keyEnv: authMode.value === "env" ? keyEnv.value.trim() : "",
    baseUrl: resolvedBaseUrl,
    model: model.value.trim(),
    handle: handle.value.trim().toLowerCase(),
    cachedModels: candidateModels.value.length > 0 ? [...candidateModels.value] : undefined,
    systemPrompt: systemPrompt.value.trim() || undefined,
    thinkingBudget: cleanBudget,
  };
});

async function handleProbeLocalServices(): Promise<void> {
  probingLocal.value = true;
  testResult.value = null;
  try {
    localProbeServices.value = await probeLocalModelServicesNative();
    const hit = localProbeServices.value.filter((s) => s.reachable);
    testResult.value =
      hit.length > 0
        ? `✅ 探测到 ${hit.length} 个本机模型服务，点击下方模型可一键填入`
        : "未探测到运行中的本机 Ollama (11434) 或 LM Studio (1234)";
  } catch (err) {
    testResult.value = err instanceof Error ? err.message : String(err);
  } finally {
    probingLocal.value = false;
  }
}

function applyLocalProbeSelection(svc: LocalModelServiceInfo, selectedModel?: string): void {
  mode.value = svc.provider;
  authMode.value = "none";
  baseUrl.value = svc.baseUrl;
  name.value = svc.provider === "ollama" ? "Ollama" : "LM Studio";
  avatar.value = svc.provider === "ollama" ? "🦙" : "🧪";
  color.value = svc.provider === "ollama" ? "#0d9488" : "#6366f1";
  handle.value = svc.provider;
  candidateModels.value = [...svc.models];
  model.value = selectedModel || svc.models[0] || "";
}

function applyPreset(): void {
  testResult.value = null;
  avatarPickerOpen.value = false;
  candidateModels.value = [];
  secretInput.value = "";
  urlChangeConfirmed.value = false;
  systemPrompt.value = "";
  thinkingBudget.value = "";
  directMode.value = "plan";
  initialDirectMode.value = "plan";
  buildModeConfirmed.value = false;
  if (isDirect(mode.value)) {
    const directAppearances: Record<string, { avatar: string; color: string }> = {
      codex: { avatar: "⚡", color: "#10a37f" },
      antigravity: { avatar: "🚀", color: "#3b82f6" },
      grok: { avatar: "🌌", color: "#f59e0b" },
      opencode: { avatar: "🧩", color: "#8b5cf6" },
    };
    const appearance = directAppearances[mode.value] ?? { avatar: "🤖", color: "#4f8cff" };
    name.value = directEngines[mode.value];
    avatar.value = appearance.avatar;
    color.value = appearance.color;
    model.value = "";
    keyEnv.value = "";
    baseUrl.value = "";
    handle.value = mode.value + "-cli";
    return;
  }
  if (mode.value === "anthropic") {
    name.value = "Claude";
    avatar.value = "🧠";
    color.value = "#d97706";
    model.value = "claude-sonnet-4-5";
    authMode.value = "stored";
    keyEnv.value = "ANTHROPIC_API_KEY";
    baseUrl.value = "https://api.anthropic.com";
    handle.value = "claude";
    return;
  }
  if (mode.value === "ollama" || mode.value === "lmstudio") {
    const isOllama = mode.value === "ollama";
    name.value = isOllama ? "Ollama" : "LM Studio";
    avatar.value = isOllama ? "🦙" : "🧪";
    color.value = isOllama ? "#0d9488" : "#6366f1";
    model.value = "";
    authMode.value = "none";
    keyEnv.value = "";
    baseUrl.value = isOllama ? "http://127.0.0.1:11434/v1" : "http://127.0.0.1:1234/v1";
    handle.value = mode.value;
    return;
  }
  const deepseek = mode.value === "deepseek";
  name.value = deepseek ? "DeepSeek" : "";
  avatar.value = deepseek ? "🐋" : "🤖";
  color.value = deepseek ? "#0ea5e9" : "#4f8cff";
  model.value = deepseek ? "deepseek-chat" : "";
  authMode.value = "stored";
  keyEnv.value = deepseek ? "DEEPSEEK_API_KEY" : "MY_AI_API_KEY";
  baseUrl.value = "";
  handle.value = deepseek ? "deepseek" : "";
}

function validateApi(api: ApiProfile, allowEmptyModel = false): string {
  const toCheck = allowEmptyModel && !direct.value && !api.model.trim()
    ? { ...api, model: "__fetch_models__" }
    : api;
  const error = apiProfileError(toCheck, {
    hasSavedSecret: hasSavedSecret.value,
    pendingSecret: secretInput.value,
  });
  if (error) return error;
  const duplicate = store.bots.some(
    (b) =>
      b.id !== props.editingBot?.id &&
      (b.api?.handle || store.botRuntime[b.id]?.botHandle || b.name).toLowerCase() === api.handle,
  );
  return duplicate ? "点名标识已被其他 Bot 使用" : "";
}

watch(
  () => [props.open, props.editingBot] as const,
  ([isOpen]) => {
    if (!isOpen) {
      if (tempSecretWritten.value && secretId.value) {
        void deleteApiSecret(secretId.value).catch(() => {});
      }
      tempSecretWritten.value = false;
      secretInput.value = "";
      avatarPickerOpen.value = false;
      return;
    }
    avatarPickerOpen.value = false;
    testResult.value = null;
    secretInput.value = "";
    tempSecretWritten.value = false;
    urlChangeConfirmed.value = false;
    hasSavedSecret.value = false;

    const api = props.editingBot?.api;
    mode.value = api?.provider ?? "local";
    authMode.value = api ? effectiveAuthMode(api) : "stored";
    secretId.value = api?.secretId || createId("sec");
    baseUrl.value = api?.baseUrl ?? "";
    initialBaseUrl.value = baseUrl.value.trim();
    keyEnv.value =
      api?.keyEnv ??
      (mode.value === "deepseek"
        ? "DEEPSEEK_API_KEY"
        : mode.value === "anthropic"
          ? "ANTHROPIC_API_KEY"
          : "");
    model.value =
      api && isDirect(api.provider) && isDirectModelDefault(api.model) ? "" : (api?.model ?? "");
    handle.value = api?.handle ?? "";
    candidateModels.value = api?.cachedModels ? [...api.cachedModels] : [];
    systemPrompt.value = api?.systemPrompt ?? "";
    thinkingBudget.value = api?.thinkingBudget ?? "";
    localProbeServices.value = [];
    const loadedMode: "plan" | "build" =
      api?.provider === "opencode" && api.directMode === "build" ? "build" : "plan";
    directMode.value = loadedMode;
    initialDirectMode.value = loadedMode;
    buildModeConfirmed.value = loadedMode === "build";

    if (props.editingBot) {
      name.value = props.editingBot.name;
      avatar.value = props.editingBot.avatar;
      color.value = props.editingBot.color;
      port.value = props.editingBot.port;
      token.value = props.editingBot.token;
      enabled.value = props.editingBot.enabled;
      if (api && !isDirect(api.provider) && effectiveAuthMode(api) === "stored" && api.secretId) {
        void hasApiSecret(api.secretId)
          .then((exists) => {
            hasSavedSecret.value = exists;
          })
          .catch(() => {
            hasSavedSecret.value = false;
          });
      }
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

async function persistPendingSecretIfAny(): Promise<void> {
  if (direct.value || authMode.value !== "stored") return;
  const raw = secretInput.value.trim();
  if (!raw) return;
  await saveApiSecret(secretId.value, raw);
  hasSavedSecret.value = true;
  if (!props.editingBot) {
    tempSecretWritten.value = true;
  }
  secretInput.value = "";
}

async function handleClearSecret(): Promise<void> {
  if (!secretId.value) return;
  try {
    await deleteApiSecret(secretId.value);
    hasSavedSecret.value = false;
    secretInput.value = "";
    tempSecretWritten.value = false;
    urlChangeConfirmed.value = false;
    testResult.value = "已清除本机保存的 API 密钥";
  } catch (err) {
    testResult.value = err instanceof Error ? err.message : String(err);
  }
}

async function handleFetchModels(): Promise<void> {
  if (!profile.value) return;
  if (baseUrlChangedWithSavedSecret.value && !urlChangeConfirmed.value) {
    testResult.value = "接口地址已变更，请先勾选下方安全确认框再拉取模型";
    return;
  }
  const error = validateApi(profile.value, true);
  if (error) {
    testResult.value = error;
    return;
  }
  fetchingModels.value = true;
  testResult.value = null;
  try {
    await persistPendingSecretIfAny();
    const models = await listApiModels(profile.value);
    candidateModels.value = models;
    if (models.length === 0) {
      if (mode.value === "codex") {
        testResult.value =
          "未找到本机 Codex 模型缓存（~/.codex/models_cache.json），请先在终端运行一次 codex 或手动填写模型 ID";
      } else {
        testResult.value = direct.value
          ? "当前 CLI 暂不支持自动枚举模型，请手动填写或留空使用 CLI 默认模型"
          : "接口未返回可用模型，请手动输入模型 ID";
      }
    } else {
      if (!direct.value && !model.value.trim()) {
        model.value = models[0];
      }
      testResult.value = `✅ 已拉取 ${models.length} 个可用模型`;
    }
  } catch (err) {
    testResult.value = err instanceof Error ? err.message : String(err);
  } finally {
    fetchingModels.value = false;
  }
}

async function testConnection(): Promise<void> {
  testing.value = true;
  testResult.value = null;
  try {
    if (profile.value) {
      if (baseUrlChangedWithSavedSecret.value && !urlChangeConfirmed.value) {
        throw new Error("接口地址已变更，请先勾选下方安全确认框");
      }
      const error = validateApi(profile.value);
      if (error) throw new Error(error);
      await persistPendingSecretIfAny();
      await checkApiProfile(profile.value);
      testResult.value = direct.value
        ? "已找到本机 CLI。首次发送时验证登录和模型权限。"
        : "密钥、地址与模型配置格式有效。未发送对话，首次发送时验证远端权限。";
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
    if (
      profile.value.provider === "opencode" &&
      profile.value.directMode === "build" &&
      initialDirectMode.value !== "build" &&
      !buildModeConfirmed.value
    ) {
      testResult.value = "首次启用 OpenCode 可写模式（build）前，请先勾选下方的安全确认框";
      return;
    }
    if (baseUrlChangedWithSavedSecret.value && !urlChangeConfirmed.value) {
      testResult.value = "接口地址已变更，请先勾选下方安全确认框以防止密钥误发";
      return;
    }
    const err = validateApi(profile.value);
    if (err) {
      testResult.value = err;
      return;
    }
    try {
      await persistPendingSecretIfAny();
    } catch (saveErr) {
      testResult.value = saveErr instanceof Error ? saveErr.message : String(saveErr);
      return;
    }
    tempSecretWritten.value = false;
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
        <h3>{{ editingBot ? t("bot.titleEdit") : t("bot.titleAdd") }}</h3>
        <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
      </div>

      <div class="mf-modal-body">
        <div class="mf-field">
          <label for="bot-provider">{{ t("bot.provider") }}</label>
          <select id="bot-provider" v-model="mode" class="mf-input" :disabled="!!editingBot" @change="applyPreset">
            <option value="local">{{ t("bot.modeLocalAgent") }}</option>
            <option v-for="(label, id) in directEngines" :key="id" :value="id">CLI · {{ label }}</option>
            <option value="anthropic">{{ t("bot.providerAnthropic") }}</option>
            <option value="deepseek">{{ t("bot.providerDeepseek") }}</option>
            <option value="compatible">{{ t("bot.providerCompatible") }}</option>
            <option value="ollama">{{ t("bot.providerOllama") }}</option>
            <option value="lmstudio">{{ t("bot.providerLmstudio") }}</option>
          </select>
        </div>

        <div v-if="!editingBot && (isLocalModel || mode === 'local')" class="mf-field">
          <button
            type="button"
            class="mf-mini-btn"
            :disabled="probingLocal"
            @click="handleProbeLocalServices"
          >
            {{ probingLocal ? t("bot.probingLocal") : t("bot.probeLocalBtn") }}
          </button>
          <div v-if="localProbeServices.length > 0" class="mf-local-probe-list">
            <div v-for="svc in localProbeServices" :key="svc.provider" class="mf-local-probe-row">
              <strong>{{ svc.label }}</strong>
              <span v-if="!svc.reachable" class="mf-muted">未启动</span>
              <template v-else-if="svc.models.length > 0">
                <button
                  v-for="m in svc.models.slice(0, 6)"
                  :key="m"
                  type="button"
                  class="mf-mini-btn primary"
                  @click="applyLocalProbeSelection(svc, m)"
                >
                  {{ m }}
                </button>
              </template>
              <button
                v-else
                type="button"
                class="mf-mini-btn"
                @click="applyLocalProbeSelection(svc)"
              >
                选用此服务
              </button>
            </div>
          </div>
        </div>

        <div class="mf-field">
          <label>Bot 名称</label>
          <input v-model="name" type="text" class="mf-input" placeholder="例如 Codex / Antigravity / DeepSeek" />
        </div>

        <div class="mf-field-grid">
          <div class="mf-field">
            <label>头像 Emoji</label>
            <div class="mf-avatar-field-row">
              <button
                type="button"
                class="mf-avatar-pick-btn"
                title="点击从图标库选择头像"
                :aria-expanded="avatarPickerOpen"
                @click="avatarPickerOpen = !avatarPickerOpen"
              >
                <span>{{ avatar.trim() || "🤖" }}</span>
                <span class="mf-avatar-pick-caret">▾</span>
              </button>
              <input
                v-model="avatar"
                type="text"
                class="mf-input mf-avatar-input"
                maxlength="4"
                placeholder="🤖"
              />
            </div>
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

        <IconPickerPopover
          v-if="avatarPickerOpen"
          title="选择 Bot 头像"
          :selected="avatar"
          default-category="dev"
          @select="
            (ic) => {
              avatar = ic;
              avatarPickerOpen = false;
            }
          "
          @close="avatarPickerOpen = false"
        />

        <!-- Direct CLI Mode -->
        <template v-if="direct">
          <div class="mf-field">
            <label>指定模型（留空使用 CLI 默认模型）</label>
            <div class="mf-inline-row">
              <input
                v-model="model"
                class="mf-input"
                autocomplete="off"
                placeholder="留空则沿用本机 CLI 默认模型"
              />
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="fetchingModels"
                @click="handleFetchModels"
              >
                {{ fetchingModels ? "拉取中…" : "拉取模型" }}
              </button>
            </div>
            <select
              v-if="candidateModels.length > 0"
              :value="model"
              class="mf-input mf-model-select"
              @change="model = ($event.target as HTMLSelectElement).value"
            >
              <option value="">使用 CLI 默认模型</option>
              <option v-for="m in candidateModels" :key="m" :value="m">{{ m }}</option>
            </select>
          </div>

          <div v-if="mode === 'opencode'" class="mf-field">
            <label>OpenCode 执行模式</label>
            <div class="mf-segmented-row">
              <button
                type="button"
                class="mf-seg-btn"
                :class="{ active: directMode === 'plan' }"
                @click="directMode = 'plan'"
              >
                🔒 plan（只读规划，默认）
              </button>
              <button
                type="button"
                class="mf-seg-btn"
                :class="{ active: directMode === 'build' }"
                @click="directMode = 'build'"
              >
                ⚠ build（可写执行）
              </button>
            </div>
            <div
              v-if="directMode === 'build' && initialDirectMode !== 'build'"
              class="mf-danger-confirm-box"
              style="margin-top: 6px"
            >
              <label class="mf-checkbox-line">
                <input v-model="buildModeConfirmed" type="checkbox" />
                <span>我确认允许 OpenCode 在已绑定项目工作目录内执行修改操作（受项目并发写锁与本机 CLI 审批边界约束）</span>
              </label>
            </div>
          </div>

          <div class="mf-ops-hint-box">
            请先在本机官方 CLI 登录。私聊直接发送，群聊仅在 @点名时发送。
            <template v-if="mode === 'opencode' && directMode === 'build'">
              当前已选 <strong>build 可写模式</strong>：仅可在已绑定项目目录的话题中使用，发送时自动申请项目写锁，并严格遵循本机 OpenCode 自身权限审批。
            </template>
            <template v-else>
              Mayflower 以只读 / Plan 边界调用 CLI（若话题绑定了项目目录则在该目录只读运行，否则在独立空目录运行），<strong>允许按本机 CLI 全局配置复用 Skill / MCP</strong>（但不绑定项目写权限），也支持通过 <code>@</code> 读取当前目录文件。
            </template>
            发送内容含文字、引用及本话题近期对话，可能联网、保存记录或消耗额度；请仅使用本人获授权的账号、模型和扩展，并遵守对应服务商条款。
          </div>
        </template>

        <!-- HTTP API / Local Model Mode -->
        <template v-else-if="profile">
          <div
            v-if="mode === 'compatible' || mode === 'anthropic' || isLocalModel"
            class="mf-field"
          >
            <label>接口根地址 (Base URL)</label>
            <input
              v-model="baseUrl"
              type="url"
              class="mf-input"
              autocomplete="off"
              :placeholder="
                mode === 'anthropic'
                  ? 'https://api.anthropic.com'
                  : mode === 'ollama'
                    ? 'http://127.0.0.1:11434/v1'
                    : mode === 'lmstudio'
                      ? 'http://127.0.0.1:1234/v1'
                      : 'https://api.example.com/v1（本机测试可用 http://127.0.0.1:PORT/v1）'
              "
            />
          </div>

          <div v-if="baseUrlChangedWithSavedSecret" class="mf-danger-confirm-box">
            <label class="mf-checkbox-line">
              <input v-model="urlChangeConfirmed" type="checkbox" />
              <span>接口地址已变更，我确认将已保存的 API 密钥发送至新地址</span>
            </label>
          </div>

          <div class="mf-field">
            <label>{{ t("bot.authMode") }}</label>
            <div class="mf-segmented-row">
              <button
                v-if="isLocalModel"
                type="button"
                class="mf-seg-btn"
                :class="{ active: authMode === 'none' }"
                @click="authMode = 'none'"
              >
                {{ t("bot.authNone") }}
              </button>
              <button
                type="button"
                class="mf-seg-btn"
                :class="{ active: authMode === 'stored' }"
                @click="authMode = 'stored'"
              >
                {{ t("bot.authStored") }}
              </button>
              <button
                type="button"
                class="mf-seg-btn"
                :class="{ active: authMode === 'env' }"
                @click="authMode = 'env'"
              >
                {{ t("bot.authEnv") }}
              </button>
            </div>
          </div>

          <div v-if="authMode === 'none'" class="mf-ops-hint-box">
            {{ t("bot.localKeylessHint") }}
          </div>

          <div v-else-if="authMode === 'stored'" class="mf-field">
            <div class="mf-label-row">
              <label>API 密钥</label>
              <span v-if="hasSavedSecret" class="mf-secret-badge">✓ 已加密保存（不回显明文）</span>
            </div>
            <div class="mf-inline-row">
              <input
                v-model="secretInput"
                type="password"
                class="mf-input"
                autocomplete="new-password"
                :placeholder="hasSavedSecret ? '已保存（如需覆盖请重新输入）' : '输入 API Key，将通过系统加密保存'"
              />
              <button
                v-if="hasSavedSecret"
                type="button"
                class="mf-mini-btn danger"
                @click="handleClearSecret"
              >
                清除密钥
              </button>
            </div>
          </div>

          <div v-else class="mf-field">
            <label>密钥环境变量名（不要输入明文密钥）</label>
            <input
              v-model="keyEnv"
              class="mf-input"
              :disabled="mode === 'deepseek'"
              autocomplete="off"
              placeholder="MY_AI_API_KEY"
            />
          </div>

          <div class="mf-field">
            <label>模型 ID</label>
            <div class="mf-inline-row">
              <input
                v-model="model"
                class="mf-input"
                autocomplete="off"
                placeholder="填写服务商模型 ID，或点击右侧拉取"
              />
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="fetchingModels"
                @click="handleFetchModels"
              >
                {{ fetchingModels ? t("common.loading") : t("bot.fetchModels") }}
              </button>
            </div>
            <select
              v-if="candidateModels.length > 0"
              :value="model"
              class="mf-input mf-model-select"
              @change="model = ($event.target as HTMLSelectElement).value"
            >
              <option value="" disabled>选择已拉取的候选模型…</option>
              <option v-for="m in candidateModels" :key="m" :value="m">{{ m }}</option>
            </select>
          </div>

          <div v-if="mode === 'anthropic'" class="mf-field">
            <label>{{ t("bot.thinkingBudget") }}</label>
            <input
              v-model.number="thinkingBudget"
              type="number"
              min="0"
              max="32768"
              step="512"
              class="mf-input"
              placeholder="例如 2048 或 4096（留空不启用）"
            />
          </div>

          <div class="mf-ops-hint-box">
            <template v-if="mode === 'anthropic'">
              {{ t("bot.anthropicComplianceNote") }}
            </template>
            <template v-else-if="isLocalModel">
              {{ t("bot.localKeylessHint") }}
            </template>
            <template v-else-if="mode === 'compatible'">
              自动向 Base URL 补全 <code>/chat/completions</code> 与 <code>/models</code>。
              <template v-if="authMode === 'env' && !baseUrl.trim()">
                未填 Base URL 时将读取环境变量 <code>{{ keyEnv.trim().replace(/_API_KEY$/, "") }}_BASE_URL</code>。
              </template>
            </template>
            <template v-else>使用 <code>https://api.deepseek.com</code> 官方接口。</template>
            密钥仅在本机通过系统凭据能力（Windows DPAPI / macOS Keychain）加密保存或由环境变量读取，不会明文写入配置或日志。
            私聊直接发送，群聊仅在 @点名时发送；服务商会收到文字、引用、本话题与该 Bot 的近期对话，以及你主动上传或通过 <code>@</code> 引用的项目文件（默认自动排除 <code>.env</code>/密钥等敏感文件），可能产生费用。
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

        <div v-if="profile" class="mf-field">
          <label>默认 System Prompt（可选，会被当前会话预设覆盖）</label>
          <textarea
            v-model="systemPrompt"
            rows="2"
            class="mf-input"
            placeholder="例如：请用中文简洁回复，优先给出结论和可执行代码"
          />
        </div>

        <div v-if="testResult" class="mf-test-result">{{ testResult }}</div>
      </div>

      <div class="mf-modal-footer">
        <button v-if="editingBot" type="button" class="mf-btn danger" @click="handleDelete">
          {{ t("common.delete") }}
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
          {{ testing ? t("common.loading") : profile ? "检查环境" : "测试连接" }}
        </button>
        <button type="button" class="mf-btn primary" @click="handleSubmit">{{ t("common.save") }}</button>
      </div>
    </div>
  </div>
</template>
