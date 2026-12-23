"use client";

// Composer — 16px card with Ask/Plan/Build intent row, auto-growing textarea,
// grouped Model/Mode/Router configuration, #, attach, context % + edge bar,
// Send/Stop states, and upward slash/symbol/dropdown menus.

import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { api } from "@/lib/api";
import { useNexus, pushToast } from "@/lib/store";
import {
  COMPOSER_INTENTS,
  MODES,
  getModeDefinition,
  intentForMode,
  isBuildMode,
  nextComposerIntent,
  readConversationIntent,
  resolveModeForIntent,
  saveConversationIntent,
  shortModelName,
  type ComposerIntent,
} from "@/lib/modes";
import {
  applySlashSelection,
  parseSlashQuery,
  suggest,
  type CommandHint,
} from "@/lib/commands";
import { isHtmlPrompt, isCodingPrompt } from "@/lib/codex";
import type { SymbolItem } from "@/types/wire";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
} from "@/components/ui/dropdown-menu";

import {
  Compass,
  Zap,
  Layers,
  Layout,
  BarChart2,
  Paperclip,
  Square,
  ArrowUp,
  ChevronDown,
  Sparkles,
  Database,
  Hash,
  MessageSquare,
  Hammer,
  Code,
  Blocks,
  Bug,
  PenTool,
  Stethoscope,
  GraduationCap,
  Folder,
  Upload,
  Slash,
} from "lucide-react";

type RouterMode = "auto" | "fast" | "deep" | "codex" | "chart";

const INTENT_TABS: ReadonlyArray<{
  id: ComposerIntent;
  label: string;
  icon: typeof MessageSquare;
}> = [
  { id: "ask", label: "Ask", icon: MessageSquare },
  { id: "plan", label: "Plan", icon: Compass },
  { id: "build", label: "Build", icon: Hammer },
];

const MODE_ICON_MAP: Record<string, typeof Code> = {
  code: Code,
  architect: Blocks,
  debug: Bug,
  general: MessageSquare,
  creative: PenTool,
  medical: Stethoscope,
  tutor: GraduationCap,
};

const ROUTER_ROUTES = [
  { id: "auto", label: "Auto", icon: Compass, desc: "Adaptive: picks reasoning depth & tool access automatically" },
  { id: "fast", label: "Fast", icon: Zap, desc: "Instant: direct, concise answer with low thinking latency" },
  { id: "deep", label: "Deep think", icon: Layers, desc: "Reasoning: deep architectural breakdown & trade-offs" },
  { id: "codex", label: "Codex", icon: Layout, desc: "IDE: opens dual-pane workspace for code & live preview" },
  { id: "chart", label: "Chart", icon: BarChart2, desc: "Visual: generates interactive charts & data tables" },
] as const;

const MODELS = [
  {
    id: "gemini-flash-lite-latest",
    label: "Flash Lite",
    full: "Gemini Flash Lite Latest",
    desc: "Fastest responses & lightweight tool loops",
  },
  {
    id: "gemini-4-hydrogen",
    label: "4 Hydrogen",
    full: "Gemini 4 Hydrogen",
    desc: "Deepest reasoning (up to xhigh) for architecture",
  },
  {
    id: "gemini-helium",
    label: "Helium",
    full: "Gemini Helium",
    desc: "General-purpose model for coding & agentic tasks",
  },
] as const;

