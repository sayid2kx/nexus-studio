"use client";

import { useEffect, useState } from "react";
import { Search, ChevronUp, ChevronDown, X } from "lucide-react";
import { Input } from "@/components/ui/input";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";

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
    <div className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-surface-1 border border-line shadow-raised backdrop-blur-md animate-in fade-in slide-in-from-top-2">
      <Search className="h-3.5 w-3.5 text-fg-subtle shrink-0" />
      <Input
        type="text"
        autoFocus
        placeholder="Search conversation…"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            if (e.shiftKey) onPrevMatch();
            else onNextMatch();
          } else if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            onClose();
          }
        }}
        className="h-7 w-44 sm:w-56 border-0 bg-transparent px-0 text-xs shadow-none focus-visible:ring-0 placeholder:text-fg-subtle"
      />

      {query && (
        <Badge variant="secondary" className="text-[10px] font-mono whitespace-nowrap px-1.5 py-0">
          {matchesCount > 0 ? `${currentMatchIndex + 1} of ${matchesCount}` : "0 matches"}
        </Badge>
      )}

      <div className="flex items-center gap-0.5 border-l border-line pl-1.5">
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          title="Previous match (Shift+Enter)"
          onClick={onPrevMatch}
          disabled={matchesCount === 0}
          className="h-6 w-6 text-fg-subtle hover:text-fg"
        >
          <ChevronUp className="h-3.5 w-3.5" />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          title="Next match (Enter)"
          onClick={onNextMatch}
          disabled={matchesCount === 0}
          className="h-6 w-6 text-fg-subtle hover:text-fg"
        >
          <ChevronDown className="h-3.5 w-3.5" />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          title="Close search (Esc)"
          onClick={onClose}
          className="h-6 w-6 text-fg-subtle hover:text-fg"
        >
          <X className="h-3.5 w-3.5" />
        </Button>
      </div>
    </div>
  );
}
