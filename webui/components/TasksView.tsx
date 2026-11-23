"use client";

import { useNexus } from "@/lib/store";
import type { TodoItem, GoalStateWire, GoalStepWire } from "@/types/wire";
import { Check, Circle, Clock, CheckSquare, Target } from "lucide-react";

export default function TasksView() {
  const todos = useNexus((x) => x.session?.todos) ?? [];
  const goal = useNexus((x) => x.session?.goal) ?? null;

  return (
    <div className="flex flex-col gap-6 p-4">
      {/* Goal Engine Section */}
      {goal && <GoalSection goal={goal} />}

      {/* Todo Checklist Section */}
      <section className="space-y-3">
        <div className="flex items-center justify-between border-b border-line pb-2">
          <div className="flex items-center gap-2">
            <CheckSquare size={15} strokeWidth={1.5} className="text-live" />
            <span className="text-xs font-semibold text-fg">Tasks checklist</span>
          </div>
          <span className="font-mono text-2xs text-fg-subtle tabular-nums">
            {todos.filter((t) => t.status === "completed").length} / {todos.length} done
          </span>
        </div>

        {todos.length === 0 ? (
          <div className="rounded-lg border border-line bg-surface-2 p-4 text-center">
            <p className="text-xs text-fg-muted">No active tasks in this turn.</p>
            <p className="text-2xs text-fg-subtle mt-1">Tasks appear as the agent breaks down your goal.</p>
          </div>
        ) : (
          <div className="divide-y divide-line rounded-lg border border-line bg-surface-1 overflow-hidden">
            {todos.map((t, idx) => (
              <div
                key={idx}
                className="flex items-start gap-2.5 px-3 py-2.5 text-xs hover:bg-surface-2/60 transition"
              >
                <div className="mt-0.5 shrink-0">
                  {t.status === "completed" ? (
                    <div className="flex h-3.5 w-3.5 items-center justify-center rounded bg-ok-soft text-ok border border-ok/30">
                      <Check size={10} strokeWidth={2} />
                    </div>
                  ) : t.status === "in_progress" ? (
                    <div className="flex h-3.5 w-3.5 items-center justify-center rounded bg-live-soft text-live border border-live/30">
                      <span className="h-1.5 w-1.5 rounded-full bg-live anim-live-pulse" />
                    </div>
                  ) : (
                    <div className="h-3.5 w-3.5 rounded border border-line-strong bg-surface-2" />
                  )}
                </div>

                <div className="min-w-0 flex-1 leading-relaxed">
                  <span
                    className={
                      t.status === "completed"
                        ? "text-fg-subtle line-through"
                        : t.status === "in_progress"
                          ? "text-fg font-medium"
                          : "text-fg-muted"
                    }
                  >
                    {t.status === "in_progress" && t.activeForm ? t.activeForm : t.content}
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

function GoalSection({ goal }: { goal: GoalStateWire }) {
  const steps = goal.steps ?? [];
  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between border-b border-line pb-2">
        <div className="flex items-center gap-2">
          <Target size={15} strokeWidth={1.5} className="text-attn" />
          <span className="text-xs font-semibold text-fg">Goal engine</span>
        </div>
        <span className="text-2xs font-medium text-attn bg-attn-soft px-2 py-0.5 rounded border border-attn/20 capitalize">
          {goal.status}
        </span>
      </div>

      <div className="rounded-lg border border-line bg-surface-1 p-3.5 space-y-2">
        <div className="text-xs font-medium text-fg">{goal.objective}</div>

        {/* Progress is a Thread (Guideline Section 12) */}
        {steps.length > 0 && (
          <div className="relative pl-5 pt-2 space-y-3">
            <div className="absolute left-2 top-3 bottom-3 w-px bg-line" />
            {steps.map((st, i) => {
              const isDone = st.status === "completed";
              const isRunning = st.status === "running";
              return (
                <div key={i} className="relative flex items-start gap-2.5 text-xs">
                  <div
                    className={`absolute -left-[15px] top-1 h-2 w-2 rounded-full ${
                      isDone
                        ? "bg-ok"
                        : isRunning
                          ? "bg-live anim-live-pulse"
                          : "bg-surface-3 border border-line-strong"
                    }`}
                  />
                  <span
                    className={`leading-tight ${
                      isDone ? "text-fg-subtle" : isRunning ? "text-live font-medium" : "text-fg-muted"
                    }`}
                  >
                    {st.title}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
}
