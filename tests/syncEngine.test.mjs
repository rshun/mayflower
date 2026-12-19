import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import {
  buildSyncStateSnapshot,
  decryptSyncEnvelope,
  encryptSyncEnvelope,
  isEncryptedSyncEnvelope,
  mergeSyncMessages,
  mergeSyncStates,
  sanitizeMessageForSync,
} from "../src/services/syncEngine.ts";

test("E2EE Web Crypto envelope round-trips and fails cleanly with wrong passphrase", async () => {
  const secretPayload = JSON.stringify({ projects: [{ id: "p1", name: "Alpha" }] });
  const encrypted = await encryptSyncEnvelope(secretPayload, "passphrase-with spaces-99");
  assert.equal(isEncryptedSyncEnvelope(encrypted), true);
  assert.equal(JSON.parse(encrypted).schema, "moonstone.e2ee.v1");
  assert.ok(!encrypted.includes("Alpha"));

  const decrypted = await decryptSyncEnvelope(encrypted, "passphrase-with spaces-99");
  assert.equal(decrypted, secretPayload);

  // Legacy Mayflower E2EE envelopes remain recognized and decryptable.
  const legacyEncrypted = JSON.stringify({
    ...JSON.parse(encrypted),
    schema: "mayflower.e2ee.v1",
  });
  assert.equal(isEncryptedSyncEnvelope(legacyEncrypted), true);
  assert.equal(
    await decryptSyncEnvelope(legacyEncrypted, "passphrase-with spaces-99"),
    secretPayload,
  );

  await assert.rejects(() => decryptSyncEnvelope(encrypted, "wrong-passphrase-123"));
});

test("buildSyncStateSnapshot strips OS paths and merges state with entity LWW + tombstones + repo match", () => {
  const localProjects = [
    {
      id: "p_win",
      groupId: "default",
      name: "Mayflower",
      workDir: "C:\\Dev\\mayflower",
      background: "Local bg",
      writeDirs: ["C:\\Dev\\mayflower"],
      archived: false,
      createdAt: "2026-12-17T01:00:00Z",
      updatedAt: "2026-12-17T02:00:00Z",
    },
    {
      id: "p_del_local",
      groupId: "default",
      name: "Stale Project",
      workDir: "",
      background: "",
      writeDirs: [],
      archived: false,
      createdAt: "2026-12-17T01:00:00Z",
      updatedAt: "2026-12-17T01:30:00Z",
    },
  ];

  const snapshot = buildSyncStateSnapshot({
    deviceId: "win-00112233",
    projects: localProjects,
    requirements: [],
  });
  assert.equal(snapshot.projects[0].workDir, "");
  assert.deepEqual(snapshot.projects[0].writeDirs, []);
  assert.equal(snapshot.projects[0].repoHint, "mayflower");

  const merged = mergeSyncStates({
    localProjects: [localProjects[1]],
    localRequirements: [],
    localProjectPaths: {},
    deletedProjects: {},
    deletedRequirements: {},
    chatSystemPrompts: {},
    includeProjectBgByChat: {},
    shareGroupContextByChat: {},
    peerReplyPolicyByChat: {},
    matchedRepos: { mayflower: "/Users/dev/code/mayflower" },
    remoteStates: [
      {
        schema: "mayflower.sync_state.v1",
        deviceId: "win-00112233",
        updatedAt: "2026-12-17T02:00:00Z",
        projects: snapshot.projects.slice(0, 1),
        requirements: [
          {
            id: "r1",
            projectId: "p_win",
            groupId: "default",
            title: "Synced Topic",
            status: "active",
            chatId: "grp:default:proj:p_win:req:r1",
            createdAt: "2026-12-17T02:00:00Z",
            updatedAt: "2026-12-17T02:00:00Z",
          },
        ],
        deletedProjects: {
          p_del_local: "2026-12-17T03:00:00Z",
        },
      },
    ],
  });

  assert.equal(merged.projects.length, 1);
  assert.equal(merged.projects[0].id, "p_win");
  assert.equal(merged.projects[0].workDir, "/Users/dev/code/mayflower");
  assert.equal(merged.localProjectPaths["p_win"]?.workDir, "/Users/dev/code/mayflower");
  assert.equal(merged.requirements.length, 1);
  assert.equal(merged.deletedProjects["p_del_local"], "2026-12-17T03:00:00Z");
});

