"use client";

// Turn renderers — the transcript's atoms.

import type { MessageItem, ToolCallEntry, WelcomeInfo } from "@/types/wire";
import { Markdown } from "./Markdown";
import { Chip } from "./Rail";

export const MODE_TONE: Record<string, { color: string }> = {
  code: { color: "var(--color-mode-code)" },
  architect: { color: "var(--color-mode-architect)" },
  debug: { color: "var(--color-mode-debug)" },
  general: { color: "var(--color-mode-general)" },
  creative: { color: "var(--color-mode-creative)" },
};

export function WelcomeHero({ w }: { w: WelcomeInfo }) {
  return (
    <div className="mx-auto mb-10 max-w-2xl pt-14 text-center anim-rise">
      <div className="font-display text-6xl italic leading-none tracking-tight text-gradteal">nexus</div>
      <p className="mt-4 font-display text-[22px] italic tracking-tight text-frost/85">
        your workspace co-driver — plan, build, review.
      </p>
      <div className="mt-7 flex flex-wrap items-center justify-center gap-1.5">
        <Chip icon="◆" label={w.model} />
        <Chip icon="✦" label={w.mode} />
        {w.cwd && <Chip icon="⌂" label={w.cwd} />}
        {w.gitBranch && <Chip icon="⌥" label={w.gitBranch} />}
        {w.contextFile && <Chip icon="🧠" label={w.contextFile} />}
        <Chip
          icon={w.hasApiKey ? "➶" : "⚠"}
          label={w.hasApiKey ? "api key set" : "no api key"}
        />
      </div>
      {!w.hasApiKey && (
        <p className="mt-6 text-[13px] text-amber-hint">
          ⚠️ <b className="font-semibold">GEMINI_API_KEY not set.</b> Configure it in the server&apos;s
          <code className="font-mono text-[12px]">.env</code> to enable turns.
        </p>
      )}
    </div>
  );
}

export function UserTurn({ m }: { m: MessageItem }) {
  return (
    <div className="flex flex-col items-end anim-rise">
      <div className="max-w-[85%] rounded-[18px] rounded-br-[7px] bg-[#0a84ff] px-4 py-2.5 shadow-[0_6px_18px_-8px_rgb(10_132_255/0.55)]">
        <p className="whitespace-pre-wrap text-[15px] leading-relaxed text-white">{m.content}</p>
        {m.attachments?.length > 0 && (
          <div className="mt-2 flex flex-wrap gap-1.5">
            {m.attachments.map((a) => (
              <span
                key={a.filePath}
                className="inline-flex max-w-full items-center gap-1 truncate rounded-full bg-black/20 px-2.5 py-0.5 text-[11px] font-medium text-white/90"
              >
                📎 <span className="truncate">{a.fileName} · {a.formattedSize}</span>
              </span>
            ))}
          </div>
        )}
      </div>
      <div className="mt-1 px-0.5 text-[10.5px] font-medium tabular-nums text-frost-faint">
        you · {hm(m.timestamp)}
      </div>
    </div>
  );
}

export function SystemNotice({ m }: { m: MessageItem }) {
  const warn = /⚠|error|Could not/i.test(m.content);
  return (
    <div className="anim-fade text-center">
      <span
        className={`inline-block max-w-[80%] rounded-full px-3.5 py-1.5 text-[12.5px] leading-snug ${
          warn
            ? "bg-ember/15 text-ember/95"
            : "bg-white/[0.06] text-frost-dim"
        }`}
      >
        {m.content.replace(/^\*\*|\*\*$/g, "").replace(/\*\*/g, "")}
      </span>
    </div>
  );
}

export function AssistantTurn({ m }: { m: MessageItem }) {
  const model = m.modelId ?? "";
  return (
    <div className="anim-rise">
      <Header model={model} mode={m.modeId} m={m} />
      {m.toolCalls?.length > 0 && <ToolGroup calls={m.toolCalls} live={false} />}
      <Markdown text={m.content} />
      {footer(m)}
    </div>
  );
}

