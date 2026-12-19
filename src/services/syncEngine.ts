import type {
  BotConfig,
  ChatMessage,
  LocalProjectPathBinding,
  PeerReplyContextPolicy,
  ProjectItem,
  RequirementItem,
  SyncDeviceState,
  SyncOpRecord,
  SystemPromptPreset,
} from "@/types/workbench";

export interface E2eeEnvelope {
  schema: "moonstone.e2ee.v1" | "mayflower.e2ee.v1";
  kdf: "PBKDF2-SHA256";
  iterations: number;
  alg: "AES-256-GCM";
  salt: string;
  iv: string;
  ciphertext: string;
}

const E2EE_ITERATIONS = 200_000;

function bytesToBase64(bytes: Uint8Array): string {
  let bin = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize);
    bin += String.fromCharCode(...slice);
  }
  return btoa(bin);
}

function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    bytes[i] = bin.charCodeAt(i);
  }
  return bytes;
}

function toArrayBuffer(view: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(view.byteLength);
  copy.set(view);
  return copy.buffer;
}

function getCryptoSubtle(): SubtleCrypto {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new Error("Web Crypto Subtle API is unavailable in this environment");
  }
  return subtle;
}

async function deriveAesGcmKey(
  passphrase: string,
  salt: Uint8Array,
  iterations: number,
  usage: KeyUsage[],
): Promise<CryptoKey> {
  const subtle = getCryptoSubtle();
  const enc = new TextEncoder();
  const baseKey = await subtle.importKey("raw", enc.encode(passphrase), "PBKDF2", false, [
    "deriveKey",
  ]);
  return subtle.deriveKey(
    {
      name: "PBKDF2",
      salt: toArrayBuffer(salt),
      iterations,
      hash: "SHA-256",
    },
    baseKey,
    { name: "AES-GCM", length: 256 },
    false,
    usage,
  );
}

export function isEncryptedSyncEnvelope(raw: string): boolean {
  try {
    const parsed = JSON.parse(raw) as Partial<E2eeEnvelope>;
    return (
      (parsed?.schema === "moonstone.e2ee.v1" || parsed?.schema === "mayflower.e2ee.v1") &&
      typeof parsed.salt === "string" &&
      typeof parsed.iv === "string" &&
      typeof parsed.ciphertext === "string"
    );
  } catch {
    return false;
  }
}

export async function encryptSyncEnvelope(plaintext: string, passphrase: string): Promise<string> {
  const subtle = getCryptoSubtle();
  const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const iv = globalThis.crypto.getRandomValues(new Uint8Array(12));
  const key = await deriveAesGcmKey(passphrase, salt, E2EE_ITERATIONS, ["encrypt"]);
  const cipherBuf = await subtle.encrypt(
    { name: "AES-GCM", iv: toArrayBuffer(iv) },
    key,
    new TextEncoder().encode(plaintext),
  );
  const envelope: E2eeEnvelope = {
    schema: "moonstone.e2ee.v1",
    kdf: "PBKDF2-SHA256",
    iterations: E2EE_ITERATIONS,
    alg: "AES-256-GCM",
    salt: bytesToBase64(salt),
    iv: bytesToBase64(iv),
    ciphertext: bytesToBase64(new Uint8Array(cipherBuf)),
  };
  return JSON.stringify(envelope);
}

export async function decryptSyncEnvelope(raw: string, passphrase: string): Promise<string> {
  if (!isEncryptedSyncEnvelope(raw)) return raw;
  const env = JSON.parse(raw) as E2eeEnvelope;
  const subtle = getCryptoSubtle();
  const salt = base64ToBytes(env.salt);
  const iv = base64ToBytes(env.iv);
  const ciphertext = base64ToBytes(env.ciphertext);
  const iterations =
    typeof env.iterations === "number" && env.iterations >= 100_000 ? env.iterations : E2EE_ITERATIONS;
  const key = await deriveAesGcmKey(passphrase, salt, iterations, ["decrypt"]);
  const plainBuf = await subtle.decrypt(
    { name: "AES-GCM", iv: toArrayBuffer(iv) },
    key,
    toArrayBuffer(ciphertext),
  );
  return new TextDecoder().decode(plainBuf);
}

