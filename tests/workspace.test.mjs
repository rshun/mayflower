import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  BUILT_IN_QUICK_SNIPPETS,
  buildForkedTopicMessages,
  buildPinnedSummaryMarkdown,
  computeRemovedGroupBotIds,
  evaluateTargetContextSync,
  findRegenerateTriggerUserMessage,
  isBotBusyInChat,
  isChatTargetStillAlive,
  migrateActiveTargetOnGroupDelete,
  normalizeGroupsState,
  pruneGroupBotIds,
  reorderById,
  resolveChatGroupId,
  resolveLiveDispatchableBot,
  selectContextSyncBots,
  validateChatDispatchTarget,
  validateOpenCodeBuildContext,
} from "../src/services/workspace.ts";
import {
  acquireProjectWriteLock,
  getProjectWriteLocks,
  releaseProjectWriteLock,
} from "../src/utils/nativeBridge.ts";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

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

test("BUG-01 & BUG-03: selectContextSyncBots isolates non-members and evaluateTargetContextSync blocks failed targets", () => {
  const bots = [
    { id: "b_member", name: "MemberBot", avatar: "🤖", color: "#111", host: "127.0.0.1", port: 18791, token: "t1", enabled: true },
    { id: "b_outsider", name: "OutsiderBot", avatar: "👾", color: "#222", host: "127.0.0.1", port: 18792, token: "t2", enabled: true },
    {
      id: "b_api",
      name: "ApiBot",
      avatar: "⚡",
      color: "#333",
      host: "127.0.0.1",
      port: 0,
      token: "",
      enabled: true,
      api: { provider: "codex", keyEnv: "", model: "", handle: "codex" },
    },
  ];
  const groups = [
    { id: "grp_a", name: "Group A", botIds: ["b_member", "b_api"], mode: "mention", maxTurns: 4 },
    { id: "grp_b", name: "Group B", botIds: ["b_outsider"], mode: "mention", maxTurns: 4 },
  ];

  // BUG-01: Opening a topic in grp_a never includes b_outsider or API bots
  const grpASync = selectContextSyncBots({
    bots,
    groups,
    projectGroupId: "grp_a",
  });
  assert.equal(grpASync.targetGroup?.id, "grp_a");
  assert.deepEqual(
    grpASync.eligibleBots.map((b) => b.id),
    ["b_member"],
  );

  // Even if onStatusChange passes onlyBotIds: ["b_outsider"], outsider is rejected for grp_a
  const outsiderReconnect = selectContextSyncBots({
    bots,
    groups,
    projectGroupId: "grp_a",
    onlyBotIds: ["b_outsider"],
  });
  assert.deepEqual(outsiderReconnect.eligibleBots, []);

  // Private DM chat only selects the DM owner
  const dmSync = selectContextSyncBots({
    bots,
    groups,
    projectGroupId: "dm:b_outsider",
  });
  assert.deepEqual(
    dmSync.eligibleBots.map((b) => b.id),
    ["b_outsider"],
  );

  // BUG-03: Target bot sync failure or offline status must return ok: false with bot names
  const allOk = evaluateTargetContextSync({
    requiredBotIds: ["b_member"],
    syncedOnlineBotIds: ["b_member"],
    failedBotIds: [],
    bots,
  });
  assert.equal(allOk.ok, true);
  assert.deepEqual(allOk.failedBotNames, []);

  const targetRejected = evaluateTargetContextSync({
    requiredBotIds: ["b_member"],
    syncedOnlineBotIds: ["b_member"],
    failedBotIds: ["b_member"],
    bots,
  });
  assert.equal(targetRejected.ok, false);
  assert.deepEqual(targetRejected.failedBotNames, ["MemberBot"]);

  const targetSkippedOffline = evaluateTargetContextSync({
    requiredBotIds: ["b_member", "b_outsider"],
    syncedOnlineBotIds: ["b_member"],
    failedBotIds: [],
    bots,
  });
  assert.equal(targetSkippedOffline.ok, false);
  assert.deepEqual(targetSkippedOffline.failedBotNames, ["OutsiderBot"]);
});

