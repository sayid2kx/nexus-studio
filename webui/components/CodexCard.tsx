"use client";

// Inline chat card for Codex Canvas artifacts (HTML or any supported programming language).
// Provides instant "Open in Canvas / Codex" button, inline preview toggle (for HTML),
// code viewer, download, and copy buttons.

import { memo, useState } from "react";
import { useNexus, pushToast } from "@/lib/store";
import {
  extractTitle,
  extractCodeTitle,
  buildSandboxHtml,
  normalizeLanguage,
  getFileExtension,
  getLanguageDisplayName,
  getLanguageColor,
  parseProjectFiles,
  detectProjectType,
} from "@/lib/codex";
import { CodeCard } from "./Markdown";

export const CodexCard = memo(function CodexCard({
  code,
  language = "html",
}: {
  code: string;
  language?: string;
}) {
  const codexOpen = useNexus((s) => s.codexOpen);
  const currentCodexCode = useNexus((s) => s.codexCode);
  const setCodexCode = useNexus((s) => s.setCodexCode);
  const setCodexOpen = useNexus((s) => s.setCodexOpen);

  const [previewInline, setPreviewInline] = useState(false);
  const [showCode, setShowCode] = useState(false);
  const [copied, setCopied] = useState(false);

  const normLang = normalizeLanguage(language);
  const isHtml = normLang === "html";
  const projectInfo = detectProjectType(code, normLang, language);
  const files = parseProjectFiles(code, normLang);
  const title = isHtml ? extractTitle(code) : extractCodeTitle(code, normLang);
  const lineCount = code ? code.split("\n").length : 0;
  const isCurrentlyActiveInPanel = codexOpen && currentCodexCode === code;
  const langColor = getLanguageColor(normLang);
  const langName = projectInfo.projectType === "django"
    ? `Django Project (${files.length} files)`
    : projectInfo.projectType === "nextjs"
      ? `Next.js App (${files.length} files)`
      : files.length > 1
        ? `${getLanguageDisplayName(normLang)} (${files.length} files)`
        : getLanguageDisplayName(normLang);

  const openInModal = () => {
    setCodexCode(code, title, normLang, isHtml, files);
    if (isHtml) {
      useNexus.getState().setCodexView("preview");
    }
    setCodexOpen(true);
  };

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      pushToast(`✓ Copied ${langName} code to clipboard`);
      setTimeout(() => setCopied(false), 1400);
    } catch {
      pushToast("Failed to copy code");
    }
  };

  const downloadFile = () => {
    const ext = getFileExtension(normLang);
    const filename = `${title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "") || "artifact"}${ext}`;
    const blob = new Blob([code], { type: isHtml ? "text/html;charset=utf-8" : "text/plain;charset=utf-8" });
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
    if (!isHtml) {
      downloadFile();
      return;
    }
    const sandboxed = buildSandboxHtml(code);
    const blob = new Blob([sandboxed], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    window.open(url, "_blank");
  };

  return (
    <div className="group relative my-4 overflow-hidden rounded-[20px] border border-line bg-panel-soft shadow-[0_8px_30px_rgba(0,0,0,0.08)] backdrop-blur-md">
      {/* Canvas Card Header */}
      <div className="flex min-h-11 items-center justify-between gap-2.5 border-b border-line bg-panel-hover px-4 py-2">
        {/* Left: Window Dots & Title */}
        <div className="flex min-w-0 items-center gap-2.5">
          <div className="flex items-center gap-1.5" aria-hidden="true">
            <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f56]/80" />
            <span className="h-2.5 w-2.5 rounded-full bg-[#ffbd2e]/80" />
            <span className="h-2.5 w-2.5 rounded-full bg-[#27c93f]/80" />
          </div>

          <div className="flex items-center gap-1.5">
            <span className="text-teal-bright text-xs">{isHtml ? "🎨" : "💻"}</span>
            <span className="truncate text-[12.5px] font-semibold text-frost" title={title}>
              {title}
            </span>
          </div>

          <span
            className="hidden sm:inline-flex items-center rounded-full border px-2 py-0.2 text-[9.5px] font-mono font-medium"
            style={{
              color: langColor,
              borderColor: `${langColor}40`,
              backgroundColor: `${langColor}18`,
            }}
          >
            {langName}
          </span>
          <span className="hidden sm:inline text-[10.5px] text-frost-faint">
            {lineCount} lines
          </span>
        </div>

        {/* Right: Actions */}
        <div className="flex items-center gap-1.5">
          {/* Main Actions for HTML vs Other Code */}
          {isHtml ? (
            <>
              {/* Quick inline preview toggle */}
              <button
                type="button"
                onClick={() => setPreviewInline(!previewInline)}
                title={previewInline ? "Hide rendered preview" : "Live interactive HTML preview"}
                className={`spring-press flex items-center gap-1.5 rounded-full px-3 py-1 text-[11px] font-semibold transition ${
                  previewInline
                    ? "bg-teal-core text-white shadow-send"
                    : "bg-teal-core/20 border border-teal-core/40 text-teal-bright hover:bg-teal-core/30"
                }`}
              >
                <span>{previewInline ? "Hide Preview" : "👁️ Live Preview"}</span>
              </button>

              {/* Direct Open in New Tab Button */}
              <button
                type="button"
                onClick={openInNewTab}
                title="Open rendered page in a new browser tab"
                className="spring-press flex items-center gap-1.5 rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[10.5px] font-medium text-frost-dim hover:text-frost hover:bg-panel-hover transition"
              >
                <PopoutIcon />
                <span className="hidden sm:inline">Browser Tab</span>
              </button>

              {/* Open in Canvas / Codex Modal */}
              <button
                type="button"
                onClick={openInModal}
                title="Open interactive Codex Canvas workspace"
                className={`spring-press hidden xs:flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[10.5px] font-medium transition ${
                  isCurrentlyActiveInPanel
                    ? "bg-teal-core/25 border-teal-core text-teal-bright"
                    : "border-line bg-panel-soft text-frost-dim hover:text-frost hover:bg-panel-hover"
                }`}
              >
                <CanvasIcon />
                <span>{isCurrentlyActiveInPanel ? "Active ↗" : "Canvas"}</span>
              </button>
            </>
          ) : (
            <button
              type="button"
              onClick={openInModal}
              className={`spring-press flex items-center gap-1.5 rounded-full px-3 py-1 text-[11px] font-semibold transition ${
                isCurrentlyActiveInPanel
                  ? "bg-teal-core/25 border border-teal-core text-teal-bright"
                  : "bg-teal-core text-white shadow-send hover:brightness-110 active:scale-95"
              }`}
            >
              <CanvasIcon />
              <span>{isCurrentlyActiveInPanel ? "Active in Modal ↗" : "🚀 Open in Codex Modal"}</span>
            </button>
          )}

          {/* View code toggle */}
          <button
            type="button"
            onClick={() => setShowCode(!showCode)}
            title={showCode ? "Hide source code" : "View source code"}
            className={`spring-press hidden md:flex items-center gap-1 rounded-full border border-line px-2 py-1 text-[10.5px] transition ${
              showCode ? "bg-teal-core/20 text-teal-bright border-teal-core/40" : "bg-panel-soft text-frost-dim hover:text-frost"
            }`}
          >
            <span>{showCode ? "Hide Code" : "Code"}</span>
          </button>

          {/* Copy button */}
          <button
            type="button"
            onClick={copyCode}
            title={`Copy ${langName} code`}
            className="spring-press flex h-7 w-7 items-center justify-center rounded-full border border-line bg-panel-soft text-frost-dim hover:text-frost transition"
          >
            {copied ? <span className="text-mint text-xs font-bold">✓</span> : <CopyIcon />}
          </button>

          {/* Download button */}
          <button
            type="button"
            onClick={downloadFile}
            title={`Download ${getFileExtension(normLang)}`}
            className="spring-press hidden sm:flex h-6 w-6 items-center justify-center rounded-full border border-line bg-panel-soft text-frost-dim hover:text-frost transition"
          >
            <DownloadIcon />
          </button>
        </div>
      </div>

      {/* Inline Preview (if toggled, HTML only) */}
      {isHtml && previewInline && (
        <div className="relative h-[480px] w-full border-b border-line bg-surface-inset/50 p-2 anim-sheet">
          <iframe
            title={title}
            srcDoc={buildSandboxHtml(code)}
            sandbox="allow-scripts allow-forms allow-modals allow-popups"
            className="h-full w-full rounded-xl border border-line bg-white dark:bg-[#0c1017]"
          />
        </div>
      )}

      {/* Source Code View (if toggled) */}
      {showCode && (
        <div className="border-b border-line">
          <CodeCard code={code} language={normLang} title={title} />
        </div>
      )}

      {/* Hero Quick Banner inside Card if neither preview nor code is expanded */}
      {!previewInline && !showCode && (
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 p-4 text-xs text-frost-dim">
          <div className="flex items-center gap-3">
            <div
              className="grid h-10 w-10 shrink-0 place-items-center rounded-xl border text-lg"
              style={{
                backgroundColor: `${langColor}14`,
                borderColor: `${langColor}35`,
                color: langColor,
              }}
            >
              {isHtml ? "🌐" : "⚡"}
            </div>
            <div>
              <div className="font-medium text-frost text-[13px]">{title}</div>
              <div className="text-frost-faint text-[11px] mt-0.5">
                {isHtml
                  ? "Interactive HTML web page ready to preview inline, open in browser, or edit in canvas."
                  : `Complete production-grade ${langName} module ready to inspect, copy, or download.`}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            {isHtml && (
              <>
                <button
                  type="button"
                  onClick={() => setPreviewInline(true)}
                  className="spring-press flex items-center gap-1.5 rounded-xl bg-teal-core text-white px-3.5 py-2 text-xs font-semibold shadow-send hover:brightness-110 transition active:scale-98"
                >
                  <span>👁️</span>
                  <span>Live Preview</span>
                </button>
                <button
                  type="button"
                  onClick={openInNewTab}
                  className="spring-press flex items-center gap-1.5 rounded-xl bg-panel-soft border border-line px-3 py-2 text-xs font-medium text-frost-dim hover:text-frost transition active:scale-98"
                  title="Open rendered HTML page in a new browser tab"
                >
                  <span>🌐</span>
                  <span>Open in Browser</span>
                </button>
              </>
            )}
            <button
              type="button"
              onClick={openInModal}
              className={`spring-press flex items-center gap-1.5 rounded-xl border px-3.5 py-2 text-xs font-medium transition active:scale-98 ${
                isHtml
                  ? "bg-panel-soft border-line text-frost-dim hover:text-frost"
                  : "bg-teal-core/15 border-teal-core/30 text-teal-bright hover:bg-teal-core/25"
              }`}
            >
              <span>{isHtml ? "🎨 Canvas Editor" : "🚀 Open in Codex Modal"}</span>
              <span>➔</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
});

function CanvasIcon() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2" y="2" width="12" height="12" rx="3" stroke="currentColor" strokeWidth="1.4" />
      <path d="M5 2V14" stroke="currentColor" strokeWidth="1.2" strokeOpacity="0.6" />
      <path d="M8 6H11" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      <path d="M8 9H12" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
    </svg>
  );
}

function PopoutIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M7 3H3a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V9M10 2h4v4M8 8l6-6" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function CopyIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="5" y="5" width="8.5" height="8.5" rx="2" stroke="currentColor" strokeWidth="1.3" />
      <path d="M3.5 11H3a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1h7a1 1 0 0 1 1 1v0.5" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

function DownloadIcon() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path d="M8 2.5v8m0 0 3-3m-3 3-3-3M2.5 13.5h11" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