function inferRepoHintFromWorkDir(workDir: string, existingHint?: string): string | undefined {
  if (existingHint?.trim()) return existingHint.trim();
  const clean = (workDir || "").trim().replace(/[\\/]+$/, "");
  if (!clean) return undefined;
  const seg = clean.split(/[\\/]/).pop()?.trim();
  if (!seg || /^[A-Za-z]:$/.test(seg)) return undefined;
  return seg;
}

export function stripTokenFromUrl(url: string): string {
  if (!url || !url.includes("token=")) return url;
  return url
    .replace(/([?&])token=[^&]*/gi, "$1")
    .replace(/[?&]+$/g, "")
    .replace(/\?&/g, "?");
}

export function sanitizeMessageForSync(
  msg: ChatMessage,
  botHandleLookup: Record<string, string>,
): ChatMessage {
  const { regenerateRecipientId: _dropLocalApproval, ...rest } = msg;
  const cleanAttachments = msg.attachments?.map((att) => ({
    ...att,
    url: stripTokenFromUrl(att.url),
  }));
  const botHandle = msg.botHandle || (msg.botId ? botHandleLookup[msg.botId] : undefined);
  return {
    ...rest,
    seqId: 0,
    ...(botHandle ? { botHandle } : {}),
    ...(cleanAttachments ? { attachments: cleanAttachments } : {}),
  };
}

export function buildSyncStateSnapshot(input: {
  deviceId: string;
  updatedAt?: string;
  projects: ProjectItem[];
  requirements: RequirementItem[];
  deletedProjects?: Record<string, string>;
  deletedRequirements?: Record<string, string>;
  chatSystemPrompts?: Record<string, string>;
  includeProjectBgByChat?: Record<string, boolean>;
  shareGroupContextByChat?: Record<string, boolean>;
  projectModelOverrides?: Record<string, Record<string, string>>;
  topicModelOverrides?: Record<string, Record<string, string>>;
  peerReplyPolicyByChat?: Record<string, PeerReplyContextPolicy>;
  promptPresets?: SystemPromptPreset[];
}): SyncDeviceState {
  const sanitizedProjects: ProjectItem[] = input.projects.map((p) => {
    const repoHint = inferRepoHintFromWorkDir(p.workDir, p.repoHint);
    return {
      ...p,
      workDir: "",
      writeDirs: [],
      ...(repoHint ? { repoHint } : {}),
    };
  });

  return {
    schema: "moonstone.sync_state.v1",
    deviceId: input.deviceId,
    updatedAt: input.updatedAt || new Date().toISOString(),
    projects: sanitizedProjects,
    requirements: input.requirements.map((r) => ({ ...r })),
    deletedProjects: input.deletedProjects ? { ...input.deletedProjects } : {},
    deletedRequirements: input.deletedRequirements ? { ...input.deletedRequirements } : {},
    chatSystemPrompts: input.chatSystemPrompts ? { ...input.chatSystemPrompts } : {},
    includeProjectBgByChat: input.includeProjectBgByChat ? { ...input.includeProjectBgByChat } : {},
    shareGroupContextByChat: input.shareGroupContextByChat ? { ...input.shareGroupContextByChat } : {},
    projectModelOverrides: input.projectModelOverrides ? { ...input.projectModelOverrides } : {},
    topicModelOverrides: input.topicModelOverrides ? { ...input.topicModelOverrides } : {},
    peerReplyPolicyByChat: input.peerReplyPolicyByChat ? { ...input.peerReplyPolicyByChat } : {},
    promptPresets: input.promptPresets ? input.promptPresets.map((p) => ({ ...p })) : [],
  };
}

function isoNewerOrEqual(a?: string | null, b?: string | null): boolean {
  const ta = a ? Date.parse(a) : 0;
  const tb = b ? Date.parse(b) : 0;
  const va = Number.isFinite(ta) ? ta : 0;
  const vb = Number.isFinite(tb) ? tb : 0;
  return va >= vb;
}

export interface MergedSyncStateResult {
  projects: ProjectItem[];
  requirements: RequirementItem[];
  localProjectPaths: Record<string, LocalProjectPathBinding>;
  deletedProjects: Record<string, string>;
  deletedRequirements: Record<string, string>;
  chatSystemPrompts: Record<string, string>;
  includeProjectBgByChat: Record<string, boolean>;
  shareGroupContextByChat: Record<string, boolean>;
  peerReplyPolicyByChat: Record<string, PeerReplyContextPolicy>;
  changed: boolean;
}

