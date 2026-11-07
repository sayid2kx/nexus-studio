"use client";

// Apple VisionOS style autonomous goal card with milestone tracking.

import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { pushToast, useNexus } from "@/lib/store";
import type { GoalStatusWire, GoalStateWire } from "@/types/wire";

const STATUS: Record<GoalStatusWire, { label: string; tone: string }> = {
  idle: { label: "Ready", tone: "text-frost-faint" },
  planning: { label: "Planning", tone: "text-violet-frost" },
  running: { label: "Working", tone: "text-teal-bright" },
  verifying: { label: "Verifying", tone: "text-amber-hint" },
  completed: { label: "Complete", tone: "text-mint" },
  failed: { label: "Blocked", tone: "text-ember" },
  aborted: { label: "Stopped", tone: "text-frost-faint" },
};

export default function GoalPanel() {
  const goal = useNexus((s) => s.session?.goal ?? null);
  if (!goal) return null;

  const live = goal.status === "planning" || goal.status === "running" || goal.status === "verifying";
  const completed = goal.steps.filter((step) => step.status === "completed").length;
  const progress = goal.steps.length ? completed / goal.steps.length : 0;
  const status = STATUS[goal.status];

  return (
    <section className="mx-auto w-full max-w-[50rem] px-4 pt-3" aria-label="Autonomous goal progress">
      <div className="glass overflow-hidden rounded-[20px] border border-violet-frost/25 shadow-lg">
        <div className="flex items-start gap-3.5 px-4.5 py-4">
          <span className="mt-0.5 grid h-8 w-8 shrink-0 place-items-center rounded-[11px] bg-violet-frost/15 text-[16px] text-violet-frost">
            🎯
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
              <span className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-violet-frost">
                Autonomous Goal
              </span>
              <span className={`text-[10.5px] font-semibold ${status.tone}`}>{status.label}</span>
              {live && (
                <span className="text-[10.5px] tabular-nums text-frost-faint">
                  iteration {goal.iteration}/{goal.maxIterations}
                </span>
              )}
            </div>
            <h2 className="mt-1 truncate text-[14px] font-semibold text-frost" title={goal.objective}>
              {goal.objective}
            </h2>
            <p className="mt-1 text-[12px] leading-relaxed text-frost-dim">{goal.currentAction}</p>
            {goal.steps.length > 0 && (
              <div className="mt-3">
                <div className="mb-1.5 flex items-center justify-between text-[10.5px] text-frost-faint">
                  <span>{completed} of {goal.steps.length} milestones complete</span>
                  {goal.activeToolCalls.length > 0 && (
                    <span className="text-teal-bright font-medium">
                      {goal.activeToolCalls.length} active tool{goal.activeToolCalls.length === 1 ? "" : "s"}
                    </span>
                  )}
                </div>
                <div className="h-1.5 overflow-hidden rounded-full bg-ink-700/50">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-violet-frost via-teal-bright to-mint transition-all duration-300"
                    style={{ width: `${progress * 100}%` }}
                  />
                </div>
              </div>
            )}
            {goal.finalSummary && (
              <p className="mt-2 text-[12px] leading-relaxed text-frost-dim">{goal.finalSummary}</p>
            )}
          </div>
          {live && (
            <button
              type="button"
              aria-label="Stop goal with Escape"
              onClick={() =>
                void api
                  .cancel()
                  .catch((e) => pushToast(e instanceof Error ? e.message : String(e)))
                  .finally(() => resyncState().catch(() => undefined))
              }
              className="spring-press flex shrink-0 items-center gap-1.5 rounded-full bg-ember/14 px-3 py-1.5 text-[11px] font-semibold text-ember transition hover:bg-ember/22 active:scale-95"
            >
              <span>Stop</span>
              <kbd className="kbd border-ember/25 text-ember opacity-80">⎋</kbd>
            </button>
          )}
        </div>
        {(goal.steps.length > 0 || goal.logs.length > 0) && (
          <details className="border-t border-line/70 px-4.5 py-2.5">
            <summary className="cursor-pointer text-[11px] font-medium text-frost-faint transition hover:text-frost">
              View Milestones & Activity
            </summary>
            <GoalDetails goal={goal} />
          </details>
        )}
      </div>
    </section>
  );
}

function GoalDetails({ goal }: { goal: GoalStateWire }) {
  return (
    <div className="grid gap-3 pb-2 pt-3 sm:grid-cols-2">
      <ol className="space-y-1.5">
        {goal.steps.map((step) => (
          <li key={step.id} className="flex items-start gap-2 text-[11.5px] leading-relaxed">
            <span
              className={
                step.status === "completed"
                  ? "text-mint font-bold"
                  : step.status === "running"
                    ? "text-teal-bright"
                    : step.status === "failed"
                      ? "text-ember font-bold"
                      : "text-frost-faint"
              }
            >
              {step.status === "completed" ? "✓" : step.status === "running" ? "▸" : step.status === "failed" ? "!" : "○"}
            </span>
            <span className={step.status === "completed" ? "text-frost-faint" : "text-frost-dim"}>
              {step.title}
            </span>
          </li>
        ))}
      </ol>
      {goal.logs.length > 0 && (
        <ul className="max-h-36 space-y-1 overflow-auto rounded-[10px] bg-surface-inset p-2 font-mono text-[10px] leading-relaxed text-frost-faint">
          {goal.logs.slice(-8).map((line, index) => (
            <li key={`${index}-${line}`}>{line}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
