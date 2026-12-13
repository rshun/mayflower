<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import BotAvatar from "@/components/BotAvatar.vue";
import { useWorkbenchStore } from "@/stores/workbench";
import type {
  BotConfig,
  BotUpgradeCheckInfo,
  BotUpgradeTarget,
} from "@/types/workbench";

const props = defineProps<{ open: boolean; botId: string | null }>();
const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-edit", bot: BotConfig): void;
}>();

const store = useWorkbenchStore();

const busyLifecycle = ref(false);
const togglingAutostart = ref(false);
const checkingUpgrade = ref(false);
const runningUpgrade = ref<BotUpgradeTarget | null>(null);
let panelGeneration = 0;
const upgradeInfo = ref<BotUpgradeCheckInfo | null>(null);
const upgradeError = ref<string | null>(null);
const upgradeSummary = ref<string | null>(null);

const logContent = ref("");
const loadingLog = ref(false);
const logError = ref<string | null>(null);
const autoRefreshLog = ref(false);
const logCopied = ref(false);
const logBoxRef = ref<HTMLPreElement | null>(null);
let logPollTimer: number | null = null;

const bot = computed<BotConfig | null>(() => {
  if (!props.botId) return null;
  return store.bots.find((b) => b.id === props.botId) || null;
});

const runtime = computed(() => {
  if (!props.botId) return undefined;
  return store.botRuntime[props.botId];
});

const isOnline = computed(() => runtime.value?.status === "online");
const isConnecting = computed(() => runtime.value?.status === "connecting");
const isManaged = computed(() => Boolean(bot.value?.exePath && bot.value?.dir));

// agent-bot v0.9.1 does not send DirectUpdateReady. agy checks for updates on invocation.
const directCLI = computed(() => {
  const info = upgradeInfo.value;
  return info?.cli_supported && !info.cli_latest && /^Antigravity( CLI)?$/i.test(info.cli_display);
});
const canUpdateCLI = computed(() => {
  const info = upgradeInfo.value;
  return info?.cli_supported && info.cli_writable && !info.cli_error &&
    info.cli_update_available;
});
const canUpdateBot = computed(() => upgradeInfo.value?.bot_update_available && upgradeInfo.value.bot_writable);
const hasAnyUpdate = computed(() => canUpdateBot.value || canUpdateCLI.value);
const upgradeBusy = computed(() => !isOnline.value || checkingUpgrade.value || !!runningUpgrade.value);

function stopLogTimer(): void {
  if (logPollTimer !== null) {
    window.clearInterval(logPollTimer);
    logPollTimer = null;
  }
}

function syncLogTimer(): void {
  stopLogTimer();
  if (props.open && autoRefreshLog.value && bot.value?.logPath) {
    logPollTimer = window.setInterval(() => {
      void loadLog(true);
    }, 2500);
  }
}

async function handleStart(): Promise<void> {
  if (!bot.value || busyLifecycle.value) return;
  busyLifecycle.value = true;
  try {
    await store.startManagedBot(bot.value.id);
    window.setTimeout(() => {
      if (props.open && bot.value?.logPath) {
        void loadLog(true);
      }
    }, 1200);
  } finally {
    busyLifecycle.value = false;
  }
}

async function handleStop(): Promise<void> {
  if (!bot.value || busyLifecycle.value) return;
  busyLifecycle.value = true;
  try {
    await store.stopManagedBot(bot.value.id);
  } finally {
    busyLifecycle.value = false;
  }
}

async function handleRestart(): Promise<void> {
  if (!bot.value || busyLifecycle.value) return;
  busyLifecycle.value = true;
  try {
    await store.restartManagedBot(bot.value.id);
    window.setTimeout(() => {
      if (props.open && bot.value?.logPath) {
        void loadLog(true);
      }
    }, 1500);
  } finally {
    busyLifecycle.value = false;
  }
}

async function handleToggleAutostart(): Promise<void> {
  if (!bot.value || togglingAutostart.value) return;
  togglingAutostart.value = true;
  try {
    await store.setManagedBotAutostart(bot.value.id, !bot.value.autoStart);
  } finally {
    togglingAutostart.value = false;
  }
}

