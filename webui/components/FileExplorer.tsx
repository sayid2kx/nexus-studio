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
        if (data.ok && data.tree) {
          setTree(data.tree);
        }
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
        if (data.ok) {
          setFileContent(data.content);
        } else {
          setFileContent(`Error: ${data.error || "Could not read file"}`);
        }
      })
      .catch((err) => setFileContent(`Read error: ${err.message}`))
      .finally(() => setContentLoading(false));
  };

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass w-full max-w-4xl h-[90vh] sm:h-[80vh] flex flex-col rounded-2xl border border-line shadow-2xl overflow-hidden anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-4 sm:px-6 py-3.5 border-b border-line bg-panel-soft/60">
          <div className="flex items-center gap-2.5">
            <span className="text-xl">🌳</span>
            <div>
              <h2 className="text-[14px] sm:text-base font-semibold text-frost">Workspace File Explorer</h2>
              <p className="text-[11px] sm:text-xs text-frost-dim">Explore directory structure, preview files, or attach to chat</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-frost-dim hover:text-frost hover:bg-panel-soft transition-colors"
          >
            ✕
          </button>
        </div>

        {/* Mobile Tab Indicator (only shown on small screens when a file is selected) */}
        {selectedFile && (
          <div className="flex md:hidden items-center border-b border-line bg-panel-soft/80 p-1 text-xs">
            <button
              type="button"
              onClick={() => setMobileTab("tree")}
              className={`flex-1 py-1.5 rounded-lg text-center font-medium transition ${
                mobileTab === "tree" ? "bg-teal-core text-white shadow-sm" : "text-frost-dim hover:text-frost"
              }`}
            >
              📁 Tree View
            </button>
            <button
              type="button"
              onClick={() => setMobileTab("preview")}
              className={`flex-1 py-1.5 rounded-lg text-center font-medium transition ${
                mobileTab === "preview" ? "bg-teal-core text-white shadow-sm" : "text-frost-dim hover:text-frost"
              }`}
            >
              📄 Preview ({selectedFile.split("/").pop()})
            </button>
          </div>
        )}

        {/* Dual pane: Tree on left, preview on right */}
        <div className="flex-1 flex flex-col md:flex-row overflow-hidden min-h-0">
          {/* Tree column */}
          <div
            className={`w-full md:w-1/2 border-r border-line overflow-y-auto p-3 font-mono text-xs text-frost-dim ${
              mobileTab === "tree" || !selectedFile ? "flex flex-col flex-1" : "hidden md:flex md:flex-col"
            }`}
          >
            {loading ? (
              <div className="py-20 text-center text-frost-faint">Scanning workspace directory...</div>
            ) : tree ? (
              <TreeNodeItem
                node={tree}
                selectedPath={selectedFile}
                onSelectFile={handleSelectFile}
                onAttachFile={onAttachFile}
              />
            ) : (
              <div className="py-20 text-center text-frost-faint">No tree data available.</div>
            )}
          </div>

          {/* Preview column */}
          <div
            className={`w-full md:w-1/2 flex flex-col bg-surface-inset overflow-hidden ${
              mobileTab === "preview" && selectedFile ? "flex flex-1" : "hidden md:flex"
            }`}
          >
            {selectedFile ? (
              <>
                <div className="flex items-center justify-between px-4 py-2.5 border-b border-line bg-panel-soft/50">
                  <span className="font-mono text-xs text-teal-bright truncate max-w-[200px] sm:max-w-[260px]" title={selectedFile}>
                    {selectedFile}
                  </span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => setMobileTab("tree")}
                      className="md:hidden px-2 py-1 text-xs rounded border border-line bg-panel-soft text-frost-dim hover:text-frost"
                    >
                      ← Back
                    </button>
                    {/\.(html?|svg)$/i.test(selectedFile) && (
                      <button
                        type="button"
                        onClick={() => openHtmlInNewTab(fileContent)}
                        className="px-2.5 py-1 text-xs font-semibold rounded-lg border border-teal-core/40 bg-teal-core/15 text-teal-bright hover:bg-teal-core/25 transition shadow-sm flex items-center gap-1"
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
                      className="px-2.5 py-1 text-xs font-semibold rounded-lg bg-teal-core hover:brightness-110 text-white transition shadow-sm flex items-center gap-1"
                    >
                      📎 Attach
                    </button>
                  </div>
                </div>
                <div className="flex-1 overflow-auto p-4 font-mono text-xs text-frost leading-relaxed whitespace-pre select-text">
                  {contentLoading ? "Loading file content..." : fileContent}
                </div>
              </>
            ) : (
              <div className="flex-1 flex items-center justify-center text-frost-faint text-xs">
                Select a file from the workspace tree to preview
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between px-4 sm:px-6 py-2.5 border-t border-line bg-panel-soft/60 text-[11px] sm:text-xs text-frost-faint">
          <span className="truncate">Ignored directories (.git, node_modules, target) are filtered.</span>
          <button
            type="button"
            onClick={onClose}
            className="spring-press px-3 py-1 text-xs font-medium rounded-lg border border-line bg-panel-soft hover:bg-panel-hover text-frost-dim transition"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

function TreeNodeItem({
  node,
  selectedPath,
  onSelectFile,
  onAttachFile,
}: {
  node: TreeNode;
  selectedPath: string | null;
  onSelectFile: (path: string) => void;
  onAttachFile: (path: string) => void;
}) {
  const [collapsed, setCollapsed] = useState<boolean>(false);
  const isSelected = selectedPath === node.path;

  if (node.isDir) {
    return (
      <div className="select-none">
        <div
          onClick={() => setCollapsed(!collapsed)}
          className="flex items-center gap-1.5 py-1 px-1.5 rounded hover:bg-panel-hover cursor-pointer text-frost font-medium"
        >
          <span className="text-[10px] text-frost-faint w-3 text-center">{collapsed ? "▶" : "▼"}</span>
          <span>📁</span>
          <span className="truncate">{node.name}</span>
        </div>
        {!collapsed && node.children && (
          <div className="pl-4 border-l border-line ml-2">
            {node.children.map((child) => (
              <TreeNodeItem
                key={child.path}
                node={child}
                selectedPath={selectedPath}
                onSelectFile={onSelectFile}
                onAttachFile={onAttachFile}
              />
            ))}
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      onClick={() => onSelectFile(node.path)}
      className={`group flex items-center justify-between py-1 px-1.5 rounded cursor-pointer transition-colors ${
        isSelected ? "bg-teal-core/20 text-teal-bright" : "hover:bg-panel-hover text-frost-dim hover:text-frost"
      }`}
    >
      <div className="flex items-center gap-1.5 truncate">
        <span className="text-frost-faint">📄</span>
        <span className="truncate">{node.name}</span>
      </div>
      <button
        type="button"
        title="Attach to chat"
        onClick={(e) => {
          e.stopPropagation();
          onAttachFile(node.path);
        }}
        className="opacity-80 sm:opacity-0 sm:group-hover:opacity-100 pointer-coarse:opacity-100 text-[10px] px-1.5 py-1 pointer-fine:py-0.5 min-h-8 pointer-fine:min-h-0 rounded bg-panel-soft border border-line hover:bg-teal-core hover:text-white text-frost-dim transition-opacity"
      >
        +Attach
      </button>
    </div>
  );
}
