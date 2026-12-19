import test from "node:test";
import assert from "node:assert/strict";
import {
  buildContextPlan,
  restorePromptImages,
  buildMeetingReportPrompt,
  compactPeerReplyText,
  estimateTextTokens,
  findActiveContextAnchor,
} from "../src/services/contextPipeline.ts";

const CHAT = "grp:g1:proj:p1:req:r1";

test("estimateTextTokens and compactPeerReplyText behave deterministically", () => {
  const cjk = "中文测试内容共十二个字";
  assert.equal(estimateTextTokens(cjk), Math.ceil(cjk.length / 1.5));
  assert.equal(estimateTextTokens("abcd".repeat(10)), 10);

  const manyLines = Array.from({ length: 20 }, (_, i) => `const x${i} = ${i};`).join("\n");
  const sample = `结论如下：\n\`\`\`ts\n${manyLines}\n\`\`\`\n请确认。`;
  const folded = compactPeerReplyText(sample);
  assert.equal(folded.compacted, true);
  assert.ok(folded.text.includes("[代码块已折叠 · ts · 共 20 行]"));
  assert.ok(folded.text.includes("结论如下："));
  assert.ok(!folded.text.includes("const x19 = 19;"));

  const longProse = "A".repeat(2_000);
  const clipped = compactPeerReplyText(longProse);
  assert.equal(clipped.compacted, true);
  assert.ok(clipped.text.includes("已省略中间 400 字符"));
});

test("FR-CTX-01 excludeFromContext removes noise from turns while preserving explicit replyTo lookup", () => {
  const history = [
    {
      id: "u1",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "先跑测试",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-17T01:00:00Z",
    },
    {
      id: "b_noise",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "STACK_TRACE_NOISE_99999",
      excludeFromContext: true,
      createdAt: "2026-12-17T01:01:00Z",
    },
    {
      id: "u2",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "忽略上面报错，继续下一步",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-17T01:02:00Z",
    },
  ];

  const plan = buildContextPlan(history, "bot_a", CHAT, { shareGroupContext: true });
  assert.equal(plan.breakdown.excludedCount, 1);
  assert.equal(plan.turns.some((t) => t.content.includes("STACK_TRACE_NOISE_99999")), false);

  // Explicit replyTo referencing the excluded message still brings it back for that question
  const withQuote = buildContextPlan(
    [
      ...history.slice(0, 2),
      {
        id: "u3",
        chatId: CHAT,
        senderType: "user",
        senderName: "我",
        text: "只解释这一条异常",
        replyTo: { messageId: "b_noise", senderName: "BotA", excerpt: "STACK_TRACE..." },
        apiRecipients: ["bot_a"],
        createdAt: "2026-12-17T01:03:00Z",
      },
    ],
    "bot_a",
    CHAT,
    { shareGroupContext: true },
  );
  assert.equal(withQuote.turns.some((t) => t.content.includes("STACK_TRACE_NOISE_99999")), true);
  assert.equal(withQuote.turns.some((t) => t.content.includes("先跑测试")), true);
});

