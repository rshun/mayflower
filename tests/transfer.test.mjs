import test from "node:test";
import assert from "node:assert/strict";
import {
  buildBotHandleLookup,
  buildMarkdownMinutes,
  buildProjectExportV2,
  buildTopicExportV1,
  dedupeProjectName,
  dedupeTitle,
  extractRepoHint,
  materializeImportedMessages,
  parseTransferBundle,
  remapModelOverridesToLocalBots,
  sanitizeAttachmentUrl,
  serializeTransferBundle,
} from "../src/services/transfer.ts";

const sourceBots = [
  {
    id: "bot_win_codex",
    name: "Codex",
    avatar: "⚙️",
    color: "#3b82f6",
    host: "127.0.0.1",
    port: 0,
    token: "",
    enabled: true,
    api: { provider: "codex", keyEnv: "", model: "gpt-5", handle: "codex" },
  },
  {
    id: "bot_win_ds",
    name: "DeepSeek",
    avatar: "🐋",
    color: "#10b981",
    host: "127.0.0.1",
    port: 0,
    token: "",
    enabled: true,
    api: { provider: "deepseek", keyEnv: "DEEPSEEK_API_KEY", model: "deepseek-chat", handle: "ds" },
  },
];

const targetMacBots = [
  {
    id: "bot_mac_codex_99",
    name: "Codex Mac",
    avatar: "🧩",
    color: "#6366f1",
    host: "127.0.0.1",
    port: 0,
    token: "",
    enabled: true,
    api: { provider: "codex", keyEnv: "", model: "gpt-5", handle: "Codex" },
  },
];

test("extractRepoHint safely strips OS paths and preserves repo folder name only", () => {
  assert.equal(extractRepoHint("C:\\Dev\\mayflower\\"), "mayflower");
  assert.equal(extractRepoHint("/Users/alice/workspace/mayflower/"), "mayflower");
  assert.equal(extractRepoHint("C:\\"), "");
  assert.equal(extractRepoHint("/"), "");
  assert.equal(extractRepoHint(""), "");
  assert.equal(
    sanitizeAttachmentUrl("http://127.0.0.1:9001/files/a.png?token=secret123&dl=1"),
    "http://127.0.0.1:9001/files/a.png?dl=1",
  );
});

test("buildTopicExportV1 exports isolated topic messages with LF newlines and zero project leak", () => {
  const { handleByBotId } = buildBotHandleLookup(sourceBots);
  const topic = {
    id: "req_1",
    projectId: "proj_1",
    groupId: "grp_default",
    title: "排查 WebSocket 断连",
    icon: "🔌",
    status: "active",
    chatId: "grp:grp_default:proj:proj_1:req:req_1",
    createdAt: "2026-12-17T01:00:00Z",
    updatedAt: "2026-12-17T02:00:00Z",
  };
  const messages = [
    {
      id: "m1",
      chatId: topic.chatId,
      senderType: "user",
      senderName: "我",
      text: "@codex 看一下连接日志",
      apiRecipients: ["bot_win_codex"],
      createdAt: "2026-12-17T01:01:00Z",
    },
    {
      id: "m2",
      chatId: topic.chatId,
      botId: "bot_win_codex",
      seqId: 42,
      senderType: "bot",
      senderName: "Codex",
      text: "建议检查 keepalive",
      reasoning: "Analyzing ping interval",
      excludeFromContext: true,
      attachments: [
        {
          attachment_id: "att_1",
          name: "log.txt",
          mime: "text/plain",
          size: 120,
          is_image: false,
          url: "http://127.0.0.1:8765/att/att_1?token=TOP_SECRET_TOK",
          botId: "bot_win_codex",
        },
      ],
      createdAt: "2026-12-17T01:02:00Z",
    },
    {
      id: "m3",
      chatId: topic.chatId,
      senderType: "system",
      kind: "context_divider",
      senderName: "系统",
      text: "阶段会议报告",
      summary: "1. 结论\n已定位 ping 超时",
      summaryMode: "meeting_report",
      useAsContextAnchor: true,
      createdAt: "2026-12-17T01:03:00Z",
    },
  ];

  const bundle = buildTopicExportV1({ topic, messages, handleByBotId });
  assert.equal(bundle.schema, "moonstone.topic_export.v1");
  assert.equal(bundle.messageCount, 3);

  const json = serializeTransferBundle(bundle);
  assert.equal(json.includes("\r\n"), false);
  assert.equal(json.includes("TOP_SECRET_TOK"), false);
  assert.equal(json.includes('"seqId"'), false);

  const parsed = parseTransferBundle(json);
  assert.equal(parsed.kind, "topic");
  assert.equal(parsed.schema, "moonstone.topic_export.v1");
  assert.equal(parsed.messages[0].apiRecipientHandles?.[0], "codex");
  assert.equal(parsed.messages[1].botHandle, "codex");
  assert.equal(parsed.messages[1].excludeFromContext, true);
  assert.equal(parsed.messages[2].useAsContextAnchor, true);

  // Verify legacy mayflower.topic_export.v1 remains importable.
  const legacyTopicJson = json.replace(
    '"moonstone.topic_export.v1"',
    '"mayflower.topic_export.v1"',
  );
  const parsedLegacyTopic = parseTransferBundle(legacyTopicJson);
  assert.equal(parsedLegacyTopic.kind, "topic");
  assert.equal(parsedLegacyTopic.schema, "mayflower.topic_export.v1");
});

