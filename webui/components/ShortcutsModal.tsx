"use client";

import { useEffect, useState } from "react";

interface ShortcutsModalProps {
  open: boolean;
  onClose: () => void;
}

export function ShortcutsModal({ open, onClose }: ShortcutsModalProps) {
  const [filterQuery, setFilterQuery] = useState("");

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const shortcuts = [
    {
      group: "Composer & Prompting",
      items: [
        { kbd: ["i", "or", "/"], desc: "Focus prompt input from anywhere" },
        { kbd: ["#"], desc: "Symbol Quick-Inject (fuzzy search workspace symbols)" },
        { kbd: ["↵ Enter"], desc: "Send prompt or advance current workflow" },
        { kbd: ["⇧ Shift", "↵ Enter"], desc: "Insert line break in prompt" },
        { kbd: ["Tab"], desc: "Autocomplete highlighted slash command or symbol" },
        { kbd: ["Alt", "M"], desc: "Open Agent Mode picker (press 1-7 to select)" },
        { kbd: ["Alt", "L"], desc: "Toggle model (Flash Lite ↔ Flash)" },
        { kbd: ["Esc"], desc: "Blur prompt / dismiss popover or menu" },
      ],
    },
    {
      group: "Navigation & Views",
      items: [
        { kbd: ["⌘ / Ctrl", "K"], desc: "Open Command Palette & Chat Vault (↑↓ navigate, ↵ load)" },
        { kbd: ["⌘ / Ctrl", "G"], desc: "Open Git Changes & Worktree Diff Viewer" },
        { kbd: ["⌘ / Ctrl", "\\"], desc: "Toggle Interactive Workspace Scratchpad" },
        { kbd: ["⌘ / Ctrl", "F"], desc: "Find in conversation transcript" },
        { kbd: ["j", "/", "k"], desc: "Scroll transcript down / up smoothly" },
        { kbd: ["⇧ Shift", "G"], desc: "Jump to bottom of conversation transcript" },
      ],
    },
    {
      group: "Productivity & Workspace Actions",
      items: [
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "Z"], desc: "Undo turn checkpoint (restore mutated files)" },
        { kbd: ["⌘ / Ctrl", "N"], desc: "Start a clean new chat session" },
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "R"], desc: "Redo / re-solve latest answer (/redo)" },
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "C"], desc: "Copy latest code block to clipboard" },
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "D"], desc: "Toggle Light and Dark appearance" },
        { kbd: ["⌘ / Ctrl", "E"], desc: "Export session (Markdown, HTML, JSON)" },
        { kbd: ["⌘ / Ctrl", "S"], desc: "Open Session Analytics & Token telemetry" },
        { kbd: ["⚡ Compute"], desc: "Open Compute & Dev Workbench (Complexity, Hashes, Diff, Base64)" },
        { kbd: ["⌘ / Ctrl", "⌥ Option", "C"], desc: "Toggle Canvas Workspace (HTML live preview, multi-device viewports, console)" },
        { kbd: ["?"], desc: "Open this keyboard shortcuts cheat sheet" },
      ],
    },
    {
      group: "Safety & Turn Pinning",
      items: [
        { kbd: ["📌 Pin"], desc: "Pin assistant turn to preserve full context (immune to pruning)" },
        { kbd: ["1"], desc: "Allow Once for this command or file mutation" },
        { kbd: ["2"], desc: "Always Allow for target across session" },
        { kbd: ["3"], desc: "Deny permission request" },
        { kbd: ["Esc"], desc: "Stop in-flight model turn / dismiss dialogs" },
      ],
    },
  ];

  const q = filterQuery.trim().toLowerCase();
  const filtered = shortcuts
    .map((g) => ({
      group: g.group,
      items: g.items.filter(
        (it) =>
          !q ||
          it.desc.toLowerCase().includes(q) ||
          it.kbd.some((k) => k.toLowerCase().includes(q)),
      ),
    }))
    .filter((g) => g.items.length > 0);

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-overlay anim-fade"
      style={{ backdropFilter: "blur(14px)", WebkitBackdropFilter: "blur(14px)" }}
      onClick={onClose}
    >
      <div
        className="glass w-full max-w-xl flex flex-col rounded-[24px] shadow-2xl overflow-hidden border border-line anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between px-6 py-4 border-b border-line bg-panel-soft/50">
          <div className="flex items-center gap-3">
            <span className="text-xl">⌨️</span>
            <div>
              <h2 className="text-[15px] font-semibold text-frost">Keyboard Shortcuts</h2>
              <p className="text-[11.5px] text-frost-dim">Full keyboard control across Nexus Studio</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="spring-press w-7 h-7 rounded-full flex items-center justify-center bg-panel-soft text-frost-dim hover:text-frost hover:bg-panel-hover transition"
            title="Close (Esc)"
          >
            ✕
          </button>
        </div>

        {/* Quick Filter Input */}
        <div className="border-b border-line px-5 py-2.5 bg-surface-inset">
          <input
            autoFocus
            value={filterQuery}
            onChange={(e) => setFilterQuery(e.target.value)}
            placeholder="Type to filter shortcuts…"
            className="w-full bg-transparent text-[13px] text-frost placeholder:text-frost-faint outline-none"
          />
        </div>

        <div className="p-5 space-y-5 overflow-y-auto max-h-[65vh]">
          {filtered.map((group) => (
            <div key={group.group} className="space-y-2">
              <h3 className="text-[10.5px] uppercase font-semibold text-frost-faint tracking-wider">
                {group.group}
              </h3>
              <div className="space-y-1.5">
                {group.items.map((item, idx) => (
                  <div
                    key={idx}
                    className="flex items-center justify-between rounded-lg px-2.5 py-1.5 text-[12px] hover:bg-panel-soft/60 transition"
                  >
                    <span className="text-frost-dim">{item.desc}</span>
                    <div className="flex items-center gap-1 shrink-0 ml-3">
                      {item.kbd.map((key, kIdx) => (
                        <kbd
                          key={kIdx}
                          className="px-2 py-0.5 rounded-md bg-panel-soft border border-line font-mono text-[11px] font-medium text-teal-bright shadow-sm"
                        >
                          {key}
                        </kbd>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          ))}
          {filtered.length === 0 && (
            <div className="py-8 text-center text-frost-faint text-xs">
              No shortcuts matching &ldquo;{filterQuery}&rdquo;
            </div>
          )}
        </div>

        <div className="flex items-center justify-between px-6 py-3 border-t border-line bg-panel-soft/40 text-[11px] text-frost-faint">
          <span>Press <kbd className="kbd">⎋</kbd> to close</span>
          <button
            type="button"
            onClick={onClose}
            className="spring-press px-4 py-1.5 text-[12px] font-medium rounded-full bg-teal-core text-white shadow-send hover:brightness-105 transition"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
}