test("mergeSyncMessages handles botHandle alignment, seqId zeroing, patch, and delete tombstones", () => {
  const bots = [
    {
      id: "local_bot_claude",
      name: "Claude Local",
      avatar: "🧠",
      color: "#3b82f6",
      host: "127.0.0.1",
      port: 0,
      token: "",
      enabled: true,
      api: { provider: "anthropic", keyEnv: "", model: "claude-sonnet-4-5", handle: "claude" },
    },
  ];

  const sanitized = sanitizeMessageForSync(
    {
      id: "m1",
      chatId: "c1",
      botId: "remote_uuid_999",
      seqId: 42,
      senderType: "bot",
      senderName: "Claude Remote",
      text: "Hello",
      attachments: [
        {
          attachment_id: "a1",
          name: "doc.txt",
          mime: "text/plain",
          size: 10,
          is_image: false,
          url: "http://127.0.0.1:9001/file?token=supersecret",
        },
      ],
      createdAt: "2026-12-17T01:00:00Z",
    },
    { remote_uuid_999: "claude" },
  );
  assert.equal(sanitized.seqId, 0);
  assert.equal(sanitized.botHandle, "claude");
  assert.ok(!sanitized.attachments[0].url.includes("supersecret"));

  const merged1 = mergeSyncMessages({
    messagesByChat: {},
    deletedMessageTombstones: {},
    bots,
    remoteOps: [
      {
        schema: "moonstone.sync_op.v1",
        opId: "op1",
        deviceId: "win-1",
        createdAt: "2026-12-17T01:00:01Z",
        op: "upsert_message",
        targetId: "m1",
        message: sanitized,
      },
      {
        schema: "moonstone.sync_op.v1",
        opId: "op2",
        deviceId: "win-1",
        createdAt: "2026-12-17T01:01:00Z",
        op: "patch_message",
        targetId: "m1",
        patch: {
          excludeFromContext: true,
          updatedAt: "2026-12-17T01:01:00Z",
        },
      },
    ],
  });

  assert.equal(merged1.messagesByChat.c1.length, 1);
  assert.equal(merged1.messagesByChat.c1[0].botId, "local_bot_claude");
  assert.equal(merged1.messagesByChat.c1[0].excludeFromContext, true);

  // Remote delete tombstone suppresses resurrection even if older upsert is replayed
  const merged2 = mergeSyncMessages({
    messagesByChat: merged1.messagesByChat,
    deletedMessageTombstones: merged1.deletedMessageTombstones,
    bots,
    remoteOps: [
      {
        schema: "mayflower.sync_op.v1",
        opId: "op3",
        deviceId: "mac-1",
        createdAt: "2026-12-17T01:05:00Z",
        op: "delete_message",
        targetId: "m1",
        deletedAt: "2026-12-17T01:05:00Z",
      },
      {
        schema: "mayflower.sync_op.v1",
        opId: "op1_replay",
        deviceId: "win-1",
        createdAt: "2026-12-17T01:00:01Z",
        op: "upsert_message",
        targetId: "m1",
        message: sanitized,
      },
    ],
  });
  assert.equal(merged2.messagesByChat.c1.length, 0);
  assert.equal(merged2.deletedMessageTombstones.m1, "2026-12-17T01:05:00Z");
});