test("buildProjectExportV2 preserves settings, strips OS paths, and supports v1 backward import", () => {
  const { handleByBotId } = buildBotHandleLookup(sourceBots);
  const project = {
    id: "proj_win",
    groupId: "grp_default",
    name: "Mayflower",
    icon: "🚢",
    workDir: "C:\\Dev\\mayflower",
    background: "Tauri 2 + Vue 3 workspace",
    writeDirs: ["C:\\Dev\\mayflower"],
    archived: false,
    createdAt: "2026-12-17T01:00:00Z",
    updatedAt: "2026-12-17T02:00:00Z",
  };
  const req = {
    id: "req_a",
    projectId: "proj_win",
    groupId: "grp_default",
    title: "v0.6.1 需求评审",
    icon: "📌",
    status: "active",
    chatId: "grp:grp_default:proj:proj_win:req:req_a",
    createdAt: "2026-12-17T01:00:00Z",
    updatedAt: "2026-12-17T01:30:00Z",
  };

  const v2 = buildProjectExportV2({
    project,
    topics: [req],
    messagesByChat: {
      [req.chatId]: [
        {
          id: "orig_1",
          chatId: req.chatId,
          botId: "bot_win_codex",
          seqId: 77,
          senderType: "bot",
          senderName: "Codex",
          text: "Init design",
          createdAt: "2026-12-17T01:01:00Z",
        },
        {
          id: "orig_2",
          chatId: req.chatId,
          senderType: "user",
          senderName: "我",
          text: "追问细节",
          replyTo: { messageId: "orig_1", senderName: "Codex", excerpt: "Init design" },
          createdAt: "2026-12-17T01:02:00Z",
        },
      ],
    },
    handleByBotId,
    projectModelOverrides: { bot_win_codex: "gpt-5.2" },
    topicModelOverridesByChat: { [req.chatId]: { bot_win_ds: "deepseek-reasoner" } },
    chatSystemPrompts: { [req.chatId]: "严格输出结论" },
    includeProjectBgByChat: { [req.chatId]: true },
    shareGroupContextByChat: { [req.chatId]: false },
  });

  const serialized = serializeTransferBundle(v2);
  assert.equal(serialized.includes("C:\\\\Dev\\\\mayflower"), false);
  const parsed = parseTransferBundle(serialized);
  assert.equal(parsed.kind, "project");
  assert.equal(parsed.schema, "moonstone.project_export.v2");

  // Verify legacy mayflower.project_export.v2 remains importable.
  const legacyV2 = parseTransferBundle(
    serialized.replace('"moonstone.project_export.v2"', '"mayflower.project_export.v2"'),
  );
  assert.equal(legacyV2.kind, "project");
  assert.equal(legacyV2.schema, "mayflower.project_export.v2");
  assert.equal(parsed.project.workDir, "");
  assert.deepEqual(parsed.project.writeDirs, []);
  assert.equal(parsed.project.repoHint, "mayflower");
  assert.equal(parsed.settings.projectModelOverrides?.codex, "gpt-5.2");
  assert.equal(parsed.topics[0].settings?.systemPrompt, "严格输出结论");
  assert.equal(parsed.topics[0].settings?.includeProjectBg, true);
  assert.equal(parsed.topics[0].settings?.shareGroupContext, false);
  assert.equal(parsed.topics[0].settings?.modelOverrides?.ds, "deepseek-reasoner");

  // Materialize onto macOS target with different bot UUIDs
  let seq = 0;
  const { messages: importedMsgs, matchedHandles } = materializeImportedMessages({
    messages: parsed.topics[0].messages,
    newChatId: "grp:grp_default:proj:proj_mac:req:req_mac",
    makeId: (prefix) => `${prefix}_new_${++seq}`,
    bots: targetMacBots,
  });
  assert.deepEqual(matchedHandles, ["codex"]);
  assert.equal(importedMsgs[0].seqId, undefined);
  assert.equal(importedMsgs[0].botId, "bot_mac_codex_99");
  assert.equal(importedMsgs[0].senderAvatar, "🧩");
  assert.equal(importedMsgs[1].replyTo?.messageId, importedMsgs[0].id);

  const remappedProjectModels = remapModelOverridesToLocalBots(
    parsed.settings.projectModelOverrides,
    targetMacBots,
  );
  assert.deepEqual(remappedProjectModels, { bot_mac_codex_99: "gpt-5.2" });

  // Verify legacy v1 import compatibility strips workDir and extracts repoHint
  const legacyV1 = JSON.stringify({
    schema: "mayflower.project_export.v1",
    exportedAt: "2026-12-10T00:00:00Z",
    project: {
      id: "old_proj",
      groupId: "grp_default",
      name: "LegacyRepo",
      workDir: "D:\\Work\\legacy-app",
      background: "old bg",
      writeDirs: ["D:\\Work\\legacy-app"],
      archived: false,
      createdAt: "2026-12-10T00:00:00Z",
      updatedAt: "2026-12-10T00:00:00Z",
    },
    topicCount: 1,
    totalMessages: 0,
    topics: [],
  });
  const parsedV1 = parseTransferBundle(legacyV1);
  assert.equal(parsedV1.kind, "project");
  assert.equal(parsedV1.schema, "mayflower.project_export.v1");
  assert.equal(parsedV1.project.workDir, "");
  assert.deepEqual(parsedV1.project.writeDirs, []);
  assert.equal(parsedV1.project.repoHint, "legacy-app");
});

