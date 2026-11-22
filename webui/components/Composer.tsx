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

type RouterMode = "auto" | "fast" | "deep" | "codex" | "chart";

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
  const routerMode = useNexus((x) => x.routerMode) as RouterMode;
  const setRouterMode = useNexus((x) => x.setRouterMode) as (m: RouterMode) => void;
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
      return;
    }
    if (e.altKey && e.key.toLowerCase() === "l") {
      e.preventDefault();
      toggleModel();
      return;
    }

    if (slashOpen && hints.length) {
      if (e.key === "ArrowDown") { e.preventDefault(); setSelection({ query: value, index: (sel + 1) % hints.length }); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setSelection({ query: value, index: (sel + hints.length - 1) % hints.length }); return; }
      if (e.key === "Tab") { e.preventDefault(); selectCommand(hints[sel].id); return; }
      if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); selectCommand(hints[sel].id); return; }
      if (e.key === "Escape") {
        if (busy) return;
        e.preventDefault();
        e.stopPropagation();
        setDismissedQuery(value);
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
    <div className="mx-auto w-full max-w-[62rem] px-4 pb-5 pt-3">
      {/* Symbol Quick-Inject Suggestions */}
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
                className={`flex w-full items-center gap-3 rounded-[12px] px-3 py-2.5 text-left text-[13px] transition ${
                  i === sel
                    ? "bg-teal-bright/12 text-frost font-medium"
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

      {/* Dynamic Island Capsule — glass slab */}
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
        className={`glass relative overflow-hidden rounded-[28px] border shadow-composer transition-all duration-200 ${
          isDragging
            ? "border-teal-bright bg-teal-bright/8 ring-2 ring-teal-bright/25"
            : busy
              ? "border-line/60 composer-lift ring-1 ring-teal-bright/25"
              : "border-line/60 shadow-lift hover:border-line focus-within:border-teal-bright/45 focus-within:ring-2 focus-within:ring-teal-bright/15"
        }`}
      >
        {/* Main Textarea */}
        <div className="px-5 pb-1.5 pt-4 sm:px-6 sm:pt-5">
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
            placeholder={busy ? "Nexus is thinking… (Esc to stop)" : "Ask Nexus anything… (/ for commands, ⌘K vault, # symbol search)"}
            className="block max-h-[220px] min-h-[56px] w-full resize-none rounded-[16px] bg-transparent px-1 text-[15.5px] leading-[1.7] outline-none placeholder:text-frost-faint/65 focus-visible:outline-none sm:text-[16px]"
          />
        </div>

        {/* Bottom chip row */}
        <div className="flex items-center justify-between gap-2 border-t border-line/60 px-3 py-2 sm:px-3.5">
          <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto no-scrollbar py-0.5 sm:gap-2">
            <ModelChip session={s} open={modelOpen} onToggle={() => { setModelOpen((v) => !v); setModeOpen(false); }}
              onPick={(id) => { void api.setModel(id).then(() => useNexus.getState().patchSession({ model: id, modelName: MODELS.find((m) => m.id === id)?.full ?? id })).catch((e) => pushToast(e instanceof Error ? e.message : String(e))); closePickers(); }} />
            <ModeChip session={s} mode={mode} open={modeOpen} onToggle={() => { setModeOpen((v) => !v); setModelOpen(false); }}
              onPick={(id) => { void api.setMode(id).then(() => useNexus.getState().patchSession({ mode: id, modeName: MODES.find((m) => m.id === id)?.label ?? id })).catch((e) => pushToast(e instanceof Error ? e.message : String(e))); closePickers(); }} />
            <RouterChip routerMode={routerMode} open={routerOpen} onToggle={() => { setRouterOpen((v) => !v); setModelOpen(false); setModeOpen(false); }}
              onPick={(id: RouterMode) => { setRouterMode(id); pushToast(`🧭 Router: ${ROUTER_ROUTES.find((r) => r.id === id)?.label} Route Activated`); closePickers(); }} />
            <span className="hidden lg:flex shrink-0 items-center gap-1 text-[10.5px] text-frost-faint select-none">
              <kbd className="kbd">⌥M</kbd><span>mode</span>
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-2.5 sm:gap-3">
            <span className="hidden lg:flex items-center gap-1 text-[10.5px] text-frost-faint">
              <kbd className="kbd">↵</kbd>
              <span>send</span>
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
                className="spring-press flex h-9 items-center gap-1.5 rounded-2xl bg-ember/14 px-3.5 text-[11.5px] font-semibold text-ember shadow-sm transition hover:bg-ember/22 active:scale-[0.98]"
              >
                <span className="h-2.5 w-2.5 rounded-[3px] bg-ember animate-pulse" />
                <span>Stop</span>
                <kbd className="kbd border-ember/25 text-ember opacity-80">⎋</kbd>
              </button>
            ) : (
              <button
                type="button"
                onClick={send}
                disabled={!value.trim()}
                className="spring-press flex h-9 items-center justify-center gap-1.5 rounded-2xl bg-teal-bright px-4 text-[12.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:bg-panel-hover disabled:text-frost-faint disabled:shadow-none sm:px-4.5"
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

      {/* Popovers */}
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
                        <span className="rounded bg-teal-bright/20 px-1.5 py-0.2 font-mono text-[9px] text-teal-bright">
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
  onToggle,
  onPick,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  open: boolean;
  onToggle: () => void;
  onPick: (id: string) => void;
}) {
  const modelText = shortModel(session?.modelName ?? session?.model ?? "");
  return (
    <div className="relative shrink-0">
      <button
        type="button"
        aria-label={`Choose model, current: ${session?.modelName ?? "Model"}`}
        aria-expanded={open}
        title="Choose model (Alt+L)"
        onClick={onToggle}
        className={`spring-press flex h-8 items-center gap-1.5 sm:gap-2 rounded-full border px-2 sm:px-2.5 text-[11.5px] font-medium transition ${
          open ? "border-teal-bright/50 bg-teal-bright/12 text-frost" : "border-line bg-panel-soft/80 text-frost-dim hover:bg-panel-hover hover:text-frost"
        }`}
      >
        <span className="text-[10.5px] text-teal-bright">⚙</span>
        <span className="max-w-[4.8rem] sm:max-w-[9rem] truncate">{modelText}</span>
        {open && <span className="text-[10px]">▾</span>}
      </button>
      {open && (
        <div role="menu" aria-label="Model" className="glass absolute bottom-full left-0 z-30 mb-1.5 min-w-[16rem] rounded-[16px] border border-line p-1 shadow-2xl anim-rise">
          {MODELS.map((m) => (
            <button
              key={m.id}
              type="button"
              role="menuitemradio"
              aria-checked={m.id === session?.model}
              onClick={() => onPick(m.id)}
              className={`flex w-full items-center justify-between rounded-[10px] px-3 py-2 text-left text-[12.5px] transition ${
                m.id === session?.model ? "bg-teal-bright/12 text-frost font-medium" : "text-frost-dim hover:bg-panel-soft hover:text-frost"
              }`}
            >
              <span>{m.full}</span>
              {m.id === session?.model && <span className="text-[13px] text-teal-bright" aria-hidden="true">✓</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function ModeChip({
  session,
  mode,
  open,
  onToggle,
  onPick,
}: {
  session: ReturnType<typeof useNexus.getState>["session"];
  mode: (typeof MODES)[number];
  open: boolean;
  onToggle: () => void;
  onPick: (id: string) => void;
}) {
  return (
    <div className="relative shrink-0">
      <button
        type="button"
        aria-label={`Choose mode, current mode ${mode.label}`}
        aria-expanded={open}
        title="Choose mode (Alt+M)"
        onClick={onToggle}
        style={{ color: mode.color, background: `color-mix(in srgb, ${mode.color} 10%, transparent)` }}
        className={`spring-press flex h-8 items-center gap-1.5 sm:gap-2 rounded-full border px-2 sm:px-2.5 text-[11.5px] font-medium transition ${
          open ? "ring-1 ring-current/40" : "hover:brightness-105"
        }`}
      >
        <span className="h-2 w-2 rounded-full" style={{ background: mode.color }} />
        <span className="max-w-[4.8rem] sm:max-w-[8rem] truncate">{mode.label}</span>
        {open && <span className="text-[10px]">▾</span>}
      </button>
      {open && (
        <div role="menu" aria-label="Agent mode" className="glass absolute bottom-full left-0 z-30 mb-1.5 min-w-[14rem] rounded-[16px] border border-line p-1 shadow-2xl anim-rise">
          {MODES.map((m, idx) => (
            <button
              key={m.id}
              type="button"
              role="menuitemradio"
              aria-checked={m.id === session?.mode}
              onClick={() => onPick(m.id)}
              className={`flex w-full items-center justify-between gap-2.5 rounded-[10px] px-3 py-2 text-left text-[12.5px] transition ${
                m.id === session?.mode ? "bg-teal-bright/12 text-frost font-medium" : "text-frost-dim hover:bg-panel-soft hover:text-frost"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <span className="h-2 w-2 rounded-full" style={{ background: m.color }} />
                {m.label}
              </span>
              <kbd className="rounded bg-panel-soft px-1.5 py-0.5 font-mono text-[10px] text-frost-faint border border-line">
                {idx + 1}
              </kbd>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function RouterChip({
  routerMode,
  open,
  onToggle,
  onPick,
}: {
  routerMode: RouterMode;
  open: boolean;
  onToggle: () => void;
  onPick: (id: RouterMode) => void;
}) {
  const active = ROUTER_ROUTES.find((r) => r.id === routerMode) ?? ROUTER_ROUTES[0];
  return (
    <div className="relative shrink-0">
      <button
        type="button"
        aria-label={`Cognitive Router path: ${active.label}`}
        aria-expanded={open}
        title="Choose cognitive router path (Alt+R)"
        onClick={onToggle}
        className={`spring-press flex h-8 items-center gap-1.5 sm:gap-2 rounded-full border px-2 sm:px-2.5 text-[11.5px] font-medium transition ${
          open || routerMode !== "auto"
            ? "border-teal-bright/50 bg-teal-bright/12 text-teal-bright shadow-sm"
            : "border-line bg-panel-soft/80 text-frost-dim hover:bg-panel-hover hover:text-frost"
        }`}
      >
        <span className="text-[11px]">{active.icon}</span>
        <span className="hidden sm:inline text-frost-dim">{active.label}</span>
      </button>
      {open && (
        <div role="menu" aria-label="Cognitive Router strategy" className="glass absolute bottom-full right-0 z-30 mb-1.5 min-w-[15rem] rounded-[16px] border border-line p-1 shadow-2xl anim-rise">
          {ROUTER_ROUTES.map((r) => (
            <button
              key={r.id}
              type="button"
              role="menuitemradio"
              aria-checked={r.id === routerMode}
              onClick={() => onPick(r.id)}
              className={`flex w-full items-center gap-3 rounded-[10px] px-3 py-2.5 text-left transition ${
                r.id === routerMode ? "bg-teal-bright/12 text-frost font-medium" : "text-frost-dim hover:bg-panel-soft hover:text-frost"
              }`}
            >
              <span className="text-[13px]">{r.icon}</span>
              <span className="min-w-0 flex-1">
                <span className="block text-[12.5px] font-medium">{r.label}</span>
                <span className="block text-[10.5px] leading-normal text-frost-faint">{r.desc}</span>
              </span>
              {r.id === "auto" && (
                <span className="rounded bg-teal-bright/20 px-1.5 py-0.2 font-mono text-[9px] text-teal-bright">Adaptive</span>
              )}
              {r.id === routerMode && <span className="text-[13px] text-teal-bright" aria-hidden="true">✓</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function Popover({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div
      role="menu"
      aria-label={title}
      className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-60 overflow-hidden rounded-[20px] shadow-2xl anim-rise border border-line"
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
