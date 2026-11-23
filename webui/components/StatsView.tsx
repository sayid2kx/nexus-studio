"use client";

import { useNexus } from "@/lib/store";
import { BarChart2, Cpu, Zap, Clock } from "lucide-react";

export default function StatsView() {
  const session = useNexus((x) => x.session);
  const totalTokens = session?.tokensUsed ?? 0;
  const turnsCount = session?.history?.length ?? 0;
  const model = session?.model ?? "gemini-flash-lite-latest";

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
        <div className="flex items-center justify-between text-xs">
          <span className="text-fg-muted">Active model</span>
          <span className="font-mono text-fg">{model}</span>
        </div>
        <div className="flex items-center justify-between text-xs">
          <span className="text-fg-muted">Context limit</span>
          <span className="font-mono text-fg">1,048,576 tokens</span>
        </div>
        <div className="flex items-center justify-between text-xs">
          <span className="text-fg-muted">Temperature</span>
          <span className="font-mono text-fg">0.2</span>
        </div>
      </div>
    </div>
  );
}
