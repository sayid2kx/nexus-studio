"use client";

import { useCallback, useEffect, useState, useRef } from "react";
import { pushToast } from "@/lib/store";

interface ScratchpadProps {
  open: boolean;
  onClose: () => void;
}

const STORAGE_KEY = "nexus-scratchpad-content";

export function Scratchpad({ open, onClose }: ScratchpadProps) {
  const [content, setContent] = useState(() => {
    if (typeof window === "undefined") return "";
    try {
      return localStorage.getItem(STORAGE_KEY) || "";
    } catch {
      return "";
    }
  });
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  // Save to local storage
  const updateContent = (val: string) => {
    setContent(val);
    try {
      localStorage.setItem(STORAGE_KEY, val);
    } catch {}
  };

  const insertIntoChat = useCallback(() => {
    const text = content.trim();
    if (!text) {
      pushToast("Scratchpad is empty");
      return;
    }
    const snippet = `\`\`\`scratchpad\n${text}\n\`\`\``;
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: snippet }));
    pushToast("✓ Piped scratchpad into chat prompt");
    onClose();
  }, [content, onClose]);

  const copyToClipboard = async () => {
    if (!content.trim()) return;
    try {
      await navigator.clipboard.writeText(content);
      pushToast("✓ Copied scratchpad to clipboard");
    } catch {
      pushToast("Failed to copy to clipboard");
    }
  };

  const clearContent = () => {
    updateContent("");
    textareaRef.current?.focus();
    pushToast("Scratchpad cleared");
  };

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        insertIntoChat();
        return;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose, insertIntoChat]);

  if (!open) return null;

  const lines = content.split("\n").length;
  const chars = content.length;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Workspace Scratchpad"
      className="fixed inset-0 z-50 flex items-center justify-end bg-overlay anim-fade"
      style={{ backdropFilter: "blur(8px)", WebkitBackdropFilter: "blur(8px)" }}
      onClick={onClose}
    >
      <div
        className="glass flex h-dvh w-full max-w-[28rem] flex-col border-l border-line shadow-2xl anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex h-[52px] shrink-0 items-center justify-between border-b border-line px-5">
          <div className="flex items-center gap-2">
            <span className="text-base">📝</span>
            <span className="text-[13.5px] font-semibold text-frost">Scratchpad</span>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={insertIntoChat}
              disabled={!content.trim()}
              title="Pipe into chat prompt (⌘⇧P)"
              className="spring-press flex h-7 items-center gap-1.5 rounded-lg bg-teal-core px-2.5 text-[11px] font-medium text-white shadow-send transition hover:brightness-105 active:scale-95 disabled:opacity-40"
            >
              <span>Insert to Chat</span>
              <kbd className="font-mono text-[9px] opacity-80">⌘⇧P</kbd>
            </button>
            <button
              type="button"
              onClick={onClose}
              title="Close (Esc)"
              className="spring-press grid h-7 w-7 place-items-center rounded-lg border border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost transition"
            >
              ✕
            </button>
          </div>
        </div>

        {/* Toolbar */}
        <div className="flex items-center justify-between border-b border-line/60 bg-panel-soft/30 px-5 py-2 text-[11px] text-frost-faint">
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={copyToClipboard}
              disabled={!content.trim()}
              className="hover:text-frost transition disabled:opacity-40"
            >
              Copy All
            </button>
            <span className="opacity-30">·</span>
            <button
              type="button"
              onClick={clearContent}
              disabled={!content.trim()}
              className="hover:text-ember transition disabled:opacity-40"
            >
              Clear
            </button>
          </div>
          <span className="tabular-nums">
            {lines} {lines === 1 ? "line" : "lines"} · {chars} chars
          </span>
        </div>

        {/* Editor Textarea */}
        <div className="relative min-h-0 flex-1 p-4">
          <textarea
            ref={textareaRef}
            autoFocus
            value={content}
            onChange={(e) => updateContent(e.target.value)}
            placeholder="Write notes, draft code, or paste snippets here...&#10;&#10;Press ⌘⇧P to pipe directly into the chat prompt."
            className="h-full w-full resize-none bg-transparent font-mono text-[13px] leading-relaxed text-frost placeholder:text-frost-faint/60 outline-none"
            spellCheck={false}
          />
        </div>

        {/* Footer info */}
        <div className="flex items-center justify-between border-t border-line bg-panel-soft/40 px-5 py-2.5 text-[10.5px] text-frost-faint">
          <span>Auto-saved locally</span>
          <span><kbd className="kbd">⎋</kbd> closes</span>
        </div>
      </div>
    </div>
  );
}
