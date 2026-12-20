// Slash-command catalog — the Web UI launches picker-backed commands and
// sends the rest through the server-owned command ladder.
// Ported from config/commands.rs (19-command catalog).

export interface CommandHint {
  id: string;
  icon: string;
  syntax: string;
  description: string;
}

/** Static offline fallback catalog (synced at runtime via GET /api/commands). */
export const COMMANDS: CommandHint[] = [
  { id: "help", icon: "?", syntax: "/help [command]", description: "Show help or a command card" },
  { id: "new", icon: "+", syntax: "/new", description: "Start a fresh session" },
  { id: "sessions", icon: "≡", syntax: "/sessions [list|load <id>]", description: "Open the chats vault (also /session, ⌘K)" },
  { id: "model", icon: "⚙", syntax: "/model [name]", description: "Switch the Gemini model" },
  { id: "mode", icon: "⚡", syntax: "/mode [name]", description: "Switch the task mode" },
  { id: "plan", icon: "◎", syntax: "/plan <objective>", description: "Research-only planning pass" },
  { id: "go", icon: "▶", syntax: "/go [focus] (alias /implement)", description: "Execute the pending plan task-by-task" },
  { id: "todo", icon: "✓", syntax: "/todo [clear]", description: "Show / clear the task checklist" },
  { id: "compact", icon: "⇥", syntax: "/compact [notes]", description: "Compact the context window" },
  { id: "redo", icon: "↺", syntax: "/redo [what was wrong] (alias /retry)", description: "Re-solve the last buggy answer" },
  { id: "review", icon: "⌥", syntax: "/review [focus]", description: "Review code / commits / branch" },
  { id: "undo", icon: "↩", syntax: "/undo [list]", description: "Restore checkpointed files" },
  { id: "init", icon: "◆", syntax: "/init", description: "Generate project memory (NEXUS.md)" },
  { id: "memory", icon: "✦", syntax: "/memory", description: "Show / edit project memory" },
  { id: "commands", icon: "≡", syntax: "/commands", description: "Detailed command browser" },
  { id: "doctor", icon: "✚", syntax: "/doctor (alias /diag)", description: "Readiness check of this environment" },
  { id: "quiz", icon: "✦", syntax: "/quiz <topic>", description: "Diagnostic quiz & flashcards with active recall" },
  { id: "soap", icon: "✚", syntax: "/soap <case>", description: "Clinical SOAP note synthesis & differential diagnoses" },
  { id: "script", icon: "§", syntax: "/script <topic>", description: "High-retention multi-platform script (Hook, Value, CTA)" },
  { id: "export", icon: "↓", syntax: "/export [md|html|json]", description: "Export session transcript as Markdown, HTML, or JSON" },
  { id: "stats", icon: "▲", syntax: "/stats", description: "Show session analytics, token usage, tool metrics, and latency" },
  { id: "tree", icon: "⊢", syntax: "/tree [path]", description: "Render workspace directory tree hierarchy" },
  { id: "calc", icon: "#", syntax: "/calc <expression>", description: "Precision math, unit conversions, and clinical formulas" },
  { id: "templates", icon: "▤", syntax: "/templates [category]", description: "Browse domain prompt templates for coding, content, medical, education" },
  { id: "commit", icon: "●", syntax: "/commit [message]", description: "Stage working changes and create a git commit with smart message" },
  { id: "diff", icon: "±", syntax: "/diff [path]", description: "Show uncommitted git changes (staged and unstaged) in workspace" },
  { id: "context", icon: "⊞", syntax: "/context", description: "Inspect active context window consumption, memory, and token headroom" },
  { id: "permissions", icon: "⚑", syntax: "/permissions [on|off|status|clear]", description: "Manage tool permissions and toggle auto-approval (YOLO mode)" },
  { id: "prompt", icon: "❖", syntax: "/prompt [name]", description: "Run custom prompt template from .nexus/prompts/ or curated catalog" },
  { id: "chart", icon: "▰", syntax: "/chart <topic or data>", description: "Generate interactive visual chart (Bar, Line, Area, Donut, KPI, or Financial)" },
  { id: "diagram", icon: "◇", syntax: "/diagram <architecture or flow>", description: "Generate interactive Mermaid flowchart, sequence, or architecture diagram" },
  { id: "router", icon: "⤹", syntax: "/router [mode] <query>", description: "Adaptive cognitive router: fast instant answers, deep reasoning, codex, or charts" },
  { id: "goal", icon: "◎", syntax: "/goal <objective>", description: "Autonomous goal loop (G engine)" },
  { id: "clear", icon: "✕", syntax: "/clear", description: "Wipe the visible transcript" },
  { id: "exit", icon: "↗", syntax: "/exit", description: "Close this browser tab" },
];