test("BUG-02: resolveChatGroupId pins chat to its owning group regardless of active UI group switch", () => {
  const groups = [{ id: "grp_a" }, { id: "grp_b" }];
  const requirements = [
    { chatId: "grp:grp_a:p1:r1", groupId: "grp_a" },
    { chatId: "grp:grp_b:p2:r2", groupId: "grp_b" },
  ];

  // Even when fallbackGroupId (active group in UI) switches to grp_b, r1 stays pinned to grp_a
  assert.equal(resolveChatGroupId("grp:grp_a:p1:r1", requirements, groups, "grp_b"), "grp_a");
  assert.equal(resolveChatGroupId("grp:grp_b:p2:r2", requirements, groups, "grp_a"), "grp_b");
  assert.equal(resolveChatGroupId("dm:bot_1", requirements, groups, "grp_a"), null);
  // Chat ID prefix fallback if requirement list hasn't indexed yet
  assert.equal(resolveChatGroupId("grp:grp_a:p9:r9", [], groups, "grp_b"), "grp_a");
});

test("BUG-04, BUG-05, BUG-06: group delete target migration, multi-group bot pruning, and queued bot liveness check", () => {
  // BUG-04: Active requirement target in deleted group migrates to fallbackGroupId
  const activeInDeleted = {
    kind: "requirement",
    groupId: "grp_del",
    projectId: "p1",
    requirementId: "r1",
    chatId: "grp:grp_del:p1:r1",
  };
  const migratedTarget = migrateActiveTargetOnGroupDelete(activeInDeleted, "grp_del", "default");
  assert.equal(migratedTarget?.kind, "requirement");
  if (migratedTarget?.kind === "requirement") {
    assert.equal(migratedTarget.groupId, "default");
    assert.equal(migratedTarget.requirementId, "r1");
  }
  const untouchedDm = { kind: "dm", botId: "b1", chatId: "dm:b1" };
  assert.deepEqual(migrateActiveTargetOnGroupDelete(untouchedDm, "grp_del", "default"), untouchedDm);

  // BUG-05: Deleting a bot prunes its ID across all groups (plus cleans any stale orphan IDs)
  const groups = [
    { id: "g1", name: "G1", botIds: ["b1", "b2", "ghost"], mode: "mention", maxTurns: 4 },
    { id: "g2", name: "G2", botIds: ["b2", "b3"], mode: "mention", maxTurns: 4 },
    { id: "g3", name: "G3", botIds: ["b2"], mode: "mention", maxTurns: 4 },
  ];
  const validAfterDelete = new Set(["b1", "b3"]);
  const pruned = pruneGroupBotIds(groups, validAfterDelete, "b2");
  assert.deepEqual(pruned.map((g) => g.botIds), [["b1"], ["b3"], []]);

  // BUG-06: Queued bot must exist, remain enabled, stay online, and still belong to target group
  const liveBots = [
    { id: "b1", name: "Bot1", avatar: "🤖", color: "#111", host: "127.0.0.1", port: 18791, token: "", enabled: true },
    { id: "b_disabled", name: "Disabled", avatar: "🤖", color: "#111", host: "127.0.0.1", port: 18792, token: "", enabled: false },
  ];
  const liveGroups = [{ id: "g1", name: "G1", botIds: ["b1"], mode: "mention", maxTurns: 4 }];
  assert.equal(
    resolveLiveDispatchableBot({
      botId: "b1",
      isPrivate: false,
      targetGroupId: "g1",
      bots: liveBots,
      groups: liveGroups,
      isOnline: () => true,
    })?.id,
    "b1",
  );
  // Deleted bot -> null
  assert.equal(
    resolveLiveDispatchableBot({
      botId: "b_deleted",
      isPrivate: false,
      targetGroupId: "g1",
      bots: liveBots,
      groups: liveGroups,
      isOnline: () => true,
    }),
    null,
  );
  // Disabled while queued -> null
  assert.equal(
    resolveLiveDispatchableBot({
      botId: "b_disabled",
      isPrivate: true,
      bots: liveBots,
      groups: liveGroups,
      isOnline: () => true,
    }),
    null,
  );
  // Removed from group g1 while queued -> null
  assert.equal(
    resolveLiveDispatchableBot({
      botId: "b1",
      isPrivate: false,
      targetGroupId: "g1",
      bots: liveBots,
      groups: [{ id: "g1", name: "G1", botIds: [], mode: "mention", maxTurns: 4 }],
      isOnline: () => true,
    }),
    null,
  );
});