test("FR-CTX-02 4A strategy keeps unread peer replies full, compacts earlier peers, and guides new bots", () => {
  const bigCode = Array.from({ length: 18 }, (_, i) => `line_${i}()`).join("\n");
  const history = [
    {
      id: "u1",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "第一轮讨论",
      apiRecipients: ["bot_a", "bot_b"],
      createdAt: "2026-12-17T01:00:00Z",
    },
    {
      id: "b_early_peer",
      chatId: CHAT,
      botId: "bot_b",
      senderType: "bot",
      senderName: "BotB",
      text: `早期大段代码：\n\`\`\`js\n${bigCode}\n\`\`\``,
      createdAt: "2026-12-17T01:01:00Z",
    },
    {
      id: "a_last",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "我当时记录的结论",
      createdAt: "2026-12-17T01:02:00Z",
    },
    {
      id: "u2",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "第二轮单独问 B",
      apiRecipients: ["bot_b"],
      createdAt: "2026-12-17T01:03:00Z",
    },
    {
      id: "b_unread_peer",
      chatId: CHAT,
      botId: "bot_b",
      senderType: "bot",
      senderName: "BotB",
      text: `未读大段代码：\n\`\`\`js\n${bigCode}\n\`\`\``,
      createdAt: "2026-12-17T01:04:00Z",
    },
    {
      id: "u3",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "@bota 综合评审一下",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-17T01:05:00Z",
    },
  ];

  const compactPlan = buildContextPlan(history, "bot_a", CHAT, {
    shareGroupContext: true,
    peerPolicy: "compact",
  });
  const combined = compactPlan.turns.map((t) => t.content).join("\n");
  assert.ok(combined.includes("[代码块已折叠 · js · 共 18 行]"));
  assert.ok(combined.includes("line_17()")); // unread peer reply stays full!
  assert.equal(compactPlan.breakdown.compactedPeerCount, 1);

  // New-joiner Bot C without anchor: latest 1 round full + earlier compacted + suggestReportForNewBot
  const newBotPlan = buildContextPlan(history, "bot_c", CHAT, {
    shareGroupContext: true,
    peerPolicy: "compact",
  });
  assert.equal(newBotPlan.breakdown.suggestReportForNewBot, true);

  // full vs latest_only
  const fullPlan = buildContextPlan(history, "bot_a", CHAT, {
    shareGroupContext: true,
    peerPolicy: "full",
  });
  assert.equal(fullPlan.breakdown.compactedPeerCount, 0);

  const latestOnlyPlan = buildContextPlan(history, "bot_a", CHAT, {
    shareGroupContext: true,
    peerPolicy: "latest_only",
  });
  const latestOnlyText = latestOnlyPlan.turns.map((t) => t.content).join("\n");
  assert.equal(latestOnlyText.includes("早期大段代码"), false);
  assert.ok(latestOnlyText.includes("未读大段代码"));
});

test("FR-CTX-03 anchor cards control truncation and buildMeetingReportPrompt handles 6-section & rolling mode", () => {
  const history = [
    {
      id: "u1",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "OLD_HISTORY_BEFORE_REPORT",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-17T01:00:00Z",
    },
    {
      id: "div_doc",
      chatId: CHAT,
      kind: "context_divider",
      senderType: "system",
      senderName: "系统",
      text: "会议报告（非锚点）",
      summary: "NON_ANCHOR_REPORT",
      useAsContextAnchor: false,
      createdAt: "2026-12-17T01:01:00Z",
    },
    {
      id: "u2",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "RECENT_AFTER_DOC",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-17T01:02:00Z",
    },
  ];

  // Non-anchor card does NOT break continuity
  const nonAnchor = buildContextPlan(history, "bot_a", CHAT, { shareGroupContext: true });
  assert.equal(nonAnchor.breakdown.hasActiveAnchor, false);
  assert.ok(nonAnchor.turns.some((t) => t.content.includes("OLD_HISTORY_BEFORE_REPORT")));

  // Enabling anchor truncates earlier turns and injects protected summary
  history[1].useAsContextAnchor = true;
  const anchored = buildContextPlan(history, "bot_a", CHAT, { shareGroupContext: true });
  assert.equal(anchored.breakdown.hasActiveAnchor, true);
  assert.equal(anchored.turns.some((t) => t.content.includes("OLD_HISTORY_BEFORE_REPORT")), false);
  assert.ok(anchored.turns.some((t) => t.content.includes("[前置会议报告 / 阶段摘要]")));
  assert.ok(anchored.turns.some((t) => t.content.includes("NON_ANCHOR_REPORT")));
  assert.ok(anchored.turns.some((t) => t.content.includes("RECENT_AFTER_DOC")));

  const anchor = findActiveContextAnchor(history);
  assert.equal(anchor.anchorIndex, 1);

  const reportPrompt = buildMeetingReportPrompt({
    mode: "meeting_report",
    topicTitle: "架构对齐",
    previousAnchorSummary: "上一轮结论：采用 WAL",
    messages: history,
  });
  assert.ok(reportPrompt.includes("1. 议题与范围"));
  assert.ok(reportPrompt.includes("6. 行动清单"));
  assert.ok(reportPrompt.includes("上一轮结论：采用 WAL"));
});