export default function Composer() {
  const s = useNexus((x) => x.session);
  const welcome = useNexus((x) => x.welcome);
  const routerMode = useNexus((x) => x.routerMode) as RouterMode;
  const setRouterMode = useNexus((x) => x.setRouterMode) as (m: RouterMode) => void;
  const [value, setValue] = useState("");
  const [routerOpen, setRouterOpen] = useState(false);
  const [modeOpen, setModeOpen] = useState(false);
  const [contextOpen, setContextOpen] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [clearOpen, setClearOpen] = useState(false);
  const [compactOpen, setCompactOpen] = useState(false);
  const [objectiveKind, setObjectiveKind] = useState<"plan" | "goal" | null>(null);
  const [objective, setObjective] = useState("");
  const [reviewTarget, setReviewTarget] = useState("");
  const [menuOffset, setMenuOffset] = useState(96);
  const [cursor, setCursor] = useState(0);
  const [slashSel, setSlashSel] = useState({ key: "", index: 0 });
  const [dismissedSlashKey, setDismissedSlashKey] = useState<string | null>(null);
  const [symbolResults, setSymbolResults] = useState<SymbolItem[]>([]);
  const [symbolIndex, setSymbolIndex] = useState(0);
  const [dismissedSymbolQuery, setDismissedSymbolQuery] = useState<string | null>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);
  const cardRef = useRef<HTMLFormElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const slashListRef = useRef<HTMLDivElement>(null);
  const symbolListRef = useRef<HTMLDivElement>(null);
  const lastRestoredSessionRef = useRef<string | null>(null);

  const busy = Boolean(s?.busy || s?.planRunning || s?.goal?.status === "running");
  const currentModeId = s?.mode ?? "code";
  const mode = getModeDefinition(currentModeId);
  const activeIntent = intentForMode(currentModeId);
  const buildMode = isBuildMode(currentModeId);
  const canvasIterating = useNexus(
    (x) => x.codexOpen && Boolean(x.codexCode.trim()) && isBuildMode(x.session?.mode ?? "code"),
  );
  const stopping = useNexus((x) => x.stopping);
  // Edit-and-branch prefill: a UserTurn "Edit" forks the transcript on the
  // server and hands the original prompt back here via the store.
  const composerPrefill = useNexus((x) => x.composerPrefill);
  useEffect(() => {
    if (!composerPrefill) return;
    setValue(composerPrefill.text);
    setCursor(composerPrefill.text.length);
    taRef.current?.focus();
  }, [composerPrefill]);

  // Restore last Ask / Plan / Build choice per conversation when switching sessions
  useEffect(() => {
    const sid = s?.sessionId ?? null;
    if (!sid || sid === lastRestoredSessionRef.current) return;
    lastRestoredSessionRef.current = sid;
    const remembered = readConversationIntent(sid);
    if (!remembered) return;
    const rememberedMode = remembered.modeByIntent?.[remembered.intent];
    if (!rememberedMode || rememberedMode === s?.mode || busy) return;
    const def = getModeDefinition(rememberedMode);
    void api
      .setMode(def.id)
      .then(() => {
        useNexus.getState().patchSession({ mode: def.id, modeName: def.label });
        if (!isBuildMode(def.id) && useNexus.getState().routerMode === "codex") {
          useNexus.getState().setRouterMode("auto");
        }
      })
      .catch(() => undefined);
  }, [s?.sessionId, s?.mode, busy]);

  // Auto-grow up to 240px (CSS field-sizing: content handles modern browsers; JS fallback otherwise)
  useEffect(() => {
    const ta = taRef.current;
    if (!ta) return;
    const supportsFieldSizing =
      typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("field-sizing", "content");
    if (supportsFieldSizing) {
      ta.style.height = "";
      return;
    }
    ta.style.height = "auto";
    ta.style.height = `${Math.min(Math.max(ta.scrollHeight, 50), 240)}px`;
  }, [value]);

  // Insert text event from templates, welcome cards, command palette, or file explorer
  useEffect(() => {
    const handler = (e: Event) => {
      const customEvent = e as CustomEvent<string>;
      if (customEvent.detail) {
        setValue((prev) => {
          const next = prev ? `${prev}\n\n${customEvent.detail}` : customEvent.detail;
          setCursor(next.length);
          return next;
        });
        setTimeout(() => taRef.current?.focus(), 50);
      }
    };
    window.addEventListener("nexus-insert-text", handler);
    return () => window.removeEventListener("nexus-insert-text", handler);
  }, []);

  // / slash command suggestions — cursor-aware: the `/query` token ending at
  // the caret (start of input or after whitespace) drives the menu, so it
  // works mid-message and closes the moment the caret leaves the token.
  const slashToken = parseSlashQuery(value, cursor);
  const slashKey = slashToken ? `${slashToken.start}:${slashToken.query}` : "";
  const slashHints: CommandHint[] = slashToken === null ? [] : suggest(slashToken.query);
  const safeSlashSel =
    slashSel.key === slashKey && slashHints.length > 0
      ? Math.min(slashSel.index, slashHints.length - 1)
      : 0;
  const slashOpen = slashToken !== null && slashHints.length > 0 && dismissedSlashKey !== slashKey;

  useEffect(() => {
    if (!slashOpen) return;
    slashListRef.current
      ?.querySelector<HTMLElement>(`[data-command-index="${safeSlashSel}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [slashOpen, safeSlashSel, value]);

  // # symbol quick-inject suggestions
  const symbolMatch = value.match(/(?:^|\s)#([a-zA-Z0-9_]*)$/);
  const symbolQuery = symbolMatch !== null && !value.startsWith("/") ? symbolMatch[1] : null;
  const isSymbolOpen = symbolQuery !== null && dismissedSymbolQuery !== value;

  useEffect(() => {
    if (symbolQuery === null) return;
    let active = true;
    const timer = setTimeout(() => {
      api
        .symbols(symbolQuery)
        .then((res) => {
          if (active) {
            setSymbolResults(res.symbols || []);
            setSymbolIndex(0);
          }
        })
        .catch(() => {
          if (active) setSymbolResults([]);
        });
    }, 60);

    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [symbolQuery]);

  useEffect(() => {
    if (!isSymbolOpen || symbolResults.length === 0) return;
    symbolListRef.current
      ?.querySelector<HTMLElement>(`[data-symbol-index="${symbolIndex}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [isSymbolOpen, symbolIndex, symbolResults.length]);

  const applyModeSelection = (targetModeId: string) => {
    const def = getModeDefinition(targetModeId);
    saveConversationIntent(s?.sessionId, def.id);
    if (!isBuildMode(def.id) && routerMode === "codex") {
      setRouterMode("auto");
    }
    void api
      .setMode(def.id)
      .then(() => useNexus.getState().patchSession({ mode: def.id, modeName: def.label }))
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const selectIntent = (intent: ComposerIntent) => {
    if (busy) {
      pushToast("Wait for the current turn to finish before switching mode.");
      return;
    }
    const targetModeId = resolveModeForIntent(s?.sessionId, intent);
    applyModeSelection(targetModeId);
  };

  /** Insert `/${id} ` in place of the slash token at the caret, keeping surrounding text. */
  const selectSlashCommand = (id: string) => {
    const token = parseSlashQuery(value, taRef.current?.selectionStart ?? cursor);
    if (!token) return;
    const { text, cursor: caret } = applySlashSelection(value, token, id);
    setValue(text);
    setCursor(caret);
    requestAnimationFrame(() => {
      const ta = taRef.current;
      if (!ta) return;
      ta.focus();
      ta.setSelectionRange(caret, caret);
    });
  };

  /** Insert text at the caret (used by the `/` and `#` toolbar buttons). */
  const insertAtCursor = (text: string) => {
    const ta = taRef.current;
    const start = ta?.selectionStart ?? cursor;
    const end = ta?.selectionEnd ?? cursor;
    const prefix = start > 0 && !/\s/.test(value[start - 1] ?? "") ? " " : "";
    const insertion = `${prefix}${text}`;
    const next = value.slice(0, start) + insertion + value.slice(end);
    const caret = start + insertion.length;
    setValue(next);
    setCursor(caret);
    requestAnimationFrame(() => {
      const el = taRef.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(caret, caret);
    });
  };

  const selectSymbol = (item: SymbolItem) => {
    const replacement = `#${item.file}:${item.line} (${item.name}) `;
    setValue((prev) =>
      prev.replace(/(?:^|\s)#[a-zA-Z0-9_]*$/, (match) => {
        return match.startsWith(" ") ? ` ${replacement}` : replacement;
      }),
    );
    setDismissedSymbolQuery(null);
    taRef.current?.focus();
  };

  const submitCommand = (content: string) => {
    setValue("");
    setCursor(0);
    setDismissedSlashKey(null);
    void api
      .message(content)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const openComposerSurface = (content: string): boolean => {
    if (/^\/sessions?\s*$/i.test(content)) {
      useNexus.getState().openSidePanel("sessions");
      return true;
    }
    if (/^\/review\s*$/i.test(content)) {
      setReviewTarget("");
      setReviewOpen(true);
      return true;
    }
    if (/^\/plan\s*$/i.test(content)) {
      setObjective("");
      setObjectiveKind("plan");
      return true;
    }
    if (/^\/goal\s*$/i.test(content)) {
      setObjective("");
      setObjectiveKind("goal");
      return true;
    }
    if (/^\/model\s*$/i.test(content)) {
      setModelOpen(true);
      return true;
    }
    if (/^\/mode\s*$/i.test(content)) {
      setModeOpen(true);
      return true;
    }
    if (/^\/clear\s*$/i.test(content)) {
      setClearOpen(true);
      return true;
    }
    if (/^\/compact\s*$/i.test(content)) {
      setCompactOpen(true);
      return true;
    }
    if (/^\/(?:router|route)\s*$/i.test(content)) {
      setRouterOpen(true);
      return true;
    }
    if (/^\/context\s*$/i.test(content)) {
      setContextOpen(true);
      return true;
    }
    return false;
  };

  /** Run a slash command outright (Enter on an exact match): interactive
   *  commands open their surface, the rest go through the server ladder. */
  const executeSlashCommand = (id: string) => {
    const content = `/${id}`;
    setValue("");
    setCursor(0);
    setDismissedSlashKey(null);
    if (openComposerSurface(content)) return;
    if (busy) return;
    void api
      .message(content)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const send = () => {
    const content = value.trim();
    if (!content || busy) return;
    if (content.startsWith("/")) {
      if (openComposerSurface(content)) {
        setValue("");
        return;
      }
      submitCommand(content);
      return;
    }

    const state = useNexus.getState();
    if (buildMode && state.codexOpen && state.codexCode.trim()) {
      setValue("");
      void state.sendCanvasFollowup(content);
      return;
    }

    const currentRoute = state.routerMode;
    const shouldOpenCodex = buildMode && (currentRoute === "codex" || isHtmlPrompt(content) || isCodingPrompt(content));
    if (shouldOpenCodex) {
      state.setPendingCodexAutoOpen(true);
    }

    let finalMessage = content;
    if (currentRoute === "fast") {
      finalMessage = `[Router: Fast Response]\n${content}`;
    } else if (currentRoute === "deep") {
      finalMessage = `[Router: Deep Reasoning]\n${content}`;
    } else if (buildMode && currentRoute === "codex") {
      finalMessage = `[Router: Codex Canvas]\n${content}`;
    } else if (currentRoute === "chart") {
      finalMessage = `[Router: Interactive Chart]\n${content}`;
    } else {
      finalMessage = `[Router: Auto]\n${content}`;
    }

    submitCommand(finalMessage);
  };

  const closePickers = () => {
    setModelOpen(false);
    setModeOpen(false);
    setRouterOpen(false);
    setContextOpen(false);
    setReviewOpen(false);
    setClearOpen(false);
    setCompactOpen(false);
    setObjectiveKind(null);
    taRef.current?.focus();
  };

  const submitObjective = () => {
    const content = objective.trim();
    if (!content || !objectiveKind || busy) return;
    const kind = objectiveKind;
    setObjective("");
    closePickers();
    if (kind === "plan") {
      const prompt = `Analyze the codebase read-only and propose a step-by-step implementation plan for: ${content}`;
      void api
        .message(prompt, { planObjective: content })
        .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
    } else {
      submitCommand(`/goal ${content}`);
    }
  };

  useEffect(() => {
    if (!reviewOpen && !clearOpen && !compactOpen && !objectiveKind) return;
    const frame = requestAnimationFrame(() => {
      pickerRef.current?.querySelector<HTMLElement>("button, input, textarea")?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [reviewOpen, clearOpen, compactOpen, objectiveKind]);

  const onPickerKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      if (busy) return;
      e.preventDefault();
      e.stopPropagation();
      closePickers();
      return;
    }

    const items = Array.from(
      pickerRef.current?.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), textarea:not(:disabled)") ?? [],
    );
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    if (e.target instanceof HTMLElement && ["INPUT", "TEXTAREA"].includes(e.target.tagName)) return;
    e.preventDefault();
    const current = items.indexOf(document.activeElement as HTMLElement);
    const direction = e.key === "ArrowDown" ? 1 : -1;
    const next = (current + direction + items.length) % items.length;
    items[next]?.focus();
  };

  const openDropdown = (which: "model" | "mode" | "router" | "context", next: boolean) => {
    if (next) {
      const trigger = cardRef.current?.querySelector<HTMLElement>(`[data-picker="${which}"]`) ?? null;
      setMenuOffset(computeCardClearOffset(cardRef.current, trigger));
    }
    setModelOpen(which === "model" ? next : false);
    setModeOpen(which === "mode" ? next : false);
    setRouterOpen(which === "router" ? next : false);
    setContextOpen(which === "context" ? next : false);
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.altKey && e.key.toLowerCase() === "m") || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "m")) {
      e.preventDefault();
      openDropdown("mode", !modeOpen);
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      openDropdown("router", !routerOpen);
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "x") {
      e.preventDefault();
      openDropdown("context", !contextOpen);
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      openDropdown("model", !modelOpen);
      return;
    }

    // Shift+Tab cycles Ask -> Plan -> Build -> Ask inside the composer textarea
    if (e.key === "Tab" && e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      selectIntent(nextComposerIntent(activeIntent));
      return;
    }

    // Slash command completion navigation: ↑↓ / ⌃N ⌃P step, PgUp/PgDn jump a
    // page, Home/End jump to the ends. ⇥ always inserts; ↵ inserts too,
    // unless the typed query already is the highlighted command and the
    // input holds nothing else — then ↵ runs it (one-keystroke `/new`, …).
    if (slashOpen && slashToken) {
      const count = slashHints.length;
      const move = (next: number) => {
        e.preventDefault();
        setSlashSel({ key: slashKey, index: ((next % count) + count) % count });
      };
      if (e.key === "ArrowDown" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n")) {
        move(safeSlashSel + 1);
        return;
      }
      if (e.key === "ArrowUp" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "p")) {
        move(safeSlashSel - 1);
        return;
      }
      if (e.key === "PageDown") {
        move(safeSlashSel + 5);
        return;
      }
      if (e.key === "PageUp") {
        move(safeSlashSel - 5);
        return;
      }
      if (e.key === "Home") {
        move(0);
        return;
      }
      if (e.key === "End") {
        move(count - 1);
        return;
      }
      if (e.key === "Tab") {
        e.preventDefault();
        selectSlashCommand(slashHints[safeSlashSel].id);
        return;
      }
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        const hint = slashHints[safeSlashSel];
        const exact =
          slashToken.query.toLowerCase() === hint.id.toLowerCase() &&
          slashToken.start === 0 &&
          value.slice(slashToken.end).trim() === "";
        if (exact && !busy) executeSlashCommand(hint.id);
        else selectSlashCommand(hint.id);
        return;
      }
      if (e.key === "Escape") {
        if (busy) return;
        e.preventDefault();
        e.stopPropagation();
        setDismissedSlashKey(slashKey);
        return;
      }
    }

    // # symbol quick-inject navigation (same keys as the slash menu)
    if (isSymbolOpen && symbolResults.length > 0) {
      const count = symbolResults.length;
      if (e.key === "ArrowDown" || e.key === "PageDown") {
        e.preventDefault();
        setSymbolIndex((prev) => (prev + (e.key === "PageDown" ? 5 : 1)) % count);
        return;
      }
      if (e.key === "ArrowUp" || e.key === "PageUp") {
        e.preventDefault();
        setSymbolIndex((prev) => (prev - (e.key === "PageUp" ? 5 : 1) + count) % count);
        return;
      }
      if (e.key === "Home") {
        e.preventDefault();
        setSymbolIndex(0);
        return;
      }
      if (e.key === "End") {
        e.preventDefault();
        setSymbolIndex(count - 1);
        return;
      }
      if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
        e.preventDefault();
        selectSymbol(symbolResults[symbolIndex]);
        return;
      }
      if (e.key === "Escape") {
        if (busy) return;
        e.preventDefault();
        e.stopPropagation();
        setDismissedSymbolQuery(value);
        return;
      }
    }

    if (e.key === "Escape" && !value.trim()) {
      taRef.current?.blur();
      return;
    }

    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (e.nativeEvent.isComposing || e.keyCode === 229) return;
      send();
    }
  };

  // Context window metrics & thresholds (75% amber, 90% red)
  const totalTokens = s?.tokensUsed ?? 0;
  const maxTokens = s?.contextWindow || 1_000_000;
  const contextRatio = Math.min(totalTokens / maxTokens, 1);
  const contextPercent = Math.round(contextRatio * 100);
  const contextBarColor =
    contextPercent >= 90 ? "bg-err" : contextPercent >= 75 ? "bg-attn" : "bg-live";

  const hasText = value.trim().length > 0;
  const placeholder = stopping
    ? "Stopping response…"
    : busy
      ? "Nexus is working… (Esc to stop)"
      : canvasIterating
        ? "Describe what to change in Canvas…"
        : activeIntent === "plan"
          ? "Plan a project, tour, house, career, or coding architecture…"
          : activeIntent === "ask"
            ? "Ask a general-knowledge question…"
            : "Write, refactor, debug, or build software & Canvas code…";

  return (
    <div className="absolute bottom-[calc(0.75rem+env(safe-area-inset-bottom,0px))] sm:bottom-[calc(1rem+env(safe-area-inset-bottom,0px))] left-0 right-0 z-30 mx-auto w-full max-w-[48rem] px-3 sm:px-4 pointer-events-none">
        {/* Slash Command Suggestions */}
        {slashOpen && (
          <div className="glass absolute bottom-[calc(100%+8px)] left-3 right-3 sm:left-4 sm:right-auto sm:w-[28rem] z-40 overflow-hidden rounded-2xl shadow-float anim-rise border border-line pointer-events-auto">
            <div className="flex items-center justify-between border-b border-line px-3.5 py-2 text-2xs font-semibold text-fg-muted">
              <span className="flex items-center gap-1.5 text-live">
                <span className="font-mono text-sm">/</span>
                <span>Commands</span>
              </span>
              <span className="text-[10px] text-fg-subtle">{slashHints.length} shown</span>
            </div>
            <div
              id="slash-command-options"
              ref={slashListRef}
              role="listbox"
              aria-label="Slash commands"
              className="max-h-[18rem] overflow-y-auto overscroll-contain p-1.5 no-scrollbar"
            >
              {slashHints.map((hi, i) => {
                const typed = (slashToken?.query ?? "").toLowerCase();
                const matched = typed && hi.id.toLowerCase().startsWith(typed) ? hi.id.slice(0, typed.length) : "";
                return (
                  <button
                    key={hi.id}
                    id={`slash-option-${hi.id}`}
                    type="button"
                    role="option"
                    tabIndex={-1}
                    aria-selected={i === safeSlashSel}
                    data-command-index={i}
                    onMouseEnter={() => setSlashSel({ key: slashKey, index: i })}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      selectSlashCommand(hi.id);
                    }}
                    className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-[13px] transition ${
                      i === safeSlashSel
                        ? "bg-live-soft text-fg font-medium"
                        : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                    }`}
                  >
                    <span className="w-5 text-center leading-none text-live text-[13px] shrink-0" aria-hidden="true">
                      {hi.icon}
                    </span>
                    <span className="font-mono text-xs shrink-0" aria-label={hi.syntax.replace(/ \(.*/, "")}>
                      <span className={matched ? "font-semibold text-live" : "text-fg"}>/{matched}</span>
                      <span className="text-fg-subtle">{hi.id.slice(matched.length)}</span>
                    </span>
                    <span className="min-w-0 flex-1 truncate text-2xs text-fg-subtle">
                      {hi.description}
                    </span>
                    {i === safeSlashSel && (
                      <span className="shrink-0 font-mono text-[10px] text-fg-subtle" aria-hidden="true">
                        ↵
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 border-t border-line px-3.5 py-1.5 text-[10.5px] text-fg-subtle">
              <span>
                <kbd className="kbd h-4 min-w-4 px-1 text-[9px]">↑↓</kbd> navigate
              </span>
              <span className="hidden sm:inline">
                <kbd className="kbd h-4 min-w-4 px-1 text-[9px]">PgUp</kbd>
                <kbd className="kbd h-4 min-w-4 px-1 text-[9px] ml-1">PgDn</kbd> jump
              </span>
              <span>
                <kbd className="kbd h-4 min-w-4 px-1 text-[9px]">↵</kbd> insert / run exact
              </span>
              <span>
                <kbd className="kbd h-4 min-w-4 px-1 text-[9px]">⇥</kbd> insert
              </span>
              <span className="ml-auto hidden sm:inline">
                <kbd className="kbd h-4 min-w-4 px-1 text-[9px]">⎋</kbd> close
              </span>
            </div>
          </div>
        )}

        {/* Symbol Quick-Inject Suggestions */}
        {isSymbolOpen && symbolResults.length > 0 && (
          <div className="glass absolute bottom-[calc(100%+8px)] left-3 right-3 sm:left-4 sm:right-auto sm:w-[28rem] z-40 overflow-hidden rounded-2xl shadow-float anim-rise border border-line pointer-events-auto">
            <div className="flex items-center justify-between border-b border-line px-3.5 py-2 text-2xs font-semibold text-fg-muted">
              <span className="flex items-center gap-1.5 text-live">
                <span className="font-mono text-sm">#</span>
                <span>Workspace Symbols</span>
              </span>
              <span className="text-[10px] text-fg-subtle">{symbolResults.length} found</span>
            </div>
            <div
              ref={symbolListRef}
              role="listbox"
              aria-label="Workspace symbols"
              className="max-h-[18rem] overflow-y-auto overscroll-contain p-1.5 no-scrollbar"
            >
              {symbolResults.map((item, i) => (
                <button
                  key={`${item.file}:${item.line}:${item.name}`}
                  type="button"
                  role="option"
                  tabIndex={-1}
                  aria-selected={i === symbolIndex}
                  data-symbol-index={i}
                  onMouseEnter={() => setSymbolIndex(i)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    selectSymbol(item);
                  }}
                  className={`flex w-full items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-[13px] transition ${
                    i === symbolIndex
                      ? "bg-live-soft text-fg font-medium"
                      : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="rounded bg-live-soft px-1.5 py-0.5 font-mono text-[10px] text-live uppercase">
                        {item.kind}
                      </span>
                      <span className="font-mono font-medium text-fg truncate">{item.name}</span>
                    </div>
                    <div className="mt-0.5 truncate font-mono text-2xs text-fg-subtle">
                      {item.file}:{item.line}
                    </div>
                  </div>
                  {item.signature && (
                    <span className="hidden sm:inline-block max-w-[160px] truncate font-mono text-[10.5px] text-fg-subtle">
                      {item.signature}
                    </span>
                  )}
                </button>
              ))}
            </div>
            <div className="flex items-center justify-between border-t border-line px-3.5 py-1.5 text-[10.5px] text-fg-subtle">
              <span>↑↓ navigate</span>
              <span>↵ or ⇥ inject</span>
              <span>⎋ dismiss</span>
            </div>
          </div>
        )}

        {/* Composer Card: 16px radius, 1px hairline border, ring on :focus-within only */}
        <form
          ref={cardRef}
          onSubmit={(e) => {
            e.preventDefault();
            send();
          }}
          onDragOver={(e) => {
            e.preventDefault();
            e.stopPropagation();
            setIsDragging(true);
          }}
          onDragLeave={(e) => {
            e.preventDefault();
            e.stopPropagation();
            setIsDragging(false);
          }}
          onDrop={(e) => {
            e.preventDefault();
            e.stopPropagation();
            setIsDragging(false);
            if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
              const names = Array.from(e.dataTransfer.files)
                .map((f) => `@${f.name}`)
                .join(" ");
              setValue((prev) => (prev ? `${prev} ${names} ` : `${names} `));
              taRef.current?.focus();
            }
          }}
          className={`composer-card pointer-events-auto relative overflow-hidden rounded-2xl border bg-[var(--glass-fill)] backdrop-blur-xl shadow-float transition-[border-color,box-shadow] duration-150 ${
            isDragging
              ? "border-live bg-live-soft ring-2 ring-live/25"
              : "border-line focus-within:border-live focus-within:ring-2 focus-within:ring-live/25"
          }`}
        >
          {/* Hidden file input for attach */}
          <input
            ref={fileInputRef}
            type="file"
            multiple
            tabIndex={-1}
            aria-hidden="true"
            className="hidden"
            onChange={(e) => {
              if (e.target.files && e.target.files.length > 0) {
                const names = Array.from(e.target.files)
                  .map((f) => `@${f.name}`)
                  .join(" ");
                setValue((prev) => (prev ? `${prev} ${names} ` : `${names} `));
                taRef.current?.focus();
              }
              e.target.value = "";
            }}
          />

          {/* Textarea: no outline, transparent, auto-grow. The intent pill,
              model/mode/router chips and actions share the one toolbar row
              below it — a two-row card instead of three. */}
          <textarea
            ref={taRef}
            value={value}
            rows={1}
            enterKeyHint="send"
            data-gramm="false"
            data-gramm_editor="false"
            data-enable-grammarly="false"
            onChange={(e) => {
              setValue(e.target.value);
              setCursor(e.target.selectionStart ?? e.target.value.length);
            }}
            onSelect={(e) => setCursor(e.currentTarget.selectionStart ?? cursor)}
            onKeyDown={onKeyDown}
            role="combobox"
            aria-label="Message Nexus"
            aria-autocomplete="list"
            aria-expanded={slashOpen || (isSymbolOpen && symbolResults.length > 0)}
            aria-controls={slashOpen ? "slash-command-options" : undefined}
            aria-activedescendant={
              slashOpen ? `slash-option-${slashHints[safeSlashSel]?.id}` : undefined
            }
            aria-haspopup="listbox"
            placeholder={placeholder}
            className="composer-textarea block w-full resize-none overflow-y-auto bg-transparent px-4 pb-1 pt-3.5 text-[15px] leading-[22px] text-fg outline-none focus-visible:outline-none placeholder:text-fg-subtle"
          />

          {/* Toolbar row: intent pill · Model | Mode | Router chips …… # · / · attach · context % · send */}
          <div className="flex flex-wrap items-center gap-x-1.5 gap-y-1.5 px-2.5 pb-2.5 sm:px-3">
            <div
              role="tablist"
              aria-label="Composer intent"
              className="inline-flex shrink-0 items-center rounded-full border border-line bg-surface-2/70 p-0.5"
              onKeyDown={(e) => {
                if (e.key !== "ArrowLeft" && e.key !== "ArrowRight" && e.key !== "Home" && e.key !== "End") return;
                e.preventDefault();
                const currentIdx = COMPOSER_INTENTS.indexOf(activeIntent);
                let nextIdx = currentIdx;
                if (e.key === "ArrowRight") nextIdx = (currentIdx + 1) % COMPOSER_INTENTS.length;
                else if (e.key === "ArrowLeft") nextIdx = (currentIdx + COMPOSER_INTENTS.length - 1) % COMPOSER_INTENTS.length;
                else if (e.key === "Home") nextIdx = 0;
                else if (e.key === "End") nextIdx = COMPOSER_INTENTS.length - 1;
                selectIntent(COMPOSER_INTENTS[nextIdx]);
              }}
            >
              {INTENT_TABS.map((tab) => {
                const selected = activeIntent === tab.id;
                const TabIcon = tab.icon;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    role="tab"
                    aria-selected={selected}
                    tabIndex={selected ? 0 : -1}
                    aria-label={tab.label}
                    title={tab.label}
                    onClick={() => selectIntent(tab.id)}
                    className={`flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-full px-2 sm:px-2.5 text-[13px] font-medium transition ${
                      selected
                        ? "bg-surface-1 text-fg shadow-raised"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    <TabIcon size={13} strokeWidth={1.65} aria-hidden="true" />
                    <span className="hidden sm:inline">{tab.label}</span>
                  </button>
                );
              })}
            </div>

            <span className="hidden h-5 w-px shrink-0 bg-line sm:block" aria-hidden="true" />

            <div className="min-w-0 max-w-full">
              <div
                role="group"
                aria-label="Model, mode, and router configuration"
                className="inline-flex items-center overflow-hidden rounded-full border border-line bg-surface-1/80 divide-x divide-line"
              >
                <ModelCell
                  session={s}
                  sideOffset={menuOffset}
                  open={modelOpen}
                  onOpenChange={(next) => openDropdown("model", next)}
                  onPick={(id) => {
                    void api
                      .setModel(id)
                      .then(() =>
                        useNexus.getState().patchSession({
                          model: id,
                          modelName: MODELS.find((m) => m.id === id)?.full ?? id,
                        }),
                      )
                      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                    closePickers();
                  }}
                />
                <ModeCell
                  mode={mode}
                  sideOffset={menuOffset}
                  open={modeOpen}
                  onOpenChange={(next) => openDropdown("mode", next)}
                  onPick={(id) => {
                    applyModeSelection(id);
                    closePickers();
                  }}
                />
                <RouterCell
                  routerMode={routerMode}
                  buildMode={buildMode}
                  sideOffset={menuOffset}
                  open={routerOpen}
                  onOpenChange={(next) => openDropdown("router", next)}
                  onPick={(id: RouterMode) => {
                    setRouterMode(id);
                    pushToast(`Router: ${ROUTER_ROUTES.find((r) => r.id === id)?.label} activated`);
                    closePickers();
                  }}
                />
              </div>
            </div>

            {/* Right Actions: #, Attach, Context %, Send/Stop */}
            <div className="ml-auto flex shrink-0 items-center gap-1 sm:gap-1.5">
              <HoverTip content="Insert symbol (#)">
                <button
                  type="button"
                  onClick={() => insertAtCursor("#")}
                  aria-label="Insert symbol reference (#)"
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-fg-muted hover:bg-surface-2 hover:text-fg transition"
                >
                  <Hash size={15} strokeWidth={1.7} aria-hidden="true" />
                </button>
              </HoverTip>

              <HoverTip content="Slash commands ( / )">
                <button
                  type="button"
                  onClick={() => insertAtCursor("/")}
                  aria-label="Insert slash command (/)"
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-line bg-surface-2/60 font-mono text-sm font-medium text-fg-muted hover:bg-surface-2 hover:text-fg transition"
                >
                  <Slash size={14} strokeWidth={2} aria-hidden="true" />
                </button>
              </HoverTip>

              <DropdownMenu modal={false}>
                <DropdownMenuTrigger asChild>
                  <button
                    type="button"
                    aria-label="Attach files"
                    title="Attach files"
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-fg-muted hover:bg-surface-2 hover:text-fg transition"
                  >
                    <Paperclip size={15} strokeWidth={1.7} aria-hidden="true" />
                  </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                  side="top"
                  align="end"
                  sideOffset={10}
                  className="w-56 glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
                >
                  <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
                    Attach to prompt
                  </DropdownMenuLabel>
                  <DropdownMenuSeparator className="bg-line" />
                  <DropdownMenuItem
                    onClick={() => useNexus.getState().setFileExplorerOpen(true)}
                    className="flex items-center gap-2 rounded-lg px-2.5 py-2 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg cursor-pointer"
                  >
                    <Folder size={14} className="text-live shrink-0" />
                    <span>Workspace file picker…</span>
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    onClick={() => useNexus.getState().openSidePanel("files")}
                    className="flex items-center gap-2 rounded-lg px-2.5 py-2 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg cursor-pointer"
                  >
                    <Folder size={14} className="text-fg-subtle shrink-0" />
                    <span>Browse workspace files</span>
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    onClick={() => fileInputRef.current?.click()}
                    className="flex items-center gap-2 rounded-lg px-2.5 py-2 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg cursor-pointer"
                  >
                    <Upload size={14} className="text-fg-subtle shrink-0" />
                    <span>From device…</span>
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>

              <ContextCell
                session={s}
                welcome={welcome}
                cardRef={cardRef}
                sideOffset={menuOffset}
                contextPercent={contextPercent}
                open={contextOpen}
                onOpenChange={(next) => openDropdown("context", next)}
                onCompact={() => {
                  closePickers();
                  void api
                    .message("/compact")
                    .then(() => pushToast("Compacting session history…"))
                    .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                }}
                onClear={() => {
                  closePickers();
                  setClearOpen(true);
                }}
                onOpenStats={() => {
                  closePickers();
                  useNexus.getState().openSidePanel("stats");
                }}
              />

              {busy ? (
                <HoverTip align="end" content={stopping ? "Stopping response…" : "Stop response (Esc)"}>
                  <button
                    type="button"
                    aria-label={stopping ? "Stopping current response" : "Stop current response"}
                    onClick={() => void useNexus.getState().requestStop()}
                    className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition active:scale-95 ${
                      stopping
                        ? "bg-err text-canvas animate-pulse"
                        : "bg-primary text-primary-fg shadow-raised hover:opacity-90"
                    }`}
                  >
                    <Square size={12} fill="currentColor" aria-hidden="true" />
                  </button>
                </HoverTip>
              ) : (
                <HoverTip align="end" content="Send message (Enter)">
                  <button
                    type="submit"
                    disabled={!hasText}
                    aria-label="Send message"
                    className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition ${
                      hasText
                        ? "bg-primary text-primary-fg shadow-raised hover:opacity-90 active:scale-95"
                        : "border border-line bg-surface-3 text-fg-subtle cursor-not-allowed"
                    }`}
                  >
                    <ArrowUp size={16} strokeWidth={2.1} aria-hidden="true" />
                  </button>
                </HoverTip>
              )}
            </div>
          </div>

          {/* Context bar flush on the card's bottom edge */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 h-[2px] bg-line/40"
          >
            <div
              className={`h-full transition-all duration-300 ${contextBarColor}`}
              style={{ width: `${totalTokens === 0 ? 0 : Math.max(contextPercent, 2)}%` }}
            />
          </div>
        </form>

        {/* Hint line below the card */}
        <p className="pointer-events-auto mt-2 hidden px-1 text-xs text-fg-muted select-none sm:block">
          <kbd className="kbd">↵</kbd> send · <kbd className="kbd">⇧↵</kbd> new line ·{" "}
          <kbd className="kbd">/</kbd> commands · <kbd className="kbd">⌘K</kbd> palette
        </p>

        {/* Backdrop to dismiss interactive command popovers on click outside */}
        {(reviewOpen || clearOpen || compactOpen || objectiveKind) && (
          <div
            className="pointer-events-auto fixed inset-0 z-30"
            onClick={closePickers}
            aria-hidden="true"
          />
        )}

        {/* Popovers for Review, Clear, Compact, Plan/Goal */}
        {(reviewOpen || clearOpen || compactOpen || objectiveKind) && (
          <div ref={pickerRef} className="pointer-events-auto contents" onKeyDown={onPickerKeyDown}>
            {reviewOpen && (
              <Popover title="Code Review Scope">
                <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review staged"); }}>
                  <span className="text-[13px] font-medium">Staged changes</span>
                  <span className="text-2xs text-fg-subtle">staged</span>
                </Row>
                <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review last 3"); }}>
                  <span className="text-[13px] font-medium">Last 3 commits</span>
                  <span className="text-2xs text-fg-subtle">last 3</span>
                </Row>
                <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review last 5"); }}>
                  <span className="text-[13px] font-medium">Last 5 commits</span>
                  <span className="text-2xs text-fg-subtle">last 5</span>
                </Row>
                <div className="border-t border-line p-2">
                  <input
                    value={reviewTarget}
                    aria-label="Custom code review target"
                    onChange={(e) => setReviewTarget(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && reviewTarget.trim()) {
                        e.preventDefault();
                        setReviewOpen(false);
                        submitCommand(`/review ${reviewTarget.trim()}`);
                      }
                    }}
                    placeholder="commit ref, branch name, or file…"
                    className="w-full rounded-lg border border-line bg-surface-2 px-2.5 py-1.5 text-xs text-fg outline-none placeholder:text-fg-subtle focus:border-live"
                  />
                </div>
              </Popover>
            )}

            {objectiveKind && (
              <Popover title={objectiveKind === "plan" ? "Plan Implementation" : "Autonomous Goal"}>
                <div className="p-3">
                  <p id="objective-hint" className="mb-2 text-2xs leading-relaxed text-fg-subtle">
                    {objectiveKind === "plan"
                      ? "Analyze the repository read-only and formulate an approval-gated plan."
                      : "Nexus will run verified workspace iterations autonomously. Press Escape any time to stop."}
                  </p>
                  <textarea
                    autoFocus
                    value={objective}
                    aria-label={objectiveKind === "plan" ? "Implementation plan objective" : "Autonomous goal objective"}
                    aria-describedby="objective-hint"
                    onChange={(e) => setObjective(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                        e.preventDefault();
                        submitObjective();
                      }
                    }}
                    placeholder={objectiveKind === "plan" ? "What should Nexus plan?" : "What goal should Nexus accomplish?"}
                    className="min-h-20 w-full resize-y rounded-xl border border-line bg-surface-2 px-3 py-2 text-[13px] leading-relaxed text-fg outline-none placeholder:text-fg-subtle focus:border-live"
                  />
                  <div className="mt-2.5 flex items-center justify-between gap-2">
                    <span className="text-[10px] text-fg-subtle">⌘/Ctrl + ↵ to begin</span>
                    <button
                      type="button"
                      disabled={!objective.trim() || busy}
                      onClick={submitObjective}
                      className="spring-press rounded-full bg-primary px-3.5 py-1.5 text-xs font-medium text-primary-fg shadow-raised transition hover:opacity-90 active:scale-95 disabled:opacity-40"
                    >
                      {objectiveKind === "plan" ? "Generate Plan" : "Start Goal"}
                    </button>
                  </div>
                </div>
              </Popover>
            )}

            {clearOpen && (
              <Popover title="Clear Conversation">
                <p className="px-3.5 py-2 text-xs leading-relaxed text-fg-subtle">
                  Start a clean session and clear the transcript view.
                </p>
                <Row active={false} onClick={() => { closePickers(); submitCommand("/clear"); }}>
                  <span className="text-[13px] font-medium text-err">Clear Chat</span>
                </Row>
                <Row active={false} onClick={closePickers}>
                  <span className="text-[13px] font-medium">Keep Current</span>
                </Row>
              </Popover>
            )}

            {compactOpen && (
              <Popover title="Compact Context">
                <p className="px-3.5 py-2 text-xs leading-relaxed text-fg-subtle">
                  Condense older messages into a summary to reclaim token space.
                </p>
                <Row active={false} onClick={() => { closePickers(); submitCommand("/compact"); }}>
                  <span className="text-[13px] font-medium text-live">Compact Now</span>
                </Row>
                <Row active={false} onClick={closePickers}>
                  <span className="text-[13px] font-medium">Cancel</span>
                </Row>
              </Popover>
            )}
          </div>
        )}
      </div>
  );
}

let activeHoverTipDismiss: (() => void) | null = null;
let lastHoverTipClosedAt = 0;

function HoverTip({
  content,
  disabled = false,
  align = "center",
  clearCardRef,
  className = "",
  contentClassName = "",
  children,
}: {
  content: React.ReactNode;
  disabled?: boolean;
  align?: "start" | "center" | "end";
  clearCardRef?: React.RefObject<HTMLFormElement | null>;
  className?: string;
  contentClassName?: string;
  children: React.ReactNode;
}) {
  const tipId = useId();
  const anchorRef = useRef<HTMLSpanElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const timerRef = useRef<number | null>(null);
  const pointerDownRef = useRef(false);
  const suppressFocusUntilRef = useRef(0);
  const prevDisabledRef = useRef(disabled);
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ left: number; bottom: number } | null>(null);

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const hide = useCallback(() => {
    clearTimer();
    setOpen((was) => {
      if (was) lastHoverTipClosedAt = Date.now();
      return false;
    });
    setPos(null);
  }, [clearTimer]);

  const show = useCallback(
    (delayMs: number) => {
      clearTimer();
      if (disabled) return;
      const run = () => {
        timerRef.current = null;
        if (activeHoverTipDismiss && activeHoverTipDismiss !== hide) {
          activeHoverTipDismiss();
        }
        activeHoverTipDismiss = hide;
        setOpen(true);
      };
      if (delayMs <= 0) run();
      else timerRef.current = window.setTimeout(run, delayMs);
    },
    [clearTimer, disabled, hide],
  );

  // Suppress re-opening on return focus when a dropdown transitions open -> closed (e.g. Escape).
  useEffect(() => {
    if (disabled && !prevDisabledRef.current) {
      hide();
    } else if (!disabled && prevDisabledRef.current) {
      suppressFocusUntilRef.current = Date.now() + 300;
    }
    prevDisabledRef.current = disabled;
  }, [disabled, hide]);

  useEffect(() => {
    return () => {
      clearTimer();
      if (activeHoverTipDismiss === hide) activeHoverTipDismiss = null;
    };
  }, [clearTimer, hide]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") hide();
    };
    const onScroll = () => hide();
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("blur", hide);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("blur", hide);
    };
  }, [open, hide]);

  useLayoutEffect(() => {
    if (!open || !anchorRef.current || !tipRef.current) return;
    const anchorRect = anchorRef.current.getBoundingClientRect();
    const cardRect = clearCardRef?.current?.getBoundingClientRect();
    const tipRect = tipRef.current.getBoundingClientRect();
    const topBoundary = cardRect ? Math.min(anchorRect.top, cardRect.top) : anchorRect.top;
    const margin = 12;
    let left =
      align === "start"
        ? anchorRect.left
        : align === "end"
          ? anchorRect.right - tipRect.width
          : anchorRect.left + anchorRect.width / 2 - tipRect.width / 2;
    left = Math.max(margin, Math.min(left, window.innerWidth - tipRect.width - margin));
    const maxBottom = window.innerHeight - tipRect.height - margin;
    const bottom = Math.min(maxBottom, Math.max(margin, window.innerHeight - topBoundary + 8));
    setPos((prev) => (prev && prev.left === left && prev.bottom === bottom ? prev : { left, bottom }));
  }, [open, align, clearCardRef]);

  return (
    <>
      <span
        ref={anchorRef}
        className={`inline-flex ${className}`}
        aria-describedby={open ? tipId : undefined}
        onMouseEnter={() => {
          if (disabled) return;
          const quick = Date.now() - lastHoverTipClosedAt < 400;
          show(quick ? 16 : 90);
        }}
        onMouseLeave={() => hide()}
        onPointerDown={() => {
          pointerDownRef.current = true;
          hide();
        }}
        onFocusCapture={(e) => {
          const fromPointer = pointerDownRef.current;
          pointerDownRef.current = false;
          if (disabled || fromPointer || Date.now() < suppressFocusUntilRef.current) return;
          const target = e.target as HTMLElement | null;
          if (target && typeof target.matches === "function" && target.matches(":focus-visible")) {
            show(60);
          }
        }}
        onBlurCapture={() => {
          pointerDownRef.current = false;
          hide();
        }}
      >
        {children}
      </span>
      {open && typeof document !== "undefined"
        ? createPortal(
            <div
              ref={tipRef}
              id={tipId}
              role="tooltip"
              style={
                pos
                  ? { left: pos.left, bottom: pos.bottom, visibility: "visible" }
                  : { left: 0, bottom: 0, visibility: "hidden" }
              }
              className={`pointer-events-none fixed z-50 rounded-md border border-line bg-surface-3 px-2.5 py-1.5 text-xs text-fg shadow-xl ${contentClassName}`}
            >
              {content}
            </div>,
            document.body,
          )
        : null}
    </>
  );
}

/* ── Grouped Configuration Cells & Context Indicator ──────────────────── */

function computeCardClearOffset(
  cardEl: HTMLElement | null,
  triggerEl: HTMLElement | null,
): number {
  if (!cardEl || !triggerEl) return 8;
  const dist = Math.round(triggerEl.getBoundingClientRect().top - cardEl.getBoundingClientRect().top + 8);
  return Math.max(8, dist);
}

function ModelCell({
  session,
  sideOffset,
  open,
  onOpenChange,
  onPick,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  sideOffset: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (id: string) => void;
}) {
  const modelText = shortModelName(session?.modelName ?? session?.model ?? "");

  return (
    <HoverTip
      disabled={open}
      align="start"
      content={`Model · ${session?.modelName ?? modelText} (Alt+L)`}
    >
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            data-picker="model"
            type="button"
            aria-label={`Choose model: ${modelText}`}
            aria-expanded={open}
            className={`flex h-8 items-center gap-1.5 px-2 sm:px-2.5 text-[13px] font-medium transition ${
              open ? "bg-surface-2 text-fg" : "text-fg-muted hover:bg-surface-2/70 hover:text-fg"
            }`}
          >
            <Sparkles size={14} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
            <span className="max-w-[5.2rem] sm:max-w-[8.5rem] truncate">{modelText}</span>
            <ChevronDown size={13} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={sideOffset}
          className="w-72 max-w-[calc(100vw-2rem)] glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
            Model
          </DropdownMenuLabel>
          <DropdownMenuSeparator className="bg-line" />
          {MODELS.map((m) => {
            const active = m.id === (session?.model ?? "gemini-flash-lite-latest");
            return (
              <DropdownMenuItem
                key={m.id}
                onClick={() => onPick(m.id)}
                className={`flex items-center justify-between gap-2.5 rounded-lg px-2.5 py-2 cursor-pointer transition ${
                  active ? "bg-surface-2 text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                }`}
              >
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] font-medium text-fg truncate">{m.full}</div>
                  <div className="text-2xs text-fg-subtle truncate">{m.desc}</div>
                </div>
                {active && (
                  <span className="text-xs text-live font-bold shrink-0" aria-hidden="true">
                    ✓
                  </span>
                )}
              </DropdownMenuItem>
            );
          })}
        </DropdownMenuContent>
      </DropdownMenu>
    </HoverTip>
  );
}

