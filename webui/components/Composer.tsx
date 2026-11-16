"use client";

// Composer — Apple Liquid Dynamic Capsule: autogrow textarea, Enter sends,
// Stop while streaming, slash autocomplete, mode/model quick segmented pickers.

import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus, pushToast } from "@/lib/store";
import { suggest, type CommandHint } from "@/lib/commands";
import { isHtmlPrompt, isCodingPrompt } from "@/lib/codex";
import type { SymbolItem } from "@/types/wire";

const ROUTER_ROUTES = [
  { id: "auto", label: "Auto", icon: "🧭", desc: "Adaptive: classifies complexity & domain automatically" },
  { id: "fast", label: "Fast", icon: "⚡", desc: "Instant: concise, direct answer with zero fluff" },
  { id: "deep", label: "Deep Think", icon: "🧠", desc: "Reasoning: deep architectural breakdown & trade-offs" },
  { id: "codex", label: "Codex", icon: "💻", desc: "IDE: opens dual-pane workspace for full code & canvas" },
  { id: "chart", label: "Chart", icon: "📊", desc: "Visual: generates interactive charts & data tables" },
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
  const routerMode = useNexus((x) => x.routerMode);
  const setRouterMode = useNexus((x) => x.setRouterMode);
  const [value, setValue] = useState("");
  const [routerOpen, setRouterOpen] = useState(false);
  const [modeOpen, setModeOpen] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [clearOpen, setClearOpen] = useState(false);
  const [compactOpen, setCompactOpen] = useState(false);
  const [objectiveKind, setObjectiveKind] = useState<"plan" | "goal" | null>(null);
  const [objective, setObjective] = useState("");
  const [reviewTarget, setReviewTarget] = useState("");
  const [selection, setSelection] = useState({ query: "", index: 0 });
  const [dismissedQuery, setDismissedQuery] = useState<string | null>(null);
  const [symbolResults, setSymbolResults] = useState<SymbolItem[]>([]);
  const [symbolIndex, setSymbolIndex] = useState(0);
  const [dismissedSymbolQuery, setDismissedSymbolQuery] = useState<string | null>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const suggestionsRef = useRef<HTMLDivElement>(null);
  const symbolListRef = useRef<HTMLDivElement>(null);

  const busy = s?.busy ?? false;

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
  const slashOpen = hints.length > 0 && dismissedQuery !== value;

  useEffect(() => {
    if (!slashOpen) return;
    suggestionsRef.current
      ?.querySelector<HTMLElement>(`[data-command-index="${sel}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [slashOpen, sel, value]);

  // # symbol quick-inject suggestions
  const symbolMatch = value.match(/(?:^|\s)#([a-zA-Z0-9_]*)$/);
  const symbolQuery = symbolMatch !== null && !value.startsWith("/") ? symbolMatch[1] : null;
  const isSymbolOpen = symbolQuery !== null && dismissedSymbolQuery !== value;

  useEffect(() => {
    if (symbolQuery === null) {
      setSymbolResults([]);
      return;
    }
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
    setDismissedQuery(null);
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
    return false;
  };

  const send = () => {
    const content = value.trim();
    if (!content || busy) return;
    if (openComposerSurface(content)) {
      setValue("");
      setDismissedQuery(null);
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
    setDismissedQuery(filled);
    taRef.current?.focus();
  };

  const closePickers = () => {
    setModelOpen(false);
    setModeOpen(false);
    setRouterOpen(false);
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

    // Number hotkeys 1-7 when agent mode popover is open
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
    // Alt+M / Cmd+M opens mode picker
    if ((e.altKey && e.key.toLowerCase() === "m") || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "m")) {
      e.preventDefault();
      setModeOpen((v) => !v);
      setModelOpen(false);
      setRouterOpen(false);
      return;
    }

    // Alt+R toggles router picker
    if (e.altKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      setRouterOpen((v) => !v);
      setModelOpen(false);
      setModeOpen(false);
      return;
    }

    // Alt+L toggles model directly
    if (e.altKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      toggleModel();
      return;
    }

    if (slashOpen && hints.length) {
      if (e.key === "ArrowDown") { e.preventDefault(); setSelection({ query: value, index: (sel + 1) % hints.length }); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setSelection({ query: value, index: (sel + hints.length - 1) % hints.length }); return; }
      if (e.key === "Tab") {
        e.preventDefault();
        selectCommand(hints[sel].id);
        return;
      }
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        selectCommand(hints[sel].id);
        return;
      }
      if (e.key === "Escape") {
        if (busy) return;
        e.preventDefault();
        e.stopPropagation();
        setDismissedQuery(value);
        return;
      }
    }

    if (isSymbolOpen && symbolResults.length > 0) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSymbolIndex((prev) => (prev + 1) % symbolResults.length);
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setSymbolIndex((prev) => (prev + symbolResults.length - 1) % symbolResults.length);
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
      send();
    }
  };

  const mode = MODES.find((m) => m.id === s?.mode) ?? MODES[0];

  return (
    <div className="relative px-4 pb-4 pt-2">
      <div className="relative mx-auto w-full max-w-[50rem]">
        {/* Symbol Quick-Inject Suggestions Palette */}
        {isSymbolOpen && symbolResults.length > 0 && (
          <div className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-full max-w-lg overflow-hidden rounded-[20px] shadow-2xl anim-rise border border-line">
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
              className="max-h-[18rem] overflow-y-auto p-1.5"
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
                      ? "bg-teal-core/15 text-frost font-medium"
                      : "text-frost-dim hover:bg-panel-soft hover:text-frost"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="rounded bg-teal-core/20 px-1.5 py-0.5 font-mono text-[10px] text-teal-bright uppercase">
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

        {/* Slash Command Suggestions Palette */}
        {slashOpen && hints.length > 0 && (
          <div className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-full max-w-md overflow-hidden rounded-[20px] shadow-2xl anim-rise">
            <div
              ref={suggestionsRef}
              id="slash-command-options"
              role="listbox"
              aria-label="Slash commands"
              className="max-h-[20rem] overflow-y-auto p-1.5"
            >
              {hints.map((hi, i) => (
                <button
                  key={hi.id}
                  type="button"
                  role="option"
                  aria-selected={i === sel}
                  data-command-index={i}
                  onClick={() => selectCommand(hi.id)}
                  className={`flex w-full items-center gap-3 rounded-[12px] px-3 py-2 text-left text-[13px] transition ${
                    i === sel
                      ? "bg-teal-core/15 text-frost font-medium"
                      : "text-frost-dim hover:bg-panel-soft hover:text-frost"
                  }`}
                >
                  <span className="w-5 text-center leading-none text-teal-bright">{hi.icon}</span>
                  <span className="font-mono text-frost/95">{hi.syntax.replace(/ \(.*/, "")}</span>
                  <span className="min-w-0 flex-1 truncate text-[11.5px] text-frost-faint">{hi.description}</span>
                </button>
              ))}
            </div>
            {hints.length > 1 && (
              <div className="flex items-center justify-between border-t border-line px-3.5 py-1.5 text-[10.5px] text-frost-faint">
                <span>↑↓ navigate</span>
                <span>↵ insert</span>
                <span>⎋ dismiss</span>
              </div>
            )}
          </div>
        )}

        {/* Dynamic Island Capsule Housing */}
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
          className={`glass relative overflow-hidden rounded-[24px] border shadow-composer transition-all duration-200 ${
            isDragging
              ? "border-teal-core bg-teal-core/10 ring-2 ring-teal-core/30"
              : busy
                ? "border-line/70 composer-lift ring-1 ring-teal-bright/30"
                : "border-line/80 focus-within:border-teal-core/60 focus-within:ring-2 focus-within:ring-teal-core/15 hover:border-line"
          }`}
        >
          {/* Main Textarea */}
          <div className="px-4 pb-1 pt-3.5 sm:px-5 sm:pt-4">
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
              placeholder={busy ? "Nexus is thinking… (Esc to stop)" : "Ask Nexus anything… (type / for commands, drag files to attach)"}
              className="block max-h-[220px] min-h-[56px] w-full resize-none rounded-[14px] bg-transparent px-2 py-1 text-[15px] leading-[1.65] outline-none placeholder:text-frost-faint/65 focus-visible:outline-none sm:text-[15.5px]"
            />
          </div>

          {/* Bottom Segmented Controls */}
          <div className="flex min-h-[48px] items-center justify-between gap-2 border-t border-line/60 px-3 py-1.5 sm:px-4">
            {/* Left: Model & Mode Segmented Controls */}
            <div className="flex min-w-0 items-center gap-1.5 sm:gap-2 overflow-x-auto no-scrollbar py-0.5">
              <button
                type="button"
                onClick={() => { setModelOpen((v) => !v); setModeOpen(false); }}
                aria-label="Choose model"
                aria-expanded={modelOpen}
                title="Choose model (Alt+L to toggle)"
                className={`spring-press flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition ${
                  modelOpen
                    ? "border-teal-core/50 bg-teal-core/15 text-frost"
                    : "border-line bg-panel-soft/80 text-frost-dim hover:bg-panel-hover hover:text-frost"
                }`}
              >
                <span className="text-[10px] opacity-75">⚙</span>
                <span>{s?.model?.includes("lite") ? "Flash Lite" : s ? "Flash" : "Model"}</span>
              </button>

              <button
                type="button"
                onClick={() => { setModeOpen((v) => !v); setModelOpen(false); }}
                aria-label={`Choose mode, current mode ${mode.label}`}
                aria-expanded={modeOpen}
                title="Choose mode (Alt+M)"
                className={`spring-press flex shrink-0 items-center gap-1.5 rounded-full border border-line px-2.5 py-1 text-[11px] font-medium transition ${
                  modeOpen ? "ring-1 ring-current/40" : "hover:brightness-105"
                }`}
                style={{
                  color: mode.color,
                  background: `color-mix(in srgb, ${mode.color} 12%, transparent)`,
                }}
              >
                <span className="h-1.5 w-1.5 rounded-full" style={{ background: mode.color }} />
                <span>{mode.label}</span>
              </button>

              {/* Cognitive Router Capsule */}
              {(() => {
                const activeRoute = ROUTER_ROUTES.find((r) => r.id === routerMode) || ROUTER_ROUTES[0];
                return (
                  <button
                    type="button"
                    onClick={() => { setRouterOpen((v) => !v); setModelOpen(false); setModeOpen(false); }}
                    aria-label={`Cognitive Router path: ${activeRoute.label}`}
                    aria-expanded={routerOpen}
                    title="Choose cognitive router path (Alt+R)"
                    className={`spring-press flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition ${
                      routerOpen || routerMode !== "auto"
                        ? "border-teal-core/50 bg-teal-core/20 text-teal-bright shadow-sm"
                        : "border-line bg-panel-soft/80 text-frost-dim hover:bg-panel-hover hover:text-frost"
                    }`}
                  >
                    <span>{activeRoute.icon}</span>
                    <span className="hidden sm:inline font-mono text-[10px] text-frost-faint">Route:</span>
                    {/* Below the sm breakpoint the three chips plus the send
                        button no longer fit on one row — the icon alone keeps
                        the router reachable instead of clipping its label.
                        The accessible name still carries the active path. */}
                    <span className="hidden sm:inline">{activeRoute.label}</span>
                  </button>
                );
              })()}
            </div>

            {/* Right: Keyboard Hints & Apple Send/Stop Button */}
            <div className="flex shrink-0 items-center gap-2">
              {/* The hints only appear once the composer row is wide enough
                  for them AND the chips — below that they push the model /
                  mode / router chips out of reach. */}
              <span className="hidden items-center gap-1 text-[10.5px] text-frost-faint lg:flex">
                <kbd className="kbd">↵</kbd>
                <span>send</span>
                <span className="px-0.5 opacity-40">·</span>
                <kbd className="kbd">⇧↵</kbd>
                <span>newline</span>
                <span className="px-0.5 opacity-40">·</span>
                <kbd className="kbd">⎋</kbd>
                <span>blur</span>
              </span>

              {busy ? (
                <button
                  type="button"
                  aria-label="Stop current response"
                  onClick={() =>
                    void api
                      .cancel()
                      .catch(() => undefined)
                      .finally(() => resyncState().catch(() => undefined))
                  }
                  className="spring-press flex h-8 items-center gap-1.5 rounded-full bg-ember/14 px-3 text-[11px] font-semibold text-ember transition hover:bg-ember/22 active:scale-95"
                >
                  <span className="h-2 w-2 rounded-[2px] bg-ember animate-pulse" />
                  <span>Stop</span>
                  <kbd className="kbd border-ember/25 text-ember opacity-80">⎋</kbd>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={send}
                  disabled={!value.trim()}
                  className="spring-press flex h-8 items-center justify-center gap-1.5 rounded-full bg-teal-core px-3 text-[12px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95 disabled:cursor-not-allowed disabled:bg-panel-soft disabled:text-frost-faint disabled:shadow-none sm:px-3.5"
                  aria-label="Send message"
                  title="Send message (Enter)"
                >
                  <SendGlyph />
                  <span className="hidden sm:inline">Send</span>
                </button>
              )}
            </div>
          </div>
        </div>

        {/* Popovers for Model, Mode, Router, Review, Plan/Goal, Clear, Compact */}
        {(modelOpen || modeOpen || routerOpen || reviewOpen || clearOpen || compactOpen || objectiveKind) && (
          <div ref={pickerRef} className="contents" onKeyDown={onPickerKeyDown}>
            {routerOpen && (
              <Popover title="Cognitive Router Strategy (Alt+R)">
                {ROUTER_ROUTES.map((r) => (
                  <Row
                    key={r.id}
                    active={r.id === routerMode}
                    onClick={() => {
                      setRouterMode(r.id);
                      pushToast(`🧭 Router: ${r.label} Route Activated`);
                      closePickers();
                    }}
                  >
                    <div className="flex flex-col text-left py-0.5">
                      <div className="flex items-center gap-2 text-[12.5px] font-medium text-frost">
                        <span>{r.icon}</span>
                        <span>{r.label}</span>
                        {r.id === "auto" && (
                          <span className="rounded bg-teal-core/20 px-1.5 py-0.2 font-mono text-[9px] text-teal-bright">
                            Adaptive
                          </span>
                        )}
                      </div>
                      <span className="text-[10.5px] text-frost-faint leading-normal mt-0.5">{r.desc}</span>
                    </div>
                  </Row>
                ))}
              </Popover>
            )}

            {modelOpen && (
              <Popover title="Model Architecture">
                {MODELS.map((m) => (
                  <Row
                    key={m.id}
                    active={m.id === s?.model}
                    onClick={() => {
                      void api
                        .setModel(m.id)
                        .then(() => useNexus.getState().patchSession({ model: m.id, modelName: m.full }))
                        .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                      closePickers();
                    }}
                  >
                    <span className="font-medium text-[12.5px]">{m.label}</span>
                  </Row>
                ))}
              </Popover>
            )}

            {modeOpen && (
              <Popover title="Agent Mode (press 1-7)">
                {MODES.map((m, idx) => (
                  <Row
                    key={m.id}
                    active={m.id === s?.mode}
                    onClick={() => {
                      void api
                        .setMode(m.id)
                        .then(() => useNexus.getState().patchSession({ mode: m.id, modeName: m.label }))
                        .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                      closePickers();
                    }}
                  >
                    <span className="flex items-center gap-2.5 text-[12.5px] font-medium">
                      <span className="h-2 w-2 rounded-full" style={{ background: m.color }} />
                      {m.label}
                    </span>
                    <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[10px] text-frost-faint border border-line">
                      {idx + 1}
                    </kbd>
                  </Row>
                ))}
              </Popover>
            )}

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
                    className="w-full rounded-[10px] border border-line bg-surface-inset px-2.5 py-1.5 text-[11.5px] outline-none placeholder:text-frost-faint focus:border-teal-core/50"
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
                    className="min-h-20 w-full resize-y rounded-[12px] border border-line bg-surface-inset px-3 py-2 text-[12.5px] leading-relaxed outline-none placeholder:text-frost-faint focus:border-teal-core/50"
                  />
                  <div className="mt-2.5 flex items-center justify-between gap-2">
                    <span className="text-[10px] text-frost-faint">⌘/Ctrl + ↵ to begin</span>
                    <button
                      type="button"
                      disabled={!objective.trim() || busy}
                      onClick={submitObjective}
                      className="spring-press rounded-full bg-teal-core px-3.5 py-1.5 text-[11.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95 disabled:opacity-40"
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
    </div>
  );
}

function Popover({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div
      role="menu"
      aria-label={title}
      className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-60 overflow-hidden rounded-[20px] shadow-2xl anim-rise"
    >
      <div className="border-b border-line px-3.5 py-2 text-[10.5px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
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
        active ? "bg-teal-core/15 text-frost font-medium" : "text-frost-dim hover:bg-panel-soft hover:text-frost"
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
