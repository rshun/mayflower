import test from "node:test";
import assert from "node:assert/strict";
import {
  apiProfileError,
  apiTurns,
  buildAttachmentTextBlock,
  clampUiZoom,
  computeAutoZoom,
  dedupeAttachmentBlocksInTurns,
  directEngines,
  displayBotModeLabel,
  displayBotModelLabel,
  effectiveAuthMode,
  extractAtFileMentions,
  formatDurationMs,
  formatUsageSummary,
  isDirect,
  isDirectModelDefault,
  isSupportedImageFile,
  isSupportedTextFile,
  mentionsApi,
  SYSTEM_PROMPT_PRESETS,
  validateBaseUrl,
  validateDirectModel,
} from "../src/services/apiChat.ts";

test("four local CLIs use native login, distinct group handles and safe optional models", () => {
  assert.deepEqual(Object.keys(directEngines).sort(), ["antigravity", "codex", "grok", "opencode"]);
  for (const provider of Object.keys(directEngines)) {
    const handle = provider + "-cli";
    assert.equal(isDirect(provider), true);
    assert.equal(displayBotModeLabel({ provider, keyEnv: "", model: "", handle }), "直连");
    assert.equal(isDirectModelDefault(""), true);
    assert.equal(isDirectModelDefault("CLI 默认模型"), true);
    assert.equal(displayBotModelLabel({ provider, keyEnv: "", model: "", handle }), "CLI 默认模型");
    assert.equal(apiProfileError({ provider, keyEnv: "", model: "", handle }), "");
    assert.equal(apiProfileError({ provider, keyEnv: "", model: "CLI 默认模型", handle }), "");
    assert.equal(apiProfileError({ provider, keyEnv: "", model: "gpt-5", handle }), "");
    assert.ok(validateDirectModel("--dangerous"));
    assert.ok(validateDirectModel("bad model"));
    assert.equal(mentionsApi("@" + handle + " hello", handle), true);
    assert.equal(mentionsApi("@" + provider + " hello", handle), false);
    assert.equal(mentionsApi("@" + handle + " hello", provider), false);
  }
  assert.equal(isDirect("constructor"), false);
  assert.equal(isDirect("compatible"), false);
});

test("only explicit handles trigger an API Bot", () => {
  for (const text of ["@Alpha 你好", "邀请 @alpha，@beta", "@beta @alpha"]) {
    assert.equal(mentionsApi(text, "alpha"), true);
  }
  for (const text of ["user@alpha.com", "@alpha.team", "@alpha2", "@alpha-test", "没有点名"]) {
    assert.equal(mentionsApi(text, "alpha"), false);
  }
});

test("scope history to the recipient, divider, system prompt, project background, and images", () => {
  const messages = [
    { chatId: "g", senderType: "user", text: "before divider", apiRecipients: ["a"] },
    { chatId: "g", senderType: "system", kind: "context_divider", text: "reset" },
    { chatId: "g", senderType: "user", text: "ordinary" },
    { chatId: "dm", senderType: "user", text: "private", apiRecipients: ["a"] },
    { chatId: "g", senderType: "user", text: "first", apiRecipients: ["a", "b"] },
    { chatId: "g", senderType: "bot", botId: "b", text: "other" },
    { chatId: "g", senderType: "bot", botId: "a", text: "answer" },
    { chatId: "g", senderType: "user", text: "next", apiRecipients: ["a"], replyTo: { excerpt: "quote" } },
  ];
  const img = { mime: "image/png", dataBase64: "T0s=", name: "shot.png" };
  assert.deepEqual(
    apiTurns(messages, "a", "g", {
      systemPrompt: "请简短回答",
      projectBackground: "Tauri + Vue 项目",
      latestImages: [img],
    }),
    [
      { role: "system", content: "请简短回答\n\n当前项目背景说明：\nTauri + Vue 项目" },
      { role: "user", content: "first" },
      { role: "assistant", content: "answer" },
      { role: "user", content: "引用：\nquote\n\nnext", images: [img] },
    ],
  );
});

test("custom endpoints require a named variable in env mode and cannot reuse DeepSeek preset", () => {
  const profile = { provider: "compatible", authMode: "env", keyEnv: "MY_AI_API_KEY", handle: "bot", model: "example" };
  assert.equal(apiProfileError(profile), "");
  assert.equal(displayBotModeLabel(profile), "API");
  for (const keyEnv of ["not-a-variable", "DEEPSEEK_API_KEY", ""]) {
    assert.ok(apiProfileError({ ...profile, keyEnv }));
  }
});

