"use client";

import { useEffect, useState, useCallback } from "react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";
import { useModalFocus } from "@/lib/use-modal-focus";

interface GitStatusFile {
  path: string;
  status: string;
  staged: boolean;
  additions: number;
  deletions: number;
}

interface CheckpointItem {
  original: string;
  backup: string;
  tool: string;
  at: string;
  existed: boolean;
  bytes: number;
}

interface GitDiffModalProps {
  open: boolean;
  onClose: () => void;
}

export function GitDiffModal({ open, onClose }: GitDiffModalProps) {
  const [activeTab, setActiveTab] = useState<"diff" | "checkpoints">("diff");
  const [loading, setLoading] = useState<boolean>(false);
  const [branch, setBranch] = useState<string>("main");
  const [files, setFiles] = useState<GitStatusFile[]>([]);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [diffText, setDiffText] = useState<string>("");
  const [diffLoading, setDiffLoading] = useState<boolean>(false);
  const [commitMessage, setCommitMessage] = useState<string>("");
  const [committing, setCommitting] = useState<boolean>(false);
  const [checkpoints, setCheckpoints] = useState<CheckpointItem[]>([]);
  const [totalAdditions, setTotalAdditions] = useState<number>(0);
  const [totalDeletions, setTotalDeletions] = useState<number>(0);

  const panelRef = useModalFocus<HTMLDivElement>(open ? "git-diff-modal" : null);

  const loadGitStatus = useCallback(async () => {
    queueMicrotask(() => setLoading(true));
    try {
      const res = await api.gitStatus();
      if (res.ok && res.status) {
        setBranch(res.status.branch);
        setFiles(res.status.files);
        setTotalAdditions(res.status.totalAdditions || 0);
        setTotalDeletions(res.status.totalDeletions || 0);
        if (res.status.files.length > 0 && !selectedFile) {
          setSelectedFile(res.status.files[0].path);
        }
      }
    } catch (e) {
      if (e instanceof Error && !e.message.includes("Unauthorized")) {
        console.error("Git status failed:", e);
      }
    } finally {
      setLoading(false);
    }
  }, [selectedFile]);

  const loadCheckpoints = useCallback(async () => {
    try {
      const res = await api.checkpoints();
      if (res.ok && res.checkpoints) {
        setCheckpoints(res.checkpoints);
      }
    } catch (e) {
      if (e instanceof Error && !e.message.includes("Unauthorized")) {
        console.error("Checkpoints failed:", e);
      }
    }
  }, []);

  const loadDiff = useCallback(async (path?: string) => {
    queueMicrotask(() => setDiffLoading(true));
    try {
      const res = await api.gitDiff(path);
      if (res.ok) {
        setDiffText(res.diff);
      } else {
        setDiffText(`Error loading diff: ${res.statSummary || "Unknown error"}`);
      }
    } catch (e) {
      setDiffText(`Diff error: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setDiffLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (alive) {
        void loadGitStatus();
        void loadCheckpoints();
      }
    });
    return () => {
      alive = false;
    };
  }, [open, loadGitStatus, loadCheckpoints]);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (alive) {
        if (selectedFile) {
          void loadDiff(selectedFile);
        } else {
          void loadDiff();
        }
      }
    });
    return () => {
      alive = false;
    };
  }, [open, selectedFile, loadDiff]);

  const handleDiscard = async (path?: string) => {
    const label = path ? `Discard changes in ${path}?` : "Discard all uncommitted changes across the entire workspace?";
    if (!confirm(label)) return;
    try {
      const res = await api.gitDiscard(path);
      if (res.ok) {
        pushToast(res.message);
        await loadGitStatus();
        if (path && selectedFile === path) {
          setSelectedFile(null);
        }
        await loadDiff();
      }
    } catch (e) {
      pushToast(`Discard failed: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const handleCommit = async () => {
    if (!commitMessage.trim()) {
      pushToast("Please enter a commit message");
      return;
    }
    setCommitting(true);
    try {
      const res = await api.gitCommit(commitMessage.trim());
      if (res.ok && res.result) {
        pushToast(`✓ Committed [${res.result.commitSha}]: ${res.result.message}`);
        setCommitMessage("");
        await loadGitStatus();
        setDiffText("");
      }
    } catch (e) {
      pushToast(`Commit failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setCommitting(false);
    }
  };

  const handleRestoreCheckpoint = async (file: string) => {
    if (!confirm(`Restore ${file} to snapshot?`)) return;
    try {
      const res = await api.undo(file);
      if (res.ok) {
        pushToast(res.message);
        await loadGitStatus();
        await loadCheckpoints();
        await loadDiff(selectedFile || undefined);
      }
    } catch (e) {
      pushToast(`Restore failed: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  const sendReviewToChat = () => {
    const target = selectedFile ? `file ${selectedFile}` : "staged";
    const prompt = `/review ${target}`;
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: prompt }));
    pushToast(`✓ Piped ${prompt} into chat`);
    onClose();
  };

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Git Changes & Diff Viewer"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        ref={panelRef}
        className="glass w-full max-w-5xl h-[92vh] sm:h-[84vh] flex flex-col rounded-2xl border border-line shadow-2xl overflow-hidden anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-3 px-4 sm:px-6 py-3.5 border-b border-line bg-panel-soft/70">
          <div className="flex items-center gap-3 min-w-0">
            <span className="text-xl">📊</span>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-[14px] sm:text-[15px] font-semibold text-frost">Git Changes & Worktree Diff</h2>
                <span className="rounded-full border border-teal-core/40 bg-teal-core/15 px-2 py-0.5 font-mono text-[11px] text-teal-bright">
                  {branch}
                </span>
              </div>
              <div className="flex items-center gap-2 mt-0.5 text-[11px] text-frost-dim">
                <span>{files.length} changed files</span>
                {(totalAdditions > 0 || totalDeletions > 0) && (
                  <span className="flex items-center gap-1 font-mono text-[10px]">
                    <span className="text-mint">+{totalAdditions}</span>
                    <span className="text-ember">-{totalDeletions}</span>
                  </span>
                )}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {/* Tabs */}
            <div className="flex items-center rounded-lg border border-line bg-ink-900/60 p-0.5 text-xs">
              <button
                type="button"
                onClick={() => setActiveTab("diff")}
                className={`px-3 py-1 rounded-md transition ${
                  activeTab === "diff"
                    ? "bg-teal-core text-white font-medium shadow-sm"
                    : "text-frost-dim hover:text-frost"
                }`}
              >
                Diff ({files.length})
              </button>
              <button
                type="button"
                onClick={() => setActiveTab("checkpoints")}
                className={`px-3 py-1 rounded-md transition ${
                  activeTab === "checkpoints"
                    ? "bg-teal-core text-white font-medium shadow-sm"
                    : "text-frost-dim hover:text-frost"
                }`}
              >
                Checkpoints ({checkpoints.length})
              </button>
            </div>

            <button
              type="button"
              onClick={loadGitStatus}
              title="Refresh git status"
              disabled={loading}
              className="w-8 h-8 rounded-lg flex items-center justify-center text-frost-dim hover:text-frost hover:bg-panel-soft transition"
            >
              🔄
            </button>
            <button
              type="button"
              onClick={onClose}
              className="w-8 h-8 rounded-lg flex items-center justify-center text-frost-dim hover:text-frost hover:bg-panel-soft transition"
            >
              ✕
            </button>
          </div>
        </div>

        {/* Content Area */}
        {activeTab === "diff" ? (
          <div className="flex flex-1 min-h-0 divide-x divide-line">
            {/* Left Sidebar: Changed Files */}
            <div className="w-64 sm:w-72 shrink-0 flex flex-col bg-panel-soft/30 overflow-y-auto">
              <div className="flex items-center justify-between px-3 py-2 border-b border-line text-[11px] font-medium text-frost-faint uppercase tracking-wider">
                <span>Working Tree</span>
                {files.length > 0 && (
                  <button
                    type="button"
                    onClick={() => handleDiscard()}
                    className="text-ember hover:underline capitalize"
                  >
                    Discard All
                  </button>
                )}
              </div>

              {files.length === 0 ? (
                <div className="p-6 text-center text-xs text-frost-dim">
                  <span className="block text-2xl mb-2">✨</span>
                  Working tree clean.
                  <p className="text-[11px] text-frost-faint mt-1">No unstaged or staged git changes.</p>
                </div>
              ) : (
                <div className="p-1 space-y-0.5">
                  <button
                    type="button"
                    onClick={() => setSelectedFile(null)}
                    className={`w-full text-left px-2.5 py-1.5 rounded-lg text-xs flex items-center justify-between transition ${
                      selectedFile === null
                        ? "bg-teal-core/20 text-teal-bright font-medium"
                        : "text-frost-dim hover:bg-panel-hover hover:text-frost"
                    }`}
                  >
                    <span className="truncate">All Changes (Workspace)</span>
                    <span className="font-mono text-[10px] text-frost-faint">⌘A</span>
                  </button>

                  {files.map((file) => {
                    const statusColor =
                      file.status === "added"
                        ? "text-mint bg-mint/15"
                        : file.status === "deleted"
                          ? "text-ember bg-ember/15"
                          : file.status === "untracked"
                            ? "text-purple-400 bg-purple-500/15"
                            : "text-amber-hint bg-amber-500/15";
                    const statusLetter =
                      file.status === "added"
                        ? "A"
                        : file.status === "deleted"
                          ? "D"
                          : file.status === "untracked"
                            ? "?"
                            : "M";

                    return (
                      <div
                        key={file.path}
                        onClick={() => setSelectedFile(file.path)}
                        className={`group flex items-center justify-between px-2.5 py-1.5 rounded-lg text-xs cursor-pointer transition ${
                          selectedFile === file.path
                            ? "bg-teal-core/20 text-teal-bright font-medium"
                            : "text-frost-dim hover:bg-panel-hover hover:text-frost"
                        }`}
                      >
                        <div className="flex items-center gap-2 min-w-0 flex-1">
                          <span className={`w-4 h-4 rounded flex items-center justify-center font-mono text-[10px] font-bold ${statusColor}`}>
                            {statusLetter}
                          </span>
                          <span className="truncate font-mono text-[11px]">{file.path}</span>
                        </div>

                        <div className="flex items-center gap-1.5 shrink-0 opacity-0 group-hover:opacity-100 transition-opacity">
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              void handleDiscard(file.path);
                            }}
                            title={`Discard changes in ${file.path}`}
                            className="p-1 rounded hover:bg-panel-soft text-frost-faint hover:text-ember transition"
                          >
                            ✕
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Right Pane: Diff Viewer */}
            <div className="flex-1 flex flex-col min-w-0 bg-ink-950/80 overflow-hidden">
              {/* Diff Header */}
              <div className="flex items-center justify-between px-4 py-2 border-b border-line bg-panel-soft/40 text-xs">
                <span className="font-mono text-[11px] text-frost truncate">
                  {selectedFile ? `diff --git a/${selectedFile} b/${selectedFile}` : "All uncommitted changes"}
                </span>

                <div className="flex items-center gap-2 shrink-0">
                  <button
                    type="button"
                    onClick={sendReviewToChat}
                    className="flex items-center gap-1 px-2.5 py-1 rounded-md border border-teal-core/40 bg-teal-core/15 text-teal-bright font-medium text-[11px] hover:bg-teal-core/25 transition"
                  >
                    <span>🔍</span> Review with AI
                  </button>
                </div>
              </div>

              {/* Diff Content */}
              <div className="flex-1 overflow-auto p-3 font-mono text-[11px] sm:text-[12px] leading-relaxed">
                {diffLoading ? (
                  <div className="text-center py-12 text-frost-dim">Loading diff...</div>
                ) : !diffText ? (
                  <div className="text-center py-12 text-frost-dim">No diff content to display.</div>
                ) : (
                  <DiffHighlighter diff={diffText} />
                )}
              </div>

              {/* Commit Action Bar */}
              {files.length > 0 && (
                <div className="border-t border-line p-3 bg-panel-soft/50 flex flex-wrap items-center gap-2">
                  <input
                    type="text"
                    value={commitMessage}
                    onChange={(e) => setCommitMessage(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void handleCommit();
                      }
                    }}
                    placeholder={`Commit message (e.g. feat: update ${selectedFile || "workspace"})...`}
                    className="flex-1 min-w-[200px] h-8 rounded-lg border border-line bg-ink-900/80 px-3 text-xs text-frost placeholder:text-frost-faint focus:outline-none focus:border-teal-core"
                  />
                  <button
                    type="button"
                    onClick={handleCommit}
                    disabled={committing || !commitMessage.trim()}
                    className="spring-press h-8 px-4 rounded-lg bg-teal-core text-white font-medium text-xs shadow-sm hover:brightness-105 disabled:opacity-40 disabled:cursor-not-allowed transition"
                  >
                    {committing ? "Committing..." : "Commit Changes"}
                  </button>
                </div>
              )}
            </div>
          </div>
        ) : (
          /* Checkpoints Tab */
          <div className="flex-1 overflow-y-auto p-4 sm:p-6 bg-ink-950/70">
            <div className="max-w-3xl mx-auto">
              <div className="mb-4">
                <h3 className="text-sm font-semibold text-frost">File Edit Checkpoints (Undo Vault)</h3>
                <p className="text-xs text-frost-dim">
                  Automatic safety snapshots recorded before the model modifies or edits files in this session.
                </p>
              </div>

              {checkpoints.length === 0 ? (
                <div className="p-8 text-center rounded-xl border border-line bg-panel-soft/30 text-xs text-frost-dim">
                  <span className="block text-2xl mb-2">🛡️</span>
                  No file checkpoints recorded yet for this session.
                  <p className="text-[11px] text-frost-faint mt-1">Checkpoints are created automatically before write_file or edit_file runs.</p>
                </div>
              ) : (
                <div className="space-y-2">
                  {checkpoints.map((cp, idx) => (
                    <div
                      key={cp.backup || idx}
                      className="flex items-center justify-between p-3 rounded-xl border border-line bg-panel-soft/40 hover:bg-panel-soft/70 transition"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-xs font-semibold text-frost truncate">
                            {cp.original}
                          </span>
                          <span className="rounded bg-teal-core/15 px-1.5 py-0.2 font-mono text-[9px] text-teal-bright">
                            {cp.tool}
                          </span>
                        </div>
                        <div className="text-[11px] text-frost-dim mt-0.5">
                          {new Date(cp.at).toLocaleString()} • {Math.round(cp.bytes / 1024)} KB
                        </div>
                      </div>

                      <button
                        type="button"
                        onClick={() => void handleRestoreCheckpoint(cp.original)}
                        className="spring-press ml-3 px-3 py-1.5 rounded-lg border border-line bg-panel-soft text-xs text-frost hover:bg-panel-hover font-medium transition"
                      >
                        Restore File
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

function DiffHighlighter({ diff }: { diff: string }) {
  const lines = diff.split("\n");
  return (
    <div className="space-y-[1px]">
      {lines.map((line, idx) => {
        const isAdd = line.startsWith("+") && !line.startsWith("+++");
        const isDel = line.startsWith("-") && !line.startsWith("---");
        const isHeader = line.startsWith("@@") || line.startsWith("diff ");

        let className = "text-frost-dim";
        let bg = "transparent";

        if (isAdd) {
          className = "text-mint font-medium";
          bg = "rgba(52, 199, 89, 0.12)";
        } else if (isDel) {
          className = "text-ember font-medium";
          bg = "rgba(255, 69, 58, 0.12)";
        } else if (isHeader) {
          className = "text-teal-bright font-semibold";
          bg = "rgba(0, 122, 255, 0.08)";
        }

        return (
          <div
            key={idx}
            className="px-2 py-0.5 rounded-sm whitespace-pre-wrap break-all"
            style={{ backgroundColor: bg }}
          >
            <span className={className}>{line}</span>
          </div>
        );
      })}
    </div>
  );
}
