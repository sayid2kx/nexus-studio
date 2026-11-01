"use client";

// Todo panel — CLI parity (todo_display.rs): `📋 Tasks · n/m done`,
// in_progress first with its activeForm, completed dim ✓, pending □,
// fold past 8 rows with `… N more tasks`, hidden when empty or all done.

import { useState } from "react";
import { useNexus } from "@/lib/store";
import type { TodoItem } from "@/types/wire";

const FOLD_AT = 8;

export default function TodoPanel() {
  const todos = useNexus((x) => x.session?.todos);

  if (!todos || todos.length === 0) return null;
  if (todos.every((t) => t.status === "completed")) return null;

  const done = todos.filter((t) => t.status === "completed").length;
  // in_progress first, then pending, then completed (tail after fold)
  const ordered = [
    ...todos.filter((t) => t.status === "in_progress"),
    ...todos.filter((t) => t.status === "pending"),
  ];
  const visible = ordered.slice(0, FOLD_AT);
  const hiddenCount = ordered.length - visible.length;

  return (
    <div className="mx-auto w-full max-w-[46rem] px-4 pb-1 pointer-events-none">
      <div className="glass-soft rounded-card px-4 py-2.5 anim-rise">
        <div className="flex items-center gap-2 text-[11.5px] font-semibold uppercase tracking-[0.12em] text-frost-dim">
          <span className="text-teal-core">📋</span>
          tasks
          <span className="text-frost-faint">·</span>
          <span className="text-frost-faint normal-case tracking-normal">
            {done}/{todos.length} done
          </span>
        </div>
        <ul className="mt-1.5 space-y-1">
          {visible.map((t, i) => (
            <li key={i} className="flex items-baseline gap-2 text-[13px]">
              <Glyph status={t.status} />
              <span
                className={
                  t.status === "completed"
                    ? "text-frost-faint line-through decoration-frost-faint/40"
                    : t.status === "in_progress"
                      ? "text-frost"
                      : "text-frost-dim"
                }
              >
                {t.status === "in_progress" ? t.activeForm : t.content}
              </span>
            </li>
          ))}
        </ul>
        {hiddenCount > 0 && (
          <div className="mt-1.5 pl-5 text-[11.5px] text-frost-faint">
            … {hiddenCount} more task{hiddenCount === 1 ? "" : "s"}
          </div>
        )}
      </div>
    </div>
  );
}

function Glyph({ status }: { status: TodoItem["status"] }) {
  if (status === "completed") return <span className="text-mint/80 text-[11px]">✓</span>;
  if (status === "in_progress")
    return (
      <span className="inline-block h-2 w-2 shrink-0 translate-y-[1px] self-center rounded-full bg-teal-core shadow-[0_0_6px_1px_rgb(69_227_200/0.55)]" />
    );
  return <span className="inline-block h-2 w-2 shrink-0 self-center rounded-[3px] border border-frost-faint/70" />;
}
