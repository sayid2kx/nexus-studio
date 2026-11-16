"use client";

import { useEffect, useState } from "react";

interface TranscriptSearchProps {
  onSearchChange: (query: string) => void;
  matchesCount: number;
  currentMatchIndex: number;
  onNextMatch: () => void;
  onPrevMatch: () => void;
  onClose: () => void;
}

export function TranscriptSearch({
  onSearchChange,
  matchesCount,
  currentMatchIndex,
  onNextMatch,
  onPrevMatch,
  onClose,
}: TranscriptSearchProps) {
  const [query, setQuery] = useState<string>("");

  useEffect(() => {
    onSearchChange(query);
  }, [query, onSearchChange]);

  return (
    <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-panel border border-line shadow-lg backdrop-blur-md animate-in fade-in slide-in-from-top-2">
      <span className="text-xs text-frost-dim">🔍</span>
      <input
        type="text"
        autoFocus
        placeholder="Search conversation..."
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            if (e.shiftKey) onPrevMatch();
            else onNextMatch();
          } else if (e.key === "Escape") {
            onClose();
          }
        }}
        className="w-44 sm:w-56 bg-transparent text-xs text-frost placeholder-frost-faint focus:outline-none"
      />

      {query && (
        <span className="text-[11px] font-mono text-frost-dim whitespace-nowrap px-1">
          {matchesCount > 0 ? `${currentMatchIndex + 1} of ${matchesCount}` : "0 matches"}
        </span>
      )}

      <div className="flex items-center gap-1 border-l border-line pl-1.5">
        <button
          type="button"
          title="Previous match (Shift+Enter)"
          onClick={onPrevMatch}
          disabled={matchesCount === 0}
          className="w-7 h-7 rounded flex items-center justify-center text-xs text-frost-dim hover:text-frost hover:bg-panel-hover disabled:opacity-30 disabled:hover:bg-transparent"
        >
          ▲
        </button>
        <button
          type="button"
          title="Next match (Enter)"
          onClick={onNextMatch}
          disabled={matchesCount === 0}
          className="w-7 h-7 rounded flex items-center justify-center text-xs text-frost-dim hover:text-frost hover:bg-panel-hover disabled:opacity-30 disabled:hover:bg-transparent"
        >
          ▼
        </button>
        <button
          type="button"
          title="Close search (Esc)"
          onClick={onClose}
          className="w-7 h-7 rounded flex items-center justify-center text-xs text-frost-dim hover:text-frost hover:bg-panel-hover"
        >
          ✕
        </button>
      </div>
    </div>
  );
}
