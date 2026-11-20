"use client";

import { useState } from "react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";

export function ComputeModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const setOpen = (val: boolean) => {
    if (!val) onClose();
  };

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
        setTextStats({ ...res.stats, checksum: res.checksum, crc32: res.crc32 });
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
      className="fixed inset-0 z-50 flex items-center justify-center bg-overlay backdrop-blur-md p-3 sm:p-4 anim-fade"
      role="dialog"
      aria-modal="true"
      aria-label="Compute & Dev Workbench"
      onClick={(e) => {
        if (e.target === e.currentTarget) setOpen(false);
      }}
    >
      <div className="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-[26px] glass glass-card text-frost shadow-2xl anim-sheet outline-none">
        {/* Header */}
        <header className="flex shrink-0 items-center justify-between gap-3 border-b border-line bg-panel-soft/40 px-6 py-4">
          <div className="flex min-w-0 items-center gap-3">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[13px] bg-violet-frost/12 text-[18px] text-violet-frost">
              ⚡
            </span>
            <div className="min-w-0">
              <h2 className="text-[15px] font-semibold tracking-[-0.02em] text-frost">Compute & Dev Workbench</h2>
              <p className="mt-0.5 text-[10.5px] font-medium uppercase tracking-[0.12em] text-frost-faint">Rust Engine</p>
            </div>
            <span className="rounded-full bg-teal-bright/10 px-2.5 py-1 font-mono text-[9.5px] uppercase tracking-[0.08em] text-teal-bright">
              local · sub-ms
            </span>
          </div>
          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label="Close compute workbench"
            className="grid h-8 w-8 shrink-0 place-items-center rounded-full bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            ✕
          </button>
        </header>

        {/* Tab switcher */}
        <div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-line bg-surface-inset px-4 py-2.5" role="tablist" aria-label="Compute tools">
          {[
            { id: "text", label: "📊 Text & Hashing" },
            { id: "complexity", label: "🔍 Code Complexity" },
            { id: "diff", label: "⚖️ Diff & Distance" },
            { id: "csv", label: "📋 CSV to Markdown" },
            { id: "base64", label: "🔒 Base64" },
          ].map((tab) => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={activeTab === tab.id}
              onClick={() => setActiveTab(tab.id as typeof activeTab)}
              className={`spring-press shrink-0 rounded-[10px] px-3 py-1.5 text-[12px] font-medium whitespace-nowrap transition ${
                activeTab === tab.id
                  ? "bg-teal-bright/15 text-teal-bright shadow-sm ring-1 ring-teal-bright/25"
                  : "text-frost-dim hover:bg-panel-soft hover:text-frost"
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto p-5 sm:p-6 sm:space-y-5 text-[12.5px]">
          {/* Tab 1: Text & Hashing */}
          {activeTab === "text" && (
            <div className="space-y-3">
              <label className="block text-[12.5px] font-semibold text-frost">Input Text</label>
              <textarea
                value={textInput}
                onChange={(e) => setTextInput(e.target.value)}
                placeholder="Paste text, log, or prompt to inspect stats and checksums…"
                rows={5}
                className="w-full rounded-[12px] border border-line bg-surface-inset p-3 font-mono text-[12px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/20"
              />
              <button
                type="button"
                onClick={handleAnalyzeText}
                disabled={busy || !textInput.trim()}
                className="spring-press rounded-[12px] bg-teal-bright px-4 py-2 text-[12.5px] font-semibold text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
              >
                Analyze Text
              </button>

              {textStats && (
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  <StatCard label="Characters" value={String(textStats.char_count)} />
                  <StatCard label="Words" value={String(textStats.word_count)} />
                  <StatCard label="Lines" value={`${textStats.line_count} (${textStats.non_empty_lines})`} />
                  <StatCard label="Bytes" value={String(textStats.byte_count)} />
                  <StatCard
                    className="col-span-2"
                    label="FNV-1a Checksum"
                    mono
                    value={`0x${textStats.checksum.toString(16)}`}
                  />
                  <StatCard className="col-span-2" label="CRC32 Digest" mono value={`0x${textStats.crc32}`} />
                </div>
              )}
            </div>
          )}

          {/* Tab 2: Code Complexity */}
          {activeTab === "complexity" && (
            <div className="space-y-3">
              <label className="block text-[12.5px] font-semibold text-frost">Source Code Snippet</label>
              <textarea
                value={codeInput}
                onChange={(e) => setCodeInput(e.target.value)}
                placeholder="Paste function, module, or snippet in TypeScript, Rust, Python, Go…"
                rows={6}
                className="w-full rounded-[12px] border border-line bg-surface-inset p-3 font-mono text-[12px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/20"
              />
              <button
                type="button"
                onClick={handleAnalyzeComplexity}
                disabled={busy || !codeInput.trim()}
                className="spring-press rounded-[12px] bg-teal-bright px-4 py-2 text-[12.5px] font-semibold text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
              >
                Compute Complexity
              </button>

              {complexityReport && (
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                  <StatCard label="Lines of Code" value={`${complexityReport.code_lines} of ${complexityReport.total_lines}`} />
                  <StatCard label="Estimated Cyclomatic" tone="amber" value={String(complexityReport.estimated_cyclomatic)} />
                  <StatCard label="Maintainability" tone="mint" value={`${complexityReport.maintainability_score}/100`} />
                  <StatCard label="Comment Lines" value={String(complexityReport.comment_lines)} />
                  <StatCard label="Blank Lines" value={String(complexityReport.blank_lines)} />
                  <StatCard label="Branch Points" value={String(complexityReport.branch_count)} />
                </div>
              )}
            </div>
          )}

          {/* Tab 3: Diff & Distance */}
          {activeTab === "diff" && (
            <div className="space-y-3">
              <div className="grid gap-3 sm:grid-cols-2">
                <label className="block">
                  <span className="mb-1.5 block text-[12.5px] font-semibold text-frost">Text A</span>
                  <textarea
                    value={diffA}
                    onChange={(e) => setDiffA(e.target.value)}
                    rows={4}
                    className="w-full rounded-[12px] border border-line bg-surface-inset p-2.5 font-mono text-[12px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/20"
                  />
                </label>
                <label className="block">
                  <span className="mb-1.5 block text-[12.5px] font-semibold text-frost">Text B</span>
                  <textarea
                    value={diffB}
                    onChange={(e) => setDiffB(e.target.value)}
                    rows={4}
                    className="w-full rounded-[12px] border border-line bg-surface-inset p-2.5 font-mono text-[12px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/20"
                  />
                </label>
              </div>
              <button
                type="button"
                onClick={handleComputeDiff}
                disabled={busy}
                className="spring-press rounded-[12px] bg-teal-bright px-4 py-2 text-[12.5px] font-semibold text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:opacity-40"
              >
                Compute Distance &amp; Similarity
              </button>

              {diffResult && (
                <div className="grid grid-cols-2 gap-2">
                  <StatCard label="Edit Distance" value={`${diffResult.distance} edits`} tone="teal" />
                  <StatCard label="Similarity Ratio" tone="mint" value={`${(diffResult.similarity * 100).toFixed(1)}%`} />
                </div>
              )}
            </div>
          )}

          {/* Tab 4: CSV to Markdown */}
          {activeTab === "csv" && (
            <div className="space-y-3">
              <label className="block">
                <span className="mb-1.5 block text-[12.5px] font-semibold text-frost">CSV Input</span>
                <textarea
                  value={csvInput}
                  onChange={(e) => setCsvInput(e.target.value)}
                  rows={6}
                  className="w-full rounded-[12px] border border-line bg-surface-inset p-3 font-mono text-[12px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/20"
                />
              </label>
              <button
                type="button"
                onClick={handleConvertCsv}
                disabled={busy || !csvInput.trim()}
                className="spring-press rounded-[12px] bg-teal-bright px-4 py-2 text-[12.5px] font-semibold text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
              >
                Convert to Markdown Table
              </button>

              {markdownOutput && (
                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[12.5px] font-semibold text-frost">Markdown Result</span>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(markdownOutput);
                        pushToast("✓ Copied markdown table");
                      }}
                      className="spring-press rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[10.5px] font-medium text-teal-bright transition hover:bg-panel-hover"
                    >
                      Copy Markdown
                    </button>
                  </div>
                  <pre className="max-h-56 overflow-auto whitespace-pre-wrap rounded-[12px] border border-line bg-surface-inset p-3 font-mono text-[11px] leading-relaxed text-frost-dim">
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
                  className={`spring-press rounded-[10px] px-3 py-1.5 text-[12.5px] font-medium transition ${
                    base64Mode === "encode"
                      ? "bg-teal-bright/15 text-teal-bright shadow-sm ring-1 ring-teal-bright/25"
                      : "border border-line text-frost-dim hover:text-frost"
                  }`}
                >
                  Encode
                </button>
                <button
                  type="button"
                  onClick={() => setBase64Mode("decode")}
                  aria-pressed={base64Mode === "decode"}
                  className={`spring-press rounded-[10px] px-3 py-1.5 text-[12.5px] font-medium transition ${
                    base64Mode === "decode"
                      ? "bg-teal-bright/15 text-teal-bright shadow-sm ring-1 ring-teal-bright/25"
                      : "border border-line text-frost-dim hover:text-frost"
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
                className="w-full rounded-[12px] border border-line bg-surface-inset p-3 font-mono text-[12px] text-frost outline-none transition focus:border-teal-bright/60 focus:ring-1 focus:ring-teal-bright/20"
              />

              <button
                type="button"
                onClick={handleComputeBase64}
                disabled={busy || !base64Input.trim()}
                className="spring-press rounded-[12px] bg-teal-bright px-4 py-2 text-[12.5px] font-semibold text-white shadow-send transition hover:brightness-110 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
              >
                Execute {base64Mode === "encode" ? "Encoding" : "Decoding"}
              </button>

              {base64Output && (
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[12.5px] font-semibold text-frost">Output</span>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(base64Output);
                        pushToast("✓ Copied to clipboard");
                      }}
                      className="spring-press rounded-full border border-line bg-panel-soft px-2.5 py-1 text-[10.5px] font-medium text-teal-bright transition hover:bg-panel-hover"
                    >
                      Copy
                    </button>
                  </div>
                  <pre className="max-h-56 overflow-auto whitespace-pre-wrap rounded-[12px] border border-line bg-surface-inset p-3 font-mono text-[11.5px] leading-relaxed text-frost-dim break-all">
                    {base64Output}
                  </pre>
                </div>
              )}
            </div>
          )}
        </div>

        {/* Footer */}
        <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-line bg-panel-soft/40 px-6 py-3">
          <span className="truncate text-[11px] text-frost-faint">
            All computations run locally — no data leaves your machine.
          </span>
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="spring-press rounded-[12px] bg-panel-soft px-4 py-2 text-[12.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            Done
          </button>
        </footer>
      </div>
    </div>
  );
}

function StatCard({
  label,
  value,
  tone = "teal",
  mono = false,
  className = "",
}: {
  label: string;
  value: string;
  tone?: "teal" | "amber" | "mint" | "violet";
  mono?: boolean;
  className?: string;
}) {
  const toneClass =
    tone === "amber"
      ? "text-amber-hint"
      : tone === "mint"
        ? "text-mint"
        : tone === "violet"
          ? "text-violet-frost"
          : "text-teal-bright";
  const tintClass =
    tone === "amber" ? "bg-amber-hint/10" : tone === "mint" ? "bg-mint/10" : tone === "violet" ? "bg-violet-frost/10" : "bg-teal-bright/10";
  return (
    <div className={`glass-soft rounded-[14px] border border-line p-3 ${className}`}>
      <div className={`mb-2.5 text-[10px] font-semibold uppercase tracking-[0.1em] text-frost-faint`}>{label}</div>
      <div className={`font-display text-[21px] font-semibold tracking-tight ${toneClass} ${mono ? "font-mono" : ""}`}>{value}</div>
    </div>
  );
}
