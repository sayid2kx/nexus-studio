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
  const dirty = content.trim().length > 0;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Workspace scratchpad"
      className="fixed inset-0 z-50 flex items-center justify-end bg-overlay anim-fade"
      style={{ backdropFilter: "blur(8px)", WebkitBackdropFilter: "blur(8px)" }}
      onClick={onClose}
    >
      <div
        className="glass glass-card flex h-dvh w-full max-w-[30rem] flex-col border-l border-line shadow-2xl anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex h-[56px] shrink-0 items-center justify-between gap-3 border-b border-line bg-panel-soft/40 px-5">
          <div className="flex min-w-0 items-center gap-2.5">
            <span className="grid h-8 w-8 shrink-0 place-items-center rounded-[12px] bg-amber-hint/12 text-[16px] text-amber-hint">
              📝
            </span>
            <div className="min-w-0">
              <div className="text-[14px] font-semibold text-frost">Scratchpad</div>
              <div className="mt-0.5 text-[10.5px] text-frost-faint">
                {dirty ? "auto-saving locally" : "empty — start drafting"}
              </div>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={insertIntoChat}
              disabled={!dirty}
              title="Pipe into chat prompt (⌘⇧P)"
              aria-label="Insert scratchpad into chat"
              className="spring-press flex h-8 items-center gap-2 rounded-full bg-teal-bright px-3.5 text-[11.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95 disabled:cursor-not-allowed disabled:opacity-40"
            >
              <span>Insert to Chat</span>
              <kbd className="kbd border-white/25">⌘⇧P</kbd>
            </button>
            <button
              type="button"
              onClick={onClose}
              title="Close (Esc)"
              aria-label="Close scratchpad"
              className="grid h-8 w-8 place-items-center rounded-full text-frost-dim transition hover:bg-panel-soft hover:text-frost"
            >
              ✕
            </button>
          </div>
        </div>

        {/* Toolbar */}
        <div className="flex shrink-0 items-center justify-between gap-3 border-b border-line/60 bg-panel-soft/30 px-5 py-2.5 text-[11.5px] text-frost-faint">
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={copyToClipboard}
              disabled={!dirty}
              className="spring-press rounded-full border border-line bg-panel-soft px-2.5 py-1 transition hover:bg-panel-hover hover:text-frost disabled:cursor-not-allowed disabled:opacity-40"
            >
              Copy All
            </button>
            <button
              type="button"
              onClick={clearContent}
              disabled={!dirty}
              className="spring-press rounded-full border border-line bg-panel-soft px-2.5 py-1 transition hover:border-ember/40 hover:bg-ember/10 hover:text-ember disabled:cursor-not-allowed disabled:opacity-40"
            >
              Clear
            </button>
          </div>
          <span className="tabular-nums">
            {lines} {lines === 1 ? "line" : "lines"} · {chars} chars
          </span>
        </div>

        {/* Editor */}
        <div className="relative min-h-0 flex-1 p-4">
          <textarea
            ref={textareaRef}
            autoFocus
            value={content}
            onChange={(e) => updateContent(e.target.value)}
            placeholder={"Write notes, draft code, or paste snippets here…\n\nPress ⌘⇧P to pipe directly into the chat prompt."}
            className="glass-soft h-full w-full rounded-[16px] p-4 font-mono text-[13.5px] leading-relaxed text-frost outline-none shadow-lift focus:border-teal-bright/50 placeholder:text-frost-faint/60"
            spellCheck={false}
            aria-label="Scratchpad editor"
          />
          {dirty && (
            <div className="absolute bottom-2.5 right-4 pointer-events-none rounded-full bg-amber-hint/12 px-2.5 py-0.5 text-[9.5px] font-medium uppercase tracking-[0.06em] text-amber-hint">
              saving
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-3 border-t border-line bg-panel-soft/40 px-5 py-2.5 text-[10.5px] text-frost-faint">
          <span>Auto-saved locally — never sent anywhere.</span>
          <span className="flex items-center gap-1">
            <kbd className="kbd">⎋</kbd> closes
          </span>
        </div>
      </div>
    </div>
  );
}