test("dedupe helpers and invalid JSON rejection work as expected", () => {
  assert.equal(dedupeTitle("需求讨论", ["其它"]), "需求讨论");
  assert.equal(dedupeTitle("需求讨论", ["需求讨论"]), "需求讨论 (导入)");
  assert.equal(dedupeTitle("需求讨论", ["需求讨论", "需求讨论 (导入)"]), "需求讨论 (导入 2)");
  assert.equal(dedupeProjectName("Mayflower", ["mayflower"]), "Mayflower (导入)");

  assert.throws(() => parseTransferBundle(""), /为空/);
  assert.throws(() => parseTransferBundle("{bad"), /解析失败/);
  assert.throws(() => parseTransferBundle('{"schema":"unknown.v9"}'), /不支持的导出包版本/);
});

test("buildMarkdownMinutes exports readable Markdown with reasoning toggle and long attachment folding", () => {
  const longBody = Array.from({ length: 26 }, (_, i) => `line ${i + 1}`).join("\n");
  const md = buildMarkdownMinutes({
    title: "发布评审纪要",
    projectName: "Mayflower",
    includeReasoning: false,
    foldLongAttachments: true,
    messages: [
      {
        id: "m1",
        chatId: "c1",
        senderType: "user",
        senderName: "我",
        text: `请审阅：\n附件文件 \`src/app.ts\` 内容如下：\n\`\`\`ts\n${longBody}\n\`\`\``,
        createdAt: "2026-12-17T01:00:00Z",
      },
      {
        id: "m2",
        chatId: "c1",
        senderType: "bot",
        senderName: "Codex",
        modelName: "gpt-5",
        reasoning: "SECRET_HIDDEN_REASONING",
        text: "审查通过",
        createdAt: "2026-12-17T01:01:00Z",
      },
    ],
  });
  assert.ok(md.startsWith("# 发布评审纪要"));
  assert.ok(md.includes("<summary>📄 附件 `src/app.ts`（共 26 行）</summary>"));
  assert.equal(md.includes("SECRET_HIDDEN_REASONING"), false);
  assert.ok(md.includes("审查通过"));
});
