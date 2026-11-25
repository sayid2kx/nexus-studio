"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import { buildSandboxHtml } from "@/lib/codex";
import { appendCappedLog, useSandboxBridge, type SandboxEvent } from "@/lib/useSandboxBridge";
import { Monitor, Tablet, Smartphone, Terminal, Code2, Eye, Copy, Check, RotateCw, Square } from "lucide-react";

interface PanelLogEntry {
  level: "log" | "info" | "warn" | "error";
  text: string;
}

export default function CodexPanelView() {
  const codexCode = useNexus((s) => s.codexCode);
  const codexTitle = useNexus((s) => s.codexTitle) || "Canvas";
  const codexFiles = useNexus((s) => s.codexFiles);
  const codexActiveFileIndex = useNexus((s) => s.codexActiveFileIndex);
  const setCodexActiveFileIndex = useNexus((s) => s.setCodexActiveFileIndex);
  const updateCodexActiveFileContent = useNexus((s) => s.updateCodexActiveFileContent);

  const [view, setView] = useState<"preview" | "code">("preview");
  const [viewport, setViewport] = useState<"desktop" | "tablet" | "mobile">("desktop");
  const [consoleOpen, setConsoleOpen] = useState(false);
  const [consoleLogs, setConsoleLogs] = useState<PanelLogEntry[]>([]);
  const [copied, setCopied] = useState(false);
  const [previewStopped, setPreviewStopped] = useState(false);
  const [reloadSeq, setReloadSeq] = useState(0);
  const iframeRef = useRef<HTMLIFrameElement>(null);

  useSandboxBridge(iframeRef, (ev: SandboxEvent) => {
    if (ev.type === "console") {
      setConsoleLogs((prev) => appendCappedLog(prev, { level: ev.level, text: ev.text }));
    } else if (ev.type === "error") {
      setConsoleLogs((prev) =>
        appendCappedLog(prev, {
          level: "error",
          text: ev.lineno ? `${ev.message} (line ${ev.lineno})` : ev.message,
        }),
      );
    } else if (ev.type === "navigation") {
      setConsoleLogs((prev) =>
        appendCappedLog(prev, { level: "warn", text: `Blocked navigation: ${ev.href}` }),
      );
    }
  });

  const activeFile = codexFiles?.[codexActiveFileIndex];
  const activeCode = activeFile ? activeFile.content : codexCode;
  const [debouncedCode, setDebouncedCode] = useState(activeCode);

  useEffect(() => {
    const t = window.setTimeout(() => setDebouncedCode(activeCode), 250);
    return () => window.clearTimeout(t);
  }, [activeCode]);

  const sandboxHtml = useMemo(() => {
    if (previewStopped) {
      return '<!DOCTYPE html><html><body style="font-family:sans-serif;padding:20px;color:#888">Preview stopped. Click Reload to resume.</body></html>';
    }
    return buildSandboxHtml(debouncedCode || "");
  }, [debouncedCode, previewStopped]);

  const handleCopy = () => {
    void navigator.clipboard.writeText(activeCode).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
      pushToast("Code copied to clipboard");
    });
  };

  const viewportWidth =
    viewport === "mobile" ? "max-w-[360px]" : viewport === "tablet" ? "max-w-[768px]" : "w-full";

  return (
    <div className="flex h-full min-h-0 flex-col bg-surface-1">
      {/* 40px Header (Guideline Section 12) */}
      <div className="flex h-10 shrink-0 items-center justify-between border-b border-line px-3 bg-surface-2/50 text-xs">
        {/* Left: File tabs */}
        <div className="flex items-center gap-1 overflow-x-auto no-scrollbar">
          {codexFiles && codexFiles.length > 0 ? (
            codexFiles.map((f, idx) => (
              <button
                key={f.path}
                onClick={() => setCodexActiveFileIndex(idx)}
                className={`h-6 px-2 rounded font-mono text-2xs transition ${
                  codexActiveFileIndex === idx
                    ? "bg-surface-1 text-fg font-medium border border-line shadow-sm"
                    : "text-fg-muted hover:text-fg hover:bg-surface-3"
                }`}
              >
                {f.name}
              </button>
            ))
          ) : (
            <span className="font-mono text-2xs text-fg-muted font-medium truncate max-w-[120px]">
              {codexTitle}
            </span>
          )}
        </div>

        {/* Center: Segmented Viewport Switch (Desktop, Tablet, Mobile) */}
        {view === "preview" && (
          <div className="flex h-6 items-center rounded border border-line bg-surface-3 p-0.5">
            <button
              onClick={() => setViewport("desktop")}
              className={`p-1 rounded ${
                viewport === "desktop" ? "bg-surface-1 text-fg" : "text-fg-subtle hover:text-fg"
              }`}
              title="Desktop view"
            >
              <Monitor size={12} strokeWidth={1.5} />
            </button>
            <button
              onClick={() => setViewport("tablet")}
              className={`p-1 rounded ${
                viewport === "tablet" ? "bg-surface-1 text-fg" : "text-fg-subtle hover:text-fg"
              }`}
              title="Tablet view"
            >
              <Tablet size={12} strokeWidth={1.5} />
            </button>
            <button
              onClick={() => setViewport("mobile")}
              className={`p-1 rounded ${
                viewport === "mobile" ? "bg-surface-1 text-fg" : "text-fg-subtle hover:text-fg"
              }`}
              title="Mobile view"
            >
              <Smartphone size={12} strokeWidth={1.5} />
            </button>
          </div>
        )}

        {/* Right: View & Console Toggles */}
        <div className="flex items-center gap-1.5">
          <div className="flex h-6 items-center rounded border border-line bg-surface-3 p-0.5">
            <button
              onClick={() => setView("preview")}
              className={`flex items-center gap-1 px-1.5 py-0.5 rounded text-2xs ${
                view === "preview" ? "bg-surface-1 text-fg font-medium" : "text-fg-subtle hover:text-fg"
              }`}
            >
              <Eye size={11} strokeWidth={1.5} />
              <span>Preview</span>
            </button>
            <button
              onClick={() => setView("code")}
              className={`flex items-center gap-1 px-1.5 py-0.5 rounded text-2xs ${
                view === "code" ? "bg-surface-1 text-fg font-medium" : "text-fg-subtle hover:text-fg"
              }`}
            >
              <Code2 size={11} strokeWidth={1.5} />
              <span>Code</span>
            </button>
          </div>

          <button
            type="button"
            onClick={() => setPreviewStopped(true)}
            className={`p-1 rounded border transition ${
              previewStopped
                ? "border-err/40 bg-err-soft text-err"
                : "border-line text-fg-subtle hover:text-fg hover:bg-surface-3"
            }`}
            title="Stop preview scripts"
            aria-label="Stop preview"
          >
            <Square size={12} strokeWidth={1.5} />
          </button>

          <button
            type="button"
            onClick={() => {
              setPreviewStopped(false);
              setReloadSeq((s) => s + 1);
            }}
            className="p-1 rounded border border-line text-fg-subtle hover:text-fg hover:bg-surface-3 transition"
            title="Reload preview"
            aria-label="Reload preview"
          >
            <RotateCw size={12} strokeWidth={1.5} />
          </button>

          <button
            onClick={() => setConsoleOpen(!consoleOpen)}
            className={`p-1 rounded border transition ${
              consoleOpen
                ? "border-live bg-live-soft text-live"
                : "border-line text-fg-subtle hover:text-fg hover:bg-surface-3"
            }`}
            title="Toggle Console drawer"
          >
            <Terminal size={12} strokeWidth={1.5} />
          </button>

          <button
            onClick={handleCopy}
            className="p-1 rounded border border-line text-fg-subtle hover:text-fg hover:bg-surface-3 transition"
            title="Copy source code"
          >
            {copied ? <Check size={12} className="text-ok" /> : <Copy size={12} strokeWidth={1.5} />}
          </button>
        </div>
      </div>

      {/* Main Canvas Frame: 12px radius with a hairline (Section 12) */}
      <div className="flex-1 min-h-0 flex flex-col p-3 bg-surface-2/30">
        <div className="flex-1 min-h-0 rounded-xl border border-line bg-surface-1 overflow-hidden relative flex flex-col items-center justify-center">
          {view === "preview" ? (
            <div className={`h-full ${viewportWidth} transition-all duration-200 bg-white`}>
              <iframe
                key={reloadSeq}
                ref={iframeRef}
                title="Codex Canvas Sandbox"
                srcDoc={sandboxHtml}
                sandbox="allow-scripts allow-modals allow-forms"
                className="h-full w-full border-0"
              />
            </div>
          ) : (
            <div className="h-full w-full overflow-auto p-4 font-mono text-xs leading-relaxed bg-surface-1 text-fg">
              <textarea
                value={activeCode}
                onChange={(e) => updateCodexActiveFileContent(e.target.value)}
                className="h-full w-full resize-none bg-transparent font-mono text-xs text-fg outline-none"
                spellCheck={false}
              />
            </div>
          )}
        </div>

        {/* Console: Collapsible Bottom Drawer (Section 12) */}
        {consoleOpen && (
          <div className="mt-2 h-32 shrink-0 rounded-xl border border-line bg-surface-1 p-2.5 font-mono text-2xs flex flex-col">
            <div className="flex items-center justify-between border-b border-line pb-1 text-fg-subtle">
              <span>Console output</span>
              <button
                onClick={() => setConsoleLogs([])}
                className="text-2xs hover:text-fg"
              >
                Clear
              </button>
            </div>
            <div className="flex-1 overflow-y-auto pt-1 space-y-1 text-fg-muted">
              {consoleLogs.length === 0 ? (
                <div className="text-fg-subtle italic">No log messages</div>
              ) : (
                consoleLogs.map((log, i) => (
                  <div
                    key={i}
                    className={
                      log.level === "error"
                        ? "text-err"
                        : log.level === "warn"
                          ? "text-attn"
                          : "text-fg-muted"
                    }
                  >
                    <span className="mr-1.5 opacity-60">[{log.level}]</span>
                    {log.text}
                  </div>
                ))
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