export function mergeSyncStates(input: {
  localProjects: ProjectItem[];
  localRequirements: RequirementItem[];
  localProjectPaths: Record<string, LocalProjectPathBinding>;
  deletedProjects: Record<string, string>;
  deletedRequirements: Record<string, string>;
  chatSystemPrompts: Record<string, string>;
  includeProjectBgByChat: Record<string, boolean>;
  shareGroupContextByChat: Record<string, boolean>;
  peerReplyPolicyByChat: Record<string, PeerReplyContextPolicy>;
  remoteStates: SyncDeviceState[];
  matchedRepos?: Record<string, string>;
}): MergedSyncStateResult {
  const nextDeletedProj = { ...input.deletedProjects };
  const nextDeletedReq = { ...input.deletedRequirements };
  const nextLocalPaths: Record<string, LocalProjectPathBinding> = { ...input.localProjectPaths };

  const projectMap = new Map<string, ProjectItem>();
  for (const p of input.localProjects) {
    projectMap.set(p.id, { ...p });
    if (p.workDir.trim() && !nextLocalPaths[p.id]?.workDir) {
      nextLocalPaths[p.id] = {
        workDir: p.workDir,
        writeDirs: [...(p.writeDirs || [])],
      };
    }
  }

  const reqMap = new Map<string, RequirementItem>();
  for (const r of input.localRequirements) {
    reqMap.set(r.id, { ...r });
  }

  const nextPrompts = { ...input.chatSystemPrompts };
  const nextIncludeBg = { ...input.includeProjectBgByChat };
  const nextShareCtx = { ...input.shareGroupContextByChat };
  const nextPeerPolicy = { ...input.peerReplyPolicyByChat };

  let changed = false;

  for (const remote of input.remoteStates) {
    for (const [id, ts] of Object.entries(remote.deletedProjects || {})) {
      if (!nextDeletedProj[id] || isoNewerOrEqual(ts, nextDeletedProj[id])) {
        if (nextDeletedProj[id] !== ts) changed = true;
        nextDeletedProj[id] = ts;
      }
    }
    for (const [id, ts] of Object.entries(remote.deletedRequirements || {})) {
      if (!nextDeletedReq[id] || isoNewerOrEqual(ts, nextDeletedReq[id])) {
        if (nextDeletedReq[id] !== ts) changed = true;
        nextDeletedReq[id] = ts;
      }
    }

    for (const rp of remote.projects || []) {
      const delTs = rp.deletedAt || nextDeletedProj[rp.id];
      if (delTs && isoNewerOrEqual(delTs, rp.updatedAt)) {
        if (!nextDeletedProj[rp.id] || isoNewerOrEqual(delTs, nextDeletedProj[rp.id])) {
          nextDeletedProj[rp.id] = delTs;
        }
        continue;
      }
      const existing = projectMap.get(rp.id);
      if (!existing || isoNewerOrEqual(rp.updatedAt, existing.updatedAt)) {
        if (!existing || existing.updatedAt !== rp.updatedAt || existing.name !== rp.name || existing.background !== rp.background || existing.archived !== rp.archived) {
          changed = true;
        }
        const bound = nextLocalPaths[rp.id];
        let workDir = bound?.workDir ?? existing?.workDir ?? "";
        const writeDirs = bound?.writeDirs ?? existing?.writeDirs ?? [];
        if (!workDir && rp.repoHint && input.matchedRepos) {
          const autoDir = input.matchedRepos[rp.repoHint.trim().toLowerCase()];
          if (autoDir) {
            workDir = autoDir;
            nextLocalPaths[rp.id] = { workDir: autoDir, writeDirs: [] };
          }
        }
        projectMap.set(rp.id, {
          ...rp,
          workDir,
          writeDirs,
        });
      }
    }

    for (const rr of remote.requirements || []) {
      const delTs = rr.deletedAt || nextDeletedReq[rr.id];
      if (delTs && isoNewerOrEqual(delTs, rr.updatedAt)) {
        if (!nextDeletedReq[rr.id] || isoNewerOrEqual(delTs, nextDeletedReq[rr.id])) {
          nextDeletedReq[rr.id] = delTs;
        }
        continue;
      }
      const existing = reqMap.get(rr.id);
      if (!existing || isoNewerOrEqual(rr.updatedAt, existing.updatedAt)) {
        if (!existing || existing.updatedAt !== rr.updatedAt || existing.title !== rr.title || existing.status !== rr.status) {
          changed = true;
        }
        reqMap.set(rr.id, { ...rr });
      }
    }

    for (const [k, v] of Object.entries(remote.chatSystemPrompts || {})) {
      if (!(k in nextPrompts) && v) {
        nextPrompts[k] = v;
        changed = true;
      }
    }
    for (const [k, v] of Object.entries(remote.includeProjectBgByChat || {})) {
      if (!(k in nextIncludeBg)) {
        nextIncludeBg[k] = v;
        changed = true;
      }
    }
    for (const [k, v] of Object.entries(remote.shareGroupContextByChat || {})) {
      if (!(k in nextShareCtx)) {
        nextShareCtx[k] = v;
        changed = true;
      }
    }
    for (const [k, v] of Object.entries(remote.peerReplyPolicyByChat || {})) {
      if (!(k in nextPeerPolicy)) {
        nextPeerPolicy[k] = v;
        changed = true;
      }
    }
  }

  // Apply project & requirement tombstones against any surviving local records
  for (const [projId, delTs] of Object.entries(nextDeletedProj)) {
    const p = projectMap.get(projId);
    if (p && isoNewerOrEqual(delTs, p.updatedAt)) {
      projectMap.delete(projId);
      changed = true;
    }
  }
  for (const [reqId, delTs] of Object.entries(nextDeletedReq)) {
    const r = reqMap.get(reqId);
    if (r && isoNewerOrEqual(delTs, r.updatedAt)) {
      reqMap.delete(reqId);
      changed = true;
    }
  }
  for (const [reqId, r] of Array.from(reqMap.entries())) {
    if (!projectMap.has(r.projectId) && nextDeletedProj[r.projectId]) {
      reqMap.delete(reqId);
      changed = true;
    }
  }

  return {
    projects: Array.from(projectMap.values()),
    requirements: Array.from(reqMap.values()),
    localProjectPaths: nextLocalPaths,
    deletedProjects: nextDeletedProj,
    deletedRequirements: nextDeletedReq,
    chatSystemPrompts: nextPrompts,
    includeProjectBgByChat: nextIncludeBg,
    shareGroupContextByChat: nextShareCtx,
    peerReplyPolicyByChat: nextPeerPolicy,
    changed,
  };
}

