"use client";

// Composer — Apple Liquid glass slab, keyboard-first: ⌘/ commands, ⌥M/⌥L
// pickers, alt+1..7 mode hotkeys, Enter sends, Esc blurs, drag-to-attach.

import { useEffect, useRef, useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus, pushToast } from "@/lib/store";
import { suggest, type CommandHint } from "@/lib/commands";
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
} from "lucide-react";

type RouterMode = "auto" | "fast" | "deep" | "codex" | "chart";

const ROUTER_ROUTES = [
  { id: "auto", label: "Auto", icon: Compass, desc: "Adaptive: classifies complexity & domain automatically" },
  { id: "fast", label: "Fast", icon: Zap, desc: "Instant: concise, direct answer with zero fluff" },
  { id: "deep", label: "Deep think", icon: Layers, desc: "Reasoning: deep architectural breakdown & trade-offs" },
  { id: "codex", label: "Codex", icon: Layout, desc: "IDE: opens dual-pane workspace for full code & canvas" },
  { id: "chart", label: "Chart", icon: BarChart2, desc: "Visual: generates interactive charts & data tables" },
] as const;

const MODES = [
  { id: "code", label: "Coding", color: "var(--color-mode-code)" },
  { id: "architect", label: "Architect", color: "var(--color-mode-architect)" },
  { id: "debug", label: "Debug", color: "var(--color-mode-debug)" },
  { id: "general", label: "General", color: "var(--color-mode-general)" },
  { id: "creative", label: "Creative", color: "var(--color-mode-creative)" },
  { id: "medical", label: "Medical", color: "var(--color-mode-medical)" },
  { id: "tutor", label: "Tutor", color: "var(--color-mode-tutor)" },
];

