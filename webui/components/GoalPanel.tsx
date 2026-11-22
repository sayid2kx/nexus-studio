"use client";

// Apple VisionOS-style autonomous goal card — compact glass card for the
// workspace dock (phase, iteration, milestones).

import type { GoalStatusWire, GoalStateWire } from "@/types/wire";
import { Badge } from "@/components/ui/badge";

const STATUS: Record<GoalStatusWire, { label: string; tone: string; dot: string }> = {
  idle: { label: "Ready", tone: "text-frost-faint", dot: "bg-frost-faint/60" },
  planning: { label: "Planning", tone: "text-violet-frost", dot: "bg-violet-frost" },
  running: { label: "Working", tone: "text-teal-bright", dot: "bg-teal-bright" },
  verifying: { label: "Verifying", tone: "text-amber-hint", dot: "bg-amber-hint" },
  completed: { label: "Complete", tone: "text-mint", dot: "bg-mint" },
  failed: { label: "Blocked", tone: "text-ember", dot: "bg-ember" },
  aborted: { label: "Stopped", tone: "text-frost-faint", dot: "bg-frost-faint" },
};

export function GoalCard({ goal }: { goal: GoalStateWire | null }) {
  if (!goal) return null;

  const live = goal.status === "planning" || goal.status === "running" || goal.status === "verifying";
  const completed = goal.steps.filter((step) => step.status === "completed").length;
  const progress = goal.steps.length ? completed / goal.steps.length : 0;
  const status = STATUS[goal.status];

  return (
    <div className="glass-soft rounded-[16px] border border-line p-3.5 shadow-sm anim-rise" aria-label="Autonomous goal progress">
      <div className="flex items-center gap-2">
        <span className={`h-2 w-2 shrink-0 rounded-full ${status.dot} ${live ? "animate-pulse" : ""}`} />
        <span className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-violet-frost">
          Autonomous Goal
        </span>
        <Badge variant={live ? "violet" : "secondary"} className="text-[10px] py-0 px-2">
          {status.label}
        </Badge>
        {live && (
          <span className="text-[10.5px] tabular-nums text-frost-faint">
            iter {goal.iteration}/{goal.maxIterations}
          </span>
        )}
      </div>
      <h2 className="mt-1 truncate text-[12.5px] font-semibold text-frost" title={goal.objective}>
        {goal.objective}
      </h2>
      <p className="mt-1 text-[11.5px] leading-relaxed text-frost-dim">{goal.currentAction}</p>
      {goal.steps.length > 0 && (
        <div className="mt-2">
          <div className="mb-1.5 flex items-center justify-between text-[10px] text-frost-faint">
            <span>{completed}/{goal.steps.length} milestones</span>
            {goal.activeToolCalls.length > 0 && (
              <span className="text-teal-bright font-medium">
                {goal.activeToolCalls.length} active
              </span>
            )}
          </div>
          <div className="h-1.5 overflow-hidden rounded-full bg-ink-700/50">
            <div
              className="h-full rounded-full bg-gradient-to-r from-violet-frost via-teal-bright to-mint transition-all duration-300"
              style={{ width: `${Math.max(progress * 100, goal.steps.length > 0 ? 3 : 0)}%` }}
            />
          </div>
        </div>
      )}
    </div>
  );
}
