import test from "node:test";
import assert from "node:assert/strict";
import { directEngines, isDirect, apiProfileError, apiTurns, mentionsApi } from "../src/services/apiChat.ts";

test("four local CLIs use native login and distinct group handles", () => {
  assert.deepEqual(Object.keys(directEngines).sort(), ["antigravity", "codex", "grok", "opencode"]);
  for (const provider of Object.keys(directEngines)) {
    const handle = provider + "-cli";
    assert.equal(isDirect(provider), true);
    assert.equal(apiProfileError({ provider, keyEnv: "", model: "", handle }), "");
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

test("scope history to the recipient and topic, preserving explicit quotes", () => {
  const messages = [
    { chatId: "g", senderType: "user", text: "ordinary" },
    { chatId: "dm", senderType: "user", text: "private", apiRecipients: ["a"] },
    { chatId: "g", senderType: "user", text: "first", apiRecipients: ["a", "b"] },
    { chatId: "g", senderType: "bot", botId: "b", text: "other" },
    { chatId: "g", senderType: "bot", botId: "a", text: "answer" },
    { chatId: "g", senderType: "user", text: "next", apiRecipients: ["a"], replyTo: { excerpt: "quote" } },
  ];
  assert.deepEqual(apiTurns(messages, "a", "g"), [
    { role: "user", content: "first" },
    { role: "assistant", content: "answer" },
    { role: "user", content: "引用：\nquote\n\nnext" },
  ]);
});

test("custom endpoints require a named variable and cannot reuse the DeepSeek preset", () => {
  const profile = { provider: "compatible", keyEnv: "MY_AI_API_KEY", handle: "bot", model: "example" };
  assert.equal(apiProfileError(profile), "");
  for (const keyEnv of ["not-a-variable", "DEEPSEEK_API_KEY", ""]) {
    assert.ok(apiProfileError({ ...profile, keyEnv }));
  }
});
