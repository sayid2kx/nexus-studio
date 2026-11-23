"use client";

import { useNexus, pushToast } from "@/lib/store";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { Shield, Sparkles, Database } from "lucide-react";

export default function StatusLine() {
  const s = useNexus((x) => x.session);
  const model = s?.model ?? "gemini-flash-lite-latest";
  const modelShort = model.includes("lite") ? "Flash Lite" : "Flash";

  // Context gauge calculation
  // Typical Flash context window is 1,048,576 tokens
  const totalTokens = s?.tokensUsed ?? 0;
  const maxTokens = 1_000_000;
  const contextRatio = Math.min(totalTokens / maxTokens, 1);
  const contextPercent = Math.round(contextRatio * 100);

  // Color logic: neutral until 70%, brass to 90%, then ember
  const gaugeColor =
    contextRatio >= 0.9 ? "bg-err" : contextRatio >= 0.7 ? "bg-attn" : "bg-fg-muted";

  const handleCompact = () => {
    void api
      .message("/compact")
      .then(() => pushToast("Compacting session history…"))
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const handleToggleModel = () => {
    const nextId = model.includes("lite") ? "gemini-flash-latest" : "gemini-flash-lite-latest";
    const nextLabel = nextId.includes("lite") ? "Gemini Flash Lite" : "Gemini Flash";
    void api
      .setModel(nextId)
      .then(() => {
        useNexus.getState().patchSession({ model: nextId, modelName: nextLabel });
        pushToast(`Switched model to ${nextLabel}`);
      })
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  return (
    <footer className="hidden md:flex z-20 h-7 w-full shrink-0 items-center justify-between border-t border-line bg-surface-1 px-4 text-xs select-none">
      {/* Left: Model & Context Gauge */}
      <div className="flex h-full items-center gap-4">
        {/* Model switcher */}
        <button
          type="button"
          onClick={handleToggleModel}
          className="flex h-full min-h-[28px] items-center gap-1.5 px-1.5 text-fg-muted hover:text-fg transition"
          title="Click to toggle model"
        >
          <Sparkles size={12} strokeWidth={1.5} className="text-live" />
          <span className="font-medium text-[11.5px]">{modelShort}</span>
        </button>

        {/* Context Gauge: 2px bar, neutral -> brass -> ember */}
        <button
          type="button"
          onClick={handleCompact}
          className="flex h-full min-h-[28px] items-center gap-2 px-1.5 group cursor-pointer"
          title={`Context used: ${contextPercent}% (${totalTokens.toLocaleString()} tokens). Click to compact.`}
        >
          <div className="flex items-center gap-1 text-[11px] text-fg-subtle group-hover:text-fg transition">
            <Database size={11} strokeWidth={1.5} />
            <span className="tabular-nums font-mono">{contextPercent}%</span>
          </div>
          <div className="h-0.5 w-16 rounded-full bg-surface-3 overflow-hidden">
            <div
              className={`h-full ${gaugeColor} transition-all duration-300`}
              style={{ width: `${Math.max(contextPercent, 2)}%` }}
            />
          </div>
        </button>
      </div>

      {/* Right: Permissions state & Session duration / tokens */}
      <div className="flex h-full items-center gap-3">
        {/* Permission status: YOLO shown in brass */}
        <div className="flex items-center gap-1 text-[11px]">
          <Shield size={11} strokeWidth={1.5} className="text-fg-subtle" />
          <span className="text-fg-subtle">Permissions:</span>
          <span className="font-medium text-fg-muted">Guarded</span>
        </div>

        {/* Session token count */}
        {totalTokens > 0 && (
          <span className="hidden sm:inline font-mono tabular-nums text-[10.5px] text-fg-subtle">
            {totalTokens.toLocaleString()} tok
          </span>
        )}
      </div>
    </footer>
  );
}
