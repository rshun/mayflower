import test from "node:test";
import assert from "node:assert/strict";
import {
  apiProfileError,
  apiTurns,
  buildAttachmentTextBlock,
  directEngines,
  displayBotModeLabel,
  displayBotModelLabel,
  effectiveAuthMode,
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