async function handleCheckUpgrade(): Promise<void> {
  if (!bot.value || upgradeBusy.value) return;
  const generation = panelGeneration;
  checkingUpgrade.value = true;
  upgradeError.value = null;
  upgradeSummary.value = null;
  try {
    const info = await store.checkManagedBotUpgrade(bot.value.id);
    if (generation === panelGeneration) upgradeInfo.value = info;
  } catch (err) {
    if (generation !== panelGeneration) return;
    upgradeInfo.value = null;
    upgradeError.value = err instanceof Error ? err.message : "检查更新失败";
  } finally {
    if (generation === panelGeneration) checkingUpgrade.value = false;
  }
}

async function handleRunUpgrade(target: BotUpgradeTarget): Promise<void> {
  if (!bot.value || upgradeBusy.value || !upgradeInfo.value) return;
  const generation = panelGeneration;
  const id = bot.value.id;
  const before = upgradeInfo.value;
  runningUpgrade.value = target;
  upgradeError.value = null;
  upgradeSummary.value = null;
  try {
    const expectedTag =
      target === "bot" || target === "all" ? upgradeInfo.value?.bot_latest || "" : "";
    const res = await store.triggerManagedBotUpgrade(id, target, expectedTag);
    if (generation !== panelGeneration) return;
    if (res.restarting) {
      upgradeSummary.value = res.summary || "Bot 正在重启";
      return;
    }
    const after = await store.checkManagedBotUpgrade(id);
    if (generation !== panelGeneration) return;
    upgradeInfo.value = after;
    if (target !== "bot") {
      if (after.cli_error || !after.cli_current) {
        upgradeError.value = after.cli_error || "更新后无法读取 CLI 版本，请重新检查";
        return;
      }
      if (after.cli_update_available ||
          (before.cli_update_available && after.cli_current === before.cli_current)) {
        const hint = /codex/i.test(before.cli_display)
          ? "请检查 CODEX_BIN 是否指向 npm 安装的 Codex。"
          : "请检查服务端 CLI 安装路径和写入权限。";
        upgradeError.value = `当前 CLI 仍为 ${after.cli_current}，未完成更新。${hint}`;
        return;
      }
      if (target === "cli" && directCLI.value && before.cli_current === after.cli_current) {
        upgradeSummary.value = `已执行 agy update，版本未变化（${after.cli_current}）`;
        return;
      }
    }
    upgradeSummary.value = res.summary || "更新指令已执行";
  } catch (err) {
    if (generation !== panelGeneration) return;
    upgradeError.value = err instanceof Error ? err.message : "执行更新失败";
  } finally {
    if (generation === panelGeneration) runningUpgrade.value = null;
  }
}

async function loadLog(silent = false): Promise<void> {
  if (!bot.value?.logPath) return;
  if (!silent) loadingLog.value = true;
  logError.value = null;
  try {
    logContent.value = await store.fetchManagedBotLog(bot.value.id, 32768);
    await nextTick();
    if (logBoxRef.value) {
      logBoxRef.value.scrollTop = logBoxRef.value.scrollHeight;
    }
  } catch (err) {
    logError.value = err instanceof Error ? err.message : "读取日志失败";
  } finally {
    if (!silent) loadingLog.value = false;
  }
}

async function copyLog(): Promise<void> {
  if (!logContent.value) return;
  try {
    await navigator.clipboard.writeText(logContent.value);
    logCopied.value = true;
    window.setTimeout(() => {
      logCopied.value = false;
    }, 1800);
  } catch {
    store.showToast("复制日志失败");
  }
}

async function sendQuickCommandToDm(cmdText: string): Promise<void> {
  if (!bot.value) return;
  await store.selectDM(bot.value.id);
  emit("close");
  await store.sendChatMessage(cmdText);
}

