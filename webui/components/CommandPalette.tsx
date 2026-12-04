"use client";

import React, { useEffect, useRef, useState, useMemo } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { approvePendingPlan } from "@/lib/plans";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import {
  Search,
  Target,
  Compass,
  Zap,
  RotateCcw,
  Archive,
  Plus,
  Layout,
  GitBranch,
  Folder,
  History,
  CheckSquare,
  BarChart2,
  Cpu,
  ShieldCheck,
  Download,
  Keyboard,
  Code,
  Blocks,
  Bug,
  MessageSquare,
  PenTool,
  Stethoscope,
  GraduationCap,
  Sparkles,
} from "lucide-react";

interface CommandItem {
  id: string;
  category: "Agent actions" | "Tools and views" | "Modes and models";
  title: string;
  description: string;
  icon: React.ReactNode;
  shortcut?: string;
  keywords?: string[];
  action: () => void;
}

export function CommandPalette() {
  const paletteOpen = useNexus((s) => s.paletteOpen);
  const setPaletteOpen = useNexus((s) => s.setPaletteOpen);
  const openSidePanel = useNexus((s) => s.openSidePanel);
  const setComputeModalOpen = useNexus((s) => s.setComputeModalOpen);
  const setExportModalOpen = useNexus((s) => s.setExportModalOpen);
  const setShortcutsModalOpen = useNexus((s) => s.setShortcutsModalOpen);
  const buildMode = useNexus((s) => isBuildMode(s.session?.mode ?? "code"));

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const insertText = (text: string) => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: text }));
  };

  const commands: CommandItem[] = useMemo(() => [
    // Agent actions (Sentence case)
    {
      id: "goal",
      category: "Agent actions",
      title: "Run autonomous goal",
      description: "Multi-milestone agent execution with verification",
      icon: <Target size={16} strokeWidth={1.5} />,
      action: () => insertText("Achieve this goal end-to-end with verified milestones: "),
    },
    {
      id: "plan",
      category: "Agent actions",
      title: "Propose implementation plan",
      description: "Research codebase read-only and generate milestones",
      icon: <Compass size={16} strokeWidth={1.5} />,
      action: () => insertText("Analyze the codebase read-only and propose a step-by-step implementation plan for: "),
    },
    {
      id: "go",
      category: "Agent actions",
      title: "Execute approved plan",
      description: "Execute tasks from pending plan step-by-step",
      icon: <Zap size={16} strokeWidth={1.5} />,
      action: () => { void approvePendingPlan(); },
    },
    {
      id: "review",
      category: "Agent actions",
      title: "Review git changes",
      description: "Security and quality review of working tree",
      icon: <GitBranch size={16} strokeWidth={1.5} />,
      action: () => insertText("Review my current git changes for bugs, security risks, and regressions."),
    },
    {
      id: "undo",
      category: "Agent actions",
      title: "Undo last file edit",
      description: "Restore previous file checkpoint",
      icon: <RotateCcw size={16} strokeWidth={1.5} />,
      action: () => {
        void api.undo()
          .then((r) => {
            pushToast(r.message || (r.ok ? "Restored file checkpoint" : "No checkpoints found"));
            void resyncState().catch(() => undefined);
          })
          .catch((err) => pushToast(err instanceof Error ? err.message : String(err)));
      },
    },
    {
      id: "compact",
      category: "Agent actions",
      title: "Compact context window",
      description: "Distill earlier conversation turns into handoff summary",
      icon: <Archive size={16} strokeWidth={1.5} />,
      action: () => {
        void api.message("/compact")
          .catch((err) => pushToast(err instanceof Error ? err.message : String(err)));
      },
    },
    {
      id: "new-session",
      category: "Agent actions",
      title: "Start new session",
      description: "Reset conversation history and start fresh",
      icon: <Plus size={16} strokeWidth={1.5} />,
      shortcut: "⌘N",
      action: () => {
        void api.newSession().finally(() => resyncState().catch(() => undefined));
      },
    },

    // Tools and views
    {
      id: "codex-canvas",
      category: "Tools and views",
      title: "Codex canvas & live preview",
      description: "Interactive HTML preview and multi-file code workspace",
      icon: <Layout size={16} strokeWidth={1.5} />,
      shortcut: "⌥C",
      keywords: ["canvas", "preview", "html", "browser", "codex", "render"],
      action: () => openSidePanel("canvas"),
    },
    {
      id: "git-diff",
      category: "Tools and views",
      title: "Git review & diff",
      description: "Inspect unstaged/staged diffs and commit changes",
      icon: <GitBranch size={16} strokeWidth={1.5} />,
      shortcut: "⌘G",
      action: () => openSidePanel("git"),
    },
    {
      id: "file-explorer",
      category: "Tools and views",
      title: "Workspace file explorer",
      description: "Browse files and attach references to the conversation",
      icon: <Folder size={16} strokeWidth={1.5} />,
      shortcut: "⌘O",
      action: () => openSidePanel("files"),
    },
    {
      id: "sessions-vault",
      category: "Tools and views",
      title: "Saved sessions vault",
      description: "Browse, search, rename, and load past conversations",
      icon: <History size={16} strokeWidth={1.5} />,
      shortcut: "⌘L",
      action: () => openSidePanel("sessions"),
    },
    {
      id: "tasks-panel",
      category: "Tools and views",
      title: "Tasks and goal engine",
      description: "Checklist of pending tasks and goal milestones",
      icon: <CheckSquare size={16} strokeWidth={1.5} />,
      shortcut: "⌘W",
      action: () => openSidePanel("tasks"),
    },
    {
      id: "security-studio",
      category: "Tools and views",
      title: "Security and PQC studio",
      description: "ML-KEM, ML-DSA signing, Hybrid X25519 encryption, key vault, TLS posture",
      icon: <ShieldCheck size={16} strokeWidth={1.5} />,
      shortcut: "⌥S",
      keywords: ["pqc", "quantum", "ml-kem", "ml-dsa", "encrypt", "sign", "vault", "sha3", "tls"],
      action: () => openSidePanel("security"),
    },
    {
      id: "stats-panel",
      category: "Tools and views",
      title: "Session statistics",
      description: "View token usage, model metrics, and turn durations",
      icon: <BarChart2 size={16} strokeWidth={1.5} />,
      shortcut: "⌘S",
      action: () => openSidePanel("stats"),
    },
    {
      id: "export-session",
      category: "Tools and views",
      title: "Export signed session",
      description: "Download transcript as Markdown, HTML, or JSON with ML-DSA-65 signature",
      icon: <Download size={16} strokeWidth={1.5} />,
      shortcut: "⌘E",
      keywords: ["export", "download", "sign", "ml-dsa", "attestation"],
      action: () => setExportModalOpen(true),
    },
    {
      id: "compute-bench",
      category: "Tools and views",
      title: "Compute workbench",
      description: "Inspect text metrics, SHA3 digests, code complexity, diff distance, CSV, and Base64",
      icon: <Cpu size={16} strokeWidth={1.5} />,
      keywords: ["hash", "sha3", "sha256", "crc32", "complexity", "diff", "csv", "base64"],
      action: () => setComputeModalOpen(true),
    },
    {
      id: "shortcuts",
      category: "Tools and views",
      title: "Keyboard shortcuts",
      description: "Review all keyboard shortcuts and navigation commands",
      icon: <Keyboard size={16} strokeWidth={1.5} />,
      shortcut: "?",
      action: () => setShortcutsModalOpen(true),
    },

    // Modes and models (Section 8: Lucide icons for specialist modes)
    {
      id: "mode-code",
      category: "Modes and models",
      title: "Mode: Coding",
      description: "Optimized for software development and architecture",
      icon: <Code size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("code").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-architect",
      category: "Modes and models",
      title: "Mode: Plan",
      description: "Cross-domain analysis, comparisons, assumptions, and recommendations",
      icon: <Blocks size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("architect").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-debug",
      category: "Modes and models",
      title: "Mode: Debugger",
      description: "Root-cause diagnostics, stack traces, and reproduction",
      icon: <Bug size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("debug").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-general",
      category: "Modes and models",
      title: "Mode: General",
      description: "General-purpose conversation and broad task assistance",
      icon: <MessageSquare size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("general").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-creative",
      category: "Modes and models",
      title: "Mode: Creative",
      description: "High-retention technical writing and documentation",
      icon: <PenTool size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("creative").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-medical",
      category: "Modes and models",
      title: "Mode: Medical",
      description: "Clinical documentation and reference intervals",
      icon: <Stethoscope size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("medical").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "mode-tutor",
      category: "Modes and models",
      title: "Mode: Tutor",
      description: "Socratic tutoring and interactive conceptual walk-throughs",
      icon: <GraduationCap size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setMode("tutor").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "model-lite",
      category: "Modes and models",
      title: "Model: Gemini Flash Lite",
      description: "Lowest latency for fast turns and tool execution",
      icon: <Sparkles size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setModel("gemini-flash-lite-latest").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "model-flash",
      category: "Modes and models",
      title: "Model: Gemini Flash",
      description: "Enhanced reasoning and complex problem solving",
      icon: <Sparkles size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setModel("gemini-flash-latest").finally(() => resyncState().catch(() => undefined));
      },
    },
    {
      id: "model-hydrogen",
      category: "Modes and models",
      title: "Model: Gemini 4 Hydrogen",
      description: "High-efficiency workhorse with adaptive depth (up to xhigh)",
      icon: <Sparkles size={16} strokeWidth={1.5} />,
      action: () => {
        void api.setModel("gemini-4-hydrogen").finally(() => resyncState().catch(() => undefined));
      },
    },
  ], [openSidePanel, setComputeModalOpen, setExportModalOpen, setShortcutsModalOpen]);

  const availableCommands = useMemo(
    () => buildMode ? commands : commands.filter((cmd) => cmd.id !== "codex-canvas"),
    [buildMode, commands],
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return availableCommands;
    return availableCommands.filter((cmd) => {
      const matchTitle = cmd.title.toLowerCase().includes(q);
      const matchDesc = cmd.description.toLowerCase().includes(q);
      const matchCat = cmd.category.toLowerCase().includes(q);
      const matchKw = cmd.keywords?.some((k) => k.toLowerCase().includes(q));
      return matchTitle || matchDesc || matchCat || matchKw;
    });
  }, [availableCommands, query]);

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
      aria-label="Command palette"
      className="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] px-4 bg-canvas/70 backdrop-blur-sm select-none"
      onClick={handleClose}
    >
      {/* 38rem wide, 16px radius, glass (Section 11) */}
      <div
        className="glass w-full max-w-[38rem] overflow-hidden rounded-2xl border border-line shadow-modal"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        {/* Search input bar */}
        <div className="flex h-12 items-center gap-3 border-b border-line px-4 bg-surface-1">
          <Search size={16} strokeWidth={1.5} className="text-fg-subtle" />
          <input
            ref={inputRef}
            type="text"
            className="flex-1 bg-transparent text-sm text-fg placeholder:text-fg-subtle outline-none"
            placeholder="Type a command, tool, or mode…"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
          />
          <kbd className="kbd">Esc</kbd>
        </div>

        {/* Results list: 36px rows */}
        <div ref={listRef} className="max-h-[380px] overflow-y-auto p-2 space-y-0.5">
          {filtered.length === 0 ? (
            <div className="py-8 text-center text-xs text-fg-muted">
              No matching commands found
            </div>
          ) : (
            filtered.map((item, idx) => {
              const isSelected = idx === selectedIndex;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`w-full flex h-9 items-center justify-between gap-3 rounded-md px-3 text-left transition select-none ${
                    isSelected
                      ? "bg-surface-2 text-fg font-medium"
                      : "text-fg-muted hover:bg-surface-2/60 hover:text-fg"
                  }`}
                  onClick={() => handleSelect(item)}
                  onMouseEnter={() => setSelectedIndex(idx)}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span className={isSelected ? "text-live" : "text-fg-subtle"}>
                      {item.icon}
                    </span>
                    <span className="text-xs truncate">{item.title}</span>
                    <span className="hidden sm:inline text-2xs text-fg-subtle truncate">
                      {item.description}
                    </span>
                  </div>
                  {item.shortcut && (
                    <kbd className="kbd">{item.shortcut}</kbd>
                  )}
                </button>
              );
            })
          )}
        </div>

        {/* Footer */}
        <div className="flex h-8 items-center justify-between border-t border-line bg-surface-2/50 px-4 text-2xs text-fg-subtle">
          <div className="flex items-center gap-3">
            <span>↑↓ navigate</span>
            <span>↵ select</span>
          </div>
          <span>Nexus Studio</span>
        </div>
      </div>
    </div>
  );
}
