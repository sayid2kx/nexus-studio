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

// ─────────────────────────────────────────────
// Post-Quantum Cryptography (FIPS 203 / 204 / TLS 1.3) & File/Export Wire Types
// ─────────────────────────────────────────────

export type PqcKeyKindWire =
  | "hybrid-x25519-mlkem768"
  | "ml-kem-512"
  | "ml-kem-768"
  | "ml-kem-1024"
  | "ml-dsa-44"
  | "ml-dsa-65"
  | "ml-dsa-87";

export interface TlsPostureWire {
  provider: string;
  postQuantumKexEnabled: boolean;
  preferredKxGroup: string;
  supportedKxGroups: string[];
  cipherSuites: string[];
  tlsVersions: string[];
}

export interface PqcKeyMetadataWire {
  id: string;
  label: string;
  kind: PqcKeyKindWire;
  algorithm: string;
  fingerprint: string;
  createdAt: string;
  isActiveIdentity: boolean;
  publicKeyB64?: string;
  x25519PublicB64?: string;
  mlkem768PublicB64?: string;
  publicBundleB64?: string;
}

export interface SealedSecretSummaryWire {
  id: string;
  name: string;
  note?: string;
  algorithm: string;
  recipientFingerprint: string;
  createdAt: string;
  updatedAt: string;
}

export interface PqcIdentityBundleWire {
  version: number;
  signingKey: PqcKeyMetadataWire;
  hybridEncryptionKey: PqcKeyMetadataWire;
}

export interface PqcKeystoreSnapshotWire {
  keystorePath: string;
  activeDsaId: string;
  activeHybridId: string;
  keys: PqcKeyMetadataWire[];
  secrets: SealedSecretSummaryWire[];
  identityBundle: PqcIdentityBundleWire;
}

export interface PqcStatusWire {
  ok: boolean;
  tls: TlsPostureWire;
  keystore: PqcKeystoreSnapshotWire;
  standards: {
    kem: string[];
    dsa: string[];
    hybrid: string;
    hashes: string[];
  };
}

export interface PqcHashResultWire {
  ok: boolean;
  algorithm: string;
  digest: string;
  sha3_256: string;
  sha3_512: string;
  sha256: string;
  inputBytes: number;
}

export interface HybridEnvelopeWire {
  version: string;
  algorithm: string;
  recipientFingerprint: string;
  x25519EphemeralPk: string;
  mlkemCiphertext: string;
  nonce: string;
  ciphertext: string;
  aad?: string;
}

export interface SignedEnvelopeWire {
  version: string;
  algorithm: "ML-DSA-44" | "ML-DSA-65" | "ML-DSA-87";
  keyFingerprint: string;
  verifyingKey: string;
  context: string;
  messageSha3_256: string;
  signature: string;
  signedAt: string;
}

export interface KemEncapsulationWire {
  algorithm: "ML-KEM-512" | "ML-KEM-768" | "ML-KEM-1024";
  ciphertextB64: string;
  sharedSecretB64: string;
  ciphertextBytes: number;
  sharedSecretBytes: number;
}

export interface EphemeralKemKeypairWire {
  algorithm: "ML-KEM-512" | "ML-KEM-768" | "ML-KEM-1024";
  standard: string;
  nistCategory: number;
  encapsulationKeyB64: string;
  seedB64: string;
  fingerprint: string;
  encapsulationKeyBytes: number;
  seedBytes: number;
}

export interface EphemeralDsaKeypairWire {
  algorithm: "ML-DSA-44" | "ML-DSA-65" | "ML-DSA-87";
  standard: string;
  nistCategory: number;
  verifyingKeyB64: string;
  seedB64: string;
  fingerprint: string;
  verifyingKeyBytes: number;
  seedBytes: number;
}

export interface EphemeralHybridKeypairWire {
  algorithm: string;
  standard: string;
  nistCategory: number;
  x25519PublicB64: string;
  mlkem768PublicB64: string;
  publicBundleB64: string;
  x25519SecretB64: string;
  mlkem768SeedB64: string;
  fingerprint: string;
}

export interface TreeNodeWire {
  name: string;
  path: string;
  is_dir?: boolean;
  isDir?: boolean;
  size?: number;
  children?: TreeNodeWire[];
}

export interface SessionStatsWire {
  ok: boolean;
  sessionId: string;
  title: string;
  mode: string;
  model: string;
  tokenCount: number;
  contextUsagePct: number;
  totalMessages: number;
  userMessages: number;
  assistantMessages: number;
  systemMessages: number;
  toolCallsCount: number;
  toolBreakdown: Record<string, number>;
  avgLatencyMs: number;
  avgThinkingMs: number;
}

export interface ExportSessionResultWire {
  ok: boolean;
  format: string;
  title: string;
  content: string;
  sha3_256: string;
  signature?: SignedEnvelopeWire | null;
}

export interface ComputeAnalyzeWire {
  ok: boolean;
  stats: {
    char_count: number;
    word_count: number;
    line_count: number;
    non_empty_lines: number;
    byte_count: number;
  };
  checksum: number;
  crc32: string;
  sha256: string;
  sha3_256: string;
  sha3_512: string;
}