test("newly created local topics survive mergeSyncStates when no deletion tombstone exists", () => {
  const localProj = {
    id: "p_active",
    groupId: "default",
    name: "Active Project",
    workDir: "C:\\Dev\\active",
    background: "",
    writeDirs: [],
    archived: false,
    createdAt: "2026-12-19T01:00:00Z",
    updatedAt: "2026-12-19T01:00:00Z",
  };
  const newTopic = {
    id: "r_new",
    projectId: "p_active",
    groupId: "default",
    title: "Fresh Topic",
    status: "active",
    chatId: "grp:default:proj:p_active:req:r_new",
    createdAt: "2026-12-19T01:10:00Z",
    updatedAt: "2026-12-19T01:10:00Z",
  };

  const mergedNoPeer = mergeSyncStates({
    localProjects: [localProj],
    localRequirements: [newTopic],
    localProjectPaths: {},
    deletedProjects: {},
    deletedRequirements: {},
    chatSystemPrompts: {},
    includeProjectBgByChat: {},
    shareGroupContextByChat: {},
    peerReplyPolicyByChat: {},
    remoteStates: [],
  });
  assert.equal(mergedNoPeer.requirements.length, 1);
  assert.equal(mergedNoPeer.requirements[0].id, "r_new");

  const mergedWithPeer = mergeSyncStates({
    localProjects: [localProj],
    localRequirements: [newTopic],
    localProjectPaths: {},
    deletedProjects: {},
    deletedRequirements: {},
    chatSystemPrompts: {},
    includeProjectBgByChat: {},
    shareGroupContextByChat: {},
    peerReplyPolicyByChat: {},
    remoteStates: [
      {
        schema: "moonstone.sync_state.v1",
        deviceId: "mac-peer01",
        updatedAt: "2026-12-19T01:09:00Z",
        projects: [{ ...localProj, workDir: "", writeDirs: [] }],
        requirements: [],
        deletedProjects: {},
        deletedRequirements: {},
      },
    ],
  });
  assert.equal(mergedWithPeer.requirements.length, 1);
  assert.equal(mergedWithPeer.requirements[0].id, "r_new");
});

test("workbench store only writes project/requirement tombstones in delete actions", () => {
  const src = fs.readFileSync(new URL("../src/stores/workbench.ts", import.meta.url), "utf8");
  const reqWrites = [...src.matchAll(/deletedRequirementTombstones\[[^\]]+\]\s*=/g)];
  const projWrites = [...src.matchAll(/deletedProjectTombstones\[[^\]]+\]\s*=/g)];
  assert.equal(
    reqWrites.length,
    2,
    `Expected exactly 2 deletedRequirementTombstones assignments (deleteRequirement + deleteProject), got ${reqWrites.length}`,
  );
  assert.equal(
    projWrites.length,
    1,
    `Expected exactly 1 deletedProjectTombstones assignment (deleteProject), got ${projWrites.length}`,
  );
});

test("BUG-26: sync sanitization and merge strip device-local regenerateRecipientId", () => {
  const localMsg = {
    id: "m_regen",
    chatId: "c1",
    botId: "bot_b",
    senderType: "bot",
    senderName: "BotB",
    text: "Regenerated reply",
    triggerMessageId: "u1",
    regenerateRecipientId: "bot_b",
    createdAt: "2026-12-19T03:00:00Z",
  };
  const sanitized = sanitizeMessageForSync(localMsg, [
    { id: "bot_b", name: "BotB", api: { provider: "openai", handle: "botb" } },
  ]);
  assert.equal(sanitized.regenerateRecipientId, undefined);

  const merged = mergeSyncMessages({
    messagesByChat: {},
    deletedMessageTombstones: {},
    bots: [{ id: "bot_b", name: "BotB", api: { provider: "openai", handle: "botb" } }],
    remoteOps: [
      {
        schema: "moonstone.sync_op.v1",
        opId: "op_regen",
        deviceId: "peer-1",
        createdAt: "2026-12-19T03:00:01Z",
        op: "upsert_message",
        targetId: "m_regen",
        message: { ...sanitized, regenerateRecipientId: "bot_b" },
      },
    ],
  });
  assert.equal(merged.messagesByChat.c1[0].regenerateRecipientId, undefined);
});