test("FR-CTX-04 supports >21 turns under standard budget and detects 512KB hard overflow", () => {
  const longHistory = [];
  for (let i = 0; i < 36; i += 1) {
    longHistory.push({
      id: `m_${i}`,
      chatId: CHAT,
      senderType: i % 2 === 0 ? "user" : "bot",
      botId: i % 2 === 1 ? "bot_a" : undefined,
      senderName: i % 2 === 0 ? "我" : "BotA",
      apiRecipients: i % 2 === 0 ? ["bot_a"] : undefined,
      text: `第 ${i} 轮简短讨论内容`,
      createdAt: `2026-12-17T01:${String(i).padStart(2, "0")}:00Z`,
    });
  }
  longHistory.push({
    id: "m_last",
    chatId: CHAT,
    senderType: "user",
    senderName: "我",
    apiRecipients: ["bot_a"],
    text: "最终总结提问",
    createdAt: "2026-12-17T02:00:00Z",
  });

  const stdPlan = buildContextPlan(longHistory, "bot_a", CHAT, {
    shareGroupContext: false,
    budgetPreset: "standard",
  });
  assert.equal(stdPlan.breakdown.trimmedCount, 0);
  assert.equal(stdPlan.breakdown.historyMessageCount, 36);

  const compactTrim = buildContextPlan(longHistory, "bot_a", CHAT, {
    shareGroupContext: false,
    budgetPreset: "compact",
    draftMessage: { text: "A".repeat(520 * 1024), apiRecipients: ["bot_a"] },
  });
  assert.equal(compactTrim.breakdown.overHardLimit, true);
});

test("FR-CTX-05 handles in-window anchor, compact exemption, cross-window quote isolation, and quoteOnly", () => {
  const bigCode = Array.from({ length: 16 }, (_, i) => `step_${i}()`).join("\n");
  const history = [
    {
      id: "u_old",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "最初的问题：数据库选型原因",
      apiRecipients: ["bot_b"],
      createdAt: "2026-12-17T01:00:00Z",
    },
    {
      id: "b_old",
      chatId: CHAT,
      botId: "bot_b",
      senderType: "bot",
      senderName: "BotB",
      text: `SPANISH_FULL_CONTENT_888\n\`\`\`sql\n${bigCode}\n\`\`\``,
      createdAt: "2026-12-17T01:01:00Z",
    },
    {
      id: "div_1",
      chatId: CHAT,
      kind: "context_divider",
      senderType: "system",
      senderName: "系统",
      text: "新上下文",
      createdAt: "2026-12-17T01:02:00Z",
    },
    {
      id: "u_in_win",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "本轮先看看",
      apiRecipients: ["bot_b"],
      createdAt: "2026-12-17T01:03:00Z",
    },
    {
      id: "b_in_win",
      chatId: CHAT,
      botId: "bot_b",
      senderType: "bot",
      senderName: "BotB",
      text: "WINDOW_BODY_UNIQUE_777",
      createdAt: "2026-12-17T01:04:00Z",
    },
  ];

  // 1) Quoting an in-window full message uses lightweight anchor ONLY (no duplicate body)
  const inWinPlan = buildContextPlan(
    [
      ...history,
      {
        id: "u_ask",
        chatId: CHAT,
        senderType: "user",
        senderName: "我",
        text: "针对上面继续问",
        replyTo: { messageId: "b_in_win", senderName: "BotB", excerpt: "WINDOW_BODY_UNIQUE_777" },
        apiRecipients: ["bot_a"],
        createdAt: "2026-12-17T01:05:00Z",
      },
    ],
    "bot_a",
    CHAT,
    { shareGroupContext: true },
  );
  const allTextInWin = inWinPlan.turns.map((t) => t.content).join("\n");
  assert.equal(allTextInWin.split("WINDOW_BODY_UNIQUE_777").length - 1, 2); // once in history, once in 80-char anchor snippet; not full duplicate
  assert.ok(allTextInWin.includes("[针对上方 BotB 的回复"));

  // 2) Quoting a pre-divider Bot reply includes the quoted body only
  const crossWinPlan = buildContextPlan(
    [
      ...history,
      {
        id: "u_ask_cross",
        chatId: CHAT,
        senderType: "user",
        senderName: "我",
        text: "展开这条早期观点",
        replyTo: { messageId: "b_old", senderName: "BotB", excerpt: "SPANISH..." },
        apiRecipients: ["bot_a"],
        createdAt: "2026-12-17T01:05:00Z",
      },
    ],
    "bot_a",
    CHAT,
    { shareGroupContext: true },
  );
  const crossText = crossWinPlan.turns.map((t) => t.content).join("\n");
  assert.ok(crossText.includes("SPANISH_FULL_CONTENT_888"));
  assert.ok(!crossText.includes("最初的问题：数据库选型原因"));

  // 3) quoteOnly skips group history completely
  const quoteOnlyPlan = buildContextPlan(
    [
      ...history,
      {
        id: "u_only",
        chatId: CHAT,
        senderType: "user",
        senderName: "我",
        text: "仅问这个",
        replyTo: {
          messageId: "b_in_win",
          senderName: "BotB",
          excerpt: "WINDOW_BODY_UNIQUE_777",
          quoteOnly: true,
        },
        apiRecipients: ["bot_a"],
        createdAt: "2026-12-17T01:06:00Z",
      },
    ],
    "bot_a",
    CHAT,
    {
      shareGroupContext: true,
      systemPrompt: "SYS_PROMPT",
      projectBackground: "PROJ_BG",
    },
  );
  assert.equal(quoteOnlyPlan.breakdown.quoteOnlyActive, true);
  assert.equal(quoteOnlyPlan.turns.length, 2);
  assert.ok(quoteOnlyPlan.turns[0].content.includes("SYS_PROMPT"));
  assert.ok(quoteOnlyPlan.turns[0].content.includes("PROJ_BG"));
  assert.equal(quoteOnlyPlan.turns[1].content.includes("SPANISH_FULL_CONTENT_888"), false);
  assert.ok(quoteOnlyPlan.turns[1].content.includes("触发该回复的原用户提问：本轮先看看"));
  assert.ok(quoteOnlyPlan.turns[1].content.includes("WINDOW_BODY_UNIQUE_777"));
});

