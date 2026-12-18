import type {
  ChatMessage,
  DefaultGroupConfig,
  ProjectItem,
} from "../types/workbench.ts";

export interface BuiltInQuickSnippet {
  id: string;
  titleZh: string;
  titleEn: string;
  content: string;
}

export const BUILT_IN_QUICK_SNIPPETS: BuiltInQuickSnippet[] = [
  {
    id: "snip-review",
    titleZh: "🔍 代码严谨评审",
    titleEn: "🔍 Rigorous Code Review",
    content: "请从正确性、边界条件、性能与安全四个维度逐条评审以上改动，只列实质风险与最小修复方案。",
  },
  {
    id: "snip-root-cause",
    titleZh: "🩺 根因定位与最小修复",
    titleEn: "🩺 Root Cause & Minimal Fix",
    content: "请先分析根因与触发路径，再给出影响面最小的修改方案及验证步骤；不要做无关重构。",
  },
  {
    id: "snip-concise-plan",
    titleZh: "🧭 结构化对比结论",
    titleEn: "🧭 Structured Comparison",
    content: "请用「结论 → 方案对比表 → 风险与回滚」三段简洁输出，去掉客套与重复说明。",
  },
  {
    id: "snip-unit-tests",
    titleZh: "🧪 补充边界单元测试",
    titleEn: "🧪 Add Edge-Case Tests",
    content: "请针对核心分支与异常边界补充最小可运行单元测试，不要引入额外依赖。",
  },
];

export function normalizeGroupsState(
  loadedGroup: DefaultGroupConfig | undefined,
  loadedGroups: DefaultGroupConfig[] | undefined,
  projects: ProjectItem[],
): DefaultGroupConfig[] {
  const seen = new Set<string>();
  const out: DefaultGroupConfig[] = [];

  const pushClean = (raw: DefaultGroupConfig | undefined, fallbackId?: string) => {
    if (!raw || typeof raw !== "object") return;
    const id = (raw.id || fallbackId || "").trim();
    if (!id || seen.has(id)) return;
    seen.add(id);
    out.push({
      id,
      name: (raw.name || "").trim() || "群聊",
      botIds: Array.isArray(raw.botIds)
        ? raw.botIds.filter((b): b is string => typeof b === "string" && b.trim().length > 0)
        : [],
      mode: raw.mode === "sequential" || raw.mode === "broadcast" ? raw.mode : "mention",
      maxTurns: typeof raw.maxTurns === "number" && raw.maxTurns > 0 ? Math.round(raw.maxTurns) : 4,
      createdAt: raw.createdAt,
    });
  };

  if (Array.isArray(loadedGroups) && loadedGroups.length > 0) {
    for (const g of loadedGroups) {
      pushClean(g);
    }
  }
  if (loadedGroup) {
    pushClean(loadedGroup, "default");
  }
  if (out.length === 0) {
    out.push({
      id: "default",
      name: "群聊",
      botIds: [],
      mode: "mention",
      maxTurns: 4,
    });
    seen.add("default");
  }

  for (const proj of projects) {
    const gid = (proj.groupId || "").trim();
    if (!gid || gid.startsWith("dm:") || seen.has(gid)) continue;
    seen.add(gid);
    out.push({
      id: gid,
      name: gid === "default" ? "群聊" : `群聊 (${gid.slice(0, 6)})`,
      botIds: [...(out[0]?.botIds || [])],
      mode: "mention",
      maxTurns: 4,
    });
  }

  return out;
}

export function buildForkedTopicMessages(
  sourceMessages: ChatMessage[],
  forkUpToMessageId: string,
  newChatId: string,
  nextId: (prefix?: string) => string,
): ChatMessage[] | null {
  const active = sourceMessages.filter((m) => !m.deletedAt);
  const cutoffIdx = active.findIndex((m) => m.id === forkUpToMessageId);
  if (cutoffIdx < 0) return null;

  const slice = active.slice(0, cutoffIdx + 1);
  const idMap = new Map<string, string>();
  for (const m of slice) {
    idMap.set(m.id, nextId("msg"));
  }

  return slice.map((m) => {
    const mappedId = idMap.get(m.id) || nextId("msg");
    const mappedReply = m.replyTo
      ? {
          ...m.replyTo,
          messageId: idMap.get(m.replyTo.messageId) || m.replyTo.messageId,
        }
      : undefined;
    return {
      ...m,
      id: mappedId,
      chatId: newChatId,
      seqId: 0,
      replyTo: mappedReply,
      apiRecipients: m.apiRecipients ? [...m.apiRecipients] : undefined,
      apiRecipientHandles: m.apiRecipientHandles ? [...m.apiRecipientHandles] : undefined,
      attachments: m.attachments ? m.attachments.map((a) => ({ ...a })) : undefined,
      buttons: m.buttons ? m.buttons.map((row) => row.map((b) => ({ ...b }))) : undefined,
      reactions: m.reactions ? m.reactions.map((r) => ({ ...r })) : undefined,
    };
  });
}

export function buildPinnedSummaryMarkdown(
  topicTitle: string,
  pinnedMessages: ChatMessage[],
): string {
  const valid = pinnedMessages.filter((m) => !m.deletedAt && (m.summary?.trim() || m.text.trim()));
  if (valid.length === 0) return "";
  const header = `### 📌 来自「${topicTitle || "当前话题"}」的关键置顶记录（${valid.length} 条）`;
  const lines = valid.map((m, idx) => {
    const body = (m.summary?.trim() || m.text.trim()).replace(/\r\n/g, "\n");
    const clipped = body.length > 1200 ? `${body.slice(0, 1200)}\n…（已截断）` : body;
    return `${idx + 1}. **${m.senderName}**（${m.createdAt.slice(0, 16).replace("T", " ")}）：\n${clipped}`;
  });
  return `${header}\n\n${lines.join("\n\n")}`;
}

export function reorderById<T extends { id: string }>(
  items: T[],
  id: string,
  direction: "up" | "down",
): T[] {
  const idx = items.findIndex((item) => item.id === id);
  if (idx < 0) return [...items];
  const target = direction === "up" ? idx - 1 : idx + 1;
  if (target < 0 || target >= items.length) return [...items];
  const next = [...items];
  const [moved] = next.splice(idx, 1);
  next.splice(target, 0, moved);
  return next;
}
