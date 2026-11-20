"use client";

import React, { useEffect, useRef, useState, useMemo } from "react";
import { useNexus } from "@/lib/store";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";

interface CommandItem {
  id: string;
  category: "Agent Actions" | "Tools & Views" | "Modes & Models";
  title: string;
  description: string;
  icon: string;
  shortcut?: string;
  keywords?: string[];
  action: () => void;
}

export function CommandPalette() {
  const paletteOpen = useNexus((s) => s.paletteOpen);
  const setPaletteOpen = useNexus((s) => s.setPaletteOpen);
  const setVault = useNexus((s) => s.setVault);
  const setGitModalOpen = useNexus((s) => s.setGitModalOpen);
  const setFileExplorerOpen = useNexus((s) => s.setFileExplorerOpen);
  const setScratchpadOpen = useNexus((s) => s.setScratchpadOpen);
  const setTemplatesModalOpen = useNexus((s) => s.setTemplatesModalOpen);
  const setStatsModalOpen = useNexus((s) => s.setStatsModalOpen);
  const setExportModalOpen = useNexus((s) => s.setExportModalOpen);
  const setComputeModalOpen = useNexus((s) => s.setComputeModalOpen);
  const setShortcutsModalOpen = useNexus((s) => s.setShortcutsModalOpen);
  const setSearchBarOpen = useNexus((s) => s.setSearchBarOpen);
  const setCodexOpen = useNexus((s) => s.setCodexOpen);

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const insertText = (text: string) => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: text }));
  };

  const commands: CommandItem[] = useMemo(() => [
    // Agent Actions
    {
      id: "goal",
      category: "Agent Actions",
      title: "Run Autonomous Goal (/goal)",
      description: "Autonomous multi-milestone agent execution with verification",
      icon: "🎯",
      action: () => insertText("/goal "),
    },
    {
      id: "plan",
      category: "Agent Actions",
      title: "Propose Implementation Plan (/plan)",
      description: "Research codebase read-only and generate a structured plan",
      icon: "🧭",
      action: () => insertText("/plan "),
    },
    {
      id: "go",
      category: "Agent Actions",
      title: "Execute Approved Plan (/go)",
      description: "Execute tasks from the pending approved plan step-by-step",
      icon: "⚡",
      action: () => insertText("/go"),
    },
    {
      id: "review",
      category: "Agent Actions",
      title: "Review Git Changes (/review)",
      description: "Security and quality review of working tree or commits",
      icon: "🔍",
      action: () => insertText("/review"),
    },
    {
      id: "doctor",
      category: "Agent Actions",
      title: "Run System Doctor (/doctor)",
      description: "Diagnose workspace environment, API keys, and tool status",
      icon: "🩺",
      action: () => insertText("/doctor"),
    },
    {
      id: "undo",
      category: "Agent Actions",
      title: "Undo Last File Edit (/undo)",
      description: "Restore previous file snapshot from checkpoint",
      icon: "⏪",
      action: () => insertText("/undo"),
    },
    {
      id: "compact",
      category: "Agent Actions",
      title: "Compact Context Window (/compact)",
      description: "Distill earlier turns into a compact handoff summary",
      icon: "📦",
      action: () => insertText("/compact"),
    },
    {
      id: "new-session",
      category: "Agent Actions",
      title: "Start New Session (/new)",
      description: "Reset conversation history and start a fresh session",
      icon: "✨",
      action: () => {
        void api.newSession().finally(() => resyncState().catch(() => undefined));
      },
    },

    // Tools & Views
    {
      id: "codex-canvas",
      category: "Tools & Views",
      title: "Codex Canvas & HTML Live Preview",
      description: "Interactive HTML preview, multi-file code editor, and live canvas",
      icon: "🎨",
      shortcut: "⌘⌥C",
      keywords: ["canvas", "preview", "html", "browser", "codex", "render", "view"],
      action: () => setCodexOpen(true),
    },
    {
      id: "git-diff",
      category: "Tools & Views",
      title: "Git Diff & Review Workbench",
      description: "Inspect unstaged/staged diffs, commit, or discard changes",
      icon: "🌿",
      shortcut: "⌘G",
      action: () => setGitModalOpen(true),
    },
    {
      id: "file-explorer",
      category: "Tools & Views",
      title: "Workspace File Explorer",
      description: "Browse files and attach references to the conversation",
      icon: "📁",
      shortcut: "⌘B",
      action: () => setFileExplorerOpen(true),
    },
    {
      id: "sessions-vault",
      category: "Tools & Views",
      title: "Saved Sessions Vault",
      description: "Browse, search, rename, and load past conversations",
      icon: "📚",
      shortcut: "⌘L",
      action: () => setVault(true),
    },
    {
      id: "scratchpad",
      category: "Tools & Views",
      title: "Interactive Scratchpad",
      description: "Live Markdown and code scratchpad with syntax highlighting",
      icon: "📝",
      shortcut: "⌘⇧P",
      action: () => setScratchpadOpen(true),
    },
    {
      id: "templates",
      category: "Tools & Views",
      title: "Prompt Templates Library",
      description: "Curated engineering, medical, education, and creative prompts",
      icon: "📑",
      action: () => setTemplatesModalOpen(true),
    },
    {
      id: "compute",
      category: "Tools & Views",
      title: "Compute Workbench",
      description: "Run code metrics, AST complexity analysis, and conversions",
      icon: "🧮",
      action: () => setComputeModalOpen(true),
    },
    {
      id: "stats",
      category: "Tools & Views",
      title: "Session Analytics & Token Usage",
      description: "Inspect token breakdown, model duration, and context usage",
      icon: "📊",
      action: () => setStatsModalOpen(true),
    },
    {
      id: "export",
      category: "Tools & Views",
      title: "Export Session (Markdown / JSON)",
      description: "Download full session transcript or copy formatted report",
      icon: "💾",
      action: () => setExportModalOpen(true),
    },
    {
      id: "search",
      category: "Tools & Views",
      title: "Search Transcript",
      description: "Find messages and code in the current conversation",
      icon: "🔎",
      shortcut: "⌘F",
      action: () => setSearchBarOpen(true),
    },
    {
      id: "shortcuts",
      category: "Tools & Views",
      title: "Keyboard Shortcuts Guide",
      description: "View all hotkeys and accelerator navigation commands",
      icon: "⌨️",
      shortcut: "?",
      action: () => setShortcutsModalOpen(true),
    },

    // Modes & Models
    {
      id: "mode-code",
      category: "Modes & Models",
      title: "Switch Mode: Code Mode",
      description: "Default full-stack implementation and editing harness",
      icon: "💻",
      action: () => {
        void api.setMode("code").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-architect",
      category: "Modes & Models",
      title: "Switch Mode: Architect Mode",
      description: "High-level system design and read-only planning",
      icon: "📐",
      action: () => {
        void api.setMode("architect").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-debug",
      category: "Modes & Models",
      title: "Switch Mode: Debug Mode",
      description: "Root-cause analysis, stack traces, and defect reproduction",
      icon: "🐛",
      action: () => {
        void api.setMode("debug").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "model-lite",
      category: "Modes & Models",
      title: "Switch Model: Gemini Flash-Lite (Fast)",
      description: "Lowest latency and cost for rapid iteration",
      icon: "⚡",
      action: () => {
        void api.setModel("gemini-2.5-flash-lite").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "model-flash",
      category: "Modes & Models",
      title: "Switch Model: Gemini Flash (Balanced)",
      description: "Stronger reasoning and multi-step coding capability",
      icon: "🔮",
      action: () => {
        void api.setModel("gemini-2.5-flash").finally(() => resyncState().catch(() => undefined));
      },
    },
  ], [
    setVault, setGitModalOpen, setFileExplorerOpen, setScratchpadOpen,
    setTemplatesModalOpen, setStatsModalOpen, setExportModalOpen,
    setComputeModalOpen, setShortcutsModalOpen, setSearchBarOpen, setCodexOpen,
  ]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commands;
    return commands.filter((cmd) => {
      const matchTitle = cmd.title.toLowerCase().includes(q);
      const matchDesc = cmd.description.toLowerCase().includes(q);
      const matchCat = cmd.category.toLowerCase().includes(q);
      const matchKw = cmd.keywords?.some((k) => k.toLowerCase().includes(q));
      return matchTitle || matchDesc || matchCat || matchKw;
    });
  }, [commands, query]);

  useEffect(() => {
    if (paletteOpen) {
      inputRef.current?.focus();
    }
  }, [paletteOpen]);

  const handleClose = () => {
    setPaletteOpen(false);
    setQuery("");
    setSelectedIndex(0);
  };

  const handleSelect = (item: CommandItem) => {
    handleClose();
    item.action();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelectedIndex((prev) => (prev + 1) % (filtered.length || 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelectedIndex((prev) => (prev - 1 + filtered.length) % (filtered.length || 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (filtered[selectedIndex]) {
        handleSelect(filtered[selectedIndex]);
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      handleClose();
    }
  };

  if (!paletteOpen) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command Palette"
      className="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] px-4 bg-overlay backdrop-blur-md transition-opacity duration-150 animate-in fade-in"
      onClick={handleClose}
    >
      <div
        className="glass-card w-full max-w-xl overflow-hidden rounded-[26px] shadow-2xl anim-sheet"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        {/* Search Input Bar */}
        <div className="flex items-center gap-3.5 border-b border-line bg-panel-soft/40 px-5 py-4">
          <span className="text-teal-bright text-[15px] select-none">⌘</span>
          <input
            ref={inputRef}
            type="text"
            className="flex-1 bg-transparent text-[13.5px] text-frost placeholder:text-frost-faint focus:outline-none"
            placeholder="Type a command, tool, or mode (e.g. /goal, git, code)..."
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
          />
          <kbd className="hidden sm:inline-flex items-center gap-1 rounded-[7px] bg-panel-soft px-1.5 py-0.5 text-[10px] font-mono text-frost-faint shadow-sm border border-line/60">
            ESC
          </kbd>
        </div>

        {/* Results List */}
        <div ref={listRef} className="max-h-[380px] overflow-y-auto p-2 space-y-1">
          {filtered.length === 0 ? (
            <div className="py-8 text-center text-xs text-frost-dim">
              No matching commands or actions found for &ldquo;{query}&rdquo;
            </div>
          ) : (
            filtered.map((item, idx) => {
              const isSelected = idx === selectedIndex;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`w-full flex items-center justify-between gap-3 rounded-[12px] px-3.5 py-3 text-left transition-colors ${
                    isSelected
                      ? "bg-teal-bright/12 text-frost font-medium shadow-sm ring-1 ring-teal-bright/25"
                      : "text-frost-dim hover:bg-panel-soft/70 hover:text-frost"
                  }`}
                  onClick={() => handleSelect(item)}
                  onMouseEnter={() => setSelectedIndex(idx)}
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <span className="text-[17px] shrink-0 leading-none">{item.icon}</span>
                    <div className="min-w-0">
                      <div className="text-[12.5px] font-medium text-frost truncate">
                        {item.title}
                      </div>
                      <div className="text-[11.5px] leading-snug text-frost-faint truncate">
                        {item.description}
                      </div>
                    </div>
                  </div>
                  {item.shortcut && (
                    <kbd className="shrink-0 rounded-[7px] bg-panel-soft px-1.5 py-0.5 text-[10px] font-mono text-frost-faint border border-line/60 shadow-sm">
                      {item.shortcut}
                    </kbd>
                  )}
                </button>
              );
            })
          )}
        </div>

        {/* Footer Navigation Bar */}
        <div className="flex items-center justify-between border-t border-line bg-panel-soft/40 px-5 py-3 text-[11px] text-frost-faint">
          <div className="flex items-center gap-3">
            <span>
              <kbd className="font-mono text-[10px] text-teal-bright">↑↓</kbd> navigate
            </span>
            <span>
              <kbd className="font-mono text-[10px] text-teal-bright">↵</kbd> select
            </span>
          </div>
          <span>Nexus Studio Command Palette</span>
        </div>
      </div>
    </div>
  );
}