test("2A cutoffMessageId keeps prior turns while isolating same-turn peer replies", () => {
  const history = [
    {
      id: "u_prev",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "PRIOR_ROUND_QUESTION",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-17T01:00:00Z",
    },
    {
      id: "b_prev_a",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "PRIOR_ROUND_ANSWER_A",
      createdAt: "2026-12-17T01:01:00Z",
    },
    {
      id: "u_curr",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "CURRENT_COMPARE_PROMPT",
      apiRecipients: ["bot_a", "bot_b"],
      createdAt: "2026-12-17T01:02:00Z",
    },
    {
      id: "b_curr_a",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "SAME_TURN_REPLY_FROM_A_SHOULD_BE_HIDDEN",
      createdAt: "2026-12-17T01:02:10Z",
    },
  ];

  for (const peerPolicy of ["compact", "full"]) {
    const planForB = buildContextPlan(history, "bot_b", CHAT, {
      shareGroupContext: true,
      peerPolicy,
      cutoffMessageId: "u_curr",
    });
    assert.equal(planForB.cutoffMissing, false);
    const combined = planForB.turns.map((t) => t.content).join("\n");
    assert.ok(combined.includes("PRIOR_ROUND_QUESTION"));
    assert.ok(combined.includes("PRIOR_ROUND_ANSWER_A"));
    assert.ok(combined.includes("CURRENT_COMPARE_PROMPT"));
    assert.equal(combined.includes("SAME_TURN_REPLY_FROM_A_SHOULD_BE_HIDDEN"), false);
  }
});

