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
  thought?: string;
  totalMs?: number;
  modelId?: string;
  modeId?: string;
  isPinned?: boolean;
}

export interface SymbolItem {
  name: string;
  kind: string;
  file: string;
  line: number;
  signature: string;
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

export interface HistoryPage {
  sessionId: string;
  before: number;
  hasMore: boolean;
  items: MessageItem[];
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

export type GoalStatusWire = "idle" | "planning" | "running" | "verifying" | "completed" | "failed" | "aborted";
export type GoalStepStatusWire = "pending" | "running" | "completed" | "failed";

export interface GoalStepWire {
  id: string;
  title: string;
  status: GoalStepStatusWire;
  summary?: string | null;
}

export interface GoalStateWire {
  goalId: string;
  objective: string;
  status: GoalStatusWire;
  iteration: number;
  maxIterations: number;
  currentStepIndex: number;
  currentAction: string;
  steps: GoalStepWire[];
  activeToolCalls: ToolCallEntry[];
  logs: string[];
  startTime: string;
  endTime?: string | null;
  finalSummary?: string | null;
}

export type ProcessStatusWire = "running" | { exited: number } | "killed";

export interface ProcessInfoWire {
  id: string;
  command: string;
  pid: number;
  startedAt?: string;
  started_at?: string;
  status: ProcessStatusWire;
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
  /** Exclusive message index used to request the preceding transcript page. */
  historyBefore: number;
  historyHasMore: boolean;
  history: MessageItem[];
  /**
   * In-flight turn captured by the server (SSE has no replay). A fresh or
   * reconnecting tab renders these instead of a bare spinner.
   */
  liveDraft?: string;
  liveThought?: string;
  liveTools?: ToolCallEntry[];
  todos: TodoItem[];
  pendingPlan?: PlanProposalWire;
  /** A prompt parked server-side — re-attached on reconnect (SSE has no replay). */
  pendingPermission?: PermissionRequestWire | null;
  pendingQuestion?: QuestionRequestWire | null;
  goal?: GoalStateWire | null;
  sessions: StoredSessionSummary[];
}

// ─────────────────────────────────────────────
// SSE envelopes (conv.rs)
// ─────────────────────────────────────────────

export type Envelope =
  | { type: "state" } & SessionState
  | { type: "busy"; busy: boolean }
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
  | { type: "goal"; state: GoalStateWire | null }
  | { type: "turnFinished" }
  | { type: "passthroughDone" }
  | { type: "sessionReset" }
  | { type: "sessionStarted"; welcome: WelcomeInfo }
  | { type: "historyBatch"; sessionId: string; items: HistoryItem[]; before: number; hasMore: boolean }
  | { type: "lagged"; missed: number };
