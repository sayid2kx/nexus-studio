"use client";

// Composer — the floating pill: autogrow textarea, Enter sends,
// Stop while streaming, slash autocomplete, mode/model quick pickers.

import { useEffect, useRef, useState } from "react";
import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { useNexus, pushToast } from "@/lib/store";
import { suggest, type CommandHint } from "@/lib/commands";

const MODES = [
  { id: "code", label: "Coding", color: "var(--color-mode-code)" },
  { id: "architect", label: "Architect", color: "var(--color-mode-architect)" },
  { id: "debug", label: "Debug", color: "var(--color-mode-debug)" },
  { id: "general", label: "General", color: "var(--color-mode-general)" },
  { id: "creative", label: "Creative", color: "var(--color-mode-creative)" },
];

const MODELS = [
  { id: "gemini-flash-lite-latest", label: "Flash Lite", full: "Gemini Flash Lite Latest" },
  { id: "gemini-flash-latest", label: "Flash Latest", full: "Gemini Flash Latest" },
];

export default function Composer() {
  const s = useNexus((x) => x.session);
  const [value, setValue] = useState("");
  const [modeOpen, setModeOpen] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [clearOpen, setClearOpen] = useState(false);
  const [compactOpen, setCompactOpen] = useState(false);
  const [objectiveKind, setObjectiveKind] = useState<"plan" | "goal" | null>(null);
  const [objective, setObjective] = useState("");
  const [reviewTarget, setReviewTarget] = useState("");
  const [selection, setSelection] = useState({ query: "", index: 0 });
  const [dismissedQuery, setDismissedQuery] = useState<string | null>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const suggestionsRef = useRef<HTMLDivElement>(null);

  const busy = s?.busy ?? false;

  // autogrow
  useEffect(() => {
    const ta = taRef.current;
    if (!ta) return;
    ta.style.height = "0px";
    ta.style.height = `${Math.min(ta.scrollHeight, 200)}px`;
  }, [value]);

  // slash suggestions
  // Suggestions only appear while the first token is still being typed —
  // once a space follows the command, the command is chosen and the popup
  // gets out of the way of the arguments.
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

  const submitCommand = (content: string) => {
    setValue("");
    setDismissedQuery(null);
    void api
      .message(content)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  /**
   * Bare interactive commands open the composer-owned surface (picker,
   * form, vault) instead of round-tripping to the server, whose notices
   * target the CLI. Commands with arguments fall through untouched.
   */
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
    return false;
  };

  const send = () => {
    const content = value.trim();
    if (!content || busy) return;
    // Slash commands ride as plain text — the server-side ladder owns
    // notices and turns. The handful with browser surfaces open here.
    if (openComposerSurface(content)) {
      setValue("");
      setDismissedQuery(null);
      return;
    }
    submitCommand(content);
  };

  /**
   * Palette selection INSERTS the command instead of executing it, so the
   * keyboard path can carry arguments (`/review the last commit`). When the
   * draft already has arguments, Enter runs the draft verbatim.
   */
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
    if (!modelOpen && !modeOpen && !reviewOpen && !clearOpen && !compactOpen && !objectiveKind) return;
    const frame = requestAnimationFrame(() => {
      pickerRef.current?.querySelector<HTMLElement>("button, input, textarea")?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [modelOpen, modeOpen, reviewOpen, clearOpen, compactOpen, objectiveKind]);

  const onPickerKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const items = Array.from(
      pickerRef.current?.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), textarea:not(:disabled)") ?? [],
    );
    if (e.key === "Escape") {
      // While work is running, Escape belongs to the global stop action.
      if (busy) return;
      e.preventDefault();
      e.stopPropagation();
      closePickers();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    if (e.target instanceof HTMLElement && ["INPUT", "TEXTAREA"].includes(e.target.tagName)) return;
    e.preventDefault();
    const current = items.indexOf(document.activeElement as HTMLElement);
    const direction = e.key === "ArrowDown" ? 1 : -1;
    const next = (current + direction + items.length) % items.length;
    items[next]?.focus();
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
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
        // Keep Escape available to stop the active turn while the command
        // list is open; otherwise it just dismisses this suggestion popup.
        if (busy) return;
        e.preventDefault();
        e.stopPropagation();
        setDismissedQuery(value);
        return;
      }
      // Enter or Tab inserts the highlighted command; you add arguments,
      // then Enter sends. Esc just dismisses the popup.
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
        {slashOpen && hints.length > 0 && (
          <div className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-full max-w-md overflow-hidden rounded-card anim-rise">
            <div ref={suggestionsRef} id="slash-command-options" role="listbox" aria-label="Slash commands" className="max-h-[21rem] overflow-y-auto">
              {hints.map((hi, i) => (
                <button
                  key={hi.id}
                  type="button"
                  role="option"
                  aria-selected={i === sel}
                  data-command-index={i}
                  onClick={() => selectCommand(hi.id)}
                  className={`flex w-full items-center gap-3 px-3.5 py-2 text-left text-[13px] transition ${
                    i === sel ? "bg-teal-core/15 text-frost" : "text-frost-dim"
                  }`}
                >
                  <span className="w-5 text-center leading-none">{hi.icon}</span>
                  <span className="font-mono text-frost/90">{hi.syntax.replace(/ \(.*/, "")}</span>
                  <span className="min-w-0 flex-1 truncate text-[11.5px] text-frost-faint">{hi.description}</span>
                </button>
              ))}
            </div>
            {hints.length > 1 && (
              <div className="border-t border-line px-3.5 py-1.5 text-[10.5px] text-frost-faint">
                ↑↓ browse · ↵ insert · Esc dismiss
              </div>
            )}
          </div>
        )}

        <div className={`glass overflow-hidden rounded-[24px] shadow-composer transition ${busy ? "composer-lift" : ""}`}>
          <div className="px-4 pb-2 pt-3.5 sm:px-5 sm:pt-4">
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
              placeholder={busy ? "Nexus is responding…" : "Ask Nexus anything… use / for commands"}
              className="block max-h-[200px] min-h-[64px] w-full resize-none rounded-[12px] bg-transparent px-2 py-1 text-[15px] leading-[1.7] outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-teal-core/35 focus-visible:outline-offset-1 placeholder:text-frost-faint/70 sm:text-[15.5px]"
            />
          </div>

          <div className="flex min-h-[54px] items-center justify-between gap-2 border-t border-line/70 px-3 py-2 sm:px-4">
            <div className="flex min-w-0 items-center gap-1.5 sm:gap-2">
              <button
                type="button"
                onClick={() => { setModelOpen((v) => !v); setModeOpen(false); }}
                aria-label="Choose model"
                aria-expanded={modelOpen}
                title="Choose model"
                className={`shrink-0 rounded-full border px-2.5 py-1.5 font-mono text-[10.5px] transition sm:px-3 sm:text-[11px] ${modelOpen ? "border-teal-core/40 bg-teal-core/10 text-frost" : "border-line bg-panel-soft/75 text-frost-dim hover:bg-panel-hover hover:text-frost"}`}
              >
                ⚙ {s?.model?.includes("lite") ? "Flash Lite" : s ? "Flash" : "Model"}
              </button>
              <button
                type="button"
                onClick={() => { setModeOpen((v) => !v); setModelOpen(false); }}
                aria-label={`Choose mode, current mode ${mode.label}`}
                aria-expanded={modeOpen}
                title="Choose mode"
                className={`shrink-0 rounded-full px-2.5 py-1.5 text-[10.5px] font-medium transition hover:brightness-110 sm:px-3 sm:text-[11px] ${modeOpen ? "ring-1 ring-current/25" : ""}`}
                style={{
                  color: mode.color,
                  background: `color-mix(in srgb, ${mode.color} 13%, transparent)`,
                }}
              >
                ⚡ {mode.label}
              </button>
            </div>

            <div className="flex shrink-0 items-center gap-2">
              <span className="hidden items-center gap-1 text-[10px] text-frost-faint lg:flex">
                <kbd className="rounded border border-line px-1 py-0.5 font-mono text-[9px]">Enter</kbd>
                <span>send</span>
                <span className="px-0.5">·</span>
                <kbd className="rounded border border-line px-1 py-0.5 font-mono text-[9px]">Shift ↵</kbd>
                <span>new line</span>
              </span>
              {busy ? (
                <button
                  type="button"
                  aria-label="Stop current response"
                  onClick={() => void api.cancel().catch(() => undefined).finally(() => resyncState().catch(() => undefined))}
                  className="flex h-9 items-center gap-2 rounded-full bg-ember/12 px-3 text-[11px] font-semibold text-ember transition hover:bg-ember/20 active:scale-[0.97]"
                >
                  <span className="h-2 w-2 rounded-[2px] bg-ember" />
                  <span>Stop</span>
                  <kbd className="rounded-[5px] border border-ember/20 px-1 py-0.5 font-mono text-[9px] opacity-75">Esc</kbd>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={send}
                  disabled={!value.trim()}
                  className="flex h-9 shrink-0 items-center justify-center gap-2 rounded-full bg-teal-core px-3 text-white shadow-send transition hover:brightness-110 active:scale-[0.97] disabled:cursor-not-allowed disabled:bg-ink-700 disabled:text-frost-faint disabled:shadow-none sm:px-3.5"
                  aria-label="Send message"
                  title="Send message (Enter)"
                >
                  <SendGlyph />
                  <span className="hidden text-[11px] font-semibold sm:inline">Send</span>
                </button>
              )}
            </div>
          </div>
        </div>

        {(modelOpen || modeOpen || reviewOpen || clearOpen || compactOpen || objectiveKind) && (
          <div ref={pickerRef} className="contents" onKeyDown={onPickerKeyDown}>
            {modelOpen && (
              <Popover title="Choose model">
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
                    <span className="font-mono text-[12px]">{m.label}</span>
                  </Row>
                ))}
              </Popover>
            )}
            {modeOpen && (
              <Popover title="Choose mode">
                {MODES.map((m) => (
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
                    <span className="flex items-center gap-2 text-[12px]">
                      <span className="h-2 w-2 rounded-full" style={{ background: m.color }} />
                      {m.label}
                    </span>
                  </Row>
                ))}
              </Popover>
            )}
            {reviewOpen && (
              <Popover title="Choose review scope">
                <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review staged"); }}>
                  <span className="text-[12px]">Staged changes</span>
                  <span className="text-[10px] text-frost-faint">staged</span>
                </Row>
                <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review last 3"); }}>
                  <span className="text-[12px]">Last 3 commits</span>
                  <span className="text-[10px] text-frost-faint">last 3</span>
                </Row>
                <Row active={false} onClick={() => { setReviewOpen(false); submitCommand("/review last 5"); }}>
                  <span className="text-[12px]">Last 5 commits</span>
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
                    placeholder="commit <ref>, branch <name>, or focus…"
                    className="w-full rounded-[9px] border border-line bg-surface-inset px-2.5 py-2 text-[11.5px] outline-none placeholder:text-frost-faint focus:border-teal-core/50"
                  />
                </div>
              </Popover>
            )}
            {objectiveKind && (
              <Popover title={objectiveKind === "plan" ? "Plan an objective" : "Start an autonomous goal"}>
                <div className="p-3">
                  <p className="mb-2 text-[11px] leading-relaxed text-frost-faint">
                    {objectiveKind === "plan"
                      ? "Research the workspace and propose a read-only implementation plan."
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
                    placeholder={objectiveKind === "plan" ? "What should Nexus plan?" : "What should Nexus accomplish?"}
                    className="min-h-20 w-full resize-y rounded-[10px] border border-line bg-surface-inset px-3 py-2 text-[12px] leading-relaxed outline-none placeholder:text-frost-faint focus:border-teal-core/50"
                  />
                  <div className="mt-2 flex items-center justify-between gap-2">
                    <span className="text-[9.5px] text-frost-faint">⌘/Ctrl + Enter to start</span>
                    <button
                      type="button"
                      disabled={!objective.trim() || busy}
                      onClick={submitObjective}
                      className="rounded-full bg-teal-core px-3 py-1.5 text-[11px] font-semibold text-white transition hover:brightness-110 disabled:opacity-40"
                    >
                      {objectiveKind === "plan" ? "Create plan" : "Start goal"}
                    </button>
                  </div>
                </div>
              </Popover>
            )}
            {clearOpen && (
              <Popover title="Clear this conversation?">
                <p className="px-3.5 py-2 text-[11px] leading-relaxed text-frost-faint">
                  This starts a clean chat and removes the current transcript from view.
                </p>
                <Row active={false} onClick={() => { closePickers(); submitCommand("/clear"); }}>
                  <span className="text-[12px] text-ember">Clear conversation</span>
                </Row>
                <Row active={false} onClick={closePickers}>
                  <span className="text-[12px]">Keep this chat</span>
                </Row>
              </Popover>
            )}
            {compactOpen && (
              <Popover title="Compact context">
                <p className="px-3.5 py-2 text-[11px] leading-relaxed text-frost-faint">
                  Replace older conversation history with a summary so there is more room for new work.
                </p>
                <Row active={false} onClick={() => { closePickers(); submitCommand("/compact"); }}>
                  <span className="text-[12px]">Compact conversation</span>
                </Row>
                <Row active={false} onClick={closePickers}>
                  <span className="text-[12px]">Cancel</span>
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
    <div className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-56 overflow-hidden rounded-card anim-rise">
      <div className="border-b border-line px-3.5 py-2 text-[11px] font-semibold uppercase tracking-[0.1em] text-frost-faint">
        {title}
      </div>
      {children}
    </div>
  );
}

function Row({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      onClick={onClick}
      className={`flex w-full items-center justify-between px-3.5 py-2.5 text-left transition ${
        active ? "bg-teal-core/15 text-frost" : "text-frost-dim hover:bg-panel-soft hover:text-frost"
      }`}
    >
      {children}
      {active && <span className="text-teal-core">✓</span>}
    </button>
  );
}

function SendGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 13V3M3.5 7.5 8 3l4.5 4.5" />
    </svg>
  );
}