test("BUG-08 & BUG-13: cutoffMessageId isolates post-regenerate chat and refuses fallback when cutoff message was deleted", () => {
  const history = [
    {
      id: "div_anchor",
      chatId: CHAT,
      kind: "context_divider",
      senderType: "system",
      senderName: "系统",
      text: "新上下文",
      summary: "ANCHOR_SUMMARY_SHOULD_NOT_LEAK_ON_MISSING_CUTOFF",
      useAsContextAnchor: true,
      createdAt: "2026-12-19T01:00:00Z",
    },
    {
      id: "u_round1",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "ROUND1_ORIGINAL_QUESTION",
      apiRecipients: ["bot_a"],
      createdAt: "2026-12-19T01:01:00Z",
    },
    {
      id: "b_round1_a",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "ROUND1_OLD_BOT_A_REPLY",
      createdAt: "2026-12-19T01:01:10Z",
    },
    {
      id: "u_deleted_trigger",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "DELETED_ROUND2_TRIGGER",
      apiRecipients: ["bot_a", "bot_b"],
      deletedAt: "2026-12-19T01:02:30Z",
      createdAt: "2026-12-19T01:02:00Z",
    },
    {
      id: "u_round3_later",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "SUBSEQUENT_POST_LEAVE_SECRET_999",
      apiRecipients: ["bot_b"],
      createdAt: "2026-12-19T01:03:00Z",
    },
  ];

  // BUG-13: Explicitly specifying a deleted/missing cutoffMessageId must NOT fall back to full history
  for (const missingId of ["u_deleted_trigger", "u_physically_removed", ""]) {
    const missingPlan = buildContextPlan(history, "bot_b", CHAT, {
      shareGroupContext: true,
      systemPrompt: "SYS_PROMPT",
      projectBackground: "PROJ_BG",
      cutoffMessageId: missingId,
    });
    assert.equal(missingPlan.cutoffMissing, true);
    assert.deepEqual(missingPlan.turns, []);
  }

  // BUG-08: Regenerating historical reply b_round1_a with cutoffMessageId = "u_round1" excludes all later messages
  const regenPlan = buildContextPlan(history, "bot_a", CHAT, {
    shareGroupContext: true,
    cutoffMessageId: "u_round1",
  });
  assert.equal(regenPlan.cutoffMissing, false);
  assert.equal(regenPlan.cutoffTargetMismatch, false);
  assert.equal(regenPlan.targetUserMessageId, "u_round1");
  const regenCombined = regenPlan.turns.map((t) => t.content).join("\n");
  assert.ok(regenCombined.includes("ROUND1_ORIGINAL_QUESTION"));
  assert.equal(regenCombined.includes("ROUND1_OLD_BOT_A_REPLY"), false);
  assert.equal(regenCombined.includes("SUBSEQUENT_POST_LEAVE_SECRET_999"), false);
});