const MODELS = [
  { id: "gemini-flash-lite-latest", label: "Flash Lite", full: "Gemini Flash Lite Latest" },
  { id: "gemini-flash-latest", label: "Flash Latest", full: "Gemini Flash Latest" },
];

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
  const [selection, setSelection] = useState({ query: "", index: 0 });
  const [dismissedSlash, setDismissedSlash] = useState(false);
  const [symbolResults, setSymbolResults] = useState<SymbolItem[]>([]);
  const [symbolIndex, setSymbolIndex] = useState(0);
  const [dismissedSymbolQuery, setDismissedSymbolQuery] = useState<string | null>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const suggestionsRef = useRef<HTMLDivElement>(null);
  const symbolListRef = useRef<HTMLDivElement>(null);
  const prevValueRef = useRef(value);

  const busy = s?.busy ?? false;

  // reset dismissed states on input change
  useEffect(() => {
    if (prevValueRef.current !== value) {
      prevValueRef.current = value;
      setDismissedSlash(false);
    }
  }, [value]);

  // autogrow
  useEffect(() => {
    const ta = taRef.current;
    if (!ta) return;
    ta.style.height = "0px";
    ta.style.height = `${Math.min(ta.scrollHeight, 220)}px`;
  }, [value]);

  // insert text event from templates or file explorer
  useEffect(() => {
    const handler = (e: Event) => {
      const customEvent = e as CustomEvent<string>;
      if (customEvent.detail) {
        setValue((prev) => (prev ? `${prev}\n\n${customEvent.detail}` : customEvent.detail));
        setTimeout(() => taRef.current?.focus(), 50);
      }
    };
    window.addEventListener("nexus-insert-text", handler);
    return () => window.removeEventListener("nexus-insert-text", handler);
  }, []);

  // slash suggestions
  const commandQuery = value.startsWith("/") && !value.includes(" ")
    ? value.slice(1)
    : null;
  const hints: CommandHint[] = commandQuery === null ? [] : suggest(commandQuery);
  const sel = selection.query === value ? selection.index : 0;
  const safeSel = sel < hints.length ? sel : 0;
  const slashOpen = hints.length > 0 && !dismissedSlash;

  useEffect(() => {
    if (!slashOpen) return;
    suggestionsRef.current
      ?.querySelector<HTMLElement>(`[data-command-index="${safeSel}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [slashOpen, safeSel, value]);

  // # symbol quick-inject suggestions
  const symbolMatch = value.match(/(?:^|\s)#([a-zA-Z0-9_]*)$/);
  const symbolQuery = symbolMatch !== null && !value.startsWith("/") ? symbolMatch[1] : null;
  const isSymbolOpen = symbolQuery !== null && dismissedSymbolQuery !== value;

  useEffect(() => {
    if (symbolQuery === null) return;
    let active = true;
    const timer = setTimeout(() => {
      api.symbols(symbolQuery)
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
    setDismissedSlash(false);
    void api
      .message(content)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const openComposerSurface = (content: string): boolean => {
    if (/^\/sessions?\s*$/i.test(content)) {
      useNexus.getState().setVault(true);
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
    if (/^\/model\s*$/i.test(content)) { setModelOpen(true); return true; }
    if (/^\/mode\s*$/i.test(content)) { setModeOpen(true); return true; }
    if (/^\/clear\s*$/i.test(content)) { setClearOpen(true); return true; }
    if (/^\/compact\s*$/i.test(content)) { setCompactOpen(true); return true; }
    if (/^\/(?:router|route)\s*$/i.test(content)) { setRouterOpen(true); return true; }
    if (/^\/context\s*$/i.test(content)) { setContextOpen(true); return true; }
    return false;
  };

  const send = () => {
    const content = value.trim();
    if (!content || busy) return;
    if (openComposerSurface(content)) {
      setValue("");
      setDismissedSlash(false);
      return;
    }
    const currentRoute = useNexus.getState().routerMode;
    const shouldOpenCodex = currentRoute === "codex" || isHtmlPrompt(content) || isCodingPrompt(content);
    if (shouldOpenCodex) {
      useNexus.getState().setPendingCodexAutoOpen(true);
    }

    let finalMessage = content;
    if (!content.startsWith("/")) {
      if (currentRoute === "fast") {
        finalMessage = `[Router: Fast Response]\n${content}`;
      } else if (currentRoute === "deep") {
        finalMessage = `[Router: Deep Reasoning]\n${content}`;
      } else if (currentRoute === "codex") {
        finalMessage = `[Router: Codex Canvas]\n${content}`;
      } else if (currentRoute === "chart") {
        finalMessage = `[Router: Interactive Chart]\n${content}`;
      }
    }

    submitCommand(finalMessage);
  };

  const selectCommand = (id: string) => {
    if (busy) return;
    const content = value.trim();
    if (content.includes(" ")) {
      send();
      return;
    }
    const filled = `/${id} `;
    setValue(filled);
    setDismissedSlash(false);
    setTimeout(() => taRef.current?.focus(), 10);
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
    closePickers();
    submitCommand(`/${kind} ${content}`);
  };

  useEffect(() => {
    if (!modelOpen && !modeOpen && !routerOpen && !reviewOpen && !clearOpen && !compactOpen && !objectiveKind) return;
    const frame = requestAnimationFrame(() => {
      pickerRef.current?.querySelector<HTMLElement>("button, input, textarea")?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [modelOpen, modeOpen, routerOpen, reviewOpen, clearOpen, compactOpen, objectiveKind]);

  const onPickerKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      if (busy) return;
      e.preventDefault();
      e.stopPropagation();
      closePickers();
      return;
    }

    if (modeOpen && e.key >= "1" && e.key <= "7") {
      const idx = parseInt(e.key, 10) - 1;
      if (idx >= 0 && idx < MODES.length) {
        e.preventDefault();
        const targetMode = MODES[idx];
        void api
          .setMode(targetMode.id)
          .then(() => useNexus.getState().patchSession({ mode: targetMode.id, modeName: targetMode.label }))
          .catch((err) => pushToast(err instanceof Error ? err.message : String(err)));
        closePickers();
        return;
      }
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

  const toggleModel = () => {
    const current = s?.model ?? "gemini-flash-lite-latest";
    const nextId = current.includes("lite") ? "gemini-flash-latest" : "gemini-flash-lite-latest";
    const nextLabel = nextId.includes("lite") ? "Gemini Flash Lite Latest" : "Gemini Flash Latest";
    void api
      .setModel(nextId)
      .then(() => useNexus.getState().patchSession({ model: nextId, modelName: nextLabel }))
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if ((e.altKey && e.key.toLowerCase() === "m") || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "m")) {
      e.preventDefault();
      setModeOpen((v) => !v);
      setModelOpen(false);
      setRouterOpen(false);
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      setRouterOpen((v) => !v);
      setModelOpen(false);
      setModeOpen(false);
      setContextOpen(false);
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "x") {
      e.preventDefault();
      setContextOpen((v) => !v);
      setModelOpen(false);
      setModeOpen(false);
      setRouterOpen(false);
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      setModelOpen((v) => !v);
      setModeOpen(false);
      setRouterOpen(false);
      setContextOpen(false);
      return;
    }

    if (slashOpen && hints.length) {
      if (e.key === "ArrowDown") { e.preventDefault(); setSelection({ query: value, index: (safeSel + 1) % hints.length }); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setSelection({ query: value, index: (safeSel + hints.length - 1) % hints.length }); return; }
      if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) { e.preventDefault(); selectCommand(hints[safeSel].id); return; }
      if (e.key === "Escape") {
        if (busy) return;
        e.preventDefault();
        e.stopPropagation();
        setDismissedSlash(true);
        return;
      }
    }

    if (isSymbolOpen && symbolResults.length > 0) {
      if (e.key === "ArrowDown") { e.preventDefault(); setSymbolIndex((prev) => (prev + 1) % symbolResults.length); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setSymbolIndex((prev) => (prev + symbolResults.length - 1) % symbolResults.length); return; }
      if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) { e.preventDefault(); selectSymbol(symbolResults[symbolIndex]); return; }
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
      send();
    }
  };

  const mode = MODES.find((m) => m.id === s?.mode) ?? MODES[0];

  return (
    <div className="absolute bottom-[calc(4rem+env(safe-area-inset-bottom,0px))] md:bottom-5 left-0 right-0 z-30 mx-auto w-full max-w-[48rem] px-3 sm:px-4 pointer-events-none">
      {/* Symbol Quick-Inject Suggestions */}
      {isSymbolOpen && symbolResults.length > 0 && (
        <div className="glass absolute bottom-[calc(100%+8px)] left-4 right-4 sm:left-4 sm:right-auto sm:w-[28rem] z-40 overflow-hidden rounded-[20px] shadow-2xl anim-rise border border-line">
          <div className="flex items-center justify-between border-b border-line px-3.5 py-2 text-[11px] font-semibold text-frost-dim">
            <span className="flex items-center gap-1.5 text-teal-bright">
              <span className="font-mono text-sm">#</span>
              <span>Workspace Symbols</span>
            </span>
            <span className="text-[10px] text-frost-faint">{symbolResults.length} found</span>
          </div>
          <div
            ref={symbolListRef}
            role="listbox"
            aria-label="Workspace symbols"
            className="max-h-[18rem] overflow-y-auto p-1.5 no-scrollbar"
          >
            {symbolResults.map((item, i) => (
              <button
                key={`${item.file}:${item.line}:${item.name}`}
                type="button"
                role="option"
                aria-selected={i === symbolIndex}
                data-symbol-index={i}
                onClick={() => selectSymbol(item)}
                className={`flex w-full items-center justify-between gap-3 rounded-[12px] px-3 py-2 text-left text-[12.5px] transition ${
                  i === symbolIndex
                    ? "bg-teal-bright/15 text-frost font-medium"
                    : "text-frost-dim hover:bg-panel-soft hover:text-frost"
                }`}
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="rounded bg-teal-bright/20 px-1.5 py-0.5 font-mono text-[10px] text-teal-bright uppercase">
                      {item.kind}
                    </span>
                    <span className="font-mono font-medium text-frost truncate">{item.name}</span>
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[11px] text-frost-faint">
                    {item.file}:{item.line}
                  </div>
                </div>
                {item.signature && (
                  <span className="hidden sm:inline-block max-w-[160px] truncate font-mono text-[10.5px] text-frost-faint/70">
                    {item.signature}
                  </span>
                )}
              </button>
            ))}
          </div>
          <div className="flex items-center justify-between border-t border-line px-3.5 py-1.5 text-[10.5px] text-frost-faint">
            <span>↑↓ navigate</span>
            <span>↵ or ⇥ inject</span>
            <span>⎋ dismiss</span>
          </div>
        </div>
      )}

      {/* Slash Command Suggestions */}
      {slashOpen && hints.length > 0 && (
        <div className="glass absolute bottom-[calc(100%+8px)] left-4 right-4 sm:left-4 sm:right-auto sm:w-[28rem] z-40 overflow-hidden rounded-[20px] shadow-2xl anim-rise border border-line">
          <div className="flex items-center justify-between border-b border-line px-3.5 py-2 text-[11px] font-semibold text-frost-dim">
            <span className="flex items-center gap-1.5 text-teal-bright">
              <span className="font-mono text-sm">/</span>
              <span>Commands</span>
            </span>
            <span className="text-[10px] text-frost-faint">{hints.length} available</span>
          </div>
          <div
            ref={suggestionsRef}
            id="slash-command-options"
            role="listbox"
            aria-label="Slash commands"
            className="max-h-[18rem] overflow-y-auto p-1.5 no-scrollbar"
          >
            {hints.map((hi, i) => (
              <button
                key={hi.id}
                type="button"
                role="option"
                aria-selected={i === safeSel}
                data-command-index={i}
                onClick={() => selectCommand(hi.id)}
                className={`flex w-full items-center gap-3 rounded-[12px] px-3 py-2 text-left text-[13px] transition ${
                  i === safeSel
                    ? "bg-teal-bright/15 text-frost font-medium"
                    : "text-frost-dim hover:bg-panel-soft hover:text-frost"
                }`}
              >
                <span className="w-5 text-center leading-none text-teal-bright text-[13px]">{hi.icon}</span>
                <span className="font-mono text-frost/95 text-[12px]">{hi.syntax.replace(/ \(.*/, "")}</span>
                <span className="min-w-0 flex-1 truncate text-[11px] text-frost-faint">{hi.description}</span>
              </button>
            ))}
          </div>
          {hints.length > 1 && (
            <div className="flex items-center justify-between border-t border-line px-3.5 py-1.5 text-[10.5px] text-frost-faint">
              <span>↑↓ navigate</span>
              <span>↵ or ⇥ insert</span>
              <span>⎋ dismiss</span>
            </div>
          )}
        </div>
      )}

      {/* Composer Dock: 22px radius, glass, floating 16px above status line (Section 10 & 11) */}
      <div
        onDragOver={(e) => { e.preventDefault(); e.stopPropagation(); setIsDragging(true); }}
        onDragLeave={(e) => { e.preventDefault(); e.stopPropagation(); setIsDragging(false); }}
        onDrop={(e) => {
          e.preventDefault();
          e.stopPropagation();
          setIsDragging(false);
          if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
            const names = Array.from(e.dataTransfer.files).map((f) => `@${f.name}`).join(" ");
            setValue((prev) => (prev ? `${prev} ${names} ` : `${names} `));
            taRef.current?.focus();
          }
        }}
        className={`pointer-events-auto glass relative overflow-hidden rounded-[22px] border transition-all duration-150 ${
          isDragging
            ? "border-live bg-live-soft ring-2 ring-live/25"
            : busy
              ? "border-line ring-1 ring-live/20"
              : "border-line shadow-float focus-within:border-field-edge focus-within:ring-2 focus-within:ring-live/15"
        }`}
      >
        {/* Hidden file input for paperclip */}
        <input
          ref={fileInputRef}
          type="file"
          multiple
          className="hidden"
          onChange={(e) => {
            if (e.target.files && e.target.files.length > 0) {
              const names = Array.from(e.target.files).map((f) => `@${f.name}`).join(" ");
              setValue((prev) => (prev ? `${prev} ${names} ` : `${names} `));
              taRef.current?.focus();
            }
          }}
        />

        {/* Main Textarea Area */}
        <div className="flex items-start justify-between gap-2 px-4 pb-1 pt-3 sm:px-5 sm:pt-4">
          <textarea
            ref={taRef}
            value={value}
            rows={1}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={onKeyDown}
            role="combobox"
            aria-label="Message Nexus"
            aria-autocomplete="list"
            aria-controls="slash-command-options"
            aria-expanded={slashOpen}
            aria-haspopup="listbox"
            placeholder={busy ? "Nexus is working… (Esc to stop)" : "Ask Nexus to plan, build or review"}
            className="block max-h-[220px] min-h-[44px] w-full resize-none bg-transparent px-1 text-sm leading-relaxed outline-none placeholder:text-fg-subtle focus-visible:outline-none"
          />

          {/* Quick Action Chips: [ / ] [ # ] [ 📎 ] */}
          <div className="flex shrink-0 items-center gap-1.5 pt-1 text-fg-subtle select-none">
            <button
              type="button"
              onClick={() => {
                setValue((prev) => (prev ? (prev.endsWith(" ") ? `${prev}/` : `${prev} /`) : "/"));
                setTimeout(() => taRef.current?.focus(), 50);
              }}
              title="Slash commands (/)"
              aria-label="Insert slash command (/)"
              className="flex h-6 min-w-6 sm:h-5 sm:min-w-5 pointer-coarse:h-8 pointer-coarse:min-w-8 items-center justify-center rounded border border-line bg-surface-2/40 px-1.5 font-mono text-xs sm:text-2xs text-fg-subtle hover:border-line-strong hover:text-fg transition"
            >
              /
            </button>
            <button
              type="button"
              onClick={() => {
                setValue((prev) => (prev ? (prev.endsWith(" ") ? `${prev}#` : `${prev} #`) : "#"));
                setTimeout(() => taRef.current?.focus(), 50);
              }}
              title="Symbol reference (#)"
              aria-label="Insert symbol reference (#)"
              className="flex h-6 min-w-6 sm:h-5 sm:min-w-5 pointer-coarse:h-8 pointer-coarse:min-w-8 items-center justify-center rounded border border-line bg-surface-2/40 px-1.5 font-mono text-xs sm:text-2xs text-fg-subtle hover:border-line-strong hover:text-fg transition"
            >
              #
            </button>
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              title="Attach files"
              aria-label="Attach files"
              className="flex h-6 w-6 sm:h-5 sm:w-5 pointer-coarse:h-8 pointer-coarse:w-8 items-center justify-center rounded border border-line bg-surface-2/40 text-fg-subtle hover:border-line-strong hover:text-fg transition"
            >
              <Paperclip size={12} strokeWidth={1.5} />
            </button>
          </div>
        </div>

        {/* Bottom chip row */}
        <div className="flex items-center justify-between gap-2 border-t border-line/60 px-3 py-1.5 sm:px-4">
          <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto no-scrollbar py-0.5 sm:gap-2">
            <ModelChip
              session={s}
              open={modelOpen}
              onOpenChange={setModelOpen}
              onPick={(id) => {
                void api
                  .setModel(id)
                  .then(() => useNexus.getState().patchSession({ model: id, modelName: MODELS.find((m) => m.id === id)?.full ?? id }))
                  .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                closePickers();
              }}
            />
            <ModeChip
              session={s}
              mode={mode}
              open={modeOpen}
              onOpenChange={setModeOpen}
              onPick={(id) => {
                void api
                  .setMode(id)
                  .then(() => useNexus.getState().patchSession({ mode: id, modeName: MODES.find((m) => m.id === id)?.label ?? id }))
                  .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                closePickers();
              }}
            />
            <RouterChip
              routerMode={routerMode}
              open={routerOpen}
              onOpenChange={setRouterOpen}
              onPick={(id: RouterMode) => {
                setRouterMode(id);
                pushToast(`Router: ${ROUTER_ROUTES.find((r) => r.id === id)?.label} activated`);
                closePickers();
              }}
            />
            <ContextChip
              session={s}
              welcome={welcome}
              open={contextOpen}
              onOpenChange={setContextOpen}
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
                useNexus.getState().setStatsModalOpen(true);
              }}
            />
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {busy ? (
              <button
                type="button"
                aria-label="Stop current response"
                title="Stop response (Escape)"
                onClick={() =>
                  void api
                    .cancel()
                    .catch(() => undefined)
                    .finally(() => resyncState().catch(() => undefined))
                }
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-err-soft text-err border border-err/30 hover:bg-err/20 active:scale-95 transition"
              >
                <Square size={12} fill="currentColor" />
              </button>
            ) : (
              <button
                type="button"
                onClick={send}
                disabled={!value.trim()}
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-surface-2 text-fg border border-line hover:bg-surface-3 active:scale-95 transition disabled:opacity-30 disabled:cursor-not-allowed shadow-sm"
                aria-label="Send message"
                title="Send message (Enter)"
              >
                <ArrowUp size={15} strokeWidth={2} />
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Backdrop to dismiss interactive surfaces on click outside */}
      {(reviewOpen || clearOpen || compactOpen || objectiveKind) && (
        <div
          className="fixed inset-0 z-30"
          onClick={closePickers}
          aria-hidden="true"
        />
      )}

      {/* Popovers for Review, Clear, Compact, Plan/Goal */}
      {(reviewOpen || clearOpen || compactOpen || objectiveKind) && (
        <div ref={pickerRef} className="contents" onKeyDown={onPickerKeyDown}>

          {reviewOpen && (
            <Popover title="Code Review Scope">
              <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review staged"); }}>
                <span className="text-[12.5px] font-medium">Staged changes</span>
                <span className="text-[10px] text-frost-faint">staged</span>
              </Row>
              <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review last 3"); }}>
                <span className="text-[12.5px] font-medium">Last 3 commits</span>
                <span className="text-[10px] text-frost-faint">last 3</span>
              </Row>
              <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review last 5"); }}>
                <span className="text-[12.5px] font-medium">Last 5 commits</span>
                <span className="text-[10px] text-frost-faint">last 5</span>
              </Row>
              <div className="border-t border-line p-2">
                <input
                  value={reviewTarget}
                  onChange={(e) => setReviewTarget(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && reviewTarget.trim()) {
                      e.preventDefault();
                      setReviewOpen(false);
                      submitCommand(`/review ${reviewTarget.trim()}`);
                    }
                  }}
                  placeholder="commit ref, branch name, or file…"
                  className="w-full rounded-[10px] border border-line bg-surface-inset px-2.5 py-1.5 text-[11.5px] outline-none placeholder:text-frost-faint focus:border-teal-bright/50"
                />
              </div>
            </Popover>
          )}

          {objectiveKind && (
            <Popover title={objectiveKind === "plan" ? "Plan Implementation" : "Autonomous Goal"}>
              <div className="p-3">
                <p className="mb-2 text-[11px] leading-relaxed text-frost-faint">
                  {objectiveKind === "plan"
                    ? "Analyze the repository and formulate an implementation plan."
                    : "Nexus will use workspace tools autonomously. Press Escape any time to stop."}
                </p>
                <textarea
                  autoFocus
                  value={objective}
                  onChange={(e) => setObjective(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                      e.preventDefault();
                      submitObjective();
                    }
                  }}
                  placeholder={objectiveKind === "plan" ? "What should Nexus plan?" : "What goal should Nexus accomplish?"}
                  className="min-h-20 w-full resize-y rounded-[12px] border border-line bg-surface-inset px-3 py-2 text-[12.5px] leading-relaxed outline-none placeholder:text-frost-faint focus:border-teal-bright/50"
                />
                <div className="mt-2.5 flex items-center justify-between gap-2">
                  <span className="text-[10px] text-frost-faint">⌘/Ctrl + ↵ to begin</span>
                  <button
                    type="button"
                    disabled={!objective.trim() || busy}
                    onClick={submitObjective}
                    className="spring-press rounded-full bg-teal-bright px-3.5 py-1.5 text-[11.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95 disabled:opacity-40"
                  >
                    {objectiveKind === "plan" ? "Generate Plan" : "Start Goal"}
                  </button>
                </div>
              </div>
            </Popover>
          )}

          {clearOpen && (
            <Popover title="Clear Conversation">
              <p className="px-3.5 py-2 text-[11.5px] leading-relaxed text-frost-faint">
                Start a clean session and clear the transcript view.
              </p>
              <Row active={false} onClick={() => { closePickers(); submitCommand("/clear"); }}>
                <span className="text-[12.5px] font-medium text-ember">Clear Chat</span>
              </Row>
              <Row active={false} onClick={closePickers}>
                <span className="text-[12.5px] font-medium">Keep Current</span>
              </Row>
            </Popover>
          )}

          {compactOpen && (
            <Popover title="Compact Context">
              <p className="px-3.5 py-2 text-[11.5px] leading-relaxed text-frost-faint">
                Condense older messages into a summary to reclaim token space.
              </p>
              <Row active={false} onClick={() => { closePickers(); submitCommand("/compact"); }}>
                <span className="text-[12.5px] font-medium text-teal-bright">Compact Now</span>
              </Row>
              <Row active={false} onClick={closePickers}>
                <span className="text-[12.5px] font-medium">Cancel</span>
              </Row>
            </Popover>
          )}
        </div>
      )}
    </div>
  );
}