export function buildBotLookupByHandle(bots: BotConfig[]): Record<string, BotConfig> {
  const map: Record<string, BotConfig> = {};
  for (const b of bots) {
    const handle = (b.api?.handle || b.name || "").trim().toLowerCase();
    if (handle && !map[handle]) {
      map[handle] = b;
    }
  }
  return map;
}

export function mergeSyncMessages(input: {
  messagesByChat: Record<string, ChatMessage[]>;
  remoteOps: SyncOpRecord[];
  deletedMessageTombstones: Record<string, string>;
  bots: BotConfig[];
}): {
  messagesByChat: Record<string, ChatMessage[]>;
  deletedMessageTombstones: Record<string, string>;
  touchedChatIds: string[];
  upsertedMessages: ChatMessage[];
  deletedIdsByChat: Record<string, string[]>;
} {
  const byChat: Record<string, ChatMessage[]> = {};
  const msgLoc = new Map<string, { chatId: string; index: number }>();
  for (const [chatId, list] of Object.entries(input.messagesByChat)) {
    byChat[chatId] = list.map((m) => ({ ...m }));
    list.forEach((m, index) => msgLoc.set(m.id, { chatId, index }));
  }

  const nextTombstones = { ...input.deletedMessageTombstones };
  const botByHandle = buildBotLookupByHandle(input.bots);
  const touched = new Set<string>();
  const upsertedMap = new Map<string, ChatMessage>();
  const deletedByChatMap: Record<string, Set<string>> = {};

  for (const op of input.remoteOps) {
    if (op.op === "delete_message" && op.targetId) {
      const delTs = op.deletedAt || op.createdAt;
      if (!nextTombstones[op.targetId] || isoNewerOrEqual(delTs, nextTombstones[op.targetId])) {
        nextTombstones[op.targetId] = delTs;
      }
      const loc = msgLoc.get(op.targetId);
      if (loc) {
        const list = byChat[loc.chatId] || [];
        const existing = list.find((m) => m.id === op.targetId);
        if (existing && isoNewerOrEqual(delTs, existing.updatedAt || existing.createdAt)) {
          byChat[loc.chatId] = list.filter((m) => m.id !== op.targetId);
          msgLoc.delete(op.targetId);
          touched.add(loc.chatId);
          upsertedMap.delete(op.targetId);
          if (!deletedByChatMap[loc.chatId]) deletedByChatMap[loc.chatId] = new Set();
          deletedByChatMap[loc.chatId].add(op.targetId);
        }
      }
      continue;
    }

    if (op.op === "upsert_message" && op.message) {
      const rawMsg = op.message;
      const msgTs = rawMsg.updatedAt || rawMsg.createdAt;
      const tombTs = rawMsg.deletedAt || nextTombstones[rawMsg.id];
      if (tombTs && isoNewerOrEqual(tombTs, msgTs)) {
        continue;
      }

      const handle = (rawMsg.botHandle || "").trim().toLowerCase();
      const matchedBot = handle ? botByHandle[handle] : undefined;
      const { regenerateRecipientId: _dropRemoteApproval, ...cleanRawMsg } = rawMsg;
      const aligned: ChatMessage = {
        ...cleanRawMsg,
        seqId: 0,
        ...(matchedBot
          ? {
              botId: matchedBot.id,
              senderName: matchedBot.name,
              senderAvatar: matchedBot.avatar,
              senderColor: matchedBot.color,
            }
          : {}),
      };

      const loc = msgLoc.get(aligned.id);
      if (!loc) {
        if (!byChat[aligned.chatId]) byChat[aligned.chatId] = [];
        byChat[aligned.chatId].push(aligned);
        msgLoc.set(aligned.id, { chatId: aligned.chatId, index: byChat[aligned.chatId].length - 1 });
        touched.add(aligned.chatId);
        upsertedMap.set(aligned.id, aligned);
      } else {
        const list = byChat[loc.chatId];
        const existing = list.find((m) => m.id === aligned.id);
        if (!existing || isoNewerOrEqual(msgTs, existing.updatedAt || existing.createdAt)) {
          const idx = list.findIndex((m) => m.id === aligned.id);
          if (idx >= 0) {
            list[idx] = aligned;
            touched.add(loc.chatId);
            upsertedMap.set(aligned.id, aligned);
          }
        }
      }
      continue;
    }

    if (op.op === "patch_message" && op.targetId && op.patch) {
      const loc = msgLoc.get(op.targetId);
      if (!loc) continue;
      const list = byChat[loc.chatId] || [];
      const idx = list.findIndex((m) => m.id === op.targetId);
      if (idx < 0) continue;
      const existing = list[idx];
      if (!isoNewerOrEqual(op.patch.updatedAt, existing.updatedAt || existing.createdAt)) {
        continue;
      }
      const patched: ChatMessage = {
        ...existing,
        ...(op.patch.excludeFromContext !== undefined
          ? { excludeFromContext: op.patch.excludeFromContext }
          : {}),
        ...(op.patch.summary !== undefined ? { summary: op.patch.summary } : {}),
        ...(op.patch.summaryMode !== undefined ? { summaryMode: op.patch.summaryMode } : {}),
        ...(op.patch.useAsContextAnchor !== undefined
          ? { useAsContextAnchor: op.patch.useAsContextAnchor }
          : {}),
        ...(op.patch.pinned !== undefined ? { pinned: op.patch.pinned } : {}),
        updatedAt: op.patch.updatedAt,
      };
      list[idx] = patched;
      touched.add(loc.chatId);
      upsertedMap.set(patched.id, patched);
    }
  }

  for (const chatId of touched) {
    byChat[chatId].sort((a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt));
  }

  const deletedIdsByChat: Record<string, string[]> = {};
  for (const [cid, set] of Object.entries(deletedByChatMap)) {
    deletedIdsByChat[cid] = Array.from(set);
  }

  return {
    messagesByChat: byChat,
    deletedMessageTombstones: nextTombstones,
    touchedChatIds: Array.from(touched),
    upsertedMessages: Array.from(upsertedMap.values()),
    deletedIdsByChat,
  };
}