test("BUG-07 & Agy ReadFile source guards remain wired in BotModal.vue, workbench.ts, and direct.rs", () => {
  const botModalSrc = fs.readFileSync(
    path.join(__dirname, "../src/components/BotModal.vue"),
    "utf8",
  );
  assert.match(
    botModalSrc,
    /function applyLocalProbeSelection[\s\S]*?mode\.value = svc\.provider;\s*providerChoice\.value = svc\.provider;/,
    "applyLocalProbeSelection must synchronize providerChoice.value with svc.provider",
  );
  assert.match(
    botModalSrc,
    /function applyCompatibleVendorPreset[\s\S]*?providerChoice\.value = preset\.id as UiProviderChoice;/,
    "applyCompatibleVendorPreset must synchronize providerChoice.value with preset.id",
  );

  const workbenchSrc = fs.readFileSync(
    path.join(__dirname, "../src/stores/workbench.ts"),
    "utf8",
  );
  assert.ok(!workbenchSrc.includes("group.value.botIds = group.value.botIds.filter"));
  assert.ok(workbenchSrc.includes("migrateActiveTargetOnGroupDelete("));
  assert.ok(workbenchSrc.includes("pruneGroupBotIds("));
  assert.ok(workbenchSrc.includes("resolveLiveDispatchableBot("));

  const directRustSrc = fs.readFileSync(
    path.join(__dirname, "../src-tauri/src/direct.rs"),
    "utf8",
  );
  assert.ok(directRustSrc.includes("strip_windows_verbatim_prefix"));
  assert.ok(directRustSrc.includes('cmd.arg("--add-dir").arg(dir)'));
  assert.ok(directRustSrc.includes("print_timeout"));
  assert.ok(directRustSrc.includes("is_file_read_tool_blocked"));
});