test("BUG-14 & BUG-17: excluding target cutoff prompt never falls back to previous question, and switch-bot regenerate preserves historical apiRecipients", () => {
  const originalRecipients = ["bot_a"];
  const history = [
    {
      id: "u_prev_q",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "PREVIOUS_QUESTION_SHOULD_NEVER_SUBSTITUTE",
      apiRecipients: ["bot_a", "bot_b"],
      createdAt: "2026-12-19T02:00:00Z",
    },
    {
      id: "b_prev_a",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "PREVIOUS_REPLY_A",
      triggerMessageId: "u_prev_q",
      createdAt: "2026-12-19T02:00:10Z",
    },
    {
      id: "u_target",
      chatId: CHAT,
      senderType: "user",
      senderName: "我",
      text: "TARGET_ORIGINAL_QUESTION",
      apiRecipients: originalRecipients,
      excludeFromContext: false,
      createdAt: "2026-12-19T02:01:00Z",
    },
    {
      id: "b_target_a",
      chatId: CHAT,
      botId: "bot_a",
      senderType: "bot",
      senderName: "BotA",
      text: "TARGET_REPLY_A",
      triggerMessageId: "u_target",
      createdAt: "2026-12-19T02:01:10Z",
    },
  ];

  // BUG-14: Switch-bot regenerate to bot_b with shareGroupContext=false works WITHOUT mutating u_target.apiRecipients
  const switchBotPlan = buildContextPlan(history, "bot_b", CHAT, {
    shareGroupContext: false,
    cutoffMessageId: "u_target",
    allowCutoffTargetWithoutRecipient: true,
  });
  assert.equal(switchBotPlan.cutoffMissing, false);
  assert.equal(switchBotPlan.cutoffTargetMismatch, false);
  assert.equal(switchBotPlan.targetUserMessageId, "u_target");
  assert.deepEqual(history[2].apiRecipients, ["bot_a"]);
  const switchCombined = switchBotPlan.turns.map((t) => t.content).join("\n");
  assert.ok(switchCombined.includes("TARGET_ORIGINAL_QUESTION"));

  // Without allowCutoffTargetWithoutRecipient (normal send), non-recipient bot_b cannot hijack u_prev_q when cutoff is u_target
  const unauthorizedCutoffPlan = buildContextPlan(history, "bot_b", CHAT, {
    shareGroupContext: false,
    cutoffMessageId: "u_target",
  });
  assert.equal(unauthorizedCutoffPlan.cutoffTargetMismatch, true);
  assert.deepEqual(unauthorizedCutoffPlan.turns, []);

  // BUG-17: When u_target is excluded from context, buildContextPlan must NOT substitute u_prev_q as target prompt
  history[2].excludeFromContext = true;
  for (const shareGroupContext of [true, false]) {
    const excludedPlan = buildContextPlan(history, "bot_a", CHAT, {
      shareGroupContext,
      systemPrompt: "SYS",
      projectBackground: "BG",
      cutoffMessageId: "u_target",
      allowCutoffTargetWithoutRecipient: true,
    });
    assert.equal(excludedPlan.cutoffMissing, false);
    assert.equal(excludedPlan.cutoffTargetMismatch, true);
    assert.equal(excludedPlan.targetUserMessageId, undefined);
    assert.deepEqual(excludedPlan.turns, []);
  }

  // BUG-17: Specifying a non-user message ID as cutoffMessageId also fails target consistency check
  const nonUserCutoffPlan = buildContextPlan(history, "bot_a", CHAT, {
    shareGroupContext: true,
    cutoffMessageId: "b_prev_a",
  });
  assert.equal(nonUserCutoffPlan.cutoffTargetMismatch, true);
  assert.deepEqual(nonUserCutoffPlan.turns, []);
});

test("BUG-19: regenerating a quote never appends another recipient's private prompt", () => {
  const history = [
    { id: "u", chatId: CHAT, senderType: "user", text: "PRIVATE_B", apiRecipients: ["B"] },
    { id: "r", chatId: CHAT, senderType: "bot", botId: "B", text: "QUOTED_REPLY" },
    { id: "q", chatId: CHAT, senderType: "user", text: "FOLLOW_UP", apiRecipients: ["A"],
      replyTo: { messageId: "r", senderName: "B", excerpt: "QUOTED_REPLY" } },
  ];
  for (const bot of ["A", "C"]) {
    const plan = buildContextPlan(history, bot, CHAT, {
      cutoffMessageId: "q",
      shareGroupContext: false,
      allowCutoffTargetWithoutRecipient: bot === "C",
    });
    const text = plan.turns.map((turn) => turn.content).join(" ");
    assert.match(text, /QUOTED_REPLY/);
    assert.match(text, /FOLLOW_UP/);
    assert.doesNotMatch(text, /PRIVATE_B/);
  }
});

test("BUG-27: restore embedded images or reject an incomplete replay", () => {
  const image = { mime: "image/png", name: "a.png", is_image: true, url: "data:image/png;base64,YQ==" };
  assert.deepEqual(restorePromptImages({ attachments: [image] }),
    [{ mime: image.mime, name: image.name, dataBase64: "YQ==" }]);
  const upperMimeWithSpace = {
    mime: "Image/PNG",
    name: "b.png",
    is_image: true,
    url: "data:Image/PNG;base64, YQ==\n",
  };
  assert.deepEqual(restorePromptImages({ attachments: [upperMimeWithSpace] }),
    [{ mime: "image/png", name: "b.png", dataBase64: "YQ==" }]);
  assert.equal(restorePromptImages({ attachments: [image, { ...image, url: "" }] }), null);
});

