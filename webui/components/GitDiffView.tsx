"use client";

import { useEffect, useState, useCallback } from "react";
import { api } from "@/lib/api";
import { pushToast } from "@/lib/store";
import { GitBranch, GitCommit, Plus, Minus, Check } from "lucide-react";

interface GitStatusFile {
  path: string;
  status: string;
  staged: boolean;
  additions: number;
  deletions: number;
}

export default function GitDiffView() {
  const [loading, setLoading] = useState(false);
  const [branch, setBranch] = useState("main");
  const [files, setFiles] = useState<GitStatusFile[]>([]);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [diffText, setDiffText] = useState("");
  const [diffLoading, setDiffLoading] = useState(false);
  const [commitMessage, setCommitMessage] = useState("");
  const [committing, setCommitting] = useState(false);

  const loadStatus = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.gitStatus();
      if (res.ok && res.status) {
        setBranch(res.status.branch);
        setFiles(res.status.files);
        if (res.status.files.length > 0 && !selectedFile) {
          setSelectedFile(res.status.files[0].path);
        }
      }
    } catch {
      // offline / not a git repo
    } finally {
      setLoading(false);
    }
  }, [selectedFile]);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  useEffect(() => {
    if (!selectedFile) return;
    setDiffLoading(true);
    api
      .gitDiff(selectedFile)
      .then((res) => {
        if (res.ok) setDiffText(res.diff);
        else setDiffText("");
      })
      .catch(() => setDiffText(""))
      .finally(() => setDiffLoading(false));
  }, [selectedFile]);

  const handleCommit = async () => {
    if (!commitMessage.trim()) return;
    setCommitting(true);
    try {
      const res = await api.gitCommit(commitMessage.trim());
      if (res.ok) {
        pushToast(`Committed: ${commitMessage.trim()}`);
        setCommitMessage("");
        void loadStatus();
      }
    } catch (e) {
      pushToast(`Commit failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setCommitting(false);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Branch & Status Header */}
      <div className="flex h-9 items-center justify-between border-b border-line px-3 bg-surface-2/40 text-xs">
        <div className="flex items-center gap-1.5 font-mono text-fg">
          <GitBranch size={13} strokeWidth={1.5} className="text-live" />
          <span>{branch}</span>
        </div>
        <span className="font-mono text-2xs tabular-nums text-fg-subtle">
          {files.length} changed file{files.length === 1 ? "" : "s"}
        </span>
      </div>

      {/* Main Split: File List & Diff Viewer */}
      <div className="flex flex-1 min-h-0 flex-col">
        {/* Changed Files List */}
        <div className="max-h-36 overflow-y-auto border-b border-line p-1.5 space-y-0.5">
          {files.length === 0 ? (
            <div className="p-3 text-center text-xs text-fg-muted">Working tree clean</div>
          ) : (
            files.map((f) => {
              const isSelected = selectedFile === f.path;
              return (
                <button
                  key={f.path}
                  onClick={() => setSelectedFile(f.path)}
                  className={`flex h-7 w-full items-center justify-between rounded px-2 text-xs transition ${
                    isSelected
                      ? "bg-surface-2 text-fg font-medium"
                      : "text-fg-muted hover:bg-surface-2/60 hover:text-fg"
                  }`}
                >
                  <span className="truncate pr-2 font-mono text-2xs">{f.path}</span>
                  <div className="flex items-center gap-1.5 font-mono text-2xs tabular-nums shrink-0">
                    {f.additions > 0 && <span className="text-ok">+{f.additions}</span>}
                    {f.deletions > 0 && <span className="text-err">-{f.deletions}</span>}
                  </div>
                </button>
              );
            })
          )}
        </div>

        {/* Diff Content Viewer */}
        <div className="flex-1 min-h-0 overflow-auto p-3 font-mono text-2xs leading-relaxed bg-surface-1">
          {diffLoading ? (
            <div className="text-fg-subtle">Loading diff…</div>
          ) : diffText ? (
            <div className="space-y-0.5">
              {diffText.split("\n").map((line, idx) => {
                const isAdd = line.startsWith("+") && !line.startsWith("+++");
                const isDel = line.startsWith("-") && !line.startsWith("---");
                const isHunk = line.startsWith("@@");

                return (
                  <div
                    key={idx}
                    className={`px-1.5 py-0.5 rounded ${
                      isAdd
                        ? "bg-ok-soft text-ok"
                        : isDel
                          ? "bg-err-soft text-err"
                          : isHunk
                            ? "text-fg-subtle"
                            : "text-fg-muted"
                    }`}
                  >
                    {line}
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="text-fg-subtle">Select a file to inspect diff</div>
          )}
        </div>
      </div>

      {/* Commit Box pinned to the bottom (Section 12) */}
      <div className="border-t border-line bg-surface-2/40 p-3 space-y-2">
        <input
          type="text"
          value={commitMessage}
          onChange={(e) => setCommitMessage(e.target.value)}
          placeholder="Commit message…"
          onKeyDown={(e) => {
            if (e.key === "Enter") handleCommit();
          }}
          className="h-8 w-full rounded border border-field-edge bg-surface-1 px-2.5 text-xs text-fg placeholder:text-fg-subtle outline-none focus:border-live"
        />
        <button
          type="button"
          disabled={!commitMessage.trim() || committing}
          onClick={handleCommit}
          className="flex h-8 w-full items-center justify-center gap-1.5 rounded bg-primary text-primary-fg text-xs font-medium hover:opacity-90 disabled:opacity-50 transition"
        >
          <GitCommit size={13} strokeWidth={1.5} />
          <span>{committing ? "Committing…" : "Commit changes"}</span>
        </button>
      </div>
    </div>
  );
}
