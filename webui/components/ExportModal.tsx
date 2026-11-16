"use client";

import { useEffect, useState } from "react";

interface ExportModalProps {
  open: boolean;
  onClose: () => void;
}

export function ExportModal({ open, onClose }: ExportModalProps) {
  const [format, setFormat] = useState<"md" | "html" | "json">("md");
  const [content, setContent] = useState<string>("");
  const [title, setTitle] = useState<string>("Nexus Studio Session");
  const [loading, setLoading] = useState<boolean>(false);
  const [copied, setCopied] = useState<boolean>(false);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (alive) setLoading(true);
    });
    fetch(`/api/export?format=${format}`)
      .then((res) => res.json())
      .then((data) => {
        if (!alive) return;
        if (data.ok) {
          setContent(data.content || "");
          setTitle(data.title || "Nexus Studio Session");
        }
      })
      .catch(() => {
        if (alive) setContent("Failed to load export data.");
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open, format]);

  if (!open) return null;

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(content);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      // ignore
    }
  };

  const handleDownload = () => {
    const ext = format === "html" ? "html" : format === "json" ? "json" : "md";
    const mime =
      format === "html"
        ? "text/html;charset=utf-8"
        : format === "json"
          ? "application/json;charset=utf-8"
          : "text/markdown;charset=utf-8";

    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safeTitle = title.toLowerCase().replace(/[^a-z0-9_-]+/g, "-");
    a.href = url;
    a.download = `${safeTitle || "nexus-studio-session"}.${ext}`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass w-full max-w-3xl max-h-[85vh] flex flex-col rounded-2xl border border-line shadow-2xl overflow-hidden anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-3 px-4 sm:px-6 py-3.5 border-b border-line bg-panel-soft/60">
          <div className="flex items-center gap-2.5">
            <span className="text-xl">💾</span>
            <div>
              <h2 className="text-[14px] sm:text-base font-semibold text-frost">Export Session Transcript</h2>
              <p className="text-[11px] sm:text-xs text-frost-dim">Save your conversation as Markdown, standalone HTML, or JSON</p>
            </div>
          </div>

          {/* Format Tabs */}
          <div className="flex items-center gap-1 p-1 bg-surface-inset rounded-xl border border-line overflow-x-auto no-scrollbar">
            <button
              type="button"
              onClick={() => setFormat("md")}
              className={`px-3 py-1 text-xs font-medium rounded-lg transition-all shrink-0 ${
                format === "md"
                  ? "bg-teal-core text-white shadow-sm font-semibold"
                  : "text-frost-dim hover:text-frost"
              }`}
            >
              Markdown (.md)
            </button>
            <button
              type="button"
              onClick={() => setFormat("html")}
              className={`px-3 py-1 text-xs font-medium rounded-lg transition-all shrink-0 ${
                format === "html"
                  ? "bg-teal-core text-white shadow-sm font-semibold"
                  : "text-frost-dim hover:text-frost"
              }`}
            >
              Styled Web (.html)
            </button>
            <button
              type="button"
              onClick={() => setFormat("json")}
              className={`px-3 py-1 text-xs font-medium rounded-lg transition-all shrink-0 ${
                format === "json"
                  ? "bg-teal-core text-white shadow-sm font-semibold"
                  : "text-frost-dim hover:text-frost"
              }`}
            >
              Raw Data (.json)
            </button>
          </div>
        </div>

        {/* Code / Content Preview */}
        <div className="flex-1 overflow-auto p-4 bg-surface-inset font-mono text-xs text-frost select-all whitespace-pre-wrap leading-relaxed">
          {loading ? (
            <div className="flex items-center justify-center py-20 text-frost-faint">
              Generating {format.toUpperCase()} export...
            </div>
          ) : (
            content
          )}
        </div>

        {/* Footer actions */}
        <div className="flex flex-wrap items-center justify-between gap-2.5 px-4 sm:px-6 py-2.5 border-t border-line bg-panel-soft/60">
          <span className="text-[11px] sm:text-xs text-frost-faint">
            {content.length.toLocaleString()} characters · {content.split("\n").length} lines
          </span>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleCopy}
              className="spring-press px-3.5 py-1.5 text-xs font-medium rounded-lg border border-line bg-panel-soft hover:bg-panel-hover text-frost transition-colors flex items-center gap-1.5"
            >
              {copied ? "✓ Copied!" : "📋 Copy"}
            </button>
            <button
              type="button"
              onClick={handleDownload}
              className="spring-press px-3.5 py-1.5 text-xs font-semibold rounded-lg bg-teal-core hover:brightness-110 text-white transition-colors shadow-sm flex items-center gap-1.5"
            >
              📥 Download
            </button>
            <button
              type="button"
              onClick={onClose}
              className="spring-press px-3 py-1.5 text-xs text-frost-dim hover:text-frost transition-colors"
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