test("v0.9.6 residual edge cases: deleted topic liveness, group delete differential bot revocation, and edit-mode quick pill sync", () => {
  const bots = [
    { id: "b1", name: "Bot1", avatar: "🤖", color: "#111", host: "127.0.0.1", port: 18791, token: "", enabled: true },
    { id: "b2", name: "Bot2", avatar: "🤖", color: "#222", host: "127.0.0.1", port: 18792, token: "", enabled: true },
  ];
  const groups = [{ id: "g1", name: "G1", botIds: ["b1", "b2"], mode: "mention", maxTurns: 4 }];
  const aliveReqs = [
    { chatId: "grp:g1:proj:p1:req:r1" },
    { chatId: "dm:b1:proj:p_priv:req:r_priv" },
  ];

  // Residual ①: group topic, private-project topic, and root DM liveness
  assert.equal(isChatTargetStillAlive({ chatId: "grp:g1:proj:p1:req:r1", requirements: aliveReqs, bots }), true);
  assert.equal(isChatTargetStillAlive({ chatId: "grp:g1:proj:p1:req:r_deleted", requirements: aliveReqs, bots }), false);
  assert.equal(isChatTargetStillAlive({ chatId: "dm:b1:proj:p_priv:req:r_priv", requirements: aliveReqs, bots }), true);
  assert.equal(isChatTargetStillAlive({ chatId: "dm:b1:proj:p_priv:req:r_priv_del", requirements: aliveReqs, bots }), false);
  assert.equal(isChatTargetStillAlive({ chatId: "dm:b1", requirements: aliveReqs, bots }), true);
  assert.equal(isChatTargetStillAlive({ chatId: "dm:b_missing", requirements: aliveReqs, bots }), false);

  // When topic was deleted mid-queue, resolveLiveDispatchableBot returns null even if bot & group are alive
  assert.equal(
    resolveLiveDispatchableBot({
      botId: "b1",
      isPrivate: false,
      targetGroupId: "g1",
      chatId: "grp:g1:proj:p1:req:r_deleted",
      requirements: aliveReqs,
      bots,
      groups,
      isOnline: () => true,
    }),
    null,
  );
  assert.equal(
    resolveLiveDispatchableBot({
      botId: "b1",
      isPrivate: false,
      targetGroupId: "g1",
      chatId: "grp:g1:proj:p1:req:r1",
      requirements: aliveReqs,
      bots,
      groups,
      isOnline: () => true,
    })?.id,
    "b1",
  );

  // Residual ②: computeRemovedGroupBotIds identifies differential bots when deleting/updating a group
  assert.deepEqual(computeRemovedGroupBotIds(["b1", "b2", "b3", "b2"], ["b1", "b4"]), ["b2", "b3"]);
  assert.deepEqual(computeRemovedGroupBotIds(["b1"], ["b1", "b2"]), []);

  // Source guards for abortChatExecution, deleteGroup revocation + full resync, and BotModal edit-mode pill sync
  const workbenchSrc = fs.readFileSync(
    path.join(__dirname, "../src/stores/workbench.ts"),
    "utf8",
  );
  assert.match(
    workbenchSrc,
    /async function deleteRequirement[\s\S]*?abortChatExecution\(req\.chatId,\s*req\.groupId\);/,
    "deleteRequirement must abort active and queued chat executions",
  );
  assert.match(
    workbenchSrc,
    /async function deleteProject[\s\S]*?abortChatExecution\(req\.chatId,\s*req\.groupId\);/,
    "deleteProject must abort active and queued chat executions for all project topics",
  );
  assert.match(
    workbenchSrc,
    /async function deleteGroup[\s\S]*?revokeRemovedLocalBotsFromRequirements\(removedBotIds,\s*migratedReqsBefore,\s*target\.mode\)[\s\S]*?migratedReqIdSet\.has\(r\.id\)/,
    "deleteGroup must revoke differential local bots and resync all migrated requirements",
  );

  const botModalSrc = fs.readFileSync(
    path.join(__dirname, "../src/components/BotModal.vue"),
    "utf8",
  );
  assert.match(
    botModalSrc,
    /function handleQuickVendorPillClick[\s\S]*?else\s*\{\s*providerChoice\.value = vp\.id as UiProviderChoice;\s*\}/,
    "editingBot quick pill click must synchronize providerChoice without overwriting custom bot identity",
  );
  assert.ok(botModalSrc.includes("syncCompatibleProviderChoiceByUrl("));
});

