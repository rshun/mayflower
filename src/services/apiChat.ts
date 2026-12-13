import type { ApiProfile, ChatMessage } from "@/types/workbench";

export const directEngines = {
  codex: "Codex", antigravity: "Antigravity", grok: "Grok", opencode: "OpenCode",
} as const;

export function isDirect(provider: string): provider is keyof typeof directEngines {
  return Object.hasOwn(directEngines, provider);
}

export function apiProfileError(profile: ApiProfile): string {
  if (!/^[a-z][a-z0-9_-]{1,31}$/.test(profile.handle)) {
    return "点名标识用 2–32 位小写字母、数字、下划线或短横线，首位为字母";
  }
  if (isDirect(profile.provider)) return "";
  if (!profile.model.trim() || profile.model.length > 200) return "请填写模型名称";
  if (!/^[A-Z][A-Z0-9_]*_API_KEY$/.test(profile.keyEnv) || profile.keyEnv.length > 100) {
    return "请填写以 _API_KEY 结尾的大写环境变量名，不要粘贴密钥";
  }
  if (profile.provider === "compatible" && profile.keyEnv === "DEEPSEEK_API_KEY") {
    return "DEEPSEEK_API_KEY 仅用于 DeepSeek 官方预设";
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
