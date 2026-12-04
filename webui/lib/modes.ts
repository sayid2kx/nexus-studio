export type ComposerIntent = "ask" | "plan" | "build";

export const COMPOSER_INTENTS: readonly ComposerIntent[] = ["ask", "plan", "build"] as const;

export interface ModeDefinition {
  id: string;
  label: string;
  color: string;
  intent: ComposerIntent;
  /** Short statement shown on the composer's top-right describing real Nexus behavior. */
  caption: string;
  /** Short description shown beneath the option in the Mode dropdown. */
  description: string;
}

export const MODES: readonly ModeDefinition[] = [
  {
    id: "code",
    label: "Coding",
    color: "var(--color-mode-code)",
    intent: "build",
    caption: "Programming, codebase edits & Canvas",
    description: "Strictly for programming, code generation, refactoring, and verification",
  },
  {
    id: "architect",
    label: "Plan",
    color: "var(--color-mode-architect)",
    intent: "plan",
    caption: "Projects, tours, house, career & code plans (read-only)",
    description: "Plan projects, tours, house, career, or software read-only without edits",
  },
  {
    id: "debug",
    label: "Debug",
    color: "var(--color-mode-debug)",
    intent: "build",
    caption: "Code debugging, root-cause & tests",
    description: "Strictly for isolating software bugs, tracing code, and verifying fixes",
  },
  {
    id: "general",
    label: "General",
    color: "var(--color-mode-general)",
    intent: "ask",
    caption: "General knowledge & direct Q&A",
    description: "General-purpose knowledge questions, concepts, and explanations",
  },
  {
    id: "creative",
    label: "Creative",
    color: "var(--color-mode-creative)",
    intent: "ask",
    caption: "Writing & ideation in chat",
    description: "Storytelling, copy, and brainstorming; edits stay off",
  },
  {
    id: "medical",
    label: "Medical",
    color: "var(--color-mode-medical)",
    intent: "ask",
    caption: "Evidence-based clinical Q&A",
    description: "Clinical reasoning, SOAP synthesis, and pharmacology",
  },
  {
    id: "tutor",
    label: "Tutor",
    color: "var(--color-mode-tutor)",
    intent: "ask",
    caption: "Socratic hints & active recall",
    description: "Step-by-step inquiry, progressive hints, and practice",
  },
] as const;

/** Modes that belong to the Build workspace pillar. */
export function isBuildMode(mode: string | null | undefined): boolean {
  return mode === "code" || mode === "debug";
}

export function getModeDefinition(modeId: string | null | undefined): ModeDefinition {
  return MODES.find((m) => m.id === modeId) ?? MODES[0];
}

export function intentForMode(modeId: string | null | undefined): ComposerIntent {
  if (modeId === "architect") return "plan";
  if (isBuildMode(modeId)) return "build";
  return "ask";
}

export function defaultModeForIntent(intent: ComposerIntent): string {
  switch (intent) {
    case "plan":
      return "architect";
    case "build":
      return "code";
    case "ask":
    default:
      return "general";
  }
}

export function nextComposerIntent(current: ComposerIntent): ComposerIntent {
  const idx = COMPOSER_INTENTS.indexOf(current);
  return COMPOSER_INTENTS[(idx + 1) % COMPOSER_INTENTS.length];
}

export function shortModelName(name: string | null | undefined): string {
  if (!name) return "Model";
  if (/hydrogen/i.test(name)) return "4 Hydrogen";
  if (/lite/i.test(name)) return "Flash Lite";
  if (/flash/i.test(name)) return "Flash Latest";
  return name.replace(/^Gemini\s*/i, "").trim() || name;
}

/* ── Per-conversation Ask / Plan / Build memory ─────────────────────────── */

const INTENT_STORAGE_KEY = "nexus:conversation-intents:v1";
const MAX_STORED_CONVERSATIONS = 50;

export interface ConversationIntentMemory {
  intent: ComposerIntent;
  modeByIntent: Partial<Record<ComposerIntent, string>>;
  updatedAt: number;
}

type StoredIntentMap = Record<string, ConversationIntentMemory>;

function readIntentStore(): StoredIntentMap {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(INTENT_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    return parsed as StoredIntentMap;
  } catch {
    return {};
  }
}

function writeIntentStore(map: StoredIntentMap): void {
  if (typeof window === "undefined") return;
  try {
    const entries = Object.entries(map)
      .sort((a, b) => (b[1]?.updatedAt ?? 0) - (a[1]?.updatedAt ?? 0))
      .slice(0, MAX_STORED_CONVERSATIONS);
    window.localStorage.setItem(INTENT_STORAGE_KEY, JSON.stringify(Object.fromEntries(entries)));
  } catch {
    // Ignore storage quota or private-browsing errors.
  }
}

export function readConversationIntent(sessionId: string | null | undefined): ConversationIntentMemory | null {
  if (!sessionId) return null;
  const store = readIntentStore();
  const entry = store[sessionId];
  if (!entry || !COMPOSER_INTENTS.includes(entry.intent)) return null;
  return entry;
}

export function saveConversationIntent(
  sessionId: string | null | undefined,
  modeId: string,
): ConversationIntentMemory | null {
  if (!sessionId) return null;
  const def = getModeDefinition(modeId);
  const store = readIntentStore();
  const prev = store[sessionId];
  const next: ConversationIntentMemory = {
    intent: def.intent,
    modeByIntent: {
      ...(prev?.modeByIntent ?? {}),
      [def.intent]: def.id,
    },
    updatedAt: Date.now(),
  };
  store[sessionId] = next;
  writeIntentStore(store);
  return next;
}

export function resolveModeForIntent(
  sessionId: string | null | undefined,
  intent: ComposerIntent,
): string {
  const remembered = readConversationIntent(sessionId)?.modeByIntent?.[intent];
  if (remembered && intentForMode(remembered) === intent) {
    return remembered;
  }
  return defaultModeForIntent(intent);
}
