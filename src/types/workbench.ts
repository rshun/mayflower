export type GroupMode = "roundtable" | "mention";
export type RequirementStatus = "active" | "done" | "archived";
export type ConnectionStatus = "offline" | "connecting" | "online" | "error";
export type CancelPhase = "idle" | "cancelling" | "cancelled";
export type ButtonStyle = "secondary" | "primary" | "success" | "danger";
export type ThemeMode = "light" | "dark" | "system";

export interface BotConfig {
  id: string;
  name: string;
  avatar: string;
  color: string;
  host: string; // V1 fixed to "127.0.0.1"; kept as field for V2 remote extensibility
  port: number;
  token: string;
  enabled: boolean;
}

export interface BotRuntimeState {
  status: ConnectionStatus;
  lastError?: string;
  agentId?: string;
  displayName?: string;
  botHandle?: string;
  engine?: string;
  version?: string;
  groupBusEnabled?: boolean;
  lastSeqId: number;
  latencyMs?: number;
}

export interface DefaultGroupConfig {
  id: string;
  name: string;
  botIds: string[];
  mode: GroupMode;
  maxTurns: number;
}

export interface ProjectItem {
  id: string;
  groupId: string;
  name: string;
  icon?: string;
  workDir: string;
  background: string;
  writeDirs: string[];
  archived: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface RequirementItem {
  id: string;
  projectId: string;
  groupId: string;
  title: string;
  icon?: string;
  status: RequirementStatus;
  chatId: string; // Unique isolated ChatID: grp:<groupId>:proj:<projectId>:req:<reqId>
  createdAt: string;
  updatedAt: string;
}

export interface ProjectFileRef {
  project_id: string;
  rel_path: string;
}

export interface AttachmentMeta {
  attachment_id: string;
  name: string;
  mime: string;
  size: number;
  sha256?: string;
  is_image: boolean;
  url: string;
  project_ref?: ProjectFileRef;
  created_at?: string;
  botId?: string; // Owning bot instance for resolving authenticated download URL
}

export interface InlineButton {
  label: string;
  command: string;
  style: ButtonStyle;
}

export interface ReplyQuote {
  messageId: string;
  senderName: string;
  excerpt: string;
}

export interface ChatMessage {
  id: string;
  chatId: string;
  botId?: string;
  seqId?: number;
  senderType: "user" | "bot" | "system";
  senderName: string;
  senderAvatar?: string;
  senderColor?: string;
  text: string;
  replyTo?: ReplyQuote;
  buttons?: InlineButton[][];
  attachments?: AttachmentMeta[];
  reactions?: Array<{ emoji: string; botId: string }>;
  createdAt: string;
}

export interface ActiveProgress {
  progressId: string;
  chatId: string;
  botId: string;
  displayName: string;
  text: string;
  startedAt: number;
  updatedAt: number;
  cancelPhase: CancelPhase;
}

export interface ProjectWriteLock {
  project_id: string;
  requirement_id: string;
  requirement_title: string;
  acquired_at: string;
}

export interface SearchHit {
  id: string;
  chat_id: string;
  sender_name: string;
  text: string;
  created_at: string;
}

export type ActiveChatTarget =
  | { kind: "dm"; botId: string; chatId: string }
  | { kind: "requirement"; groupId: string; projectId: string; requirementId: string; chatId: string };

export interface PersistedWorkbenchState {
  themeMode?: ThemeMode;
  bots: BotConfig[];
  group: DefaultGroupConfig;
  projects: ProjectItem[];
  requirements: RequirementItem[];
  unreadByChat: Record<string, number>;
  activeTarget: ActiveChatTarget | null;
}

export interface ProjectExportTopicEntry {
  topic: RequirementItem;
  messageCount: number;
  messages: ChatMessage[];
}

export interface ProjectExportBundle {
  schema: "mayflower.project_export.v1";
  exportedAt: string;
  project: ProjectItem;
  topicCount: number;
  totalMessages: number;
  topics: ProjectExportTopicEntry[];
}

export interface DesktopEventEnvelope {
  seq_id: number;
  chat_id?: string;
  type: string;
  payload: Record<string, unknown>;
  created_at: string;
}

export interface BotMetaResponse {
  protocol: string;
  agent_id: string;
  display_name: string;
  bot_handle: string;
  engine: string;
  version: string;
  group_bus_enabled: boolean;
  latest_seq: number;
}
