"use client";

// Apple Reminders / visionOS style task panel (`📋 Tasks · n/m done`).

import { useNexus } from "@/lib/store";
import type { TodoItem } from "@/types/wire";

const FOLD_AT = 8;

export default function TodoPanel() {
  const todos = useNexus((x) => x.session?.todos);

  if (!todos || todos.length === 0) return null;
  if (todos.every((t) => t.status === "completed")) return null;

  const done = todos.filter((t) => t.status === "completed").length;
  const ordered = [
    ...todos.filter((t) => t.status === "in_progress"),
    ...todos.filter((t) => t.status === "pending"),
  ];
  const visible = ordered.slice(0, FOLD_AT);
  const hiddenCount = ordered.length - visible.length;
  const progressPct = Math.round((done / todos.length) * 100);

  return (
    <div className="pointer-events-none mx-auto w-full max-w-[50rem] px-4 pb-2">
      <div className="glass-soft rounded-[18px] border border-line p-3.5 shadow-sm anim-rise backdrop-blur-xl">
        <div className="flex items-center justify-between text-[11px] font-semibold text-frost-dim">
          <div className="flex items-center gap-2">
            <span className="text-teal-bright text-[13px]">☑</span>
            <span className="uppercase tracking-[0.1em]">Tasks</span>
            <span className="text-frost-faint">·</span>
            <span className="font-normal text-frost-faint">
              {done} of {todos.length} done
            </span>
          </div>
          <span className="font-mono text-[10px] text-frost-faint">{progressPct}%</span>
        </div>

        {/* Mini progress track */}
        <div className="mt-2 h-[3px] overflow-hidden rounded-full bg-ink-700/50">
          <div
            className="h-full rounded-full bg-gradient-to-r from-teal-bright to-mint transition-all duration-300"
            style={{ width: `${progressPct}%` }}
          />
        </div>

        <ul className="mt-2.5 space-y-1.5">
          {visible.map((t, i) => (
            <li key={i} className="flex items-start gap-2.5 text-[12.5px]">
              <Glyph status={t.status} />
              <span
                className={`min-w-0 leading-snug ${
                  t.status === "completed"
                    ? "text-frost-faint line-through decoration-frost-faint/40"
                    : t.status === "in_progress"
                      ? "text-frost font-medium"
                      : "text-frost-dim"
                }`}
              >
                {t.status === "in_progress" ? t.activeForm : t.content}
              </span>
            </li>
          ))}
        </ul>

        {hiddenCount > 0 && (
          <div className="mt-2 pl-6 text-[11px] text-frost-faint">
            … {hiddenCount} more task{hiddenCount === 1 ? "" : "s"}
          </div>
        )}
      </div>
    </div>
  );
}

function Glyph({ status }: { status: TodoItem["status"] }) {
  if (status === "completed") {
    return (
      <span className="grid h-4 w-4 shrink-0 place-items-center rounded-full bg-mint/15 text-[10px] font-bold text-mint">
        ✓
      </span>
    );
  }
  if (status === "in_progress") {
    return (
      <span className="relative mt-0.5 grid h-4 w-4 shrink-0 place-items-center">
        <span className="h-2 w-2 rounded-full bg-teal-bright shadow-[0_0_8px_rgba(0,122,255,0.7)] animate-pulse" />
      </span>
    );
  }
  return (
    <span className="mt-0.5 inline-block h-3.5 w-3.5 shrink-0 rounded-full border border-frost-faint/60" />
  );
}
