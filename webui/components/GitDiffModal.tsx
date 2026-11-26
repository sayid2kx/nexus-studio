"use client";

import { useEffect, useState, useCallback } from "react";
import {
  GitBranch,
  RefreshCw,
  X,
  Sparkles,
  Undo2,
  Check,
  Search,
} from "lucide-react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";
import { useModalFocus } from "@/lib/use-modal-focus";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";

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
    void loadDiff(selectedFile || undefined);
  }, [open, selectedFile, loadDiff]);

  const sendReviewToChat = () => {
    const prompt = selectedFile
      ? `Review my git changes in ${selectedFile} for bugs, security risks, and regressions.`
      : "Review my current git changes for bugs, security risks, and regressions.";
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: prompt }));
    onClose();
  };

  const handleDiscard = async (path?: string) => {
    const label = path
      ? `Discard changes in ${path}?`
      : "Discard ALL uncommitted changes in worktree?";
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
        pushToast(`Committed [${res.result.commitSha}]: ${res.result.message}`);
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
        pushToast(res.message || `Restored ${file}`);
        await loadCheckpoints();
        await loadGitStatus();
        await loadDiff(selectedFile || undefined);
      }
    } catch (e) {
      pushToast(`Undo failed: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Git changes and diff viewer"
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-5 bg-canvas/70 backdrop-blur-sm anim-fade"
      onClick={onClose}
    >
      <div
        ref={panelRef}
        className="w-full max-w-5xl h-[90vh] sm:h-[84vh] flex flex-col rounded-2xl border border-line bg-surface-1 shadow-modal overflow-hidden anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-3 px-6 py-3.5 border-b border-line">
          <div className="flex items-center gap-3 min-w-0">
            <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-fg-muted">
              <GitBranch className="h-4 w-4" />
            </span>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-sm font-semibold text-fg">Git changes and worktree diff</h2>
                <Badge variant="secondary" className="font-mono text-[11px]">
                  {branch}
                </Badge>
              </div>
              <div className="flex items-center gap-2 mt-0.5 text-xs text-fg-subtle">
                <span>{files.length} changed files</span>
                {(totalAdditions > 0 || totalDeletions > 0) && (
                  <span className="flex items-center gap-1 font-mono text-[10.5px]">
                    <span className="text-ok">+{totalAdditions}</span>
                    <span className="text-err">-{totalDeletions}</span>
                  </span>
                )}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {/* Tabs */}
            <div className="flex items-center rounded-lg border border-line bg-surface-2 p-0.5 text-xs">
              <button
                type="button"
                onClick={() => setActiveTab("diff")}
                className={`px-3 py-1 rounded-md transition ${
                  activeTab === "diff"
                    ? "bg-surface-1 text-fg shadow-sm font-medium"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                Diff ({files.length})
              </button>
              <button
                type="button"
                onClick={() => setActiveTab("checkpoints")}
                className={`px-3 py-1 rounded-md transition ${
                  activeTab === "checkpoints"
                    ? "bg-surface-1 text-fg shadow-sm font-medium"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                Checkpoints ({checkpoints.length})
              </button>
            </div>

            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={loadGitStatus}
              title="Refresh git status"
              disabled={loading}
              className="text-fg-subtle hover:text-fg"
            >
              <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={onClose}
              className="text-fg-subtle hover:text-fg"
            >
              <X className="h-4 w-4" />
            </Button>
          </div>
        </div>

        {/* Content Area */}
        {activeTab === "diff" ? (
          <div className="flex flex-1 min-h-0 divide-x divide-line">
            {/* Left Sidebar: Changed Files */}
            <div className="w-64 sm:w-72 shrink-0 flex flex-col bg-surface-2/40 overflow-y-auto">
              <div className="flex items-center justify-between px-3 py-2 border-b border-line text-[11px] font-medium text-fg-subtle uppercase tracking-wider">
                <span>Working tree</span>
                {files.length > 0 && (
                  <button
                    type="button"
                    onClick={() => handleDiscard()}
                    className="text-err hover:underline capitalize"
                  >
                    Discard all
                  </button>
                )}
              </div>

              {files.length === 0 ? (
                <div className="p-6 text-center text-xs text-fg-subtle">
                  Working tree clean.
                  <p className="text-[11px] text-fg-subtle mt-1">No unstaged or staged git changes.</p>
                </div>
              ) : (
                <div className="p-1 space-y-0.5">
                  <button
                    type="button"
                    onClick={() => setSelectedFile(null)}
                    className={`w-full text-left px-2.5 py-1.5 rounded-lg text-xs flex items-center justify-between transition ${
                      selectedFile === null
                        ? "bg-surface-3 text-fg font-medium"
                        : "text-fg-muted hover:bg-surface-2 hover:text-fg"
                    }`}
                  >
                    <span className="truncate">All changes (workspace)</span>
                    <span className="font-mono text-[10px] text-fg-subtle">⌘A</span>
                  </button>

                  {files.map((file) => {
                    const statusColor =
                      file.status === "added"
                        ? "text-ok bg-ok-soft"
                        : file.status === "deleted"
                          ? "text-err bg-err-soft"
                          : file.status === "untracked"
                            ? "text-fg-muted bg-surface-3"
                            : "text-attn bg-attn-soft";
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
                            ? "bg-surface-3 text-fg font-medium"
                            : "text-fg-muted hover:bg-surface-2 hover:text-fg"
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
                            className="p-1 rounded text-fg-subtle hover:text-err transition"
                          >
                            <X className="h-3 w-3" />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Right Pane: Diff Viewer */}
            <div className="flex-1 flex flex-col min-w-0 bg-surface-2/20 overflow-hidden">
              {/* Diff Header */}
              <div className="flex items-center justify-between px-4 py-2 border-b border-line bg-surface-1 text-xs">
                <span className="font-mono text-[11px] text-fg truncate">
                  {selectedFile ? `diff --git a/${selectedFile} b/${selectedFile}` : "All uncommitted changes"}
                </span>

                <div className="flex items-center gap-2 shrink-0">
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    onClick={sendReviewToChat}
                    className="gap-1.5 text-xs"
                  >
                    <Search className="h-3 w-3" />
                    <span>Review with agent</span>
                  </Button>
                </div>
              </div>

              {/* Diff Content */}
              <div className="flex-1 overflow-auto p-3 font-mono text-xs leading-relaxed">
                {diffLoading ? (
                  <div className="text-center py-12 text-fg-subtle">Loading diff...</div>
                ) : !diffText ? (
                  <div className="text-center py-12 text-fg-subtle">No diff content to display.</div>
                ) : (
                  <DiffHighlighter diff={diffText} />
                )}
              </div>

              {/* Commit Action Bar */}
              {files.length > 0 && (
                <div className="border-t border-line p-3 bg-surface-1 flex flex-wrap items-center gap-2">
                  <Input
                    type="text"
                    value={commitMessage}
                    onChange={(e) => setCommitMessage(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void handleCommit();
                      }
                    }}
                    placeholder={`Commit message (e.g. feat: update ${selectedFile || "workspace"})…`}
                    className="flex-1 min-w-[200px] h-8 text-xs"
                  />
                  <Button
                    type="button"
                    variant="default"
                    size="sm"
                    onClick={handleCommit}
                    disabled={committing || !commitMessage.trim()}
                  >
                    {committing ? "Committing…" : "Commit changes"}
                  </Button>
                </div>
              )}
            </div>
          </div>
        ) : (
          /* Checkpoints Tab */
          <div className="flex-1 overflow-y-auto p-4 sm:p-6 bg-surface-2/20">
            <div className="max-w-3xl mx-auto">
              <div className="mb-4">
                <h3 className="text-sm font-semibold text-fg">File edit checkpoints (undo vault)</h3>
                <p className="text-xs text-fg-subtle">
                  Automatic safety snapshots recorded before the model modifies or edits files in this session.
                </p>
              </div>

              {checkpoints.length === 0 ? (
                <div className="p-8 text-center rounded-xl border border-line bg-surface-2 text-xs text-fg-subtle">
                  No file checkpoints recorded yet for this session.
                  <p className="text-[11px] text-fg-subtle mt-1">
                    Checkpoints are created automatically before write_file or edit_file runs.
                  </p>
                </div>
              ) : (
                <div className="space-y-2">
                  {checkpoints.map((cp, idx) => (
                    <div
                      key={cp.backup || idx}
                      className="flex items-center justify-between p-3 rounded-xl border border-line bg-surface-2 hover:bg-surface-3 transition"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-xs font-semibold text-fg truncate">
                            {cp.original}
                          </span>
                          <span className="rounded bg-surface-3 px-1.5 py-0.2 font-mono text-[9px] text-fg-muted">
                            {cp.tool}
                          </span>
                        </div>
                        <div className="text-[11px] text-fg-subtle mt-0.5">
                          {new Date(cp.at).toLocaleString()} • {Math.round(cp.bytes / 1024)} KB
                        </div>
                      </div>

                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        onClick={() => void handleRestoreCheckpoint(cp.original)}
                        className="ml-3 text-xs"
                      >
                        Restore file
                      </Button>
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

        let className = "text-fg-muted";
        let bgClass = "transparent";

        if (isAdd) {
          className = "text-ok font-medium";
          bgClass = "bg-ok-soft/30";
        } else if (isDel) {
          className = "text-err font-medium";
          bgClass = "bg-err-soft/30";
        } else if (isHeader) {
          className = "text-live font-semibold";
          bgClass = "bg-live-soft/20";
        }

        return (
          <div
            key={idx}
            className={`px-2 py-0.5 rounded-sm whitespace-pre-wrap break-all ${bgClass}`}
          >
            <span className={className}>{line}</span>
          </div>
        );
      })}
    </div>
  );
}
