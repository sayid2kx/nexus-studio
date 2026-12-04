"use client";

import { useState } from "react";
import {
  Cpu,
  FileText,
  Binary,
  GitCompare,
  Table,
  Lock,
  ShieldCheck,
  X,
  Copy,
} from "lucide-react";
import { api } from "@/lib/api";
import { pushToast, useNexus } from "@/lib/store";
import { Button } from "@/components/ui/button";

export function ComputeModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const openSidePanel = useNexus((s) => s.openSidePanel);
  const [activeTab, setActiveTab] = useState<"text" | "complexity" | "diff" | "csv" | "base64">("text");

  const [textInput, setTextInput] = useState("");
  const [textStats, setTextStats] = useState<{
    char_count: number;
    word_count: number;
    line_count: number;
    non_empty_lines: number;
    byte_count: number;
    checksum: number;
    crc32: string;
    sha256: string;
    sha3_256: string;
    sha3_512: string;
  } | null>(null);

  const [codeInput, setCodeInput] = useState("");
  const [complexityReport, setComplexityReport] = useState<{
    total_lines: number;
    code_lines: number;
    comment_lines: number;
    blank_lines: number;
    branch_count: number;
    estimated_cyclomatic: number;
    maintainability_score: number;
  } | null>(null);

  const [diffA, setDiffA] = useState("");
  const [diffB, setDiffB] = useState("");
  const [diffResult, setDiffResult] = useState<{ distance: number; similarity: number } | null>(null);

  const [csvInput, setCsvInput] = useState("name,role,status\nAlice,Admin,Active\nBob,Developer,Active\nCharlie,Designer,Pending");
  const [markdownOutput, setMarkdownOutput] = useState("");

  const [base64Input, setBase64Input] = useState("");
  const [base64Mode, setBase64Mode] = useState<"encode" | "decode">("encode");
  const [base64Output, setBase64Output] = useState("");

  const [busy, setBusy] = useState(false);

  if (!open) return null;

  const handleAnalyzeText = async () => {
    if (!textInput.trim()) return;
    setBusy(true);
    try {
      const res = await api.computeAnalyze(textInput);
      if (res.ok) {
        setTextStats({
          ...res.stats,
          checksum: res.checksum,
          crc32: res.crc32,
          sha256: res.sha256,
          sha3_256: res.sha3_256,
          sha3_512: res.sha3_512,
        });
      }
    } catch (e) {
      pushToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleAnalyzeComplexity = async () => {
    if (!codeInput.trim()) return;
    setBusy(true);
    try {
      const res = await api.computeComplexity(codeInput);
      if (res.ok) setComplexityReport(res.report);
    } catch (e) {
      pushToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleComputeDiff = async () => {
    setBusy(true);
    try {
      const res = await api.computeDiff(diffA, diffB);
      if (res.ok) setDiffResult({ distance: res.distance, similarity: res.similarity });
    } catch (e) {
      pushToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleConvertCsv = async () => {
    if (!csvInput.trim()) return;
    setBusy(true);
    try {
      const res = await api.computeCsv2Md(csvInput);
      if (res.ok) setMarkdownOutput(res.markdown);
    } catch (e) {
      pushToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleComputeBase64 = async () => {
    if (!base64Input.trim()) return;
    setBusy(true);
    try {
      const res = await api.computeBase64(base64Input, base64Mode);
      if (res.ok) setBase64Output(res.encoded || res.text || "");
    } catch (e) {
      pushToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-canvas/70 backdrop-blur-sm p-3 sm:p-5 anim-fade"
      role="dialog"
      aria-modal="true"
      aria-labelledby="compute-modal-title"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet outline-none">
        {/* Header */}
        <header className="flex shrink-0 items-center justify-between gap-3 border-b border-line px-6 py-4">
          <div className="flex min-w-0 items-center gap-3">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-fg-muted">
              <Cpu className="h-4 w-4" />
            </span>
            <div className="min-w-0">
              <h2 id="compute-modal-title" className="text-sm font-semibold tracking-tight text-fg">Compute workbench</h2>
              <p className="mt-0.5 text-xs text-fg-subtle">Rust engine · local metrics &amp; cryptographic digests</p>
            </div>
            <span className="rounded-full border border-line bg-surface-2 px-2 py-0.5 font-mono text-[10px] text-fg-muted">
              sub-ms
            </span>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close compute workbench"
            className="text-fg-subtle hover:text-fg"
          >
            <X className="h-4 w-4" />
          </Button>
        </header>

        {/* Tab switcher */}
        <div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-line bg-surface-2 p-1.5" role="tablist" aria-label="Compute tools">
          {[
            { id: "text", label: "Text and hashing", icon: FileText },
            { id: "complexity", label: "Code complexity", icon: Binary },
            { id: "diff", label: "Diff and distance", icon: GitCompare },
            { id: "csv", label: "CSV to markdown", icon: Table },
            { id: "base64", label: "Base64", icon: Lock },
          ].map((tab) => {
            const Icon = tab.icon;
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setActiveTab(tab.id as typeof activeTab)}
                className={`flex items-center gap-1.5 shrink-0 rounded-md px-3 py-1.5 text-xs font-medium whitespace-nowrap transition ${
                  active
                    ? "bg-surface-1 text-fg shadow-sm"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                <span>{tab.label}</span>
              </button>
            );
          })}
        </div>

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto p-5 sm:p-6 text-xs">
          {/* Tab 1: Text & Hashing */}
          {activeTab === "text" && (
            <div className="space-y-3">
              <label className="block text-xs font-medium text-fg">Input text</label>
              <textarea
                value={textInput}
                onChange={(e) => setTextInput(e.target.value)}
                placeholder="Paste text, log, or prompt to inspect stats and checksums…"
                rows={5}
                className="w-full rounded-lg border border-field-edge bg-surface-2 p-3 font-mono text-xs text-fg outline-none transition focus:border-live"
              />
              <Button
                type="button"
                onClick={handleAnalyzeText}
                disabled={busy || !textInput.trim()}
                variant="default"
                size="sm"
              >
                Analyze text
              </Button>

              {textStats && (
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 pt-2">
                  <StatCard label="Characters" value={String(textStats.char_count)} />
                  <StatCard label="Words" value={String(textStats.word_count)} />
                  <StatCard label="Lines" value={`${textStats.line_count} (${textStats.non_empty_lines})`} />
                  <StatCard label="Bytes" value={String(textStats.byte_count)} />
                  <StatCard
                    className="col-span-2"
                    label="FNV-1a checksum"
                    mono
                    value={`0x${textStats.checksum.toString(16)}`}
                  />
                  <StatCard className="col-span-2" label="CRC32 digest" mono value={`0x${textStats.crc32}`} />
                  <StatCard
                    className="col-span-2 sm:col-span-4"
                    label="SHA3-256 (FIPS 202 · quantum-safe)"
                    mono
                    tone="live"
                    value={textStats.sha3_256}
                    smallValue
                  />
                  <StatCard
                    className="col-span-2 sm:col-span-4"
                    label="SHA3-512 (FIPS 202)"
                    mono
                    value={textStats.sha3_512}
                    smallValue
                  />
                  <StatCard
                    className="col-span-2 sm:col-span-4"
                    label="SHA-256"
                    mono
                    value={textStats.sha256}
                    smallValue
                  />
                </div>
              )}
              <div className="pt-1 flex items-center justify-between gap-2 text-[11px] text-fg-subtle">
                <span>Need ML-KEM encryption or ML-DSA signing?</span>
                <button
                  type="button"
                  onClick={() => {
                    onClose();
                    openSidePanel("security");
                  }}
                  className="inline-flex items-center gap-1 font-medium text-live hover:underline"
                >
                  <ShieldCheck className="h-3.5 w-3.5" />
                  <span>Open Security Studio →</span>
                </button>
              </div>
            </div>
          )}

          {/* Tab 2: Code Complexity */}
          {activeTab === "complexity" && (
            <div className="space-y-3">
              <label className="block text-xs font-medium text-fg">Source code snippet</label>
              <textarea
                value={codeInput}
                onChange={(e) => setCodeInput(e.target.value)}
                placeholder="Paste function, module, or snippet in TypeScript, Rust, Python, Go…"
                rows={6}
                className="w-full rounded-lg border border-field-edge bg-surface-2 p-3 font-mono text-xs text-fg outline-none transition focus:border-live"
              />
              <Button
                type="button"
                onClick={handleAnalyzeComplexity}
                disabled={busy || !codeInput.trim()}
                variant="default"
                size="sm"
              >
                Compute complexity
              </Button>

              {complexityReport && (
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 pt-2">
                  <StatCard label="Lines of code" value={`${complexityReport.code_lines} of ${complexityReport.total_lines}`} />
                  <StatCard label="Estimated cyclomatic" tone="attn" value={String(complexityReport.estimated_cyclomatic)} />
                  <StatCard label="Maintainability" tone="ok" value={`${complexityReport.maintainability_score}/100`} />
                  <StatCard label="Comment lines" value={String(complexityReport.comment_lines)} />
                  <StatCard label="Blank lines" value={String(complexityReport.blank_lines)} />
                  <StatCard label="Branch points" value={String(complexityReport.branch_count)} />
                </div>
              )}
            </div>
          )}

          {/* Tab 3: Diff & Distance */}
          {activeTab === "diff" && (
            <div className="space-y-3">
              <div className="grid gap-3 sm:grid-cols-2">
                <label className="block">
                  <span className="mb-1.5 block text-xs font-medium text-fg">Text A</span>
                  <textarea
                    value={diffA}
                    onChange={(e) => setDiffA(e.target.value)}
                    rows={4}
                    className="w-full rounded-lg border border-field-edge bg-surface-2 p-2.5 font-mono text-xs text-fg outline-none transition focus:border-live"
                  />
                </label>
                <label className="block">
                  <span className="mb-1.5 block text-xs font-medium text-fg">Text B</span>
                  <textarea
                    value={diffB}
                    onChange={(e) => setDiffB(e.target.value)}
                    rows={4}
                    className="w-full rounded-lg border border-field-edge bg-surface-2 p-2.5 font-mono text-xs text-fg outline-none transition focus:border-live"
                  />
                </label>
              </div>
              <Button
                type="button"
                onClick={handleComputeDiff}
                disabled={busy}
                variant="default"
                size="sm"
              >
                Compute distance and similarity
              </Button>

              {diffResult && (
                <div className="grid grid-cols-2 gap-2 pt-2">
                  <StatCard label="Edit distance" value={`${diffResult.distance} edits`} tone="live" />
                  <StatCard label="Similarity ratio" tone="ok" value={`${(diffResult.similarity * 100).toFixed(1)}%`} />
                </div>
              )}
            </div>
          )}

          {/* Tab 4: CSV to Markdown */}
          {activeTab === "csv" && (
            <div className="space-y-3">
              <label className="block">
                <span className="mb-1.5 block text-xs font-medium text-fg">CSV input</span>
                <textarea
                  value={csvInput}
                  onChange={(e) => setCsvInput(e.target.value)}
                  rows={6}
                  className="w-full rounded-lg border border-field-edge bg-surface-2 p-3 font-mono text-xs text-fg outline-none transition focus:border-live"
                />
              </label>
              <Button
                type="button"
                onClick={handleConvertCsv}
                disabled={busy || !csvInput.trim()}
                variant="default"
                size="sm"
              >
                Convert to markdown table
              </Button>

              {markdownOutput && (
                <div className="space-y-2 pt-2">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-fg">Markdown result</span>
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={() => {
                        void navigator.clipboard.writeText(markdownOutput);
                        pushToast("Copied markdown table");
                      }}
                      className="gap-1 text-xs"
                    >
                      <Copy className="h-3 w-3" />
                      <span>Copy</span>
                    </Button>
                  </div>
                  <pre className="max-h-56 overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-surface-2 p-3 font-mono text-xs leading-relaxed text-fg-muted">
                    {markdownOutput}
                  </pre>
                </div>
              )}
            </div>
          )}

          {/* Tab 5: Base64 */}
          {activeTab === "base64" && (
            <div className="space-y-3">
              <div className="flex gap-1.5">
                <button
                  type="button"
                  onClick={() => setBase64Mode("encode")}
                  aria-pressed={base64Mode === "encode"}
                  className={`rounded-md px-3 py-1.5 text-xs font-medium transition ${
                    base64Mode === "encode"
                      ? "bg-surface-2 text-fg border border-line"
                      : "text-fg-muted hover:text-fg"
                  }`}
                >
                  Encode
                </button>
                <button
                  type="button"
                  onClick={() => setBase64Mode("decode")}
                  aria-pressed={base64Mode === "decode"}
                  className={`rounded-md px-3 py-1.5 text-xs font-medium transition ${
                    base64Mode === "decode"
                      ? "bg-surface-2 text-fg border border-line"
                      : "text-fg-muted hover:text-fg"
                  }`}
                >
                  Decode
                </button>
              </div>

              <textarea
                value={base64Input}
                onChange={(e) => setBase64Input(e.target.value)}
                placeholder={base64Mode === "encode" ? "Enter raw text to encode…" : "Enter Base64 string to decode…"}
                rows={4}
                className="w-full rounded-lg border border-field-edge bg-surface-2 p-3 font-mono text-xs text-fg outline-none transition focus:border-live"
              />

              <Button
                type="button"
                onClick={handleComputeBase64}
                disabled={busy || !base64Input.trim()}
                variant="default"
                size="sm"
              >
                Execute {base64Mode === "encode" ? "encoding" : "decoding"}
              </Button>

              {base64Output && (
                <div className="space-y-1.5 pt-2">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-fg">Output</span>
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      onClick={() => {
                        void navigator.clipboard.writeText(base64Output);
                        pushToast("Copied to clipboard");
                      }}
                      className="gap-1 text-xs"
                    >
                      <Copy className="h-3 w-3" />
                      <span>Copy</span>
                    </Button>
                  </div>
                  <pre className="max-h-56 overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-surface-2 p-3 font-mono text-xs leading-relaxed text-fg-muted break-all">
                    {base64Output}
                  </pre>
                </div>
              )}
            </div>
          )}
        </div>

        {/* Footer */}
        <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-line px-6 py-3">
          <span className="truncate text-xs text-fg-subtle">
            All computations run locally — no data leaves your machine.
          </span>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={onClose}
          >
            Done
          </Button>
        </footer>
      </div>
    </div>
  );
}

function StatCard({
  label,
  value,
  tone,
  mono = false,
  smallValue = false,
  className = "",
}: {
  label: string;
  value: string;
  tone?: "live" | "attn" | "ok" | "err";
  mono?: boolean;
  smallValue?: boolean;
  className?: string;
}) {
  const toneClass =
    tone === "attn"
      ? "text-attn"
      : tone === "ok"
        ? "text-ok"
        : tone === "err"
          ? "text-err"
          : tone === "live"
            ? "text-live"
            : "text-fg";

  return (
    <div className={`rounded-lg border border-line bg-surface-2 p-3 ${className}`}>
      <div className="mb-1 text-[11px] font-medium text-fg-subtle">{label}</div>
      <div
        className={`font-semibold tracking-tight break-all select-all ${toneClass} ${mono ? "font-mono" : ""} ${
          smallValue ? "text-xs leading-relaxed" : "text-lg"
        }`}
      >
        {value}
      </div>
    </div>
  );
}
