import test from "node:test";
import assert from "node:assert/strict";
import {
  ONBOARDING_CLI_PRESETS,
  ONBOARDING_CLOUD_PRESETS,
  dedupeBotHandle,
  isLocalInstanceAlreadyAdded,
  isProviderAlreadyAdded,
  shouldAutoOpenOnboarding,
} from "../src/services/onboarding.ts";

test("shouldAutoOpenOnboarding opens only on empty workbench before completion", () => {
  assert.equal(shouldAutoOpenOnboarding({ botsCount: 0, onboardingCompleted: false }), true);
  assert.equal(shouldAutoOpenOnboarding({ botsCount: 0 }), true);
  assert.equal(shouldAutoOpenOnboarding({ botsCount: 0, onboardingCompleted: true }), false);
  assert.equal(shouldAutoOpenOnboarding({ botsCount: 2, onboardingCompleted: false }), false);
});

test("dedupeBotHandle sanitizes and avoids handle collisions across batch additions", () => {
  const used = new Set(["codex-cli", "deepseek"]);
  assert.equal(dedupeBotHandle("Codex-CLI", used), "codex-cli-2");
  used.add("codex-cli-2");
  assert.equal(dedupeBotHandle("codex-cli", used), "codex-cli-3");
  assert.equal(dedupeBotHandle("Antigravity CLI!", used), "antigravity-cli");
});

test("isProviderAlreadyAdded and isLocalInstanceAlreadyAdded prevent duplicate imports", () => {
  const bots = [
    {
      id: "b1",
      name: "Codex",
      avatar: "⚡",
      color: "#10a37f",
      host: "127.0.0.1",
      port: 18791,
      token: "",
      enabled: true,
      api: { provider: "codex", keyEnv: "", model: "", handle: "codex-cli" },
    },
    {
      id: "b2",
      name: "OpenAI",
      avatar: "🤖",
      color: "#4f8cff",
      host: "127.0.0.1",
      port: 18791,
      token: "",
      enabled: true,
      api: {
        provider: "compatible",
        authMode: "stored",
        secretId: "sec_1",
        keyEnv: "",
        baseUrl: "https://api.openai.com/v1/",
        model: "gpt-4o-mini",
        handle: "openai",
      },
    },
    {
      id: "b3",
      name: "Local Agent",
      avatar: "🤖",
      color: "#4f8cff",
      host: "127.0.0.1",
      port: 18801,
      token: "tok",
      enabled: true,
      managedId: "agent_1",
    },
  ];

  assert.equal(isProviderAlreadyAdded("codex", bots), true);
  assert.equal(isProviderAlreadyAdded("antigravity", bots), false);
  assert.equal(isProviderAlreadyAdded("compatible", bots, "https://api.openai.com/v1"), true);
  assert.equal(isProviderAlreadyAdded("compatible", bots, "https://api.siliconflow.cn/v1"), false);

  assert.equal(
    isLocalInstanceAlreadyAdded(
      {
        id: "agent_1",
        host: "127.0.0.1",
        port: 19999,
        token: "",
        dir: "",
        exe_path: "",
        log_path: "",
        auto_start: false,
      },
      bots,
    ),
    true,
  );
  assert.equal(
    isLocalInstanceAlreadyAdded(
      {
        id: "agent_new",
        host: "127.0.0.1",
        port: 18801,
        token: "",
        dir: "",
        exe_path: "",
        log_path: "",
        auto_start: false,
      },
      bots,
    ),
    true,
  );
  assert.equal(
    isLocalInstanceAlreadyAdded(
      {
        id: "agent_new",
        host: "127.0.0.1",
        port: 18809,
        token: "",
        dir: "",
        exe_path: "",
        log_path: "",
        auto_start: false,
      },
      bots,
    ),
    false,
  );

  assert.equal(ONBOARDING_CLI_PRESETS.length, 4);
  assert.equal(ONBOARDING_CLOUD_PRESETS.length, 3);
});
