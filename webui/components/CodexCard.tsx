"use client";

// Inline chat card for Codex Canvas artifacts (HTML or any supported programming language).
// Provides instant "Open in Canvas / Codex" button, inline preview toggle (for HTML),
// code viewer, download, and copy buttons.

import { memo, useState } from "react";
import { Layout, ExternalLink, Code2, Download, Copy, Check } from "lucide-react";
import { useNexus, pushToast } from "@/lib/store";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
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
      pushToast(`Copied ${langName} code to clipboard`);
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
    pushToast(`Downloaded ${filename}`);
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
    <div className="group relative my-4 overflow-hidden rounded-xl border border-line bg-surface-1 shadow-sm transition-all hover:border-line-strong">
      {/* Canvas Card Header */}
      <div className="flex min-h-11 items-center justify-between gap-3 border-b border-line bg-surface-2 px-4 py-2">
        {/* Left: Icon & Title */}
        <div className="flex min-w-0 items-center gap-2">
          <span className="grid h-6 w-6 place-items-center rounded-md bg-surface-3 text-fg-muted">
            <Layout className="h-3.5 w-3.5 text-live" />
          </span>

          <span className="truncate text-xs font-semibold text-fg" title={title}>
            {title}
          </span>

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
          <Badge variant="secondary" className="hidden sm:inline-flex text-[10.5px]">
            {lineCount} lines
          </Badge>
        </div>

        {/* Right: Actions */}
        <div className="flex items-center gap-1.5">
          {/* Main "Expand Canvas" Button */}
          <Button
            type="button"
            variant={isCurrentlyActiveInPanel ? "secondary" : "default"}
            size="sm"
            onClick={openInModal}
            className="h-7 text-xs gap-1.5"
          >
            <Layout className="h-3.5 w-3.5" />
            <span>{isCurrentlyActiveInPanel ? "Active in canvas" : "Expand canvas"}</span>
          </Button>

          {/* Quick inline preview toggle - only shown when canvas preview is already expanded */}
          {isHtml && previewInline && (
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => setPreviewInline(false)}
              title="Collapse preview"
              className="h-7 px-2.5 text-xs font-medium"
            >
              <span>Hide preview</span>
            </Button>
          )}

          {/* View code toggle */}
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => setShowCode(!showCode)}
            title={showCode ? "Hide source code" : "View source code"}
            className="hidden md:flex h-7 px-2.5 text-xs"
          >
            <span>{showCode ? "Hide code" : "Code"}</span>
          </Button>

          {/* Copy button */}
          <Button
            type="button"
            variant="secondary"
            size="icon-sm"
            onClick={copyCode}
            title={`Copy ${langName} code`}
            className="h-7 w-7 text-fg-subtle hover:text-fg"
          >
            {copied ? <Check className="h-3.5 w-3.5 text-ok" /> : <Copy className="h-3.5 w-3.5" />}
          </Button>

          {/* Download button */}
          <Button
            type="button"
            variant="secondary"
            size="icon-sm"
            onClick={downloadFile}
            title={`Download ${getFileExtension(normLang)}`}
            className="hidden sm:flex h-7 w-7 text-fg-subtle hover:text-fg"
          >
            <Download className="h-3.5 w-3.5" />
          </Button>
        </div>
      </div>

      {/* Inline Preview (if toggled, HTML only) */}
      {isHtml && previewInline && (
        <div className="relative h-[480px] w-full border-b border-line bg-surface-2/40 p-3 anim-sheet">
          <div className="flex justify-end pb-1.5 px-1">
            <button
              type="button"
              onClick={openInNewTab}
              className="flex items-center gap-1.5 text-xs font-medium text-live hover:underline"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              <span>Open in browser tab</span>
            </button>
          </div>
          <iframe
            title={title}
            srcDoc={buildSandboxHtml(code)}
            sandbox="allow-scripts allow-forms allow-modals allow-popups"
            className="h-[calc(100%-28px)] w-full rounded-lg border border-line bg-surface-1"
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
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 p-4 text-xs text-fg-muted">
          <div className="flex items-center gap-3">
            <div
              className="grid h-9 w-9 shrink-0 place-items-center rounded-lg border"
              style={{
                backgroundColor: `${langColor}14`,
                borderColor: `${langColor}35`,
                color: langColor,
              }}
            >
              <Code2 className="h-4 w-4" />
            </div>
            <div>
              <div className="font-medium text-fg text-xs">{title}</div>
              <div className="text-fg-subtle text-[11px] mt-0.5">
                {isHtml
                  ? "Interactive HTML document. Click to open in Canvas."
                  : `Production-grade ${langName} artifact ready to inspect, copy, or download.`}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <Button
              type="button"
              variant="default"
              size="sm"
              onClick={openInModal}
              className="gap-1.5"
            >
              <Layout className="h-3.5 w-3.5" />
              <span>{isCurrentlyActiveInPanel ? "Active in canvas" : "Expand canvas"}</span>
            </Button>
          </div>
        </div>
      )}
    </div>
  );
});
