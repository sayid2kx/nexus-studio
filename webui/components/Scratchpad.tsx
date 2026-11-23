"use client";

import { useCallback, useEffect, useState, useRef } from "react";
import { PenLine, X, Copy, Trash2, CornerDownLeft } from "lucide-react";
import { pushToast } from "@/lib/store";
import { Button } from "@/components/ui/button";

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
    pushToast("Inserted scratchpad into composer");
    onClose();
  }, [content, onClose]);

  const copyToClipboard = async () => {
    if (!content.trim()) return;
    try {
      await navigator.clipboard.writeText(content);
      pushToast("Copied scratchpad to clipboard");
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
      className="fixed inset-0 z-50 flex items-center justify-end bg-canvas/70 backdrop-blur-sm anim-fade"
      onClick={onClose}
    >
      <div
        className="flex h-dvh w-full max-w-[30rem] flex-col border-l border-line bg-surface-1 shadow-modal anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex h-11 shrink-0 items-center justify-between gap-3 border-b border-line px-5">
          <div className="flex min-w-0 items-center gap-2.5">
            <span className="grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-surface-2 text-fg-muted">
              <PenLine className="h-3.5 w-3.5" />
            </span>
            <div className="min-w-0">
              <div className="text-xs font-semibold text-fg">Scratchpad</div>
              <div className="text-[10.5px] text-fg-subtle">
                {dirty ? "Auto-saving locally" : "Empty — start drafting"}
              </div>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <Button
              type="button"
              variant="default"
              size="sm"
              onClick={insertIntoChat}
              disabled={!dirty}
              title="Pipe into chat prompt (⌘⇧P)"
              aria-label="Insert scratchpad into chat"
              className="gap-1.5"
            >
              <span>Insert</span>
              <kbd className="kbd border-primary-fg/20 bg-primary-fg/10 text-primary-fg">⌘⇧P</kbd>
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={onClose}
              title="Close (Esc)"
              aria-label="Close scratchpad"
              className="text-fg-subtle hover:text-fg"
            >
              <X className="h-4 w-4" />
            </Button>
          </div>
        </div>

        {/* Toolbar */}
        <div className="flex shrink-0 items-center justify-between gap-3 border-b border-line bg-surface-2/40 px-5 py-2 text-[11px] text-fg-subtle">
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={copyToClipboard}
              disabled={!dirty}
              className="h-6 px-2 text-[11px] gap-1"
            >
              <Copy className="h-3 w-3" />
              <span>Copy</span>
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={clearContent}
              disabled={!dirty}
              className="h-6 px-2 text-[11px] text-err hover:bg-err-soft gap-1"
            >
              <Trash2 className="h-3 w-3" />
              <span>Clear</span>
            </Button>
          </div>
          <span className="tabular-nums font-mono">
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
            className="h-full w-full rounded-xl border border-field-edge bg-surface-2 p-3.5 font-mono text-xs leading-relaxed text-fg outline-none transition focus:border-live placeholder:text-fg-subtle"
            spellCheck={false}
            aria-label="Scratchpad editor"
          />
          {dirty && (
            <div className="absolute bottom-6 right-6 pointer-events-none rounded-full bg-attn-soft px-2 py-0.5 text-[10px] font-medium text-attn uppercase tracking-wider">
              saving
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-3 border-t border-line px-5 py-2.5 text-[11px] text-fg-subtle">
          <span>Auto-saved locally — never sent anywhere.</span>
          <span className="flex items-center gap-1">
            <kbd className="kbd">⎋</kbd> closes
          </span>
        </div>
      </div>
    </div>
  );
}
