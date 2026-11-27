"use client";

import { useNexus } from "@/lib/store";
import { BarChart2 } from "lucide-react";

export default function StatsView() {
  const session = useNexus((x) => x.session);
  const totalTokens = session?.tokensUsed ?? 0;
  const maxTokens = session?.contextWindow || 1_048_576;
  const turnsCount = session?.history?.length ?? 0;
  const model = session?.model ?? "gemini-flash-lite-latest";
  const modeLabel = session?.modeName || session?.mode || "code";

  return (
    <div className="flex flex-col gap-5 p-4 select-none">
      <div className="flex items-center gap-2 border-b border-line pb-2">
        <BarChart2 size={15} strokeWidth={1.5} className="text-live" />
        <span className="text-xs font-semibold text-fg">Session statistics</span>
      </div>

      {/* Metric Cards - unboxed: a number, a label, and a hairline (Section 12) */}
      <div className="grid grid-cols-2 gap-4">
        <div className="border-b border-line pb-3">
          <div className="font-mono text-2xl font-semibold tabular-nums text-fg">
            {totalTokens.toLocaleString()}
          </div>
          <div className="text-xs text-fg-muted mt-0.5">Total tokens</div>
        </div>

        <div className="border-b border-line pb-3">
          <div className="font-mono text-2xl font-semibold tabular-nums text-fg">
            {turnsCount}
          </div>
          <div className="text-xs text-fg-muted mt-0.5">Turns in history</div>
        </div>
      </div>

      {/* Model Spec */}
      <div className="rounded-lg border border-line bg-surface-1 p-3.5 space-y-2">
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Active model</span>
          <span className="font-mono text-fg truncate">{model}</span>
        </div>
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Active mode</span>
          <span className="font-mono text-fg capitalize">{modeLabel}</span>
        </div>
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Context limit</span>
          <span className="font-mono text-fg tabular-nums">{maxTokens.toLocaleString()} tokens</span>
        </div>
        <div className="flex items-center justify-between text-xs gap-3">
          <span className="text-fg-muted">Sampling profile</span>
          <span className="font-mono text-fg">1.0 · adaptive thinking</span>
        </div>
      </div>
    </div>
  );
}
