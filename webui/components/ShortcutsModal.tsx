"use client";

import { useEffect, useState } from "react";
import { Input } from "@/components/ui/input";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Keyboard, Search, X } from "lucide-react";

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
        { kbd: ["i", "or", "/"], desc: "Focus prompt input (or open slash commands)" },
        { kbd: ["⇧ Shift", "Tab"], desc: "Cycle Ask → Plan → Build intent in prompt" },
        { kbd: ["#"], desc: "Symbol Quick-Inject (fuzzy search workspace symbols)" },
        { kbd: ["↵ Enter"], desc: "Send prompt, or insert/run highlighted slash command (exact match runs it)" },
        { kbd: ["⇧ Shift", "↵ Enter"], desc: "Insert line break in prompt" },
        { kbd: ["Tab"], desc: "Insert highlighted slash command or symbol (#)" },
        { kbd: ["↑", "↓"], desc: "Navigate slash-command / symbol menu (⌃N / ⌃P also work)" },
        { kbd: ["PgUp", "PgDn"], desc: "Jump five rows in the slash-command menu (Home / End for the ends)" },
        { kbd: ["⎋ Esc"], desc: "Close slash menu (first press); blur/stop on later presses" },
        { kbd: ["Alt", "M"], desc: "Open Mode picker" },
        { kbd: ["Alt", "L"], desc: "Open Model picker" },
        { kbd: ["Alt", "R"], desc: "Open Router picker" },
        { kbd: ["Alt", "X"], desc: "Inspect Context Window & token headroom" },
        { kbd: ["⌘ / Ctrl", "/"], desc: "Open the Shortcuts Sheet" },
        { kbd: ["Esc"], desc: "Blur prompt / dismiss popover or menu" },
      ],
    },
    {
      group: "Navigation & Views",
      items: [
        { kbd: ["⌘ / Ctrl", "K"], desc: "Open Command Palette & Chat Vault (↑↓ navigate, ↵ load)" },
        { kbd: ["⌘ / Ctrl", "L"], desc: "Toggle the Chats vault" },
        { kbd: ["⌘ / Ctrl", "O"], desc: "Open Workspace File Explorer" },
        { kbd: ["⌘ / Ctrl", "G"], desc: "Open Git Changes & Worktree Diff Viewer" },
        { kbd: ["⌥ Option", "S"], desc: "Toggle Post-Quantum Security Studio (ML-KEM / ML-DSA / Vault)" },
        { kbd: ["⌘ / Ctrl", "\\"], desc: "Toggle the Interactive Scratchpad" },
        { kbd: ["⌘ / Ctrl", "F"], desc: "Find in conversation transcript" },
        { kbd: ["⌘ / Ctrl", "W"], desc: "Toggle the Workspace panel (todos, goal)" },
        { kbd: ["j", "/", "k"], desc: "Scroll transcript down / up smoothly" },
        { kbd: ["⇧ Shift", "G"], desc: "Jump to bottom of conversation transcript" },
      ],
    },
    {
      group: "Productivity & Workspace Actions",
      items: [
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "Z"], desc: "Undo turn checkpoint (restore mutated files)" },
        { kbd: ["⌘ / Ctrl", "N"], desc: "Start a clean new chat session" },
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "R"], desc: "Redo / re-solve latest answer" },
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "C"], desc: "Copy latest code block to clipboard" },
        { kbd: ["⌘ / Ctrl", "⇧ Shift", "D"], desc: "Toggle Light and Dark appearance" },
        { kbd: ["⌘ / Ctrl", "E"], desc: "Export session (Markdown, HTML, JSON + optional ML-DSA-65 signature)" },
        { kbd: ["⌘ / Ctrl", "S"], desc: "Open Session Analytics & Token telemetry" },
        { kbd: ["⌘ / Ctrl", "K"], desc: "Launch Compute Workbench & Digest tools from the palette or header" },
        { kbd: ["⌥ Option", "C"], desc: "Toggle the Canvas Workspace (HTML live preview, multi-device viewports, console)" },
        { kbd: ["?"], desc: "Open this keyboard shortcuts cheat sheet" },
      ],
    },
    {
      group: "Safety & Turn Pinning",
      items: [
        { kbd: ["Pin"], desc: "Pin assistant turn to preserve full context (immune to pruning)" },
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

  const total = filtered.reduce((n, g) => n + g.items.length, 0);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Keyboard shortcuts"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-canvas/70 backdrop-blur-sm select-none"
      onClick={onClose}
    >
      <div
        className="w-full max-w-xl flex flex-col rounded-2xl border border-line bg-surface-1 shadow-modal outline-none overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-line bg-surface-2 px-5 py-3">
          <div className="flex items-center gap-2.5">
            <Keyboard size={16} strokeWidth={1.5} className="text-live" />
            <div>
              <h2 className="text-sm font-semibold text-fg">Keyboard shortcuts</h2>
              <p className="text-2xs text-fg-muted">Full keyboard control across Nexus Studio</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close shortcuts"
            className="flex h-7 w-7 items-center justify-center rounded text-fg-subtle hover:text-fg hover:bg-surface-3 transition"
          >
            <X size={15} strokeWidth={1.5} />
          </button>
        </div>

        {/* Search */}
        <div className="flex items-center gap-2.5 border-b border-line bg-surface-1 px-4 py-2">
          <Search size={14} className="text-fg-subtle shrink-0" />
          <input
            type="text"
            value={filterQuery}
            onChange={(e) => setFilterQuery(e.target.value)}
            placeholder="Type to filter shortcuts…"
            className="h-8 flex-1 bg-transparent text-xs text-fg placeholder:text-fg-subtle outline-none"
            autoFocus
          />
          {filterQuery && (
            <button
              type="button"
              onClick={() => setFilterQuery("")}
              className="text-2xs text-fg-subtle hover:text-fg"
            >
              Clear
            </button>
          )}
          <Badge variant="secondary" className="text-[10px] uppercase tracking-[0.08em] font-medium font-mono">
            {total} shortcuts
          </Badge>
        </div>

        {/* Groups */}
        <div className="max-h-[70vh] space-y-4 overflow-y-auto p-5 sm:p-6">
          {filtered.map((group) => (
            <div key={group.group} className="space-y-1.5">
              <h3 className="text-[10.5px] font-semibold uppercase tracking-[0.14em] text-frost-faint">{group.group}</h3>
              <div className="space-y-1.5">
                {group.items.map((item, idx) => (
                  <div
                    key={idx}
                    className="group flex items-center justify-between gap-3 rounded-[12px] px-2.5 py-1.5 transition hover:bg-panel-soft/70"
                  >
                    <span className="min-w-0 flex-1 truncate text-[12.5px] text-frost-dim">{item.desc}</span>
                    <div className="flex shrink-0 items-center gap-1.5">
                      {item.kbd.map((key, kIdx) => (
                        <Kbd key={kIdx}>{key}</Kbd>
                      ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          ))}
          {filtered.length === 0 && (
            <div className="flex flex-col items-center gap-2 py-8 text-center text-[12px] text-frost-faint">
              <SearchGlyphBig />
              No shortcuts matching “{filterQuery}”
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-2 border-t border-line bg-panel-soft/40 px-6 py-3">
          <span className="text-[11px] text-frost-faint">
            Press <KbdInline>⎋</KbdInline> to close
          </span>
          <Button
            type="button"
            variant="teal"
            size="sm"
            onClick={onClose}
            className="rounded-[12px] px-4 font-medium"
          >
            Done
          </Button>
        </div>
      </div>
    </div>
  );
}

function Kbd({ children }: { children: string }) {
  return (
    <kbd className="h-6 min-w-[22px] shrink-0 rounded-[8px] border border-line bg-surface-inset px-2 flex items-center justify-center font-mono text-[10.5px] font-medium text-frost-dim shadow-sm transition group-hover:bg-panel-soft">
      {children}
    </kbd>
  );
}

function KbdInline({ children }: { children: string }) {
  return (
    <kbd className="rounded-[7px] border border-line bg-surface-inset px-1.5 py-0.5 font-mono text-[10.5px] text-frost-faint shadow-sm">
      {children}
    </kbd>
  );
}

function GlyphSearch() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" className="text-frost-faint" aria-hidden="true">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function SearchGlyphBig() {
  return (
    <svg width="20" height="20" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" className="text-frost-faint" aria-hidden="true">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}
