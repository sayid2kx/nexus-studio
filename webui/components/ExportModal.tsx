"use client";

import { useEffect, useState } from "react";
import { pushToast } from "@/lib/store";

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
    setContent("");
    setCopied(false);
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
    pushToast(`✓ Downloaded ${a.download}`);
  };

  const formats = [
    { id: "md" as const, label: "Markdown", icon: "📝", desc: "Plain text, ideal for notes" },
    { id: "html" as const, label: "Styled Web", icon: "🖼️", desc: "Standalone HTML with transcript styling" },
    { id: "json" as const, label: "Raw Data", icon: "🔢", desc: "Full transcript as JSON" },
  ];

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Export session transcript"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass glass-card w-full max-w-3xl max-h-[85vh] flex flex-col rounded-[26px] shadow-2xl anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line bg-panel-soft/40 px-6 py-4 sm:px-7">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[13px] bg-teal-bright/12 text-[18px] text-teal-bright">
            💾
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold tracking-[-0.02em] text-frost">Export Session Transcript</h2>
            <p className="mt-0.5 text-[11.5px] text-frost-dim">Save your conversation as Markdown, styled Web, or JSON</p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close export"
            className="grid h-8 w-8 shrink-0 place-items-center rounded-full text-frost-dim transition hover:bg-panel-soft hover:text-frost"
          >
            ✕
          </button>
        </div>

        {/* Format cards */}
        <div className="grid gap-2.5 px-6 py-4 sm:grid-cols-3">
          {formats.map((f) => {
            const active = f.id === format;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => setFormat(f.id)}
                aria-pressed={active}
                className={`spring-press flex flex-col gap-1.5 rounded-[14px] border px-4 py-3.5 text-left transition ${
                  active
                    ? "border-teal-bright/50 bg-teal-bright/10 shadow-sm ring-1 ring-teal-bright/25"
                    : "border-line bg-panel-soft hover:bg-panel-hover hover:border-teal-bright/30"
                }`}
              >
                <span className="text-[17px]">{f.icon}</span>
                <span className="text-[12.5px] font-semibold text-frost">{f.label}</span>
                <span className="text-[10.5px] text-frost-faint">{f.desc}</span>
              </button>
            );
          })}
        </div>

        {/* Preview */}
        <div className="flex-1 overflow-auto border-t border-line bg-surface-inset p-4 font-mono text-xs text-frost select-all whitespace-pre-wrap leading-relaxed">
          {loading ? (
            <div className="flex items-center justify-center py-16 text-frost-faint">
              Generating {format.toUpperCase()} export…
            </div>
          ) : content ? (
            <code>{content}</code>
          ) : (
            <div className="flex items-center justify-center py-16 text-frost-faint">No content yet</div>
          )}
        </div>

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line bg-panel-soft/40 px-6 py-3">
          <span className="text-[11.5px] text-frost-faint tabular-nums">
            {content.length.toLocaleString()} characters · {content.split("\n").length} lines
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleCopy}
              className="spring-press flex items-center gap-1.5 rounded-[12px] border border-line bg-panel-soft px-4 py-2 text-[12px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            >
              <CopyGlyph />
              {copied ? <span className="text-mint font-semibold">✓ Copied</span> : "Copy"}
            </button>
            <button
              type="button"
              onClick={handleDownload}
              disabled={!content}
              className="spring-press flex items-center gap-1.5 rounded-[12px] bg-teal-bright px-4 py-2 text-[12px] font-semibold text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
            >
              <DownloadGlyph />
              Download
            </button>
            <button
              type="button"
              onClick={onClose}
              className="spring-press rounded-[12px] border border-line bg-panel-soft px-4 py-2 text-[12px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function CopyGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="3" y="3" width="9" height="11" rx="2" />
      <path d="m13.5 12v2.5a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1h1.5" />
    </svg>
  );
}

function DownloadGlyph() {
  return (
    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M8 2.5v8.5M8 10.5l3-3M3 10v2a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-2" />
    </svg>
  );
}
