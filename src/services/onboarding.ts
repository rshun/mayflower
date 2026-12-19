import type {
  ApiProfile,
  BotConfig,
  DiscoveredLocalBot,
} from "../types/workbench.ts";

export interface OnboardingCliPreset {
  provider: "codex" | "antigravity" | "opencode" | "grok";
  name: string;
  avatar: string;
  color: string;
  handle: string;
  directMode?: "plan" | "build";
}

export interface OnboardingCloudPreset {
  provider: "deepseek" | "anthropic" | "compatible";
  name: string;
  avatar: string;
  color: string;
  handle: string;
  defaultModel: string;
  keyEnv: string;
  baseUrl?: string;
}

export const ONBOARDING_CLI_PRESETS: OnboardingCliPreset[] = [
  {
    provider: "codex",
    name: "Codex",
    avatar: "⚡",
    color: "#10a37f",
    handle: "codex-cli",
  },
  {
    provider: "antigravity",
    name: "Antigravity",
    avatar: "🚀",
    color: "#3b82f6",
    handle: "antigravity-cli",
  },
  {
    provider: "opencode",
    name: "OpenCode",
    avatar: "🧩",
    color: "#8b5cf6",
    handle: "opencode-cli",
    directMode: "plan",
  },
  {
    provider: "grok",
    name: "Grok",
    avatar: "🌌",
    color: "#f59e0b",
    handle: "grok-cli",
  },
];

export const ONBOARDING_CLOUD_PRESETS: OnboardingCloudPreset[] = [
  {
    provider: "deepseek",
    name: "DeepSeek",
    avatar: "🐋",
    color: "#0ea5e9",
    handle: "deepseek",
    defaultModel: "deepseek-chat",
    keyEnv: "DEEPSEEK_API_KEY",
  },
  {
    provider: "anthropic",
    name: "Claude",
    avatar: "🧠",
    color: "#d97706",
    handle: "claude",
    defaultModel: "claude-sonnet-4-5",
    keyEnv: "ANTHROPIC_API_KEY",
    baseUrl: "https://api.anthropic.com",
  },
  {
    provider: "compatible",
    name: "OpenAI",
    avatar: "🤖",
    color: "#4f8cff",
    handle: "openai",
    defaultModel: "gpt-4o-mini",
    keyEnv: "OPENAI_API_KEY",
    baseUrl: "https://api.openai.com/v1",
  },
];

export function shouldAutoOpenOnboarding(input: {
  botsCount: number;
  onboardingCompleted?: boolean;
}): boolean {
  return input.botsCount === 0 && input.onboardingCompleted !== true;
}

export function dedupeBotHandle(desired: string, existingHandles: Iterable<string>): string {
  const base =
    desired
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9_-]+/g, "-")
      .replace(/^-+|-+$/g, "") || "ai-bot";
  const taken = new Set<string>();
  for (const h of existingHandles) {
    const clean = h.trim().toLowerCase();
    if (clean) taken.add(clean);
  }
  if (!taken.has(base)) return base;
  for (let i = 2; i < 1000; i++) {
    const candidate = `${base}-${i}`;
    if (!taken.has(candidate)) return candidate;
  }
  return `${base}-${Date.now()}`;
}

export function isProviderAlreadyAdded(
  provider: ApiProfile["provider"],
  existingBots: BotConfig[],
  baseUrl?: string,
): boolean {
  const cleanUrl = (baseUrl || "").trim().replace(/\/+$/, "").toLowerCase();
  return existingBots.some((b) => {
    if (!b.api || b.api.provider !== provider) return false;
    if (provider === "compatible" && cleanUrl) {
      return (b.api.baseUrl || "").trim().replace(/\/+$/, "").toLowerCase() === cleanUrl;
    }
    return true;
  });
}

export function isLocalInstanceAlreadyAdded(
  inst: DiscoveredLocalBot,
  existingBots: BotConfig[],
): boolean {
  return existingBots.some(
    (b) =>
      !b.api &&
      ((b.managedId && b.managedId === inst.id) ||
        ((b.host || "127.0.0.1") === (inst.host || "127.0.0.1") && b.port === inst.port)),
  );
}
