"use client";

// Composer — the floating pill: autogrow textarea, Enter sends,
// Stop while streaming, slash autocomplete, mode/model quick pickers.

import { useEffect, useRef, useState } from "react";
import { api } from "@/lib/api";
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
  const [selection, setSelection] = useState({ query: "", index: 0 });
  const [dismissedQuery, setDismissedQuery] = useState<string | null>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);

  const busy = s?.busy ?? false;
  const planRunning = s?.planRunning ?? false;

  // autogrow
  useEffect(() => {
    const ta = taRef.current;
    if (!ta) return;
    ta.style.height = "0px";
    ta.style.height = `${Math.min(ta.scrollHeight, 200)}px`;
  }, [value]);

  // slash suggestions
  const hints: CommandHint[] = value.startsWith("/")
    ? suggest(value.slice(1).split(" ")[0] ?? "")
    : [];
  const sel = selection.query === value ? selection.index : 0;
  const slashOpen = hints.length > 0 && dismissedQuery !== value;

  const send = () => {
    const content = value.trim();
    if (!content || busy) return;
    // Chats vault: bare /sessions (+ /session alias) opens the sheet here —
    // the browser rail owns session navigation. With arguments (list / load
    // <id>) the command still rides the server ladder.
    if (/^\/sessions?\s*$/i.test(content)) {
      setValue("");
      useNexus.getState().setVault(true);
      return;
    }
    // Slash commands ride as plain text — the server-side ladder owns
    // them (notices commit via add_system_message, turns claim the busy
    // latch server-side). Plain prompts drive send_message.
    setValue("");
    void api
      .message(content)
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (slashOpen && hints.length) {
      if (e.key === "ArrowDown") { e.preventDefault(); setSelection({ query: value, index: (sel + 1) % hints.length }); return; }
      if (e.key === "ArrowUp") { e.preventDefault(); setSelection({ query: value, index: (sel + hints.length - 1) % hints.length }); return; }
      if (e.key === "Tab") {
        e.preventDefault();
        const filled = `/${hints[sel].id} `;
        setValue(filled);
        setDismissedQuery(filled);
        taRef.current?.focus();
        return;
      }
      if (e.key === "Escape") { setDismissedQuery(value); return; }
      // Enter falls through and SUBMITS — the highlight is a hint, Enter
      // keeps typing freedom (fill is Tab's job now).
    }
    if (e.key === "Escape" && (busy || planRunning)) {
      e.preventDefault();
      void api.cancel().catch(() => undefined);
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
        {slashOpen && hints.length > 0 && (
          <div className="glass absolute bottom-[calc(100%+10px)] left-0 z-30 w-full max-w-md overflow-hidden rounded-card anim-rise">
            <div className="max-h-[21rem] overflow-y-auto">
              {hints.map((hi, i) => (
                <button
                  key={hi.id}
                  onClick={() => { const filled = `/${hi.id} `; setValue(filled); setDismissedQuery(filled); taRef.current?.focus(); }}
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
                ↑↓ browse · Tab fill · Esc close
              </div>
            )}
          </div>
        )}

        <div className={`glass rounded-[22px] shadow-composer transition focus-within:shadow-focus ${busy ? "composer-lift" : ""}`}>
          {busy && (
            <div className="flex justify-end px-4 pt-3">
              <button
                onClick={() => void api.cancel().catch(() => undefined)}
                className="flex items-center gap-1.5 rounded-full bg-ember/15 px-3 py-1 text-[11.5px] font-semibold text-ember transition hover:bg-ember/25"
              >
                <span className="h-1.5 w-1.5 rounded-[2px] bg-ember" /> Stop {planRunning && "plan"}
              </button>
            </div>
          )}
          <div className="flex items-end gap-2 px-3 py-2.5">
            <button
              onClick={() => { setModelOpen((v) => !v); setModeOpen(false); }}
              className="shrink-0 rounded-full border border-line bg-panel-soft px-2.5 py-1 font-mono text-[11px] text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            >
              ⚙ {s?.model?.includes("lite") ? "lite" : s ? "flash" : "…"}
            </button>
            <button
              onClick={() => { setModeOpen((v) => !v); setModelOpen(false); }}
              className="shrink-0 rounded-full px-2.5 py-1 text-[11px] font-medium transition hover:brightness-110"
              style={{
                color: mode.color,
                background: `color-mix(in srgb, ${mode.color} 13%, transparent)`,
              }}
            >
              ⚡ {mode.label}
            </button>
            <textarea
              ref={taRef}
              value={value}
              rows={1}
              onChange={(e) => setValue(e.target.value)}
              onKeyDown={onKeyDown}
              placeholder={busy ? "nexus is working — Esc to stop…" : "Message the workspace… (/ for commands)"}
              className="max-h-[200px] min-h-[24px] flex-1 resize-none bg-transparent py-1 text-[15px] leading-relaxed outline-none placeholder:text-frost-faint/60"
            />
            <button
              onClick={send}
              disabled={!value.trim() || busy}
              className="mb-0.5 grid h-8 w-8 shrink-0 place-items-center rounded-full bg-teal-core text-white shadow-send transition hover:brightness-110 active:scale-90 disabled:cursor-not-allowed disabled:bg-ink-700 disabled:text-frost-faint disabled:shadow-none"
              title="Send (Enter)"
            >
              <SendGlyph />
            </button>
          </div>
        </div>

        {modelOpen && (
          <Popover title="Model">
            {MODELS.map((m) => (
              <Row
                key={m.id}
                active={m.id === s?.model}
                onClick={() => {
                  void api
                    .setModel(m.id)
                    .then(() => useNexus.getState().patchSession({ model: m.id, modelName: m.full }))
                    .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                  setModelOpen(false);
                }}
              >
                <span className="font-mono text-[12px]">{m.label}</span>
              </Row>
            ))}
          </Popover>
        )}
        {modeOpen && (
          <Popover title="Mode">
            {MODES.map((m) => (
              <Row
                key={m.id}
                active={m.id === s?.mode}
                onClick={() => {
                  void api
                    .setMode(m.id)
                    .then(() => useNexus.getState().patchSession({ mode: m.id, modeName: m.label }))
                    .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
                  setModeOpen(false);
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