watch(
  () => [props.open, props.botId],
  ([isOpen]) => {
    panelGeneration++;
    checkingUpgrade.value = false;
    runningUpgrade.value = null;
    upgradeInfo.value = null;
    upgradeError.value = null;
    upgradeSummary.value = null;
    logContent.value = "";
    logError.value = null;
    stopLogTimer();
    if (isOpen && bot.value) {
      if (bot.value.logPath) {
        void loadLog(false);
      }
      if (isOnline.value) {
        void handleCheckUpgrade();
      }
      syncLogTimer();
    }
  },
  { immediate: true },
);

watch(autoRefreshLog, () => {
  syncLogTimer();
});

watch(isOnline, (nowOnline, wasOnline) => {
  if (props.open && nowOnline && !wasOnline) {
    void handleCheckUpgrade();
    if (bot.value?.logPath) {
      void loadLog(true);
    }
  }
});

onBeforeUnmount(() => {
  stopLogTimer();
});
</script>

<template>
  <div v-if="open && bot" class="mf-modal-backdrop" @click.self="emit('close')">
    <div class="mf-modal mf-modal-ops">
      <div class="mf-modal-header">
        <div class="mf-ops-title-wrap">
          <BotAvatar class="mf-ops-avatar" :bot-id="bot.id" />
          <div>
            <h3>{{ bot.name }} — 实例运维控制台</h3>
            <div class="mf-ops-subtitle">
              <span>127.0.0.1:{{ bot.port }}</span>
              <span v-if="runtime?.engine || bot.engine">
                · 引擎 {{ runtime?.engine || bot.engine }}
              </span>
              <span v-if="runtime?.version">· {{ runtime.version }}</span>
              <span v-if="runtime?.latencyMs">· {{ runtime.latencyMs }}ms</span>
            </div>
          </div>
        </div>
        <div class="mf-ops-header-actions">
          <button type="button" class="mf-mini-btn" @click="emit('open-edit', bot)">
            ⚙ 连接配置
          </button>
          <button type="button" class="mf-icon-btn" @click="emit('close')">✕</button>
        </div>
      </div>

      <div class="mf-modal-body">
        <!-- Card 1: Lifecycle & Auto-Start -->
        <section class="mf-ops-card">
          <div class="mf-ops-card-head">
            <div class="mf-ops-status-line">
              <span class="mf-ops-section-title">进程运行与生命周期</span>
              <span
                class="mf-ops-status-pill"
                :class="runtime?.status || 'offline'"
              >
                {{
                  isOnline
                    ? "● 运行中"
                    : isConnecting
                      ? "◌ 启动连接中…"
                      : "○ 已停止 / 离线"
                }}
              </span>
            </div>

            <div class="mf-ops-btn-group">
              <button
                v-if="!isOnline && isManaged"
                type="button"
                class="mf-btn primary"
                :disabled="busyLifecycle || isConnecting"
                @click="handleStart"
              >
                {{ isConnecting ? "正在启动…" : "▶ 启动实例" }}
              </button>
              <template v-if="isOnline">
                <button
                  type="button"
                  class="mf-btn"
                  :disabled="busyLifecycle"
                  @click="handleRestart"
                >
                  🔄 平滑重启
                </button>
                <button
                  type="button"
                  class="mf-btn danger"
                  :disabled="busyLifecycle"
                  @click="handleStop"
                >
                  ⏹ 停止
                </button>
              </template>
            </div>
          </div>

          <div v-if="isManaged" class="mf-ops-meta-path" :title="bot.exePath">
            托管程序：<code>{{ bot.exePath }}</code>
          </div>
          <div v-else class="mf-ops-hint-box">
            当前实例未绑定本机 <code>instances.json</code> 托管路径（离线时无法由桌面端直接拉起进程）。可点击侧边栏
            <strong>「🔍 扫描本机」</strong> 自动匹配本地安装向导部署的实例。
          </div>

          <div v-if="isManaged" class="mf-ops-autostart-row">
            <div>
              <div class="mf-ops-autostart-title">开机无窗口自启动</div>
              <div class="mf-muted">免管理员权限写入当前用户登录启动项，后台静默驻留无黑框</div>
            </div>
            <button
              type="button"
              class="mf-switch-btn"
              :class="{ on: Boolean(bot.autoStart) }"
              :disabled="togglingAutostart"
              @click="handleToggleAutostart"
            >
              <span class="mf-switch-knob" />
              <span class="mf-switch-label">{{ bot.autoStart ? "已开启" : "已关闭" }}</span>
            </button>
          </div>
        </section>

        <!-- Card 2: Online Version Check & Atomic Upgrade -->
        <section class="mf-ops-card">
          <div class="mf-ops-card-head">
            <span class="mf-ops-section-title">在线检查与一键原子更新</span>
            <button
              type="button"
              class="mf-mini-btn"
              :disabled="upgradeBusy"
              @click="handleCheckUpgrade"
            >
              {{ checkingUpgrade ? "检查中…" : "🔍 检查更新" }}
            </button>
          </div>

          <div v-if="!isOnline" class="mf-muted">
            请先启动并连接该 Bot 实例后再在线检查版本与执行热更新。
          </div>

          <div v-else-if="upgradeError" class="mf-ops-alert error">
            ❌ {{ upgradeError }}
          </div>

          <template v-if="upgradeInfo">
            <div class="mf-upgrade-grid">
              <div class="mf-upgrade-item">
                <div class="mf-upgrade-name">
                  <span>agent-bot 核心</span>
                  <span
                    v-if="upgradeInfo.bot_update_available"
                    class="mf-ver-badge update"
                  >
                    可更新
                  </span>
                  <span v-else-if="upgradeInfo.bot_is_dev" class="mf-ver-badge">开发版</span>
                  <span v-else class="mf-ver-badge ok">最新</span>
                </div>
                <div class="mf-upgrade-ver">
                  当前 <code>{{ upgradeInfo.bot_current || "未知" }}</code>
                  <span v-if="upgradeInfo.bot_latest">
                    → 最新 <code>{{ upgradeInfo.bot_latest }}</code>
                  </span>
                </div>
                <div v-if="upgradeInfo.bot_error" class="mf-upgrade-note warn">
                  {{ upgradeInfo.bot_error }}
                </div>
                <div v-else-if="upgradeInfo.bot_write_hint" class="mf-upgrade-note">
                  {{ upgradeInfo.bot_write_hint }}
                </div>
              </div>

              <div v-if="upgradeInfo.cli_supported" class="mf-upgrade-item">
                <div class="mf-upgrade-name">
                  <span>{{ upgradeInfo.cli_display || "底层引擎 CLI" }}</span>
                  <span v-if="upgradeInfo.cli_error" class="mf-ver-badge">检查失败</span>
                  <span
                    v-else-if="upgradeInfo.cli_update_available"
                    class="mf-ver-badge update"
                  >
                    可更新
                  </span>
                  <span v-else-if="directCLI" class="mf-ver-badge">按需检查</span>
                  <span v-else-if="!upgradeInfo.cli_latest" class="mf-ver-badge">未知</span>
                  <span v-else class="mf-ver-badge ok">最新</span>
                </div>
                <div class="mf-upgrade-ver">
                  当前 <code>{{ upgradeInfo.cli_current || "未知" }}</code>
                  <span v-if="upgradeInfo.cli_latest">
                    → 最新 <code>{{ upgradeInfo.cli_latest }}</code>
                  </span>
                </div>
                <div v-if="upgradeInfo.cli_error" class="mf-upgrade-note warn">
                  {{ upgradeInfo.cli_error }}
                </div>
                <div v-else-if="upgradeInfo.cli_write_hint" class="mf-upgrade-note">
                  {{ upgradeInfo.cli_write_hint }}
                </div>
              </div>
            </div>

            <div class="mf-upgrade-actions">
              <button
                type="button"
                class="mf-btn"
                :class="{ primary: hasAnyUpdate }"
                :disabled="upgradeBusy || !hasAnyUpdate"
                @click="handleRunUpgrade(canUpdateBot ? (canUpdateCLI ? 'all' : 'bot') : 'cli')"
              >
                {{ runningUpgrade === "all" ? "正在升级…" : "⬆ 一键升级全部" }}
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="
                  upgradeBusy || !canUpdateBot
                "
                @click="handleRunUpgrade('bot')"
              >
                {{ runningUpgrade === "bot" ? "正在升级 Bot…" : "仅升级 Bot" }}
              </button>
              <button
                v-if="upgradeInfo.cli_supported"
                type="button"
                class="mf-mini-btn"
                :disabled="upgradeBusy || !(canUpdateCLI || (directCLI && upgradeInfo.cli_writable && !upgradeInfo.cli_error))"
                @click="handleRunUpgrade('cli')"
              >
                {{ runningUpgrade === "cli" ? "正在更新 CLI…" : directCLI ? "按需检查并安装（如有更新）" : "仅升级 CLI" }}
              </button>
              <span
                v-if="upgradeInfo.auto_upgrade"
                class="mf-muted"
                style="margin-left: auto"
              >
                每日自动升级：{{
                  upgradeInfo.auto_clock || upgradeInfo.auto_upgrade_clock || "已启用"
                }}
              </span>
            </div>
          </template>

          <div v-if="upgradeSummary" class="mf-ops-alert ok">
            {{ upgradeSummary }}
          </div>
        </section>

        <!-- Card 2.5: Quick MCP & Skill Inspection / Management -->
        <section class="mf-ops-card">
          <div class="mf-ops-card-head">
            <span class="mf-ops-section-title">🔌 MCP 与 Skill 快捷管理</span>
            <div class="mf-ops-btn-group">
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="!isOnline"
                @click="sendQuickCommandToDm('/mcp list')"
              >
                查看 MCP 列表
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="!isOnline"
                @click="sendQuickCommandToDm('/mcp doctor')"
              >
                MCP 握手诊断
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="!isOnline"
                @click="sendQuickCommandToDm('/status')"
              >
                查看完整状态
              </button>
            </div>
          </div>
          <div class="mf-ops-hint-box">
            可在私聊通过 <code>/mcp add &lt;名称&gt; &lt;URL&gt;</code> 或
            <code>/mcp add &lt;名称&gt; -- &lt;命令&gt;</code> 动态增删底层引擎 MCP；Skill 目录由对应引擎自动加载（Codex：<code>~/.codex/skills</code>，Antigravity：<code>~/.gemini/config/skills</code>，项目级：<code>.agents/skills</code> / <code>AGENTS.md</code>）。
          </div>
        </section>

        <!-- Card 3: Tail Log Viewer -->
        <section class="mf-ops-card">
          <div class="mf-ops-card-head">
            <span class="mf-ops-section-title">运行日志预览（尾部 32 KB）</span>
            <div class="mf-ops-log-tools">
              <label v-if="bot.logPath" class="mf-checkbox-line" style="font-size: 12px">
                <input v-model="autoRefreshLog" type="checkbox" />
                <span>自动刷新</span>
              </label>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="!bot.logPath || loadingLog"
                @click="loadLog(false)"
              >
                {{ loadingLog ? "读取中…" : "↻ 刷新" }}
              </button>
              <button
                type="button"
                class="mf-mini-btn"
                :disabled="!logContent"
                @click="copyLog"
              >
                {{ logCopied ? "✅ 已复制" : "📋 复制" }}
              </button>
            </div>
          </div>

          <div v-if="bot.logPath" class="mf-ops-meta-path" :title="bot.logPath">
            日志文件：<code>{{ bot.logPath }}</code>
          </div>

          <div v-if="!bot.logPath" class="mf-muted">
            当前实例未关联本地 <code>bot.log</code> 路径，请先点击“扫描本机”同步实例清单。
          </div>
          <div v-else-if="logError" class="mf-ops-alert error">❌ {{ logError }}</div>
          <pre v-else ref="logBoxRef" class="mf-ops-log-box">{{
            logContent || "（暂无日志输出，启动实例后将在此显示最新运行日志）"
          }}</pre>
        </section>
      </div>

      <div class="mf-modal-footer">
        <div class="mf-spacer" />
        <button type="button" class="mf-btn" @click="emit('close')">关闭</button>
      </div>
    </div>
  </div>
</template>