test("BUG-28: active context anchor and excludeFromContext isolate quoted prompts while non-anchor report cards keep continuity", () => {
  const historyWithAnchor = [
    { id: "u_old", chatId: CHAT, senderType: "user", text: "PRE_ANCHOR_SECRET_PROMPT", apiRecipients: ["A", "B"] },
    { id: "r_old", chatId: CHAT, senderType: "bot", botId: "B", senderName: "BotB", text: "PRE_ANCHOR_BOT_REPLY", triggerMessageId: "u_old" },
    { id: "div_1", chatId: CHAT, kind: "context_divider", senderType: "system", text: "新上下文" },
    {
      id: "u_new",
      chatId: CHAT,
      senderType: "user",
      text: "POST_ANCHOR_FOLLOWUP",
      apiRecipients: ["A"],
      replyTo: { messageId: "r_old", senderName: "BotB", excerpt: "SHORT_EXCERPT" },
    },
  ];
  const anchorPlan = buildContextPlan(historyWithAnchor, "A", CHAT, { shareGroupContext: false });
  const anchorJoined = anchorPlan.turns.map((t) => t.content).join("\n");
  assert.doesNotMatch(anchorJoined, /PRE_ANCHOR_SECRET_PROMPT/);
  assert.match(anchorJoined, /PRE_ANCHOR_BOT_REPLY/);

  // Non-anchor report card (useAsContextAnchor: false) must NOT break trigger prompt lookup in the same context window
  const historyWithNonAnchorReport = [
    { id: "u_win", chatId: CHAT, senderType: "user", text: "SAME_WINDOW_SHARED_PROMPT", apiRecipients: ["A", "B"] },
    { id: "r_win", chatId: CHAT, senderType: "bot", botId: "B", senderName: "BotB", text: "SAME_WINDOW_BOT_B_REPLY", triggerMessageId: "u_win" },
    {
      id: "report_card",
      chatId: CHAT,
      kind: "context_divider",
      senderType: "system",
      text: "会议报告",
      summary: "REPORT_SUMMARY_NOT_ANCHOR",
      useAsContextAnchor: false,
    },
    {
      id: "u_follow",
      chatId: CHAT,
      senderType: "user",
      text: "PLEASE_REVIEW_B",
      apiRecipients: ["A"],
      replyTo: { messageId: "r_win", senderName: "BotB", excerpt: "SAME_WINDOW_BOT_B_REPLY" },
    },
  ];
  const nonAnchorPlan = buildContextPlan(historyWithNonAnchorReport, "A", CHAT, { shareGroupContext: false });
  const nonAnchorJoined = nonAnchorPlan.turns.map((t) => t.content).join("\n");
  assert.match(nonAnchorJoined, /SAME_WINDOW_SHARED_PROMPT/);

  // Excluded trigger prompt must NOT be appended when quoting the Bot reply that answered it
  const historyWithExcludedTrigger = [
    {
      id: "u_excl_prompt",
      chatId: CHAT,
      senderType: "user",
      text: "EXCLUDED_TRIGGER_PROMPT_SECRET_9999",
      apiRecipients: ["A", "B"],
      excludeFromContext: true,
    },
    {
      id: "r_from_excl",
      chatId: CHAT,
      senderType: "bot",
      botId: "B",
      senderName: "BotB",
      text: "QUOTED_BOT_REPLY_SAFE",
      triggerMessageId: "u_excl_prompt",
    },
    {
      id: "u_q",
      chatId: CHAT,
      senderType: "user",
      text: "CHECK_QUOTE",
      apiRecipients: ["A"],
      replyTo: { messageId: "r_from_excl", senderName: "BotB", excerpt: "QUOTED_BOT_REPLY_SAFE" },
    },
  ];
  const exclPlan = buildContextPlan(historyWithExcludedTrigger, "A", CHAT, { shareGroupContext: false });
  const exclJoined = exclPlan.turns.map((t) => t.content).join("\n");
  assert.doesNotMatch(exclJoined, /EXCLUDED_TRIGGER_PROMPT_SECRET_9999/);
  assert.match(exclJoined, /QUOTED_BOT_REPLY_SAFE/);
});
