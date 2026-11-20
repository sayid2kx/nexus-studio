"use client";

import { useEffect, useState } from "react";
import { openHtmlInNewTab } from "@/lib/codex";

interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  size?: number;
  children?: TreeNode[];
}

interface FileExplorerProps {
  open: boolean;
  onClose: () => void;
  onAttachFile: (path: string) => void;
}

export function FileExplorer({ open, onClose, onAttachFile }: FileExplorerProps) {
  const [tree, setTree] = useState<TreeNode | null>(null);
  const [loading, setLoading] = useState<boolean>(false);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [fileContent, setFileContent] = useState<string>("");
  const [contentLoading, setContentLoading] = useState<boolean>(false);
  const [mobileTab, setMobileTab] = useState<"tree" | "preview">("tree");

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (alive) setLoading(true);
    });
    fetch("/api/tree?maxDepth=4")
      .then((res) => res.json())
      .then((data) => {
        if (!alive) return;
        if (data.ok && data.tree) setTree(data.tree);
      })
      .catch(() => {})
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open]);

  const handleSelectFile = (path: string) => {
    setSelectedFile(path);
    setMobileTab("preview");
    setContentLoading(true);
    fetch(`/api/file/read?path=${encodeURIComponent(path)}&limit=300`)
      .then((res) => res.json())
      .then((data) => {
        if (data.ok) setFileContent(data.content);
        else setFileContent(`Error: ${data.error || "Could not read file"}`);
      })
      .catch((err) => setFileContent(`Read error: ${err.message}`))
      .finally(() => setContentLoading(false));
  };

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Workspace file explorer"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass glass-card h-[90vh] w-full max-w-4xl flex flex-col rounded-[26px] shadow-2xl anim-sheet outline-none sm:h-[80vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line bg-panel-soft/40 px-6 py-4">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[13px] bg-teal-bright/12 text-[18px] text-teal-bright">
            🌳
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold tracking-[-0.02em] text-frost">Workspace File Explorer</h2>
            <p className="mt-0.5 text-[11.5px] text-frost-dim">Explore the directory structure, preview files, or attach to chat</p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close file explorer"
            className="grid h-8 w-8 shrink-0 place-items-center rounded-full text-frost-dim transition hover:bg-panel-soft hover:text-frost"
          >
            ✕
          </button>
        </div>

        {/* Mobile tabs */}
        {selectedFile && (
          <div className="flex shrink-0 items-center gap-2 border-b border-line bg-panel-soft/30 p-2 md:hidden">
            <button
              type="button"
              onClick={() => setMobileTab("tree")}
              aria-pressed={mobileTab === "tree"}
              className={`flex-1 rounded-[10px] py-1.5 text-center text-[11.5px] font-medium transition ${mobileTab === "tree" ? "bg-teal-bright/15 text-teal-bright" : "text-frost-dim"}`}
            >
              📁 Tree View
            </button>
            <button
              type="button"
              onClick={() => setMobileTab("preview")}
              aria-pressed={mobileTab === "preview"}
              className={`flex-1 rounded-[10px] py-1.5 text-center text-[11.5px] font-medium transition ${mobileTab === "preview" ? "bg-teal-bright/15 text-teal-bright" : "text-frost-dim"}`}
            >
              📄 Preview ({selectedFile.split("/").pop()})
            </button>
          </div>
        )}

        {/* Dual pane */}
        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          {/* Tree column */}
          <div
            className={`flex min-h-0 w-full flex-col border-r border-line overflow-y-auto p-2 font-mono text-[12px] text-frost-dim ${
              mobileTab === "tree" || !selectedFile ? "flex flex-1" : "hidden md:flex md:flex-col"
            }`}
            role="tree"
            aria-label="Workspace tree"
          >
            {loading ? (
              <div className="py-14 text-center text-frost-faint">Scanning workspace directory…</div>
            ) : tree ? (
              <TreeNodeItem node={tree} selectedPath={selectedFile} onSelectFile={handleSelectFile} onAttachFile={onAttachFile} depth={0} />
            ) : (
              <div className="py-14 text-center text-frost-faint">No tree data available.</div>
            )}
          </div>

          {/* Preview column */}
          <div
            className={`flex min-h-0 w-full flex-col overflow-hidden bg-surface-inset md:w-1/2 ${
              mobileTab === "preview" && selectedFile ? "flex" : "hidden md:flex"
            }`}
          >
            {selectedFile ? (
              <>
                <div className="flex items-center justify-between gap-3 border-b border-line bg-panel-soft/40 px-4 py-3 sm:px-5">
                  <div className="flex items-center gap-2 min-w-0">
                    <FileGlyph name={selectedFile} />
                    <span className="truncate font-mono text-[11.5px] text-frost" title={selectedFile}>{selectedFile}</span>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    {/\.(html?|svg)$/i.test(selectedFile) && (
                      <button
                        type="button"
                        onClick={() => openHtmlInNewTab(fileContent)}
                        className="spring-press flex items-center gap-1.5 rounded-full border border-teal-bright/30 bg-teal-bright/10 px-3 py-1.5 text-[11.5px] font-medium text-teal-bright transition hover:bg-teal-bright/20"
                        title="Preview rendered HTML in a new browser tab"
                      >
                        <span>🌐</span>
                        <span>Preview in Browser</span>
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => {
                        onAttachFile(selectedFile);
                        onClose();
                      }}
                      className="spring-press flex items-center gap-1.5 rounded-full bg-teal-bright px-3.5 py-1.5 text-[11.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95"
                    >
                      📎 Attach
                    </button>
                    <button type="button" onClick={() => setMobileTab("tree")} className="grid h-7 w-7 place-items-center rounded-full text-frost-dim hover:bg-panel-soft hover:text-frost md:hidden" aria-label="Back to tree">
                      ✕
                    </button>
                  </div>
                </div>
                <div className="flex-1 overflow-auto p-4 font-mono text-[12px] leading-relaxed whitespace-pre text-frost select-text">
                  {contentLoading ? "Loading file content…" : fileContent || "This file is empty."}
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-[12px] text-frost-faint">
                Select a file from the workspace tree to preview
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-2 border-t border-line bg-panel-soft/40 px-6 py-3">
          <span className="truncate text-[11.5px] text-frost-faint">
            Ignored directories (.git, node_modules, target, dist, venv) are filtered.
          </span>
          <button
            type="button"
            onClick={onClose}
            className="spring-press rounded-[12px] bg-panel-soft px-4 py-2 text-[12.5px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

const LANG_COLOR: Record<string, string> = {
  ts: "text-blue-frost", tsx: "text-blue-frost", js: "text-amber-hint", jsx: "text-amber-hint",
  py: "text-amber-hint", rs: "text-teal-bright", css: "text-teal-bright", scss: "text-violet-frost",
  html: "text-pink-frost", json: "text-violet-frost", md: "text-frost-faint", sh: "text-mint",
};

function FileGlyph({ name }: { name: string }) {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  const color = LANG_COLOR[ext] ?? "text-frost-faint";
  return <span className={`text-[14px] ${color}`}>{emojiFor(ext)}</span>;
}

function emojiFor(ext: string): string {
  switch (ext) {
    case "ts": case "tsx": case "js": case "jsx": case "py": case "rs": case "go":
      return "💻";
    case "json": return "📦";
    case "css": case "scss": return "🎨";
    case "html": case "svg": return "🌐";
    case "md": return "📝";
    default: return "📄";
  }
}

function TreeNodeItem({
  node,
  selectedPath,
  onSelectFile,
  onAttachFile,
  depth,
}: {
  node: TreeNode;
  selectedPath: string | null;
  onSelectFile: (path: string) => void;
  onAttachFile: (path: string) => void;
  depth: number;
}) {
  const [collapsed, setCollapsed] = useState<boolean>(false);
  const isSelected = selectedPath === node.path;

  if (node.isDir) {
    const isOpen = !collapsed;
    return (
      <div className="select-none" style={{ marginLeft: depth > 0 ? 14 : 0 }}>
        <div
          onClick={() => setCollapsed(!collapsed)}
          role="treeitem"
          aria-expanded={isOpen}
          className="group flex cursor-pointer items-center gap-2 rounded-[10px] py-1.5 px-2 text-frost font-medium transition hover:bg-panel-soft"
        >
          <Chevron className="transition" open={isOpen} />
          <span className="grid h-3.5 w-3.5 shrink-0 place-items-center">
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" className="text-teal-bright" aria-hidden="true">
              <path d="M3.5 6v7a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V5a1 1 0 0 0-1-1h-4l-1.5-2H4a1 1 0 0 0-1 1Z" />
            </svg>
          </span>
          <span className="min-w-0 flex-1 truncate text-[12.5px]">{node.name}</span>
          {node.children && (
            <span className="rounded-full bg-panel-hover px-1.5 py-0.5 text-[9.5px] tabular-nums text-frost-faint">{node.children.length}</span>
          )}
        </div>
        {isOpen && node.children && (
          <div className="mt-0.5 space-y-0.5 border-l border-line/70 pl-3">
            {node.children.map((child) => (
              <TreeNodeItem
                key={child.path}
                node={child}
                selectedPath={selectedPath}
                onSelectFile={onSelectFile}
                onAttachFile={onAttachFile}
                depth={depth + 1}
              />
            ))}
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      role="treeitem"
      onClick={() => onSelectFile(node.path)}
      className={`group flex items-center justify-between gap-2 rounded-[10px] py-1.5 px-2 cursor-pointer transition-colors ${
        isSelected
          ? "bg-teal-bright/12 text-teal-bright"
          : "hover:bg-panel-soft text-frost-dim hover:text-frost"
      }`}
      style={{ marginLeft: depth > 0 ? 20 : 0 }}
    >
      <div className="flex min-w-0 items-center gap-2">
        <FileGlyph name={node.name} />
        <span className="truncate text-[12.5px]">{node.name}</span>
      </div>
      <button
        type="button"
        title="Attach to chat"
        aria-label={`Attach ${node.name} to chat`}
        onClick={(e) => {
          e.stopPropagation();
          onAttachFile(node.path);
        }}
        className="pointer-coarse:opacity-100 spring-press hidden rounded-full border border-line bg-panel-soft px-1.5 py-0.5 text-[9.5px] text-frost-dim opacity-80 transition-opacity hover:bg-teal-bright/15 hover:text-teal-bright sm:opacity-0 sm:group-hover:opacity-100"
      >
        +
      </button>
    </div>
  );
}

function Chevron({ open }: { open: boolean; className?: string }) {
  return (
    <svg width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={`text-frost-faint transition-transform ${open ? "rotate-90" : ""}`} aria-hidden="true">
      <path d="m6 3 5 5-5 5" />
    </svg>
  );
}