function ModeCell({
  mode,
  sideOffset,
  open,
  onOpenChange,
  onPick,
}: {
  mode: ReturnType<typeof getModeDefinition>;
  sideOffset: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (id: string) => void;
}) {
  const ActiveIcon = MODE_ICON_MAP[mode.id] ?? MessageSquare;

  return (
    <HoverTip
      disabled={open}
      align="center"
      content={`Mode · ${mode.label} (Alt+M)`}
    >
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            data-picker="mode"
            type="button"
            aria-label={`Choose mode: ${mode.label}`}
            aria-expanded={open}
            className={`flex h-8 items-center gap-1.5 px-2 sm:px-2.5 text-[13px] font-medium transition ${
              open ? "bg-surface-2 text-fg" : "text-fg-muted hover:bg-surface-2/70 hover:text-fg"
            }`}
          >
            <ActiveIcon size={14} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
            <span className="max-w-[5rem] sm:max-w-[7.5rem] truncate">{mode.label}</span>
            <ChevronDown size={13} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={sideOffset}
          onKeyDown={(e) => {
            if (e.key >= "1" && e.key <= "7") {
              const idx = parseInt(e.key, 10) - 1;
              const target = MODES[idx];
              if (target) {
                e.preventDefault();
                onPick(target.id);
              }
            }
          }}
          className="w-72 max-w-[calc(100vw-2rem)] glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
            Mode (1–7)
          </DropdownMenuLabel>
          <DropdownMenuSeparator className="bg-line" />
          {MODES.map((m) => {
            const active = m.id === mode.id;
            const ItemIcon = MODE_ICON_MAP[m.id] ?? MessageSquare;
            return (
              <DropdownMenuItem
                key={m.id}
                onClick={() => onPick(m.id)}
                className={`flex items-center gap-2.5 rounded-lg px-2.5 py-2 cursor-pointer transition ${
                  active ? "bg-surface-2 text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                }`}
              >
                <ItemIcon size={14} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] font-medium text-fg truncate">{m.label}</div>
                  <div className="text-2xs text-fg-subtle truncate">{m.description}</div>
                </div>
                {active && (
                  <span className="text-xs text-live font-bold shrink-0" aria-hidden="true">
                    ✓
                  </span>
                )}
              </DropdownMenuItem>
            );
          })}
        </DropdownMenuContent>
      </DropdownMenu>
    </HoverTip>
  );
}

