"use client";

// OpenAI Codex / Canvas dual-pane workspace panel for Nexus Studio.
// Provides live sandboxed HTML/CSS/JS preview, responsive device frames,
// read-only syntax-highlighted editor, version history, and one-click follow-up prompt pills.

import { useEffect, useMemo, useRef, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { buildSandboxHtml } from "@/lib/codex";
import { getCachedHighlight, highlightCode } from "@/lib/highlighter";
import Spinner from "@/components/Spinner";

type Viewport = "desktop" | "tablet" | "mobile";

export function CodexPanel() {
  const codexOpen = useNexus((s) => s.codexOpen);
  const codexCode = useNexus((s) => s.codexCode);
  const codexTitle = useNexus((s) => s.codexTitle);
  const codexView = useNexus((s) => s.codexView);
  const codexViewport = useNexus((s) => s.codexViewport);
  const codexVersions = useNexus((s) => s.codexVersions);
  const codexVersionIndex = useNexus((s) => s.codexVersionIndex);
  const codexFullscreen = useNexus((s) => s.codexFullscreen);

  const setCodexOpen = useNexus((s) => s.setCodexOpen);
  const setCodexView = useNexus((s) => s.setCodexView);
  const setCodexViewport = useNexus((s) => s.setCodexViewport);
  const setCodexVersionIndex = useNexus((s) => s.setCodexVersionIndex);
  const setCodexFullscreen = useNexus((s) => s.setCodexFullscreen);

  const [refreshKey, setRefreshKey] = useState(0);
  const [copied, setCopied] = useState(false);
  const [versionsMenuOpen, setVersionsMenuOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [wrapCode, setWrapCode] = useState(false);
  const [runtimeErrors, setRuntimeErrors] = useState<Array<{ message: string; lineno?: number }>>([]);
  const [highlightedHtml, setHighlightedHtml] = useState<string | null>(null);
  const [isHighlighting, setIsHighlighting] = useState(false);

  const versionsDropdownRef = useRef<HTMLDivElement>(null);

  // Active code based on version selector
  const activeVersion = codexVersions[codexVersionIndex];
  const activeCode = activeVersion?.code ?? codexCode;
  const activeTitle = activeVersion?.title ?? codexTitle ?? "Interactive Web Canvas";

  // Listen for iframe postMessage runtime errors
  useEffect(() => {
    const handleMessage = (e: MessageEvent) => {
      if (e.data && e.data.type === "nexus-codex-error") {
        setRuntimeErrors((prev) => [
          ...prev.slice(-4),
          { message: e.data.message || "Script error", lineno: e.data.lineno },
        ]);
      }
    };
    window.addEventListener("message", handleMessage);
    return () => window.removeEventListener("message", handleMessage);
  }, []);

  // Syntax highlighting for the code viewer
  useEffect(() => {
    if (codexView !== "code") return;
    let alive = true;
    const cached = getCachedHighlight(activeCode, "html");
    if (cached) {
      setHighlightedHtml(cached);
      return;
    }
    setIsHighlighting(true);
    const timer = setTimeout(() => {
      void highlightCode(activeCode, "html")
        .then((out) => {
          if (alive) {
            setHighlightedHtml(out);
            setIsHighlighting(false);
          }
        })
        .catch(() => {
          if (alive) setIsHighlighting(false);
        });
    }, 80);

    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [activeCode, codexView]);

  // Close versions dropdown on outside click
  useEffect(() => {
    if (!versionsMenuOpen) return;
    const onClick = (e: MouseEvent) => {
      if (versionsDropdownRef.current && !versionsDropdownRef.current.contains(e.target as Node)) {
        setVersionsMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", onClick);
    return () => window.removeEventListener("mousedown", onClick);
  }, [versionsMenuOpen]);

  // Keyboard shortcut (Escape exits fullscreen or closes panel if not busy)
  useEffect(() => {
    if (!codexOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (codexFullscreen) {
          e.preventDefault();
          setCodexFullscreen(false);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [codexOpen, codexFullscreen, setCodexFullscreen]);

  if (!codexOpen) return null;

  const sandboxedSrc = buildSandboxHtml(activeCode);
  const lineCount = activeCode ? activeCode.split("\n").length : 0;
  const byteSize = (new Blob([activeCode]).size / 1024).toFixed(1);

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(activeCode);
      setCopied(true);
      pushToast("✓ Canvas HTML copied to clipboard");
      setTimeout(() => setCopied(false), 1800);
    } catch {
      pushToast("Failed to copy code");
    }
  };

  const downloadFile = () => {
    const filename = `${activeTitle.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "") || "canvas"}.html`;
    const blob = new Blob([activeCode], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    pushToast(`✓ Downloaded ${filename}`);
  };

  const openInNewTab = () => {
    const blob = new Blob([sandboxedSrc], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    window.open(url, "_blank");
  };

  const sendFollowUpPrompt = (instruction: string) => {
    const promptText = `In the HTML canvas, please update: ${instruction}`;
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: promptText }));
    pushToast("✓ Piped follow-up instruction into chat");
    // Switch to preview mode so user sees upcoming change
    setCodexView("preview");
  };

  return (
    <aside
      className={`glass relative flex flex-col border-line bg-ink-950/85 backdrop-blur-3xl transition-all duration-300 ${
        codexFullscreen
          ? "fixed inset-0 z-50 h-dvh w-dvw"
          : "h-full w-full min-w-0"
      }`}
      aria-label="Codex Canvas Editor & Preview"
    >
      {/* ── Top Bar ──────────────────────────────────────────────────────── */}
      <div className="flex h-[52px] shrink-0 items-center justify-between border-b border-line bg-ink-950/60 px-4">
        {/* Left: Brand / Title / Version Selector */}
        <div className="flex min-w-0 items-center gap-2.5">
          <div className="grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-gradient-to-br from-[#10b981] via-[#06b6d4] to-[#6366f1] text-white shadow-sm">
            <CanvasGlyph />
          </div>

          <div className="flex min-w-0 flex-col">
            <div className="flex items-center gap-2">
              <h2 className="max-w-[14rem] sm:max-w-[20rem] truncate text-[13px] font-semibold text-frost" title={activeTitle}>
                {activeTitle}
              </h2>

              {/* Version History Pill / Dropdown */}
              <div className="relative" ref={versionsDropdownRef}>
                <button
                  type="button"
                  onClick={() => setVersionsMenuOpen(!versionsMenuOpen)}
                  title="Revision history"
                  className="flex items-center gap-1 rounded-full border border-teal-500/30 bg-teal-500/10 px-2 py-0.5 text-[10.5px] font-mono font-medium text-teal-300 hover:bg-teal-500/20 transition"
                >
                  <span>v{codexVersions.length > 0 ? (codexVersionIndex + 1) : 1}</span>
                  {codexVersions.length > 1 && <span className="text-[8px] opacity-70">▼</span>}
                </button>

                {versionsMenuOpen && codexVersions.length > 0 && (
                  <div className="glass absolute left-0 top-[calc(100%+6px)] z-50 w-56 rounded-xl border border-line p-1 shadow-2xl anim-rise">
                    <div className="px-2.5 py-1.5 text-[10px] font-semibold uppercase tracking-wider text-frost-faint">
                      Revision History
                    </div>
                    <div className="max-h-48 overflow-y-auto space-y-0.5">
                      {codexVersions.map((v, i) => (
                        <button
                          key={v.id}
                          type="button"
                          onClick={() => {
                            setCodexVersionIndex(i);
                            setVersionsMenuOpen(false);
                          }}
                          className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11.5px] transition ${
                            i === codexVersionIndex
                              ? "bg-teal-core/20 text-teal-bright font-medium"
                              : "text-frost-dim hover:bg-panel-soft hover:text-frost"
                          }`}
                        >
                          <span className="font-mono">v{i + 1}</span>
                          <span className="truncate max-w-[110px] text-frost-faint text-[10.5px]">
                            {new Date(v.timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Center: View Mode Switcher (Preview vs Code) */}
        <div className="flex items-center rounded-xl border border-line bg-panel-soft/60 p-0.5">
          <button
            type="button"
            onClick={() => setCodexView("preview")}
            className={`spring-press flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition ${
              codexView === "preview"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            <EyeGlyph />
            <span>Preview</span>
          </button>
          <button
            type="button"
            onClick={() => setCodexView("code")}
            className={`spring-press flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition ${
              codexView === "code"
                ? "bg-teal-core text-white shadow-sm"
                : "text-frost-dim hover:text-frost"
            }`}
          >
            <CodeGlyph />
            <span>Code</span>
          </button>
        </div>

        {/* Right: Actions (Refresh, Viewport, Copy, Popout, Fullscreen, Close) */}
        <div className="flex items-center gap-1 sm:gap-1.5">
          {codexView === "preview" && (
            <>
              {/* Viewport Segmented Control */}
              <div className="hidden sm:flex items-center rounded-lg border border-line bg-panel-soft/50 p-0.5">
                <button
                  type="button"
                  title="Desktop View (100%)"
                  onClick={() => setCodexViewport("desktop")}
                  className={`rounded px-1.5 py-0.5 text-[10.5px] transition ${
                    codexViewport === "desktop" ? "bg-teal-core/20 text-teal-300 font-semibold" : "text-frost-faint hover:text-frost"
                  }`}
                >
                  Desktop
                </button>
                <button
                  type="button"
                  title="Tablet View (768px)"
                  onClick={() => setCodexViewport("tablet")}
                  className={`rounded px-1.5 py-0.5 text-[10.5px] transition ${
                    codexViewport === "tablet" ? "bg-teal-core/20 text-teal-300 font-semibold" : "text-frost-faint hover:text-frost"
                  }`}
                >
                  Tablet
                </button>
                <button
                  type="button"
                  title="Mobile View (375px)"
                  onClick={() => setCodexViewport("mobile")}
                  className={`rounded px-1.5 py-0.5 text-[10.5px] transition ${
                    codexViewport === "mobile" ? "bg-teal-core/20 text-teal-300 font-semibold" : "text-frost-faint hover:text-frost"
                  }`}
                >
                  Mobile
                </button>
              </div>

              {/* Refresh Button */}
              <button
                type="button"
                onClick={() => {
                  setRefreshKey((k) => k + 1);
                  setRuntimeErrors([]);
                }}
                title="Reload preview"
                className="spring-press flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost transition"
              >
                <RefreshGlyph />
              </button>
            </>
          )}

          {/* Copy Button */}
          <button
            type="button"
            onClick={copyCode}
            title="Copy HTML to clipboard"
            className="spring-press flex h-7 items-center gap-1 rounded-lg border border-line bg-panel-soft px-2 text-[11px] text-frost-dim hover:bg-panel-hover hover:text-frost transition"
          >
            {copied ? (
              <>
                <span className="text-mint font-bold">✓</span>
                <span className="hidden md:inline">Copied</span>
              </>
            ) : (
              <>
                <CopyGlyph />
                <span className="hidden md:inline">Copy</span>
              </>
            )}
          </button>

          {/* Open in New Window */}
          <button
            type="button"
            onClick={openInNewTab}
            title="Open standalone page in new tab"
            className="spring-press hidden md:flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost transition"
          >
            <PopoutGlyph />
          </button>

          {/* Download File */}
          <button
            type="button"
            onClick={downloadFile}
            title="Download .html file"
            className="spring-press hidden md:flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost transition"
          >
            <DownloadGlyph />
          </button>

          {/* Fullscreen / Expand */}
          <button
            type="button"
            onClick={() => setCodexFullscreen(!codexFullscreen)}
            title={codexFullscreen ? "Exit full screen (Esc)" : "Expand canvas full width"}
            className="spring-press flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost transition"
          >
            {codexFullscreen ? <CompressGlyph /> : <ExpandGlyph />}
          </button>

          {/* Close Panel Button */}
          <button
            type="button"
            onClick={() => {
              setCodexOpen(false);
              setCodexFullscreen(false);
            }}
            title="Close Canvas"
            className="spring-press flex h-7 w-7 items-center justify-center rounded-lg border border-line bg-panel-soft text-frost-dim hover:bg-ember/20 hover:text-ember transition"
          >
            <CloseGlyph />
          </button>
        </div>
      </div>

      {/* ── Main Canvas View ─────────────────────────────────────────────── */}
      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        {codexView === "preview" ? (
          /* PREVIEW MODE */
          <div className="relative flex h-full w-full flex-col items-center justify-center overflow-auto bg-surface-inset/40 p-2 sm:p-4">
            <div
              className={`relative flex h-full w-full flex-col transition-all duration-300 ${
                codexViewport === "mobile"
                  ? "max-w-[390px] rounded-[36px] border-4 border-slate-700/80 shadow-[0_20px_50px_rgba(0,0,0,0.5)] overflow-hidden"
                  : codexViewport === "tablet"
                    ? "max-w-[768px] rounded-[24px] border-2 border-slate-700/60 shadow-[0_16px_40px_rgba(0,0,0,0.4)] overflow-hidden"
                    : "w-full rounded-[16px] border border-line shadow-sm overflow-hidden"
              }`}
            >
              {/* Mobile device notch simulation */}
              {codexViewport === "mobile" && (
                <div className="flex h-5 w-full items-center justify-center bg-slate-900">
                  <div className="h-3 w-20 rounded-full bg-slate-800" />
                </div>
              )}

              <iframe
                key={refreshKey}
                title={activeTitle}
                srcDoc={sandboxedSrc}
                sandbox="allow-scripts allow-forms allow-modals allow-popups"
                className="h-full w-full flex-1 bg-white dark:bg-[#0c1017] border-0"
              />
            </div>

            {/* Runtime Error Overlay */}
            {runtimeErrors.length > 0 && (
              <div className="absolute bottom-16 left-4 right-4 z-20 rounded-xl border border-ember/40 bg-ember/15 p-3 text-xs text-frost backdrop-blur-md anim-sheet">
                <div className="flex items-center justify-between font-semibold text-ember">
                  <span className="flex items-center gap-1.5">
                    <span>⚠</span>
                    <span>Script Runtime Error ({runtimeErrors.length})</span>
                  </span>
                  <button
                    type="button"
                    onClick={() => setRuntimeErrors([])}
                    className="text-[11px] underline opacity-80 hover:opacity-100"
                  >
                    Dismiss
                  </button>
                </div>
                <div className="mt-1 font-mono text-[11px] text-frost-dim">
                  {runtimeErrors[runtimeErrors.length - 1].message}
                  {runtimeErrors[runtimeErrors.length - 1].lineno ? ` (line ${runtimeErrors[runtimeErrors.length - 1].lineno})` : ""}
                </div>
              </div>
            )}
          </div>
        ) : (
          /* CODE MODE (READ-ONLY EDITOR) */
          <div className="relative flex h-full w-full flex-col overflow-hidden bg-code-surface">
            {/* Editor Sub-Header */}
            <div className="flex h-9 shrink-0 items-center justify-between border-b border-line bg-panel-soft/60 px-4 text-xs">
              <div className="flex items-center gap-2">
                <span className="flex items-center gap-1 rounded-full bg-teal-500/10 border border-teal-500/20 px-2 py-0.5 text-[10px] font-medium text-teal-300">
                  <span>🔒</span>
                  <span>Read-only Editor · Updated by LLM</span>
                </span>
                <span className="text-[11px] text-frost-faint">
                  {lineCount} lines · {byteSize} KB
                </span>
              </div>

              <div className="flex items-center gap-2">
                {/* Search in Code */}
                <input
                  type="text"
                  placeholder="Find in code…"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  className="h-6 w-32 rounded-lg border border-line bg-surface-inset px-2 text-[10.5px] text-frost placeholder:text-frost-faint focus:w-44 focus:outline-none focus:border-teal-core/50 transition-all"
                />

                {/* Wrap Toggle */}
                <button
                  type="button"
                  onClick={() => setWrapCode(!wrapCode)}
                  className={`rounded px-1.5 py-0.5 text-[10.5px] border border-line transition ${
                    wrapCode ? "bg-teal-core/20 text-teal-300 border-teal-core/40" : "bg-panel-soft text-frost-faint hover:text-frost"
                  }`}
                >
                  wrap
                </button>
              </div>
            </div>

            {/* Code Body with Line Numbers */}
            <div className="relative flex-1 overflow-auto p-4 font-mono text-[12px] leading-[1.6]">
              {isHighlighting && !highlightedHtml && (
                <div className="flex items-center gap-2 py-4 text-frost-dim">
                  <Spinner />
                  <span className="text-xs">Formatting syntax…</span>
                </div>
              )}

              {highlightedHtml ? (
                <div
                  className={`[&_pre]:!m-0 [&_pre]:!bg-transparent [&_pre]:!p-0 ${
                    wrapCode ? "[&_pre]:!whitespace-pre-wrap [&_code]:!whitespace-pre-wrap" : ""
                  }`}
                  dangerouslySetInnerHTML={{ __html: highlightedHtml }}
                />
              ) : (
                <pre className={`m-0 text-frost-dim ${wrapCode ? "whitespace-pre-wrap" : "whitespace-pre"}`}>
                  <code>{activeCode}</code>
                </pre>
              )}
            </div>
          </div>
        )}
      </div>

      {/* ── Follow-Up Suggestion Pills (Footer) ─────────────────────────── */}
      <div className="flex shrink-0 flex-col border-t border-line bg-panel-soft/40 px-3 py-2">
        <div className="flex items-center justify-between text-[11px] font-medium text-frost-faint mb-1.5 px-1">
          <span className="flex items-center gap-1.5">
            <span>✨</span>
            <span>Follow-up prompt suggestions:</span>
          </span>
          <span className="text-[10px] opacity-75">Click to refine in chat</span>
        </div>

        <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5 no-scrollbar">
          <FollowUpChip
            icon="🎨"
            label="Modern Dark Theme"
            onClick={() => sendFollowUpPrompt("Switch to an obsidian dark theme with sleek frosted borders and emerald accents")}
          />
          <FollowUpChip
            icon="🔍"
            label="Search & Filters"
            onClick={() => sendFollowUpPrompt("Add a search input and category filter buttons to dynamically slice data")}
          />
          <FollowUpChip
            icon="📱"
            label="Mobile Responsive"
            onClick={() => sendFollowUpPrompt("Optimize CSS layout for mobile screens with collapsible sections and fluid grids")}
          />
          <FollowUpChip
            icon="📊"
            label="KPI Metric Cards"
            onClick={() => sendFollowUpPrompt("Add a top section with 4 key KPI metric cards showing values, icons, and trend indicators")}
          />
          <FollowUpChip
            icon="🧮"
            label="Interactive Calculator"
            onClick={() => sendFollowUpPrompt("Add interactive slider inputs and live calculation formulas that update results on change")}
          />
          <FollowUpChip
            icon="📥"
            label="Print / PDF Ready"
            onClick={() => sendFollowUpPrompt("Add @media print styles and a Print / Export PDF button")}
          />
        </div>
      </div>
    </aside>
  );
}

function FollowUpChip({
  icon,
  label,
  onClick,
}: {
  icon: string;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="spring-press flex shrink-0 items-center gap-1.5 rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[11px] text-frost-dim hover:bg-panel-hover hover:text-frost hover:border-teal-500/30 transition active:scale-95"
    >
      <span>{icon}</span>
      <span className="whitespace-nowrap font-medium">{label}</span>
    </button>
  );
}

// ── Icons ──────────────────────────────────────────────────────────────────

function CanvasGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2" y="2" width="12" height="12" rx="3" stroke="currentColor" strokeWidth="1.4" />
      <path d="M5 2V14" stroke="currentColor" strokeWidth="1.2" strokeOpacity="0.6" />
      <path d="M8 6H11" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      <path d="M8 9H12" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
    </svg>
  );
}

function EyeGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M1.5 8C2.8 4.7 5.2 3 8 3s5.2 1.7 6.5 5c-1.3 3.3-3.7 5-6.5 5s-5.2-1.7-6.5-5Z"
        stroke="currentColor"
        strokeWidth="1.3"
      />
      <circle cx="8" cy="8" r="2.2" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

function CodeGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="m5.5 4.5-3.5 3.5 3.5 3.5m5-7 3.5 3.5-3.5 3.5"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function RefreshGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M2.5 8a5.5 5.5 0 1 0 1.2-3.4M2.5 3.5v3.5h3.5"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CopyGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="5" y="5" width="8.5" height="8.5" rx="2" stroke="currentColor" strokeWidth="1.3" />
      <path d="M3.5 11H3a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1h7a1 1 0 0 1 1 1v0.5" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

function PopoutGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M7 3H3a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V9M10 2h4v4M8 8l6-6" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function DownloadGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M8 2.5v8m0 0 3-3m-3 3-3-3M2.5 13.5h11" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function ExpandGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M2.5 6V2.5H6m4 0h3.5V6m0 4v3.5H10m-4 0H2.5V10" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function CompressGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M5.5 2.5v3H2.5m8-3v3h3m-3 8v-3h3m-8 3v-3H2.5" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function CloseGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="m3.5 3.5 9 9m0-9-9 9" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  );
}
