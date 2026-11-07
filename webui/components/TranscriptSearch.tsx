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
    <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-slate-900/90 border border-slate-700/80 shadow-lg backdrop-blur-md animate-in fade-in slide-in-from-top-2">
      <span className="text-xs text-slate-400">🔍</span>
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
        className="w-44 sm:w-56 bg-transparent text-xs text-slate-200 placeholder-slate-500 focus:outline-none"
      />

      {query && (
        <span className="text-[11px] font-mono text-slate-400 whitespace-nowrap px-1">
          {matchesCount > 0 ? `${currentMatchIndex + 1} of ${matchesCount}` : "0 matches"}
        </span>
      )}

      <div className="flex items-center gap-1 border-l border-slate-700/80 pl-1.5">
        <button
          type="button"
          title="Previous match (Shift+Enter)"
          onClick={onPrevMatch}
          disabled={matchesCount === 0}
          className="w-6 h-6 rounded flex items-center justify-center text-xs text-slate-400 hover:text-slate-100 hover:bg-slate-800 disabled:opacity-30 disabled:hover:bg-transparent"
        >
          ▲
        </button>
        <button
          type="button"
          title="Next match (Enter)"
          onClick={onNextMatch}
          disabled={matchesCount === 0}
          className="w-6 h-6 rounded flex items-center justify-center text-xs text-slate-400 hover:text-slate-100 hover:bg-slate-800 disabled:opacity-30 disabled:hover:bg-transparent"
        >
          ▼
        </button>
        <button
          type="button"
          title="Close search (Esc)"
          onClick={onClose}
          className="w-6 h-6 rounded flex items-center justify-center text-xs text-slate-400 hover:text-slate-100 hover:bg-slate-800"
        >
          ✕
        </button>
      </div>
    </div>
  );
}