test("stored secret mode validates secret state, Base URL, and distinguishes API from direct", () => {
  const storedCompat = {
    provider: "compatible",
    authMode: "stored",
    secretId: "sec_demo_1",
    keyEnv: "",
    baseUrl: "https://api.example.com/v1",
    handle: "custom",
    model: "demo-1",
  };
  assert.equal(effectiveAuthMode(storedCompat), "stored");
  assert.equal(displayBotModeLabel(storedCompat), "API");
  assert.equal(apiProfileError(storedCompat, { hasSavedSecret: true, pendingSecret: "" }), "");
  assert.equal(apiProfileError(storedCompat, { hasSavedSecret: false, pendingSecret: "sk-test-123" }), "");
  assert.ok(apiProfileError(storedCompat, { hasSavedSecret: false, pendingSecret: "" }));
  assert.ok(apiProfileError(storedCompat, { hasSavedSecret: false, pendingSecret: 'bad"key' }));

  assert.equal(validateBaseUrl("http://127.0.0.1:8080/v1"), "");
  assert.equal(validateBaseUrl("https://api.example.com/v1"), "");
  for (const badUrl of [
    "",
    "http://api.example.com/v1",
    "https://user@api.example.com/v1",
    "https://api.example.com/v1?a=1",
    "https://api.example.com/v1#frag",
  ]) {
    assert.ok(validateBaseUrl(badUrl), `should reject ${badUrl}`);
  }
});

test("attachment filters, presets, and usage/duration formatting work cleanly", () => {
  assert.ok(SYSTEM_PROMPT_PRESETS.length >= 4);
  assert.equal(isSupportedImageFile("image/png"), true);
  assert.equal(isSupportedImageFile("application/pdf"), false);
  assert.equal(isSupportedTextFile("app.log", ""), true);
  assert.equal(isSupportedTextFile("main.rs", ""), true);
  assert.equal(isSupportedTextFile("archive.zip", "application/zip"), false);
  assert.ok(buildAttachmentTextBlock("err`1.log", "boom").includes("err_1.log"));
  assert.equal(formatDurationMs(350), "350ms");
  assert.equal(formatDurationMs(2450), "2.5s");
  assert.equal(
    formatUsageSummary({ inputTokens: 100, outputTokens: 50, totalTokens: 150 }, 2450, "deepseek-chat"),
    "deepseek-chat · 2.5s · 输入 100 / 输出 50 tokens",
  );
});

test("ui zoom helper scales up on maximized or wide screens and clamps manual bounds", () => {
  assert.equal(computeAutoZoom({ maximized: false, logicalWidth: 1280 }), 1.0);
  assert.equal(computeAutoZoom({ maximized: true, logicalWidth: 1440 }), 1.1);
  assert.equal(computeAutoZoom({ maximized: true, logicalWidth: 1920 }), 1.18);
  assert.equal(computeAutoZoom({ maximized: true, logicalWidth: 2560 }), 1.25);
  assert.equal(clampUiZoom(0.5), 0.85);
  assert.equal(clampUiZoom(2.0), 1.5);
  assert.equal(clampUiZoom(1.1500001), 1.15);
});

test("extractAtFileMentions ignores bot handles and emails while keeping nested/CJK file paths", () => {
  const mentions = extractAtFileMentions(
    "请看 @deepseek 和 @src/App.vue 以及 @docs/说明文档.md，忽略 user@example.com，再看一次 @src/App.vue",
    ["deepseek", "codex-cli"],
  );
  assert.deepEqual(mentions, ["src/App.vue", "docs/说明文档.md"]);
});

test("dynamic backtick fencing and cross-turn/same-turn document deduplication", () => {
  const mdBlock = buildAttachmentTextBlock("docs/spec.md", "正文\n```ts\nconst x = 1;\n```\n结尾");
  assert.ok(mdBlock.includes("````\n正文"));

  const blockA1 = buildAttachmentTextBlock("README.md", "old content");
  const blockB1 = buildAttachmentTextBlock("src/main.ts", "console.log(1)");
  const blockA2 = buildAttachmentTextBlock("README.md", "new content");
  const blockOldBeforeDivider = buildAttachmentTextBlock("CHANGELOG.md", "v0.1");

  const messages = [
    { chatId: "c1", senderType: "user", text: `旧阶段\n\n${blockOldBeforeDivider}`, apiRecipients: ["bot1"] },
    { chatId: "c1", senderType: "system", kind: "context_divider", text: "reset" },
    { chatId: "c1", senderType: "user", text: `第一轮\n\n${blockA1}\n\n${blockB1}`, apiRecipients: ["bot1"] },
    { chatId: "c1", senderType: "bot", botId: "bot1", text: "收到第一轮" },
    { chatId: "c1", senderType: "user", text: `第二轮\n\n${blockA2}\n\n${blockA2}`, apiRecipients: ["bot1"] },
  ];

  const turns = apiTurns(messages, "bot1", "c1");
  assert.equal(turns.length, 3);
  assert.ok(!turns[0].content.includes("old content"));
  assert.ok(turns[0].content.includes("重复文档 `README.md` 已去重"));
  assert.ok(turns[0].content.includes("console.log(1)"));
  assert.equal((turns[2].content.match(/new content/g) || []).length, 1);
  assert.equal((turns[2].content.match(/重复文档 `README\.md` 已去重/g) || []).length, 1);

  const rawDeduped = dedupeAttachmentBlocksInTurns([
    { role: "user", content: `${mdBlock}\n\n${mdBlock}` },
  ]);
  assert.equal((rawDeduped[0].content.match(/const x = 1;/g) || []).length, 1);
  assert.ok(rawDeduped[0].content.includes("重复文档 `docs/spec.md` 已去重"));
});