let liveCatalog: CommandHint[] | null = null;

/** Replace the runtime command catalog from GET /api/commands (with static fallback). */
export function setCommandsCatalog(
  entries: Array<{ id: string; icon: string; syntax: string; description: string; showInPicker?: boolean }>,
): void {
  const normalized: CommandHint[] = entries
    .filter((c) => c.showInPicker !== false)
    .map((c) => ({
      id: c.id.replace(/^\//, ""),
      icon: c.icon,
      syntax: c.syntax,
      description: c.description,
    }));
  if (normalized.length > 0) {
    liveCatalog = normalized;
  }
}

export function getCommandsCatalog(): CommandHint[] {
  return liveCatalog ?? COMMANDS;
}

/**
 * Ranked slash-command suggestions. Tiers (best first): exact id → id prefix
 * → id substring → word-boundary prefix in syntax/description → description
 * substring → fuzzy subsequence of the id → fuzzy subsequence of the
 * description. Ties keep catalog order, so the bare `/` list is stable.
 */
export function suggest(query: string, limit = 8): CommandHint[] {
  const catalog = getCommandsCatalog();
  const q = query.trim().toLowerCase().replace(/^\//, "");
  if (!q) return catalog.slice(0, limit);

  const scored: Array<{ cmd: CommandHint; score: number; index: number }> = [];
  catalog.forEach((cmd, index) => {
    const score = scoreCommand(cmd, q);
    if (score !== null) scored.push({ cmd, score, index });
  });
  scored.sort((a, b) => a.score - b.score || a.index - b.index);
  return scored.slice(0, limit).map((s) => s.cmd);
}

function scoreCommand(cmd: CommandHint, q: string): number | null {
  const id = cmd.id.toLowerCase();
  if (id === q) return 0;
  if (id.startsWith(q)) return 1;
  if (id.includes(q)) return 2;
  const words = `${cmd.syntax} ${cmd.description}`.toLowerCase().split(/[^a-z0-9]+/);
  if (words.some((w) => w.startsWith(q))) return 3;
  if (cmd.description.toLowerCase().includes(q)) return 4;
  if (isSubsequence(q, id)) return 5;
  if (isSubsequence(q, cmd.description.toLowerCase().replace(/[^a-z0-9]+/g, ""))) return 6;
  return null;
}

function isSubsequence(needle: string, haystack: string): boolean {
  if (!needle) return true;
  let i = 0;
  for (const ch of haystack) {
    if (ch === needle[i]) i += 1;
    if (i === needle.length) return true;
  }
  return false;
}

/** A `/query` token ending exactly at the caret (start of line or after whitespace). */
export interface SlashToken {
  /** Index of the `/` character. */
  start: number;
  /** Caret index (exclusive end of the token). */
  end: number;
  query: string;
}

export function parseSlashQuery(value: string, cursor: number): SlashToken | null {
  const caret = Math.max(0, Math.min(cursor, value.length));
  const before = value.slice(0, caret);
  const match = before.match(/(^|\s)\/([a-zA-Z0-9_-]*)$/);
  if (!match || match.index === undefined) return null;
  const query = match[2] ?? "";
  const start = match.index + (match[1]?.length ?? 0);
  return { start, end: caret, query };
}

/** Replace the slash token at the caret with `/${id} `, preserving surrounding text. */
export function applySlashSelection(
  value: string,
  token: SlashToken,
  id: string,
): { text: string; cursor: number } {
  const insert = `/${id} `;
  const text = value.slice(0, token.start) + insert + value.slice(token.end);
  return { text, cursor: token.start + insert.length };
}