/* ── Chip components (rendered after main island) ─────────────────────── */

function shortModel(name: string): string {
  if (!name) return "Model";
  if (/lite/i.test(name)) return "Flash Lite";
  if (/flash/i.test(name)) return "Flash";
  return name.replace(/^Gemini\s*/i, "").trim() || name;
}

function ModelChip({
  session,
  open,
  onOpenChange,
  onPick,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (id: string) => void;
}) {
  const modelText = shortModel(session?.modelName ?? session?.model ?? "");
  return (
    <div className="relative shrink-0">
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={`Choose model, current: ${session?.modelName ?? "Model"}`}
            aria-expanded={open}
            title="Choose model (Alt+L)"
            className={`flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border px-2 pointer-coarse:px-2.5 text-xs font-medium transition ${
              open
                ? "border-line-strong bg-surface-2 text-fg"
                : "border-line bg-surface-1 text-fg-muted hover:bg-surface-2 hover:text-fg"
            }`}
          >
            <Sparkles size={12} strokeWidth={1.5} className="text-fg-subtle" />
            <span className="max-w-[4.8rem] sm:max-w-[9rem] truncate">{modelText}</span>
            <ChevronDown size={11} className="text-fg-subtle" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={8}
          className="w-64 max-w-[calc(100vw-2rem)] glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
            Model Architecture
          </DropdownMenuLabel>
          <DropdownMenuSeparator className="bg-line" />
          {MODELS.map((m) => {
            const active = m.id === (session?.model ?? "gemini-flash-lite-latest");
            return (
              <DropdownMenuItem
                key={m.id}
                onClick={() => onPick(m.id)}
                className={`flex items-center justify-between rounded-md px-2.5 py-1.5 text-xs cursor-pointer transition ${
                  active ? "bg-surface-2 text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                }`}
              >
                <span>{m.full}</span>
                {active && <span className="text-xs text-live font-bold">✓</span>}
              </DropdownMenuItem>
            );
          })}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

function ModeChip({
  session,
  mode,
  open,
  onOpenChange,
  onPick,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  mode: (typeof MODES)[number];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (id: string) => void;
}) {
  return (
    <div className="relative shrink-0">
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={`Choose mode, current mode ${mode.label}`}
            aria-expanded={open}
            title="Choose mode (Alt+M)"
            className={`flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border px-2 pointer-coarse:px-2.5 text-xs font-medium transition ${
              open
                ? "border-line-strong bg-surface-2 text-fg"
                : "border-line bg-surface-1 text-fg-muted hover:bg-surface-2 hover:text-fg"
            }`}
          >
            <span className="max-w-[4.8rem] sm:max-w-[8rem] truncate">{mode.label}</span>
            <ChevronDown size={11} className="text-fg-subtle" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={8}
          className="w-56 max-w-[calc(100vw-2rem)] glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
            Agent Mode (1-7)
          </DropdownMenuLabel>
          <DropdownMenuSeparator className="bg-line" />
          {MODES.map((m, idx) => {
            const active = m.id === (session?.mode ?? "code");
            return (
              <DropdownMenuItem
                key={m.id}
                onClick={() => onPick(m.id)}
                className={`flex items-center justify-between gap-2.5 rounded-md px-2.5 py-1.5 text-xs cursor-pointer transition ${
                  active ? "bg-surface-2 text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                }`}
              >
                <span className="flex items-center gap-2">
                  <span className="h-2 w-2 rounded-full" style={{ background: m.color }} />
                  <span>{m.label}</span>
                </span>
                <kbd className="rounded bg-surface-2 px-1.5 py-0.5 font-mono text-2xs text-fg-subtle border border-line">
                  {idx + 1}
                </kbd>
              </DropdownMenuItem>
            );
          })}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

function RouterChip({
  routerMode,
  open,
  onOpenChange,
  onPick,
}: {
  routerMode: RouterMode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (id: RouterMode) => void;
}) {
  const active = ROUTER_ROUTES.find((r) => r.id === routerMode) ?? ROUTER_ROUTES[0];
  const Icon = active.icon;
  return (
    <div className="relative shrink-0">
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={`Cognitive Router path: ${active.label}`}
            aria-expanded={open}
            title="Choose cognitive router path (Alt+R)"
            className={`flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border px-2 pointer-coarse:px-2.5 text-xs font-medium transition ${
              open || routerMode !== "auto"
                ? "border-line-strong bg-surface-2 text-fg"
                : "border-line bg-surface-1 text-fg-muted hover:bg-surface-2 hover:text-fg"
            }`}
          >
            <Icon size={12} strokeWidth={1.5} className="text-fg-subtle" />
            <span className="hidden sm:inline text-fg-muted">{active.label}</span>
            <ChevronDown size={11} className="text-fg-subtle" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={8}
          className="w-64 max-w-[calc(100vw-2rem)] glass border border-line p-1 shadow-2xl rounded-xl z-50 anim-rise"
        >
          <DropdownMenuLabel className="px-2.5 py-1.5 text-2xs font-semibold uppercase tracking-wider text-fg-subtle">
            Cognitive Router Strategy (Alt+R)
          </DropdownMenuLabel>
          <DropdownMenuSeparator className="bg-line" />
          {ROUTER_ROUTES.map((r) => {
            const isSelected = r.id === routerMode;
            const IconComponent = r.icon;
            return (
              <DropdownMenuItem
                key={r.id}
                onClick={() => onPick(r.id)}
                className={`flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-left cursor-pointer transition ${
                  isSelected ? "bg-surface-2 text-fg font-medium" : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                }`}
              >
                <IconComponent size={14} className="shrink-0 text-fg-subtle" />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs font-medium">{r.label}</span>
                    {r.id === "auto" && (
                      <span className="rounded bg-surface-3 px-1 py-0.2 font-mono text-[9px] text-fg-subtle">
                        Adaptive
                      </span>
                    )}
                  </div>
                  <span className="block text-2xs text-fg-subtle truncate">{r.desc}</span>
                </div>
                {isSelected && <span className="text-xs text-live font-bold">✓</span>}
              </DropdownMenuItem>
            );
          })}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

function ContextChip({
  session,
  welcome,
  open,
  onOpenChange,
  onCompact,
  onClear,
  onOpenStats,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  welcome: ReturnType<typeof useNexus.getState>["welcome"];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCompact: () => void;
  onClear: () => void;
  onOpenStats: () => void;
}) {
  const totalTokens = session?.tokensUsed ?? 0;
  const maxTokens = session?.contextWindow || 1_000_000;
  const contextRatio = Math.min(totalTokens / maxTokens, 1);
  const contextPercent = Math.round(contextRatio * 100);
  const contextFile = session?.contextFile ?? welcome?.contextFile;
  const gitBranch = session?.gitBranch ?? welcome?.gitBranch;

  const gaugeColor =
    contextRatio >= 0.9 ? "bg-err" : contextRatio >= 0.7 ? "bg-attn" : "bg-fg-muted";

  return (
    <div className="relative shrink-0">
      <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={`Context window usage: ${contextPercent}%, ${totalTokens.toLocaleString()} of ${maxTokens.toLocaleString()} tokens`}
            aria-expanded={open}
            title={`Context used: ${contextPercent}% (${totalTokens.toLocaleString()} / ${maxTokens.toLocaleString()} tokens). Click for details.`}
            className={`flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border px-1.5 sm:px-2 pointer-coarse:px-2.5 text-xs font-medium transition cursor-pointer ${
              open
                ? "border-line-strong bg-surface-2 text-fg"
                : "border-line bg-surface-1 text-fg-muted hover:bg-surface-2 hover:text-fg"
            }`}
          >
            <div className="flex items-center gap-1 text-xs text-fg-subtle">
              <span>Context</span>
              <span className="tabular-nums font-mono text-fg-muted">{contextPercent}%</span>
            </div>
            <div className="h-0.5 w-6 sm:w-8 rounded-full bg-surface-3 overflow-hidden shrink-0">
              <div
                className={`h-full ${gaugeColor} transition-all duration-300`}
                style={{ width: `${Math.max(contextPercent, 2)}%` }}
              />
            </div>
            {contextFile && (
              <span
                className="h-1.5 w-1.5 rounded-full bg-teal-bright shrink-0"
                title={`Active project context: ${contextFile}`}
              />
            )}
            <ChevronDown size={10} className="text-fg-subtle shrink-0" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={8}
          className="w-64 max-w-[calc(100vw-2rem)] glass border border-line p-3 shadow-2xl rounded-xl z-50 anim-rise"
        >
          {/* Header */}
          <div className="flex items-center justify-between pb-2 border-b border-line">
            <div className="flex items-center gap-1.5">
              <Database size={13} className="text-fg-subtle" />
              <span className="text-xs font-semibold text-fg">Context Window</span>
            </div>
            <span className="rounded bg-surface-2 px-1.5 py-0.5 font-mono text-[10px] text-fg-subtle border border-line">
              {maxTokens >= 1_000_000 ? `${(maxTokens / 1_000_000).toFixed(0)}M max` : `${Math.round(maxTokens / 1000)}k max`}
            </span>
          </div>

          {/* Progress Bar & Token Stats */}
          <div className="py-2.5">
            <div className="flex items-baseline justify-between text-xs mb-1.5">
              <span className="font-mono font-medium text-fg">{totalTokens.toLocaleString()} tokens</span>
              <span className="font-mono text-fg-subtle text-2xs">{contextPercent}% used</span>
            </div>
            <div className="h-1.5 w-full rounded-full bg-surface-3 overflow-hidden">
              <div
                className={`h-full ${gaugeColor} transition-all duration-300`}
                style={{ width: `${Math.max(contextPercent, 2)}%` }}
              />
            </div>
            <div className="mt-1.5 flex items-center justify-between text-[11px] text-fg-subtle">
              <span>Remaining headroom</span>
              <span className="font-mono tabular-nums">{Math.max(0, maxTokens - totalTokens).toLocaleString()} tok</span>
            </div>
          </div>

          {/* Active Context Memory (NEXUS.md / AGENTS.md / Git Branch) */}
          <div className="my-1 rounded-lg border border-line bg-surface-inset p-2 space-y-1.5 text-2xs">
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
                <span className="font-mono text-fg-faint">None (run /init)</span>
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

          {/* Actions */}
          <div className="space-y-0.5 pt-0.5">
            <button
              type="button"
              onClick={onCompact}
              disabled={session?.busy || totalTokens === 0}
              className="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-xs text-fg-muted hover:bg-surface-2 hover:text-fg transition disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            >
              <div className="flex items-center gap-2">
                <span className="text-teal-bright font-mono text-xs">⇥</span>
                <div className="text-left">
                  <div className="font-medium text-fg">Compact Context</div>
                  <div className="text-[10px] text-fg-subtle">Condense history to free space (/compact)</div>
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
                <span className="text-ember font-mono text-xs">✕</span>
                <div className="text-left">
                  <div className="font-medium text-ember">Clear Session</div>
                  <div className="text-[10px] text-fg-subtle">Start fresh with 0 tokens (/clear)</div>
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
    </div>
  );
}

function Popover({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div
      role="menu"
      aria-label={title}
      className="glass absolute bottom-[calc(100%+10px)] left-4 z-40 w-72 overflow-hidden rounded-[20px] shadow-2xl anim-rise border border-line"
    >
      <div className="border-b border-line bg-panel-soft/60 px-3.5 py-2 text-[10.5px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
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
      className={`flex w-full items-center justify-between rounded-[10px] px-3 py-2 text-left transition ${
        active ? "bg-teal-bright/12 text-frost font-medium" : "text-frost-dim hover:bg-panel-soft hover:text-frost"
      }`}
    >
      {children}
      {active && <span className="text-teal-bright text-[13px] font-bold" aria-hidden="true">✓</span>}
    </button>
  );
}

function SendGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 13V3M3.5 7.5 8 3l4.5 4.5" />
    </svg>
  );
}
