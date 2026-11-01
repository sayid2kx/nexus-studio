"use client";

// Turn renderers — the transcript's atoms.

import { useMemo } from "react";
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
    <div className="mx-auto mb-10 max-w-2xl pt-10 text-center anim-rise">
      <div className="font-display text-6xl italic leading-none text-gradteal">nexus</div>
      <p className="mt-4 font-display text-xl italic text-frost/85">
        your workspace co-driver — plan, build, review.
      </p>
      <div className="mt-6 flex flex-wrap items-center justify-center gap-1.5">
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
        <p className="mt-5 text-[13px] text-amber-hint">
          ⚠️ <b>GEMINI_API_KEY not set.</b> Configure it in the server's
          <code>.env</code> to enable turns.
        </p>
      )}
    </div>
  );
}

export function UserTurn({ m }: { m: MessageItem }) {
  const time = hm(m.timestamp);
  return (
    <div className="flex justify-end anim-rise">
      <div className="glass max-w-[85%] rounded-dialog rounded-br-[6px] px-4 py-3">
        <div className="flex items-baseline gap-2.5">
          <span className="text-[12px] font-semibold text-blue-frost">you</span>
          <span className="text-[11px] text-frost-faint">{time}</span>
        </div>
        <p className="mt-1.5 whitespace-pre-wrap text-[15px] leading-relaxed">{m.content}</p>
        {m.attachments?.length > 0 && (
          <div className="mt-2 flex flex-wrap gap-1.5">
            {m.attachments.map((a) => (
              <Chip key={a.filePath} icon="📎" label={`${a.fileName} · ${a.formattedSize}`} />
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

export function SystemNotice({ m }: { m: MessageItem }) {
  const warn = /⚠|error|Could not/i.test(m.content);
  return (
    <div className="anim-fade text-center">
      <span
        className={`inline-block max-w-[80%] rounded-chip border px-3.5 py-1.5 text-[13px] leading-snug ${
          warn
            ? "border-ember/30 bg-ember/10 text-ember/95"
            : "border-white/8 bg-ink-800/60 text-frost-dim"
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
      <span className="text-[11.5px] tracking-wide text-frost-faint">
        nexus · {hm(m.timestamp)}
      </span>
      {mode && (
        <span
          className="rounded-chip border px-2 py-px text-[10.5px]"
          style={{ borderColor: `${tone}44`, color: tone, background: `${tone}12` }}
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
    <div className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-white/5 pt-2 text-[11px] text-frost-faint/80">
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
    <details className="glass-soft group rounded-card" open={c.status === "error"}>
      <summary className="flex cursor-pointer list-none items-center gap-2 px-3 py-1.5 text-[12.5px]">
        <span className={`h-1.5 w-1.5 rounded-full ${dot} ${c.status === "awaiting" ? "animate-pulse" : ""}`} />
        {statusGlyph}
        <span className="font-mono text-frost/90">{c.name}</span>
        <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-frost-faint">
          {argSummary(c)}
        </span>
        {c.durationMs && (
          <span className="text-[10.5px] text-frost-faint">{c.durationMs}ms</span>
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