function RouterCell({
  routerMode,
  buildMode,
  sideOffset,
  open,
  onOpenChange,
  onPick,
}: {
  routerMode: RouterMode;
  buildMode: boolean;
  sideOffset: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (id: RouterMode) => void;
}) {
  const routes = buildMode ? ROUTER_ROUTES : ROUTER_ROUTES.filter((r) => r.id !== "codex");
  const active = routes.find((r) => r.id === routerMode) ?? routes[0];
  const Icon = active.icon;

  return (
    <HoverTip
      disabled={open}
      align="center"
      content={`Router · ${active.label} (Alt+R)`}
    >
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            data-picker="router"
            type="button"
            aria-label={`Cognitive Router path: ${active.label}`}
            aria-expanded={open}
            className={`flex h-8 items-center gap-1.5 px-2 sm:px-2.5 text-[13px] font-medium transition ${
              open || routerMode !== "auto"
                ? "bg-surface-2 text-fg"
                : "text-fg-muted hover:bg-surface-2/70 hover:text-fg"
            }`}
          >
            <Icon size={14} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
            <span className="max-w-[5rem] sm:max-w-[7.5rem] truncate">{active.label}</span>
            <ChevronDown size={13} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={sideOffset}
          className="w-72 max-w-[calc(100vw-2rem)] glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
            Router (Alt+R)
          </DropdownMenuLabel>
          <DropdownMenuSeparator className="bg-line" />
          {routes.map((r) => {
            const isSelected = r.id === routerMode;
            const IconComponent = r.icon;
            return (
              <DropdownMenuItem
                key={r.id}
                onClick={() => onPick(r.id)}
                className={`flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left cursor-pointer transition ${
                  isSelected ? "bg-surface-2 text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                }`}
              >
                <IconComponent size={14} className="shrink-0 text-fg-subtle" aria-hidden="true" />
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] font-medium text-fg truncate">{r.label}</div>
                  <div className="text-2xs text-fg-subtle truncate">{r.desc}</div>
                </div>
                {isSelected && (
                  <span className="text-xs text-live font-bold shrink-0" aria-hidden="true">
                    ✓
                  </span>
                )}
              </DropdownMenuItem>
            );
          })}
        </DropdownMenuContent>
      </DropdownMenu>
    </HoverTip>
  );
}