test("BUG-08 & BUG-10: validateChatDispatchTarget and findRegenerateTriggerUserMessage block removed group bots and missing triggers", () => {
  const bots = [
    {
      id: "api_in",
      name: "ApiInGroup",
      avatar: "🤖",
      color: "#111",
      host: "127.0.0.1",
      port: 0,
      token: "",
      enabled: true,
      api: { provider: "deepseek", model: "deepseek-chat", keyEnv: "DEEPSEEK_API_KEY", handle: "api_in" },
    },
    {
      id: "api_removed",
      name: "ApiRemovedFromGroup",
      avatar: "🤖",
      color: "#222",
      host: "127.0.0.1",
      port: 0,
      token: "",
      enabled: true,
      api: { provider: "deepseek", model: "deepseek-chat", keyEnv: "DEEPSEEK_API_KEY", handle: "api_out" },
    },
    {
      id: "local_in",
      name: "LocalInGroup",
      avatar: "🛠️",
      color: "#333",
      host: "127.0.0.1",
      port: 18791,
      token: "",
      enabled: true,
    },
    {
      id: "local_removed",
      name: "LocalRemovedFromGroup",
      avatar: "🛠️",
      color: "#444",
      host: "127.0.0.1",
      port: 18792,
      token: "",
      enabled: true,
    },
  ];
  const groups = [{ id: "g1", name: "核心群", botIds: ["api_in", "local_in"], mode: "mention", maxTurns: 4 }];
  const projects = [
    {
      id: "p1",
      groupId: "g1",
      name: "Mayflower",
      icon: "🌸",
      workDir: "/repo/mayflower",
      background: "",
      writeDirs: ["/repo/mayflower"],
      createdAt: "2026-12-19T00:00:00Z",
    },
    {
      id: "p_priv",
      groupId: "dm:api_in",
      name: "PrivateProj",
      icon: "🔒",
      workDir: "/repo/priv",
      background: "",
      writeDirs: [],
      createdAt: "2026-12-19T00:00:00Z",
    },
  ];
  const requirements = [
    {
      id: "r1",
      groupId: "g1",
      projectId: "p1",
      title: "Topic 1",
      chatId: "grp:g1:proj:p1:req:r1",
      status: "in_progress",
      createdAt: "2026-12-19T00:00:00Z",
    },
    {
      id: "r_priv",
      groupId: "dm:api_in",
      projectId: "p_priv",
      title: "Private Topic",
      chatId: "dm:api_in:proj:p_priv:req:r_priv",
      status: "in_progress",
      createdAt: "2026-12-19T00:00:00Z",
    },
  ];

  // BUG-08: Removed group API bot cannot regenerate even though globally enabled & online
  const removedRegen = validateChatDispatchTarget({
    botId: "api_removed",
    chatId: "grp:g1:proj:p1:req:r1",
    bots,
    groups,
    requirements,
    projects,
    isOnline: () => true,
    requireApiBot: true,
  });
  assert.equal(removedRegen.ok, false);
  if (!removedRegen.ok) assert.equal(removedRegen.reason, "not_member");

  // Active group API bot succeeds
  const validRegen = validateChatDispatchTarget({
    botId: "api_in",
    chatId: "grp:g1:proj:p1:req:r1",
    bots,
    groups,
    requirements,
    projects,
    isOnline: () => true,
    requireApiBot: true,
  });
  assert.equal(validRegen.ok, true);

  // Private topic rejects other bots
  const wrongDmOwner = validateChatDispatchTarget({
    botId: "api_removed",
    chatId: "dm:api_in:proj:p_priv:req:r_priv",
    bots,
    groups,
    requirements,
    projects,
    isOnline: () => true,
    requireApiBot: true,
  });
  assert.equal(wrongDmOwner.ok, false);
  if (!wrongDmOwner.ok) assert.equal(wrongDmOwner.reason, "not_member");

  // BUG-10: Removed group local bot cannot execute historical inline button callback
  const removedBtn = validateChatDispatchTarget({
    botId: "local_removed",
    chatId: "grp:g1:proj:p1:req:r1",
    bots,
    groups,
    requirements,
    projects,
    isOnline: () => true,
    requireLocalBot: true,
  });
  assert.equal(removedBtn.ok, false);
  if (!removedBtn.ok) assert.equal(removedBtn.reason, "not_member");

  // BUG-10: Broken/deleted project or mismatched project-topic groupId blocks inline button callback
  const brokenProjBtn = validateChatDispatchTarget({
    botId: "local_in",
    chatId: "grp:g1:proj:p1:req:r1",
    bots,
    groups,
    requirements,
    projects: [],
    isOnline: () => true,
    requireLocalBot: true,
  });
  assert.equal(brokenProjBtn.ok, false);
  if (!brokenProjBtn.ok) assert.equal(brokenProjBtn.reason, "invalid_topic_context");

  // Trigger user message lookup stops at context_divider and ignores deleted user prompts
  const msgs = [
    { id: "u1", chatId: "c1", senderType: "user", senderName: "你", text: "第一问", createdAt: "t1" },
    { id: "b1", chatId: "c1", botId: "api_in", senderType: "bot", senderName: "AI", text: "第一答", createdAt: "t2" },
    { id: "div1", chatId: "c1", kind: "context_divider", senderType: "system", senderName: "系统", text: "分隔", createdAt: "t3" },
    { id: "u2_del", chatId: "c1", senderType: "user", senderName: "你", text: "已删提问", deletedAt: "t4_del", createdAt: "t4" },
    { id: "b2", chatId: "c1", botId: "api_in", senderType: "bot", senderName: "AI", text: "孤儿回复", createdAt: "t5" },
  ];
  assert.equal(findRegenerateTriggerUserMessage(msgs, "b1")?.id, "u1");
  assert.equal(findRegenerateTriggerUserMessage(msgs, "b2"), null);
});