export function Header({
  m,
  model,
  mode,
}: {
  m: MessageItem;
  model: string;
  mode?: string;
}) {
  const tone = mode ? MODE_TONE[mode]?.color : undefined;
  return (
    <div className="mb-2 flex items-center gap-2.5">
      <span className="text-[13px] leading-none text-violet-frost">◆</span>
      <span className="text-[12px] font-medium tracking-[-0.005em] text-frost-dim">nexus</span>
      <span className="text-[11px] font-medium tabular-nums text-frost-faint">
        {hm(m.timestamp)}
      </span>
      {mode && (
        <span
          className="rounded-full px-2 py-px text-[10.5px] font-medium"
          style={{ color: tone, background: `${tone}1f` }}
        >
          {mode}
        </span>
      )}
      {model && <span className="font-mono text-[10.5px] text-frost-faint/70">{model}</span>}
    </div>
  );
}

function footer(m: MessageItem) {
  const bits: string[] = [];
  if (m.totalMs) bits.push(`▸ ${(m.totalMs / 1000).toFixed(1)}s`);
  if (m.thinkingMs) bits.push(`⏳ ${(m.thinkingMs / 1000).toFixed(1)}s think`);
  if (m.modelId) bits.push(`⚙ ${m.modelId}`);
  if (!bits.length) return null;
  return (
    <div className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-white/[0.06] pt-2 text-[11px] text-frost-faint/80">
      {bits.map((b, i) => (
        <span key={i}>{b}</span>
      ))}
    </div>
  );
}

export function ToolGroup({
  calls,
  live,
}: {
  calls: ToolCallEntry[];
  live: boolean;
}) {
  return (
    <div className="mb-3 space-y-1.5">
      {calls.map((c) => (
        <ToolCard key={c.id} call={c} live={live && c.status !== "done" && c.status !== "error"} />
      ))}
    </div>
  );
}

function ToolCard({ call: c, live }: { call: ToolCallEntry; live: boolean }) {
  const risk = RISK[c.name] ?? "neutral";
  const dot =
    risk === "mutating"
      ? "bg-amber-hint"
      : risk === "dangerous"
        ? "bg-ember"
        : "bg-mint";
  const statusGlyph =
    c.status === "running" || live ? (
      <span className="anim-breathe inline-block h-2.5 w-0.5 rounded-full bg-teal-core" />
    ) : c.status === "error" ? (
      <span className="text-ember">✕</span>
    ) : (
      <span className="text-mint">✓</span>
    );

  return (
    <details className="glass-soft group rounded-[12px]" open={c.status === "error"}>
      <summary className="flex cursor-pointer list-none items-center gap-2 px-3 py-1.5 text-[12.5px]">
        <span className={`h-1.5 w-1.5 rounded-full ${dot} ${c.status === "awaiting" ? "animate-pulse" : ""}`} />
        {statusGlyph}
        <span className="font-mono text-frost/90">{c.name}</span>
        <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-frost-faint">
          {argSummary(c)}
        </span>
        {c.durationMs && (
          <span className="text-[10.5px] tabular-nums text-frost-faint">{c.durationMs}ms</span>
        )}
      </summary>
      <div className="border-t border-white/6 px-3 py-2.5">
        <pre className="max-h-56 overflow-auto whitespace-pre-wrap break-words font-mono text-[11.5px] leading-relaxed text-frost-dim">
          {c.output ?? c.error ?? argsJson(c)}
        </pre>
        {(c.output ?? c.error) && (
          <details className="mt-1.5">
            <summary className="cursor-pointer text-[10.5px] text-frost-faint hover:text-frost-dim">args</summary>
            <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap font-mono text-[10.5px] text-frost-faint/80">
              {argsJson(c)}
            </pre>
          </details>
        )}
      </div>
    </details>
  );
}

export const RISK: Record<string, "mutating" | "dangerous" | "neutral"> = {
  write_file: "mutating",
  edit_file: "mutating",
  run_shell: "dangerous",
  download_file: "mutating",
  search_replace: "mutating",
};

function argSummary(c: ToolCallEntry): string {
  const a = (c.args ?? {}) as Record<string, unknown>;
  const first = Object.values(a)[0];
  if (typeof first === "string") return first.length > 90 ? first.slice(0, 90) + "…" : first;
  return Object.keys(a).slice(0, 3).join(", ");
}

function argsJson(c: ToolCallEntry): string {
  try {
    return JSON.stringify(c.args, null, 2);
  } catch {
    return String(c.args);
  }
}

function hm(iso: string): string {
  const d = new Date(iso);
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}
