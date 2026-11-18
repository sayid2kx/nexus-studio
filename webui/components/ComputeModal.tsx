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

  // Tab 1: Text analysis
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

  // Tab 2: Complexity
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

  // Tab 3: Diff
  const [diffA, setDiffA] = useState("");
  const [diffB, setDiffB] = useState("");
  const [diffResult, setDiffResult] = useState<{ distance: number; similarity: number } | null>(null);

  // Tab 4: CSV to Markdown
  const [csvInput, setCsvInput] = useState("name,role,status\nAlice,Admin,Active\nBob,Developer,Active\nCharlie,Designer,Pending");
  const [markdownOutput, setMarkdownOutput] = useState("");

  // Tab 5: Base64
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
      if (res.ok) {
        setComplexityReport(res.report);
      }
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
      if (res.ok) {
        setDiffResult({ distance: res.distance, similarity: res.similarity });
      }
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
      if (res.ok) {
        setMarkdownOutput(res.markdown);
      }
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
      if (res.ok) {
        setBase64Output(res.encoded || res.text || "");
      }
    } catch (e) {
      pushToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/80 backdrop-blur-md p-3 sm:p-4 anim-fade"
      role="dialog"
      aria-modal="true"
      aria-label="Compute & Dev Workbench"
      onClick={(e) => {
        if (e.target === e.currentTarget) setOpen(false);
      }}
    >
      <div className="relative flex flex-col w-full max-w-2xl max-h-[90vh] rounded-2xl border border-teal-500/35 bg-[#0b101c] text-slate-100 shadow-2xl overflow-hidden">
        {/* Header */}
        <header className="flex h-12 shrink-0 items-center justify-between border-b border-white/10 bg-[#0d1424] px-4">
          <div className="flex items-center gap-2">
            <span className="text-base">⚡</span>
            <h2 className="text-sm font-semibold text-white">Compute & Dev Workbench</h2>
            <span className="rounded-full bg-teal-500/20 px-2 py-0.5 text-[10px] font-mono text-teal-300">
              Rust Engine
            </span>
          </div>
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="flex h-7 w-7 items-center justify-center rounded-lg border border-white/10 text-slate-400 hover:text-white transition"
          >
            ✕
          </button>
        </header>

        {/* Tab switcher */}
        <div className="flex border-b border-white/10 bg-white/[0.02] px-3 py-1.5 gap-1 overflow-x-auto shrink-0">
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
              onClick={() => setActiveTab(tab.id as typeof activeTab)}
              className={`rounded-lg px-2.5 py-1 text-xs font-medium transition whitespace-nowrap ${
                activeTab === tab.id
                  ? "bg-teal-core text-white shadow-sm"
                  : "text-slate-400 hover:text-white hover:bg-white/[0.04]"
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-4 space-y-4 text-xs">
          {/* Tab 1: Text */}
          {activeTab === "text" && (
            <div className="space-y-3">
              <label className="block text-slate-300 font-medium">Input Text</label>
              <textarea
                value={textInput}
                onChange={(e) => setTextInput(e.target.value)}
                placeholder="Paste text, log, or prompt to inspect stats and checksums..."
                rows={5}
                className="w-full rounded-xl border border-white/15 bg-white/[0.04] p-3 font-mono text-xs text-white placeholder-slate-500 focus:border-teal-400 focus:outline-none"
              />
              <button
                type="button"
                onClick={handleAnalyzeText}
                disabled={busy || !textInput.trim()}
                className="rounded-xl bg-teal-core px-4 py-2 font-semibold text-white shadow-sm hover:brightness-110 disabled:opacity-50"
              >
                Analyze Text
              </button>

              {textStats && (
                <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 pt-2">
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Characters</div>
                    <div className="text-base font-bold text-teal-300">{textStats.char_count}</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Words</div>
                    <div className="text-base font-bold text-teal-300">{textStats.word_count}</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Lines (Non-Empty)</div>
                    <div className="text-base font-bold text-teal-300">{textStats.line_count} ({textStats.non_empty_lines})</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Bytes</div>
                    <div className="text-base font-bold text-teal-300">{textStats.byte_count}</div>
                  </div>
                  <div className="col-span-2 rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">FNV-1a Checksum</div>
                    <div className="font-mono text-xs text-teal-300">0x{textStats.checksum.toString(16)}</div>
                  </div>
                  <div className="col-span-2 rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">CRC32 Digest</div>
                    <div className="font-mono text-xs text-teal-300">0x{textStats.crc32}</div>
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Tab 2: Complexity */}
          {activeTab === "complexity" && (
            <div className="space-y-3">
              <label className="block text-slate-300 font-medium">Source Code Snippet</label>
              <textarea
                value={codeInput}
                onChange={(e) => setCodeInput(e.target.value)}
                placeholder="Paste function, module, or snippet in TypeScript, Rust, Python, Go..."
                rows={6}
                className="w-full rounded-xl border border-white/15 bg-white/[0.04] p-3 font-mono text-xs text-white placeholder-slate-500 focus:border-teal-400 focus:outline-none"
              />
              <button
                type="button"
                onClick={handleAnalyzeComplexity}
                disabled={busy || !codeInput.trim()}
                className="rounded-xl bg-teal-core px-4 py-2 font-semibold text-white shadow-sm hover:brightness-110 disabled:opacity-50"
              >
                Compute Complexity
              </button>

              {complexityReport && (
                <div className="grid grid-cols-2 sm:grid-cols-3 gap-2 pt-2">
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Lines of Code</div>
                    <div className="text-base font-bold text-teal-300">{complexityReport.code_lines} <span className="text-[10px] text-slate-400">/ {complexityReport.total_lines} total</span></div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Estimated Cyclomatic</div>
                    <div className="text-base font-bold text-amber-300">{complexityReport.estimated_cyclomatic}</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Maintainability Index</div>
                    <div className="text-base font-bold text-emerald-300">{complexityReport.maintainability_score} / 100</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Comment Lines</div>
                    <div className="text-base font-bold text-slate-300">{complexityReport.comment_lines}</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Blank Lines</div>
                    <div className="text-base font-bold text-slate-300">{complexityReport.blank_lines}</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-2.5">
                    <div className="text-[10px] text-slate-400 uppercase">Branch Decision Points</div>
                    <div className="text-base font-bold text-teal-300">{complexityReport.branch_count}</div>
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Tab 3: Diff */}
          {activeTab === "diff" && (
            <div className="space-y-3">
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                <div>
                  <label className="block text-slate-300 font-medium mb-1">Text A</label>
                  <textarea
                    value={diffA}
                    onChange={(e) => setDiffA(e.target.value)}
                    rows={4}
                    className="w-full rounded-xl border border-white/15 bg-white/[0.04] p-2.5 font-mono text-xs text-white focus:border-teal-400 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-slate-300 font-medium mb-1">Text B</label>
                  <textarea
                    value={diffB}
                    onChange={(e) => setDiffB(e.target.value)}
                    rows={4}
                    className="w-full rounded-xl border border-white/15 bg-white/[0.04] p-2.5 font-mono text-xs text-white focus:border-teal-400 focus:outline-none"
                  />
                </div>
              </div>
              <button
                type="button"
                onClick={handleComputeDiff}
                disabled={busy}
                className="rounded-xl bg-teal-core px-4 py-2 font-semibold text-white shadow-sm hover:brightness-110 disabled:opacity-50"
              >
                Compute Distance & Similarity
              </button>

              {diffResult && (
                <div className="grid grid-cols-2 gap-2 pt-2">
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-3">
                    <div className="text-[10px] text-slate-400 uppercase">Levenshtein Edit Distance</div>
                    <div className="text-xl font-bold text-teal-300">{diffResult.distance} edits</div>
                  </div>
                  <div className="rounded-xl border border-white/10 bg-white/[0.03] p-3">
                    <div className="text-[10px] text-slate-400 uppercase">Similarity Ratio</div>
                    <div className="text-xl font-bold text-emerald-300">{(diffResult.similarity * 100).toFixed(1)}%</div>
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Tab 4: CSV to Markdown */}
          {activeTab === "csv" && (
            <div className="space-y-3">
              <label className="block text-slate-300 font-medium">CSV Input</label>
              <textarea
                value={csvInput}
                onChange={(e) => setCsvInput(e.target.value)}
                rows={5}
                className="w-full rounded-xl border border-white/15 bg-white/[0.04] p-3 font-mono text-xs text-white focus:border-teal-400 focus:outline-none"
              />
              <button
                type="button"
                onClick={handleConvertCsv}
                disabled={busy || !csvInput.trim()}
                className="rounded-xl bg-teal-core px-4 py-2 font-semibold text-white shadow-sm hover:brightness-110 disabled:opacity-50"
              >
                Convert to Markdown Table
              </button>

              {markdownOutput && (
                <div className="space-y-2 pt-2">
                  <div className="flex items-center justify-between text-slate-300 font-medium">
                    <span>Markdown Result</span>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(markdownOutput);
                        pushToast("✓ Copied markdown table");
                      }}
                      className="text-[11px] text-teal-300 hover:underline"
                    >
                      Copy Markdown
                    </button>
                  </div>
                  <pre className="rounded-xl border border-white/10 bg-black/40 p-3 font-mono text-xs text-teal-200 overflow-x-auto">
                    {markdownOutput}
                  </pre>
                </div>
              )}
            </div>
          )}

          {/* Tab 5: Base64 */}
          {activeTab === "base64" && (
            <div className="space-y-3">
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setBase64Mode("encode")}
                  className={`rounded-lg px-3 py-1 font-medium transition ${
                    base64Mode === "encode" ? "bg-teal-core text-white" : "border border-white/10 text-slate-300"
                  }`}
                >
                  Encode
                </button>
                <button
                  type="button"
                  onClick={() => setBase64Mode("decode")}
                  className={`rounded-lg px-3 py-1 font-medium transition ${
                    base64Mode === "decode" ? "bg-teal-core text-white" : "border border-white/10 text-slate-300"
                  }`}
                >
                  Decode
                </button>
              </div>

              <textarea
                value={base64Input}
                onChange={(e) => setBase64Input(e.target.value)}
                placeholder={base64Mode === "encode" ? "Enter raw text to encode..." : "Enter Base64 string to decode..."}
                rows={4}
                className="w-full rounded-xl border border-white/15 bg-white/[0.04] p-3 font-mono text-xs text-white focus:border-teal-400 focus:outline-none"
              />

              <button
                type="button"
                onClick={handleComputeBase64}
                disabled={busy || !base64Input.trim()}
                className="rounded-xl bg-teal-core px-4 py-2 font-semibold text-white shadow-sm hover:brightness-110 disabled:opacity-50"
              >
                Execute {base64Mode === "encode" ? "Encoding" : "Decoding"}
              </button>

              {base64Output && (
                <div className="space-y-1 pt-2">
                  <div className="flex items-center justify-between text-slate-300 font-medium">
                    <span>Output</span>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard.writeText(base64Output);
                        pushToast("✓ Copied to clipboard");
                      }}
                      className="text-[11px] text-teal-300 hover:underline"
                    >
                      Copy
                    </button>
                  </div>
                  <pre className="rounded-xl border border-white/10 bg-black/40 p-3 font-mono text-xs text-teal-200 overflow-x-auto break-all">
                    {base64Output}
                  </pre>
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