test("BUG-09, BUG-11, BUG-12: OpenCode build lock mutex, attachment upload failure lock rollback, and queued bot busy guard", async () => {
  const openCodeBuildBot = {
    id: "oc_build",
    api: { provider: "opencode", model: "", handle: "opencode", directMode: "build" },
  };
  const openCodePlanBot = {
    id: "oc_plan",
    api: { provider: "opencode", model: "", handle: "opencode_plan", directMode: "plan" },
  };
  const projects = [
    {
      id: "proj_lock",
      groupId: "g1",
      name: "LockedRepo",
      icon: "🦀",
      workDir: "/workspace/locked-repo",
      background: "",
      writeDirs: ["/workspace/locked-repo"],
      createdAt: "2026-12-19T00:00:00Z",
    },
    {
      id: "proj_noworkdir",
      groupId: "g1",
      name: "NoDirRepo",
      icon: "📁",
      workDir: "   ",
      background: "",
      writeDirs: [],
      createdAt: "2026-12-19T00:00:00Z",
    },
  ];
  const requirements = [
    {
      id: "req_a",
      groupId: "g1",
      projectId: "proj_lock",
      title: "话题 A",
      chatId: "grp:g1:proj:proj_lock:req:req_a",
      status: "in_progress",
      createdAt: "2026-12-19T00:00:00Z",
    },
    {
      id: "req_b",
      groupId: "g1",
      projectId: "proj_lock",
      title: "话题 B",
      chatId: "grp:g1:proj:proj_lock:req:req_b",
      status: "in_progress",
      createdAt: "2026-12-19T00:00:00Z",
    },
    {
      id: "req_nodir",
      groupId: "g1",
      projectId: "proj_noworkdir",
      title: "无目录话题",
      chatId: "grp:g1:proj:proj_noworkdir:req:req_nodir",
      status: "in_progress",
      createdAt: "2026-12-19T00:00:00Z",
    },
  ];

  // BUG-09: OpenCode build requires bound workDir topic; plan mode does not require write lock
  assert.deepEqual(
    validateOpenCodeBuildContext({
      bot: openCodePlanBot,
      chatId: "dm:oc_plan",
      requirements,
      projects,
    }),
    { needsLock: false, ok: true },
  );
  assert.deepEqual(
    validateOpenCodeBuildContext({
      bot: openCodeBuildBot,
      chatId: "dm:oc_build",
      requirements,
      projects,
    }),
    { needsLock: true, ok: false, reason: "missing_workdir" },
  );
  assert.deepEqual(
    validateOpenCodeBuildContext({
      bot: openCodeBuildBot,
      chatId: "grp:g1:proj:proj_noworkdir:req:req_nodir",
      requirements,
      projects,
    }),
    { needsLock: true, ok: false, reason: "missing_workdir" },
  );
  const validBuildCtx = validateOpenCodeBuildContext({
    bot: openCodeBuildBot,
    chatId: "grp:g1:proj:proj_lock:req:req_b",
    requirements,
    projects,
  });
  assert.equal(validBuildCtx.ok, true);
  assert.equal(validBuildCtx.needsLock, true);

  // BUG-09 & BUG-11: Cross-topic write lock blocks Topic B regenerate while Topic A holds lock; rollback releases cleanly
  await releaseProjectWriteLock("proj_lock", "*");
  const lockA = await acquireProjectWriteLock("proj_lock", "req_a", "话题 A", false);
  assert.equal(lockA.acquired, true);

  // Same topic re-entrant lock acquisition (e.g. sendChatMessage -> runApiTurn) succeeds
  const reentrantA = await acquireProjectWriteLock("proj_lock", "req_a", "话题 A", false);
  assert.equal(reentrantA.acquired, true);

  // Topic B attempting regenerate while Topic A holds lock is rejected
  const blockedB = await acquireProjectWriteLock("proj_lock", "req_b", "话题 B", false);
  assert.equal(blockedB.acquired, false);
  assert.equal(blockedB.holder?.requirement_id, "req_a");

  // Simulate BUG-11 attachment upload failure cleanup releasing Topic A's lock
  await releaseProjectWriteLock("proj_lock", "req_a");
  assert.equal((await getProjectWriteLocks()).some((l) => l.project_id === "proj_lock"), false);

  // After rollback release, Topic B immediately acquires the project write lock without residue
  const unblockedB = await acquireProjectWriteLock("proj_lock", "req_b", "话题 B", false);
  assert.equal(unblockedB.acquired, true);
  await releaseProjectWriteLock("proj_lock", "req_b");

  // BUG-12: Queued bot (not yet in apiPending) is detected as busy and blocked from duplicate regenerate
  const apiPending = new Map([["bot_a:chat_1", "req_1"]]);
  const queuedBotIds = new Set(["bot_b"]);
  assert.equal(
    isBotBusyInChat({ botId: "bot_a", chatId: "chat_1", apiPendingKeys: apiPending, queuedBotIds }),
    true,
  );
  assert.equal(
    isBotBusyInChat({ botId: "bot_b", chatId: "chat_1", apiPendingKeys: apiPending, queuedBotIds }),
    true,
  );
  assert.equal(
    isBotBusyInChat({ botId: "bot_c", chatId: "chat_1", apiPendingKeys: apiPending, queuedBotIds }),
    false,
  );

  // Source wiring guards across MessageList.vue and workbench.ts for BUG-08..BUG-13
  const msgListSrc = fs.readFileSync(
    path.join(__dirname, "../src/components/MessageList.vue"),
    "utf8",
  );
  assert.ok(
    msgListSrc.includes("function canRegenerateSameBot") &&
      msgListSrc.includes("store.chatBots.some((b) => b.id === msg.botId && b.api"),
    "MessageList.vue must gate same-bot regenerate button on store.chatBots membership",
  );

  const workbenchSrc = fs.readFileSync(
    path.join(__dirname, "../src/stores/workbench.ts"),
    "utf8",
  );
  assert.match(
    workbenchSrc,
    /async function runApiTurn[\s\S]*?validateChatDispatchTarget\([\s\S]*?validateOpenCodeBuildContext\([\s\S]*?acquireManagedWriteLock\([\s\S]*?if \(plan\.cutoffMissing \|\| !plan\.turns\.some\(\(turn\) => turn\.role === "user"\)\)/,
    "runApiTurn must enforce membership, OpenCode build lock, and missing-cutoff abort",
  );
  assert.match(
    workbenchSrc,
    /try\s*\{[\s\S]*?conn\.uploadAttachment\(f\)[\s\S]*?await appendAndPersistMessage\(localMsg\);[\s\S]*?\}\s*catch\s*\(err\)\s*\{[\s\S]*?await sendLockGuard\.release\(\);/,
    "sendChatMessage must roll back acquired write lock when attachment upload or message persistence throws",
  );
  assert.match(
    workbenchSrc,
    /async function clickInlineButton[\s\S]*?validateChatDispatchTarget\([\s\S]*?requireLocalBot:\s*true[\s\S]*?syncRequirementContextDetailed\(req\.id,\s*\[msg\.botId\]\)/,
    "clickInlineButton must validate group membership, topic/project integrity, and context sync before sending callback",
  );
  assert.match(
    workbenchSrc,
    /async function regenerateBotMessage[\s\S]*?validateChatDispatchTarget\([\s\S]*?isBotBusyInChat\([\s\S]*?findRegenerateTriggerUserMessage\([\s\S]*?runApiTurn\(bot,\s*cid,\s*\{\s*cutoffMessageId:\s*triggerUserMsg\.id\s*\}\)/,
    "regenerateBotMessage must enforce membership, queue/running busy check, and original prompt cutoffMessageId",
  );
});
