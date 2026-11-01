// Wire contract — TS mirror of src/web/conv.rs + state.rs (Rust).
// Keep field names exactly as the server emits them (camelCase).

// ─────────────────────────────────────────────
// Engine-domain shapes
// ─────────────────────────────────────────────

export type ToolStatus = "pending" | "awaiting" | "running" | "done" | "error";

export interface ToolCallEntry {
  id: string;
  name: string;
  args: unknown;
  status: ToolStatus;
  output?: string;
  error?: string;
  durationMs?: number;
  startedAt?: number;
}

export type Role = "user" | "assistant" | "system";

export interface AttachedFileInfo {
  fileName: string;
  filePath: string;
  formattedSize: string;
  lineCount: number;
  extension: string;
  language: string;
  icon?: string;
  isTruncated?: boolean;
}

export interface MessageItem {
  id: string;
  role: Role;
  content: string;
  modelPrompt?: string;
  timestamp: string; // RFC3339
  isStreaming: boolean;
  toolCalls: ToolCallEntry[];
  attachments: AttachedFileInfo[];
  turnStartedAt?: number;
  thinkingMs?: number;
  totalMs?: number;
  modelId?: string;
  modeId?: string;
}

export interface WelcomeInfo {
  model: string;
  modelId: string;
  hasApiKey: boolean;
  mode: string;
  modeIcon: string;
  cwd?: string;
  gitBranch?: string;
  contextFile?: string;
}

/** Discriminated union: serde tag = "type" → welcome | message. */
export type HistoryItem =
  | ({ type: "welcome" } & WelcomeInfo)
  | ({ type: "message" } & MessageItem);

export type TodoStatus = "pending" | "in_progress" | "completed";

export interface TodoItem {
  content: string;
  activeForm: string;
  status: TodoStatus;
}

export interface StoredSessionSummary {
  id: string;
  title: string;
  model: string;
  mode: string;
  createdAt: string;
  updatedAt: string;
  messageCount: number;
  tokenCount: number;
}

export interface PermissionRequestWire {
  id: string;
  tool: string;
  action: string;
  target: string;
  preview?: string;
}

export interface QuestionOptionWire {
  label: string;
  description?: string;
}

export interface UserQuestionWire {
  header: string;
  question: string;
  options: QuestionOptionWire[];
  multiSelect: boolean;
}

export interface QuestionRequestWire {
  id: string;
  questions: UserQuestionWire[];
}

export interface PlanProposalWire {
  objective: string;
  planText: string;
}

export interface SessionState {
  sessionId: string;
  sessionTitle: string;
  model: string;
  modelName: string;
  mode: string;
  modeName: string;
  tokensUsed: number;
  contextWindow: number;
  busy: boolean;
  planRunning: boolean;
  autoMode: boolean;
  hasApiKey: boolean;
  cwd: string;
  gitBranch?: string;
  contextFile?: string;
  history: MessageItem[];
  todos: TodoItem[];
  pendingPlan?: PlanProposalWire;
  sessions: StoredSessionSummary[];
}

// ─────────────────────────────────────────────
// SSE envelopes (conv.rs)
// ─────────────────────────────────────────────

export type Envelope =
  | { type: "state" } & SessionState
  | { type: "historyCommitted"; item: HistoryItem }
  | { type: "streamDelta"; text: string }
  | { type: "thoughtDelta"; text: string }
  | { type: "thinking"; active: boolean }
  | { type: "toolCalls"; calls: ToolCallEntry[] }
  | { type: "tokens"; used: number }
  | { type: "permission"; id: string; tool: string; action: string; target: string; preview?: string }
  | { type: "question"; request: QuestionRequestWire }
  | { type: "todos"; todos: TodoItem[] }
  | { type: "planReady"; objective: string; planText: string }
  | { type: "goal"; state: Record<string, unknown> } // goal engine — v1.1 UI
  | { type: "turnFinished" }
  | { type: "passthroughDone" }
  | { type: "sessionReset" }
  | { type: "sessionStarted"; welcome: WelcomeInfo }
  | { type: "historyBatch"; items: HistoryItem[] }
  | { type: "lagged"; missed: number };
