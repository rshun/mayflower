import test from "node:test";
import assert from "node:assert/strict";
import {
  buildJudgeVerdictPrompt,
  groupMessagesForDisplay,
} from "../src/services/compare.ts";

function msg(partial) {
  return {
    id: partial.id || "m1",
    chatId: "c1",
    senderType: partial.senderType || "bot",
    senderName: partial.senderName || "BotA",
    text: partial.text || "hi",
    createdAt: partial.createdAt || "2026-12-17T00:00:00.000Z",
    ...partial,
  };
}

test("groupMessagesForDisplay groups consecutive multi-bot replies only in compareMode and skips dividers", () => {
  const list = [
    msg({ id: "u1", senderType: "user", senderName: "You", text: "Compare A vs B" }),
    msg({ id: "b1", senderType: "bot", senderName: "Claude", text: "Answer 1" }),
    msg({ id: "b2", senderType: "bot", senderName: "Codex", text: "Answer 2" }),
    msg({ id: "div", kind: "context_divider", senderType: "system", text: "Divider" }),
    msg({ id: "u2", senderType: "user", senderName: "You", text: "Single question" }),
    msg({ id: "b3", senderType: "bot", senderName: "Claude", text: "Solo answer" }),
  ];

  const timeline = groupMessagesForDisplay(list, false);
  assert.equal(timeline.length, 6);
  assert.ok(timeline.every((item) => item.kind === "single"));

  const compared = groupMessagesForDisplay(list, true);
  assert.equal(compared.length, 5);
  assert.equal(compared[0].kind, "single");
  assert.equal(compared[0].message.id, "u1");
  assert.equal(compared[1].kind, "compare_group");
  assert.equal(compared[1].replies.length, 2);
  assert.equal(compared[1].triggerUserMessage?.id, "u1");
  assert.equal(compared[2].kind, "single");
  assert.equal(compared[2].message.id, "div");
  assert.equal(compared[3].kind, "single");
  assert.equal(compared[3].message.id, "u2");
  assert.equal(compared[4].kind, "single");
  assert.equal(compared[4].message.id, "b3");
});

test("groupMessagesForDisplay keeps single bot reply ungrouped and builds bilingual judge prompts", () => {
  const list = [
    msg({ id: "u1", senderType: "user", senderName: "You", text: "Hello?" }),
    msg({ id: "b1", senderType: "bot", senderName: "BotA", text: "Alpha approach" }),
    msg({ id: "b2", senderType: "bot", senderName: "BotB", text: "Beta approach" }),
    msg({ id: "u2", senderType: "user", senderName: "You", text: "Solo?" }),
    msg({ id: "b3", senderType: "bot", senderName: "BotA", text: "Only one reply" }),
  ];
  const items = groupMessagesForDisplay(list, true);
  assert.equal(items.length, 4);
  assert.equal(items[1].kind, "compare_group");
  assert.equal(items[2].kind, "single");
  assert.equal(items[3].kind, "single");

  const zhPrompt = buildJudgeVerdictPrompt("Hello?", items[1].replies, "zh-CN");
  assert.ok(zhPrompt.includes("横向对比矩阵"));
  assert.ok(zhPrompt.includes("[BotA]"));
  assert.ok(zhPrompt.includes("[BotB]"));

  const enPrompt = buildJudgeVerdictPrompt("Hello?", items[1].replies, "en");
  assert.ok(enPrompt.includes("Comparison Matrix"));
  assert.ok(enPrompt.includes("Alpha approach"));
});
