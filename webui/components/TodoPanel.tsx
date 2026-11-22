"use client";

// Apple Reminders-style task list — compact glass card for the workspace dock.

import type { TodoItem } from "@/types/wire";
import { Badge } from "@/components/ui/badge";

export function TodoList({ todos }: { todos: TodoItem[] }) {
  if (todos.length === 0) return null;
  if (todos.every((t) => t.status === "completed")) return null;

  const done = todos.filter((t) => t.status === "completed").length;
  const total = todos.length;
  const ordered = [
    ...todos.filter((t) => t.status === "in_progress"),
    ...todos.filter((t) => t.status === "pending"),
  ];
  const FOLD_AT = 5;
  const visible = ordered.slice(0, FOLD_AT);
  const hiddenCount = ordered.length - visible.length;
  const progressPct = Math.round((done / total) * 100);

  return (
    <div className="glass-soft rounded-[16px] border border-line p-3.5 shadow-sm anim-rise">
      <div className="flex items-center justify-between text-[11px] font-semibold text-frost-dim">
        <div className="flex items-center gap-2">
          <span className="text-teal-bright text-[13px]">☑</span>
          <span className="uppercase tracking-[0.1em]">Tasks</span>
          <span className="text-frost-faint">·</span>
          <span className="font-normal tabular-nums text-frost-faint">
            {done} of {total}
          </span>
        </div>
        <Badge variant={progressPct === 100 ? "mint" : "teal"} className="text-[10px] py-0 px-1.5 font-mono">
          {progressPct}%
        </Badge>
      </div>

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