function ContextCell({
  session,
  welcome,
  cardRef,
  sideOffset,
  contextPercent,
  open,
  onOpenChange,
  onCompact,
  onClear,
  onOpenStats,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  welcome: ReturnType<typeof useNexus.getState>["welcome"];
  cardRef: React.RefObject<HTMLFormElement | null>;
  sideOffset: number;
  contextPercent: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCompact: () => void;
  onClear: () => void;
  onOpenStats: () => void;
}) {
  const totalTokens = session?.tokensUsed ?? 0;
  const maxTokens = session?.contextWindow || 1_000_000;
  const contextFile = session?.contextFile ?? welcome?.contextFile;
  const gitBranch = session?.gitBranch ?? welcome?.gitBranch;

  const gaugeColor =
    contextPercent >= 90 ? "bg-err" : contextPercent >= 75 ? "bg-attn" : "bg-live";
  const pctTextColor =
    contextPercent >= 90
      ? "text-err"
      : contextPercent >= 75
        ? "text-attn"
        : "text-fg-muted hover:text-fg";

  const contextDetailsTooltip = (
    <>
      <div className="flex items-center justify-between gap-2 pb-1.5 border-b border-line">
        <span className="text-xs font-semibold text-fg">Context Window</span>
        <span className="font-mono text-2xs text-fg-muted tabular-nums">{contextPercent}%</span>
      </div>
      <div className="pt-2 space-y-1 text-2xs">
        <div className="flex items-center justify-between text-fg-muted">
          <span>Used</span>
          <span className="font-mono text-fg tabular-nums">
            {totalTokens.toLocaleString()} / {maxTokens.toLocaleString()}
          </span>
        </div>
        <div className="flex items-center justify-between text-fg-muted">
          <span>Headroom</span>
          <span className="font-mono text-fg tabular-nums">
            {Math.max(0, maxTokens - totalTokens).toLocaleString()} tok
          </span>
        </div>
        {contextFile && (
          <div className="flex items-center justify-between text-fg-muted">
            <span>Memory</span>
            <span className="font-mono text-fg truncate max-w-[120px]">{contextFile}</span>
          </div>
        )}
        {gitBranch && (
          <div className="flex items-center justify-between text-fg-muted">
            <span>Branch</span>
            <span className="font-mono text-fg truncate max-w-[120px]">{gitBranch}</span>
          </div>
        )}
      </div>
      <div className="mt-2 pt-1.5 border-t border-line text-[10px] text-fg-subtle">
        Click for context actions (Alt+X)
      </div>
    </>
  );

  return (
    <HoverTip
      disabled={open}
      align="end"
      clearCardRef={cardRef}
      contentClassName="w-60 p-3 text-left"
      content={contextDetailsTooltip}
    >
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            data-picker="context"
            type="button"
            aria-label={`Context window usage: ${contextPercent}%, ${totalTokens.toLocaleString()} of ${maxTokens.toLocaleString()} tokens`}
            aria-expanded={open}
            className={`flex h-8 shrink-0 items-center justify-center rounded-lg px-2 text-[13px] font-medium tabular-nums transition ${
              open ? "bg-surface-2 text-fg" : `hover:bg-surface-2 ${pctTextColor}`
            }`}
          >
            <span>{contextPercent}%</span>
          </button>
        </DropdownMenuTrigger>

        {/* Actions menu on click / Alt+X */}
        <DropdownMenuContent
          side="top"
          align="end"
          sideOffset={sideOffset}
          className="w-64 max-w-[calc(100vw-2rem)] glass border border-line p-3 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <div className="flex items-center justify-between pb-2 border-b border-line">
            <div className="flex items-center gap-1.5">
              <Database size={13} className="text-fg-subtle" />
              <span className="text-xs font-semibold text-fg">Context Window</span>
            </div>
            <span className="rounded bg-surface-2 px-1.5 py-0.5 font-mono text-[10px] text-fg-subtle border border-line">
              {maxTokens >= 1_000_000 ? `${(maxTokens / 1_000_000).toFixed(0)}M max` : `${Math.round(maxTokens / 1000)}k max`}
            </span>
          </div>

          <div className="py-2.5">
            <div className="flex items-baseline justify-between text-xs mb-1.5">
              <span className="font-mono font-medium text-fg">{totalTokens.toLocaleString()} tokens</span>
              <span className="font-mono text-fg-subtle text-2xs">{contextPercent}% used</span>
            </div>
            <div className="h-1.5 w-full rounded-full bg-surface-3 overflow-hidden">
              <div
                className={`h-full ${gaugeColor} transition-all duration-300`}
                style={{ width: `${totalTokens === 0 ? 0 : Math.max(contextPercent, 2)}%` }}
              />
            </div>
            <div className="mt-1.5 flex items-center justify-between text-2xs text-fg-subtle">
              <span>Remaining headroom</span>
              <span className="font-mono tabular-nums">{Math.max(0, maxTokens - totalTokens).toLocaleString()} tok</span>
            </div>
          </div>

          <div className="my-1 rounded-lg border border-line bg-surface-2 p-2 space-y-1.5 text-2xs">
            {contextFile ? (
              <div className="flex items-center justify-between text-fg-muted">
                <span className="flex items-center gap-1.5 text-fg">
                  <span className="text-ok">✓</span>
                  <span className="font-medium">Project Memory</span>
                </span>
                <span className="font-mono text-fg-subtle truncate max-w-[130px]" title={contextFile}>
                  {contextFile}
                </span>
              </div>
            ) : (
              <div className="flex items-center justify-between text-fg-subtle">
                <span>Project Memory</span>
                <span className="font-mono text-fg-subtle">None</span>
              </div>
            )}
            {gitBranch && (
              <div className="flex items-center justify-between text-fg-subtle">
                <span>Git Branch</span>
                <span className="font-mono text-fg-muted truncate max-w-[130px]">{gitBranch}</span>
              </div>
            )}
          </div>

          <DropdownMenuSeparator className="my-1.5 bg-line" />

          <div className="space-y-0.5 pt-0.5">
            <button
              type="button"
              onClick={onCompact}
              disabled={session?.busy || totalTokens === 0}
              className="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg transition disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            >
              <div className="flex items-center gap-2">
                <span className="text-live font-mono text-xs">⇥</span>
                <div className="text-left">
                  <div className="font-medium text-fg">Compact Context</div>
                  <div className="text-[10px] text-fg-subtle">Condense history to free space</div>
                </div>
              </div>
            </button>

            <button
              type="button"
              onClick={onClear}
              disabled={session?.busy}
              className="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg transition disabled:opacity-40 cursor-pointer"
            >
              <div className="flex items-center gap-2">
                <span className="text-err font-mono text-xs">✕</span>
                <div className="text-left">
                  <div className="font-medium text-err">Clear Session</div>
                  <div className="text-[10px] text-fg-subtle">Start fresh with 0 tokens</div>
                </div>
              </div>
            </button>

            <button
              type="button"
              onClick={onOpenStats}
              className="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg transition cursor-pointer"
            >
              <div className="flex items-center gap-2">
                <BarChart2 size={13} className="text-fg-subtle" />
                <div className="text-left">
                  <div className="font-medium text-fg">Token Analytics</div>
                  <div className="text-[10px] text-fg-subtle">View detailed usage stats (⌘S)</div>
                </div>
              </div>
            </button>
          </div>
        </DropdownMenuContent>
      </DropdownMenu>
    </HoverTip>
  );
}

function Popover({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div
      role="menu"
      aria-label={title}
      className="glass absolute bottom-[calc(100%+10px)] left-4 z-40 w-72 overflow-hidden rounded-2xl shadow-2xl anim-rise border border-line"
    >
      <div className="border-b border-line bg-surface-2/60 px-3.5 py-2 text-[10.5px] font-semibold uppercase tracking-[0.1em] text-fg-subtle">
        {title}
      </div>
      <div className="p-1 space-y-0.5">{children}</div>
    </div>
  );
}

function Row({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={active}
      onClick={onClick}
      className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-left transition ${
        active ? "bg-live-soft text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
      }`}
    >
      {children}
      {active && <span className="text-live text-[13px] font-bold" aria-hidden="true">✓</span>}
    </button>
  );
}
