import test from "node:test";
import assert from "node:assert/strict";
import {
  BUILT_IN_QUICK_SNIPPETS,
  buildForkedTopicMessages,
  buildPinnedSummaryMarkdown,
  normalizeGroupsState,
  reorderById,
} from "../src/services/workspace.ts";

test("normalizeGroupsState migrates legacy single group and preserves custom groups", () => {
  const legacyGroup = {
    id: "default",
    name: "核心群",
    botIds: ["b1", "b2"],
    mode: "mention",
    maxTurns: 4,
  };
  const projects = [
    {
      id: "p1",
      groupId: "default",
      name: "App",
      workDir: "",
      background: "",
      writeDirs: [],
      archived: false,
      createdAt: "2026-12-18T00:00:00Z",
      updatedAt: "2026-12-18T00:00:00Z",
    },
    {
      id: "p2",
      groupId: "grp_arch",
      name: "Arch",
      workDir: "",
      background: "",
      writeDirs: [],
      archived: false,
      createdAt: "2026-12-18T00:00:00Z",
      updatedAt: "2026-12-18T00:00:00Z",
    },
    {
      id: "p_dm",
      groupId: "dm:b1",
      name: "Private",
      workDir: "",
      background: "",
      writeDirs: [],
      archived: false,
      createdAt: "2026-12-18T00:00:00Z",
      updatedAt: "2026-12-18T00:00:00Z",
    },
  ];

  const migrated = normalizeGroupsState(legacyGroup, undefined, projects);
  assert.equal(migrated.length, 2);
  assert.equal(migrated[0].id, "default");
  assert.equal(migrated[0].name, "核心群");
  assert.equal(migrated[1].id, "grp_arch");

  const multi = normalizeGroupsState(
    legacyGroup,
    [
      { id: "grp_a", name: "架构评审", botIds: ["b1"], mode: "mention", maxTurns: 4 },
      { id: "grp_a", name: "重复", botIds: [], mode: "mention", maxTurns: 4 },
      { id: "grp_b", name: "日常排障", botIds: ["b2"], mode: "mention", maxTurns: 4 },
    ],
    [],
  );
  assert.deepEqual(
    multi.map((g) => g.id),
    ["grp_a", "grp_b", "default"],
  );
});

test("buildForkedTopicMessages truncates up to target message, resets seqId, and remaps replyTo", () => {
  let seq = 0;
  const msgs = [
    {
      id: "m1",
      chatId: "chat_old",
      senderType: "user",
      senderName: "你",
      text: "问题一",
      seqId: 10,
      createdAt: "2026-12-18T01:00:00Z",
    },
    {
      id: "m2",
      chatId: "chat_old",
      senderType: "bot",
      botId: "b1",
      senderName: "Codex",
      text: "回答一",
      seqId: 11,
      pinned: true,
      replyTo: { messageId: "m1", senderName: "你", excerpt: "问题一" },
      createdAt: "2026-12-18T01:01:00Z",
    },
    {
      id: "m3",
      chatId: "chat_old",
      senderType: "user",
      senderName: "你",
      text: "不应被复制到分支",
      seqId: 12,
      createdAt: "2026-12-18T01:02:00Z",
    },
  ];

  const forked = buildForkedTopicMessages(msgs, "m2", "chat_new", () => `f_${++seq}`);
  assert.ok(forked);
  assert.equal(forked.length, 2);
  assert.equal(forked[0].id, "f_1");
  assert.equal(forked[0].chatId, "chat_new");
  assert.equal(forked[0].seqId, 0);
  assert.equal(forked[1].id, "f_2");
  assert.equal(forked[1].pinned, true);
  assert.equal(forked[1].replyTo?.messageId, "f_1");
  assert.equal(buildForkedTopicMessages(msgs, "missing", "chat_new", () => "x"), null);
});

test("buildPinnedSummaryMarkdown and reorderById behave deterministically", () => {
  const md = buildPinnedSummaryMarkdown("架构讨论", [
    {
      id: "p1",
      chatId: "c1",
      senderType: "bot",
      senderName: "DeepSeek",
      text: "采用 SQLite WAL + 设备级增量流。",
      pinned: true,
      createdAt: "2026-12-18T08:30:00Z",
    },
  ]);
  assert.ok(md.includes("架构讨论"));
  assert.ok(md.includes("DeepSeek"));
  assert.ok(md.includes("SQLite WAL"));

  assert.equal(BUILT_IN_QUICK_SNIPPETS.length >= 4, true);
  const list = [{ id: "a" }, { id: "b" }, { id: "c" }];
  assert.deepEqual(
    reorderById(list, "b", "up").map((x) => x.id),
    ["b", "a", "c"],
  );
  assert.deepEqual(
    reorderById(list, "b", "down").map((x) => x.id),
    ["a", "c", "b"],
  );
  assert.deepEqual(
    reorderById(list, "a", "up").map((x) => x.id),
    ["a", "b", "c"],
  );
});
