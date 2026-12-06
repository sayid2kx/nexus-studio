"use client";

import { useEffect, useMemo, useState } from "react";
import {
  ArrowLeft,
  Check,
  Copy,
  Globe,
  Paperclip,
  WrapText,
  X,
} from "lucide-react";
import { api } from "@/lib/api";
import {
  formatFileSize,
  splitMiddleTruncatedPath,
  toWorkspaceRelativePath,
} from "@/lib/files";
import { getCachedHighlight, highlightCode } from "@/lib/highlighter";
import { pushToast, useNexus } from "@/lib/store";
import { languageFromPath } from "./Markdown";
import { FileGlyph } from "./FileTree";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { openHtmlInNewTab } from "@/lib/codex";

const MAX_PREVIEW_LINES = 10_000;
const MAX_SHIKI_LINES = 4_000;

export default function FilePreviewView() {
  const filePath = useNexus((x) => x.previewFilePath);
  const knownSize = useNexus((x) => x.previewFileSize);
  const fromFilesPanel = useNexus((x) => x.previewFromFilesPanel);
  const sidePanelTab = useNexus((x) => x.sidePanelTab);
  const openSidePanel = useNexus((x) => x.openSidePanel);
  const closeFilePreview = useNexus((x) => x.closeFilePreview);
  const workspaceRoot = useNexus((x) => x.session?.cwd ?? x.welcome?.cwd ?? null);

  const [content, setContent] = useState("");
  const [totalLines, setTotalLines] = useState<number | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [wrap, setWrap] = useState(false);
  const [copiedPath, setCopiedPath] = useState(false);
  const [attachedFlash, setAttachedFlash] = useState(false);
  const [highlighted, setHighlighted] = useState<{
    path: string;
    content: string;
    html: string;
  } | null>(null);

  useEffect(() => {
    if (!filePath) return;
    let alive = true;
    queueMicrotask(() => {
      if (!alive) return;
      setLoading(true);
      setError(null);
      setContent("");
      setTotalLines(null);
      setHighlighted(null);
    });

    api
      .fileRead(filePath, MAX_PREVIEW_LINES, 1)
      .then((res) => {
        if (!alive) return;
        if (res.ok) {
          setContent(res.content ?? "");
          setTotalLines(res.totalLines ?? null);
        } else {
          setError(res.error || "Could not read file");
        }
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });

    return () => {
      alive = false;
    };
  }, [filePath]);

  const lang = useMemo(() => (filePath ? languageFromPath(filePath) : "text"), [filePath]);

  const lines = useMemo(() => {
    if (!content) return [];
    return content.split("\n");
  }, [content]);

  useEffect(() => {
    if (!filePath || !content || loading || error) return;
    if (lines.length > MAX_SHIKI_LINES) return;

    const cached = getCachedHighlight(content, lang);
    if (cached) {
      queueMicrotask(() => {
        setHighlighted({ path: filePath, content, html: cached });
      });
      return;
    }

    let alive = true;
    const timer = window.setTimeout(() => {
      void highlightCode(content, lang).then((html) => {
        if (alive && html) {
          setHighlighted({ path: filePath, content, html });
        }
      });
    }, 30);

    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [filePath, content, lang, loading, error, lines.length]);

  if (!filePath) return null;

  const relPath = toWorkspaceRelativePath(filePath, workspaceRoot);
  const { dirPrefix, fileName } = splitMiddleTruncatedPath(relPath);
  const computedBytes = knownSize ?? (content ? new Blob([content]).size : 0);
  const sizeLabel = formatFileSize(computedBytes);
  const lineCount = totalLines ?? (content ? lines.length : 0);
  const isHtmlPreviewable = /\.(html?|svg)$/i.test(filePath);

  const highlightHtml =
    highlighted?.path === filePath && highlighted.content === content
      ? highlighted.html
      : null;

  const handleCopyPath = async () => {
    try {
      await navigator.clipboard.writeText(relPath);
      setCopiedPath(true);
      pushToast("Copied file path");
      window.setTimeout(() => setCopiedPath(false), 1500);
    } catch {
      pushToast("Could not copy file path", "error");
    }
  };

  const handleAttach = () => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: `@${relPath} ` }));
    setAttachedFlash(true);
    pushToast(`Attached @${relPath}`);
    window.setTimeout(() => setAttachedFlash(false), 1500);
  };

  const handleBackToFiles = () => {
    closeFilePreview();
    openSidePanel("files");
  };

  return (
    <section
      aria-label={`File preview: ${relPath}`}
      className="flex min-h-0 flex-1 flex-col overflow-hidden bg-surface-1"
    >
      {/* Sticky Preview Header */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-line bg-surface-2/70 px-3 py-2 sm:px-5">
        {/* Left: Back (on mobile/drill-in), File glyph, Middle-truncated path, Copy path */}
        <div className="flex min-w-0 flex-1 items-center gap-1.5 sm:gap-2">
          {(fromFilesPanel || sidePanelTab !== "files") && (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={handleBackToFiles}
              aria-label="Back to file tree"
              title="Back to file tree"
              className={`h-7 pointer-coarse:h-8 shrink-0 gap-1 px-2 text-xs text-fg-muted hover:text-fg ${
                fromFilesPanel ? "" : "xl:hidden"
              }`}
            >
              <ArrowLeft size={14} strokeWidth={1.6} />
              <span>Files</span>
            </Button>
          )}

          <FileGlyph name={fileName || relPath} />

          <Tooltip>
            <TooltipTrigger asChild>
              <div
                tabIndex={0}
                aria-label={relPath}
                className="flex min-h-6 min-w-0 flex-1 items-center rounded px-1 py-0.5 font-mono text-xs font-medium text-fg focus-visible:outline-2 focus-visible:outline-live pointer-coarse:min-h-7"
              >
                {dirPrefix ? (
                  <>
                    <span className="min-w-0 truncate text-fg-muted">{dirPrefix}</span>
                    <span className="max-w-[65%] shrink-0 truncate text-fg">{fileName}</span>
                  </>
                ) : (
                  <span className="min-w-0 truncate text-fg">{fileName}</span>
                )}
              </div>
            </TooltipTrigger>
            <TooltipContent side="bottom" className="max-w-md break-all font-mono text-[11px]">
              {relPath}
            </TooltipContent>
          </Tooltip>

          <button
            type="button"
            onClick={() => void handleCopyPath()}
            aria-label={copiedPath ? "Path copied" : "Copy file path"}
            title="Copy path"
            className="flex h-7 w-7 pointer-coarse:h-8 pointer-coarse:w-8 shrink-0 items-center justify-center rounded-md border border-line bg-surface-1 text-fg-muted hover:bg-surface-3 hover:text-fg transition"
          >
            {copiedPath ? (
              <Check size={13} className="text-ok" />
            ) : (
              <Copy size={13} strokeWidth={1.6} />
            )}
          </button>
        </div>

        {/* Right: Size + line count, Wrap toggle, HTML preview, Sticky Attach, Close */}
        <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
          {!loading && !error && (
            <span className="hidden md:inline-flex items-center rounded-md border border-line bg-surface-1 px-2 py-1 font-mono text-2xs tabular-nums text-fg-muted">
              {sizeLabel} · {lineCount.toLocaleString()} {lineCount === 1 ? "line" : "lines"}
            </span>
          )}

          <button
            type="button"
            onClick={() => setWrap((w) => !w)}
            aria-pressed={wrap}
            title={wrap ? "Disable line wrapping" : "Wrap long lines"}
            aria-label={wrap ? "Disable line wrapping" : "Wrap long lines"}
            className={`flex h-7 pointer-coarse:h-8 items-center gap-1.5 rounded-md border px-2 text-xs font-medium transition ${
              wrap
                ? "border-live bg-live-soft text-live"
                : "border-line bg-surface-1 text-fg-muted hover:bg-surface-3 hover:text-fg"
            }`}
          >
            <WrapText size={13} strokeWidth={1.6} />
            <span className="hidden sm:inline">{wrap ? "Wrap" : "No wrap"}</span>
          </button>

          {isHtmlPreviewable && content && !loading && !error && (
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => openHtmlInNewTab(content)}
              title="Preview rendered HTML in a new browser tab"
              className="hidden sm:inline-flex h-7 pointer-coarse:h-8 gap-1.5 text-xs"
            >
              <Globe size={13} />
              <span className="hidden lg:inline">Browser</span>
            </Button>
          )}

          {/* Always visible sticky Attach action */}
          <Button
            type="button"
            variant="default"
            size="sm"
            onClick={handleAttach}
            className="h-7 pointer-coarse:h-8 shrink-0 gap-1.5 px-2.5 text-xs font-medium"
          >
            {attachedFlash ? (
              <Check size={13} className="text-primary-fg" />
            ) : (
              <Paperclip size={13} />
            )}
            <span>{attachedFlash ? "Attached" : "Attach"}</span>
          </Button>

          <button
            type="button"
            onClick={closeFilePreview}
            aria-label="Close file preview"
            title="Back to chat (Esc)"
            className="flex h-7 w-7 pointer-coarse:h-8 pointer-coarse:w-8 shrink-0 items-center justify-center rounded-md text-fg-muted hover:bg-surface-3 hover:text-fg transition"
          >
            <X size={15} strokeWidth={1.6} />
          </button>
        </div>
      </div>

      {/* Compact mobile metadata bar */}
      {!loading && !error && (
        <div className="flex md:hidden shrink-0 items-center justify-between border-b border-line bg-surface-1 px-3 py-1 font-mono text-2xs tabular-nums text-fg-subtle">
          <span>{lang}</span>
          <span>
            {sizeLabel} · {lineCount.toLocaleString()} {lineCount === 1 ? "line" : "lines"}
          </span>
        </div>
      )}

      {/* Partial-read notice for very large files */}
      {totalLines !== null && totalLines > lines.length && (
        <div className="shrink-0 border-b border-line bg-attn-soft px-4 py-1.5 text-xs text-attn">
          Showing first {lines.length.toLocaleString()} of {totalLines.toLocaleString()} lines.
        </div>
      )}

      {/* Independent Scrollable Code Body */}
      <div className="min-h-0 flex-1 overflow-auto overscroll-contain bg-surface-1 select-text">
        {loading ? (
          <div className="flex h-full items-center justify-center p-8 text-xs text-fg-subtle">
            Loading file content…
          </div>
        ) : error ? (
          <div className="p-6">
            <div role="alert" className="rounded-xl border border-err/30 bg-err-soft p-4 text-xs text-err">
              {error}
            </div>
          </div>
        ) : !content ? (
          <div className="flex h-full items-center justify-center p-8 text-xs text-fg-subtle">
            This file is empty.
          </div>
        ) : highlightHtml ? (
          <div
            className={`nexus-code-viewer text-fg ${wrap ? "is-wrapped" : ""}`}
            dangerouslySetInnerHTML={{ __html: highlightHtml }}
          />
        ) : (
          <div className={`nexus-code-viewer text-fg ${wrap ? "is-wrapped" : ""}`}>
            <pre>
              <code>
                {lines.map((line, i) => (
                  <span key={i} className="line">
                    {line}
                  </span>
                ))}
              </code>
            </pre>
          </div>
        )}
      </div>
    </section>
  );
}
