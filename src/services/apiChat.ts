import type { ApiProfile, ChatMessage } from "@/types/workbench";

export const directEngines = {
  codex: "Codex", antigravity: "Antigravity", grok: "Grok", opencode: "OpenCode",
} as const;

export function isDirect(provider: string): provider is keyof typeof directEngines {
  return Object.hasOwn(directEngines, provider);
}

export function effectiveAuthMode(profile: ApiProfile): "stored" | "env" {
  if (profile.authMode === "stored" || profile.authMode === "env") return profile.authMode;
  return profile.secretId?.trim() ? "stored" : "env";
}

export function isDirectModelDefault(model?: string): boolean {
  const trimmed = (model ?? "").trim();
  return !trimmed || trimmed === "CLI 默认模型";
}

export function validateDirectModel(model?: string): string {
  if (isDirectModelDefault(model)) return "";
  const trimmed = (model ?? "").trim();
  if (trimmed.length > 200 || trimmed.startsWith("-") || !/^[\x21-\x7e]+$/.test(trimmed)) {
    return "直连模型名称仅允许可见 ASCII 字符，且不能以 - 开头";
  }
  return "";
}

export function validateBaseUrl(raw?: string): string {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return "请填写兼容接口地址 (Base URL)";
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return "API 地址格式无效";
  }
  const local = url.hostname === "127.0.0.1" || url.hostname === "localhost" || url.hostname === "[::1]";
  if (
    !(url.protocol === "https:" || (local && url.protocol === "http:")) ||
    !url.hostname ||
    url.username ||
    url.password ||
    url.search ||
    url.hash
  ) {
    return "API 地址需要 HTTPS（本机可用 HTTP），不能包含凭据、查询或片段";
  }
  return "";
}

export function displayBotModeLabel(profile: ApiProfile): "直连" | "API" {
  return isDirect(profile.provider) ? "直连" : "API";
}

export function displayBotModelLabel(profile: ApiProfile): string {
  if (isDirect(profile.provider)) {
    return isDirectModelDefault(profile.model) ? "CLI 默认模型" : profile.model.trim();
  }
  return profile.model.trim() || "未指定模型";
}

export function apiProfileError(
  profile: ApiProfile,
  opts?: { hasSavedSecret?: boolean; pendingSecret?: string },
): string {
  if (!/^[a-z][a-z0-9_-]{1,31}$/.test(profile.handle)) {
    return "点名标识用 2–32 位小写字母、数字、下划线或短横线，首位为字母";
  }
  if (isDirect(profile.provider)) {
    return validateDirectModel(profile.model);
  }
  if (!profile.model.trim() || profile.model.length > 200) return "请填写模型名称";
  if (effectiveAuthMode(profile) === "stored") {
    if (!profile.secretId?.trim()) return "缺少加密密钥标识";
    const pending = (opts?.pendingSecret ?? "").trim();
    if (opts && !opts.hasSavedSecret && !pending) {
      return "请输入并保存 API 密钥";
    }
    if (
      pending &&
      (pending.length > 8192 || !/^[\x21-\x7e]+$/.test(pending) || pending.includes('"') || pending.includes("\\"))
    ) {
      return "API 密钥包含无效字符（不允许空格、引号或反斜杠）";
    }
    if (profile.provider === "compatible") {
      return validateBaseUrl(profile.baseUrl);
    }
    return "";
  }
  if (!/^[A-Z][A-Z0-9_]*_API_KEY$/.test(profile.keyEnv) || profile.keyEnv.length > 100) {
    return "请填写以 _API_KEY 结尾的大写环境变量名，不要粘贴密钥";
  }
  if (profile.provider === "compatible" && profile.keyEnv === "DEEPSEEK_API_KEY") {
    return "DEEPSEEK_API_KEY 仅用于 DeepSeek 官方预设";
  }
  if (profile.provider === "compatible" && profile.baseUrl?.trim()) {
    return validateBaseUrl(profile.baseUrl);
  }
  return "";
}

export function mentionsApi(text: string, handle: string): boolean {
  return Array.from(text.matchAll(/(?:^|[\s，。！？、：])@([a-z0-9_-]+)(?![a-z0-9_-]|\.[a-z0-9])/gi))
    .some((match) => match[1].toLowerCase() === handle);
}

// Limit context to this Bot's own turns. Never forward unrelated group history.
export function apiTurns(history: ChatMessage[], botId: string, chatId: string) {
  const turns: { role: "assistant" | "user"; content: string }[] = [];
  for (const msg of history) {
    if (msg.chatId !== chatId) continue;
    if (msg.senderType === "user" && msg.apiRecipients?.includes(botId)) {
      const quote = msg.replyTo?.excerpt;
      turns.push({ role: "user", content: quote ? "引用：\n" + quote + "\n\n" + msg.text : msg.text });
    } else if (msg.senderType === "bot" && msg.botId === botId) {
      turns.push({ role: "assistant", content: msg.text });
    }
  }
  const recent = turns.slice(-21);
  if (recent[0]?.role === "assistant") recent.shift();
  return recent;
}
