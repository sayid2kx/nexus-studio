"use client";

import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import type { SignedEnvelopeWire } from "@/types/wire";
import { Download, FileText, Globe, Code, ShieldCheck, Check, X } from "lucide-react";

interface ExportModalProps {
  open: boolean;
  onClose: () => void;
}

export function ExportModal({ open, onClose }: ExportModalProps) {
  const [format, setFormat] = useState<"md" | "html" | "json">("md");
  const [signPqc, setSignPqc] = useState<boolean>(true);
  const [content, setContent] = useState<string>("");
  const [title, setTitle] = useState<string>("Nexus Studio Session");
  const [sha3Digest, setSha3Digest] = useState<string>("");
  const [signature, setSignature] = useState<SignedEnvelopeWire | null>(null);
  const [loading, setLoading] = useState<boolean>(false);
  const [copied, setCopied] = useState<boolean>(false);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (!alive) return;
      setContent("");
      setSha3Digest("");
      setSignature(null);
      setCopied(false);
      setLoading(true);
    });
    api
      .exportSession(format, signPqc)
      .then((data) => {
        if (!alive) return;
        if (data.ok) {
          setContent(data.content || "");
          setTitle(data.title || "Nexus Studio Session");
          setSha3Digest(data.sha3_256 || "");
          setSignature(data.signature ?? null);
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
  }, [open, format, signPqc]);

  if (!open) return null;

  const triggerDownload = (body: string, filename: string, mime: string) => {
    const blob = new Blob([body], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    pushToast(`Downloaded ${filename}`, "success");
  };

  const safeSlug = title.toLowerCase().replace(/[^a-z0-9_-]+/g, "-") || "nexus-studio-session";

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

    triggerDownload(content, `${safeSlug}.${ext}`, mime);
  };

  const handleDownloadAttestation = () => {
    if (!signature) return;
    const bundle = JSON.stringify(
      {
        title,
        format,
        sha3_256: sha3Digest,
        attestation: signature,
      },
      null,
      2,
    );
    triggerDownload(bundle, `${safeSlug}.${format}.sig.json`, "application/json;charset=utf-8");
  };

  const formats = [
    { id: "md" as const, label: "Markdown", icon: <FileText size={16} strokeWidth={1.5} />, desc: "Plain text, ideal for notes" },
    { id: "html" as const, label: "Styled web", icon: <Globe size={16} strokeWidth={1.5} />, desc: "Standalone HTML with styling" },
    { id: "json" as const, label: "Raw data", icon: <Code size={16} strokeWidth={1.5} />, desc: "Full transcript as JSON" },
  ];

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Export session transcript"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-canvas/70 backdrop-blur-sm select-none"
      onClick={onClose}
    >
      <div
        className="w-full max-w-2xl max-h-[85vh] flex flex-col rounded-2xl border border-line bg-surface-1 shadow-modal outline-none overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-line bg-surface-2 px-5 py-3">
          <div className="flex items-center gap-2.5">
            <Download size={16} strokeWidth={1.5} className="text-live" />
            <div>
              <h2 className="text-sm font-semibold text-fg">Export session transcript</h2>
              <p className="text-2xs text-fg-muted">Save your conversation as Markdown, styled web, or JSON</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close export"
            className="flex h-7 w-7 items-center justify-center rounded text-fg-subtle hover:text-fg hover:bg-surface-3 transition"
          >
            <X size={15} strokeWidth={1.5} />
          </button>
        </div>

        {/* Format cards */}
        <div className="grid gap-2.5 px-5 pt-4 pb-3 sm:grid-cols-3">
          {formats.map((f) => {
            const active = f.id === format;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => setFormat(f.id)}
                aria-pressed={active}
                className={`flex flex-col gap-1.5 rounded-lg border p-3 text-left transition ${
                  active
                    ? "border-live/50 bg-live-soft text-fg"
                    : "border-line bg-surface-2 text-fg-muted hover:border-line-strong hover:text-fg"
                }`}
              >
                <span className={active ? "text-live" : "text-fg-subtle"}>{f.icon}</span>
                <span className="text-xs font-semibold">{f.label}</span>
                <span className="text-2xs text-fg-subtle">{f.desc}</span>
              </button>
            );
          })}
        </div>

        {/* Post-Quantum Attestation Strip */}
        <div className="mx-5 mb-3 flex flex-wrap items-center justify-between gap-2.5 rounded-lg border border-line bg-surface-2 px-3 py-2">
          <div className="flex items-center gap-2 min-w-0">
            <ShieldCheck size={15} strokeWidth={1.5} className={signPqc ? "text-live shrink-0" : "text-fg-subtle shrink-0"} />
            <div className="min-w-0">
              <label htmlFor="export-sign-pqc" className="text-xs font-medium text-fg cursor-pointer select-none">
                Sign export with ML-DSA-65 (FIPS 204)
              </label>
              <div className="font-mono text-[10px] text-fg-subtle truncate">
                {sha3Digest
                  ? `SHA3-256: ${sha3Digest.slice(0, 18)}…${signature ? ` · Key ${signature.keyFingerprint}` : ""}`
                  : "Generates verifiable SHA3-256 + lattice signature attestation"}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {signature && (
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={handleDownloadAttestation}
                className="h-7 px-2.5 text-[11px] gap-1"
              >
                <Download size={12} />
                <span>.sig.json</span>
              </Button>
            )}
            <input
              id="export-sign-pqc"
              type="checkbox"
              checked={signPqc}
              onChange={(e) => setSignPqc(e.target.checked)}
              className="h-4 w-4 accent-[var(--live)] cursor-pointer"
            />
          </div>
        </div>

        {/* Preview */}
        <div className="flex-1 overflow-auto border-t border-line bg-canvas p-4 font-mono text-xs text-fg select-all whitespace-pre-wrap leading-relaxed">
          {loading ? (
            <div className="flex items-center justify-center py-16 text-fg-subtle">
              Generating {format.toUpperCase()} export…
            </div>
          ) : content ? (
            <code>{content}</code>
          ) : (
            <div className="flex items-center justify-center py-16 text-fg-subtle">No content yet</div>
          )}
        </div>

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line bg-surface-2 px-6 py-3">
          <div className="flex flex-wrap items-center gap-1.5">
            <Badge variant="secondary" className="text-[11px] font-mono tabular-nums">
              {content.length.toLocaleString()} characters · {content.split("\n").length} lines
            </Badge>
            {signature && (
              <Badge variant="outline" className="text-[11px] font-mono text-live border-live/35 gap-1">
                <Check size={11} />
                {signature.algorithm} signed
              </Badge>
            )}
          </div>
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={handleCopy}
              className="gap-1.5"
            >
              <CopyGlyph />
              {copied ? <span className="text-mint font-semibold">✓ Copied</span> : "Copy"}
            </Button>
            <Button
              type="button"
              variant="default"
              size="sm"
              onClick={handleDownload}
              disabled={!content}
              className="gap-1.5"
            >
              <DownloadGlyph />
              Download
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={onClose}
            >
              Close
            </Button>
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
