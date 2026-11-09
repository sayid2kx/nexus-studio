"use client";

import { useEffect, useState } from "react";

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
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm animate-in fade-in"
      onClick={onClose}
    >
      <div
        className="w-full max-w-4xl h-[80vh] flex flex-col rounded-2xl bg-slate-900/95 border border-slate-700/80 shadow-2xl overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-900/50">
          <div className="flex items-center gap-3">
            <span className="text-xl">🌳</span>
            <div>
              <h2 className="text-base font-semibold text-slate-100">Workspace File Explorer</h2>
              <p className="text-xs text-slate-400">Explore directory structure, preview files, or attach to chat</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-slate-800 transition-colors"
          >
            ✕
          </button>
        </div>

        {/* Dual pane: Tree on left, preview on right */}
        <div className="flex-1 flex overflow-hidden">
          {/* Tree column */}
          <div className="w-1/2 border-r border-slate-800 overflow-y-auto p-3 font-mono text-xs text-slate-300">
            {loading ? (
              <div className="py-20 text-center text-slate-500">Scanning workspace directory...</div>
            ) : tree ? (
              <TreeNodeItem
                node={tree}
                selectedPath={selectedFile}
                onSelectFile={handleSelectFile}
                onAttachFile={onAttachFile}
              />
            ) : (
              <div className="py-20 text-center text-slate-500">No tree data available.</div>
            )}
          </div>

          {/* Preview column */}
          <div className="w-1/2 flex flex-col bg-slate-950 overflow-hidden">
            {selectedFile ? (
              <>
                <div className="flex items-center justify-between px-4 py-2.5 border-b border-slate-800 bg-slate-900/40">
                  <span className="font-mono text-xs text-teal-300 truncate max-w-[240px]" title={selectedFile}>
                    {selectedFile}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      onAttachFile(selectedFile);
                      onClose();
                    }}
                    className="px-2.5 py-1 text-xs font-semibold rounded bg-teal-500 hover:bg-teal-400 text-slate-950 transition-colors flex items-center gap-1"
                  >
                    📎 Attach to Prompt
                  </button>
                </div>
                <div className="flex-1 overflow-auto p-4 font-mono text-xs text-slate-300 whitespace-pre leading-relaxed">
                  {contentLoading ? "Loading file content..." : fileContent}
                </div>
              </>
            ) : (
              <div className="flex-1 flex items-center justify-center text-slate-500 text-xs">
                Select a file from the workspace tree to preview
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between px-6 py-2.5 border-t border-slate-800 bg-slate-900/50 text-xs text-slate-500">
          <span>Ignored directories (.git, node_modules, target) are filtered automatically.</span>
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1 text-xs font-medium rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 transition-colors"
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
          className="flex items-center gap-1.5 py-1 px-1.5 rounded hover:bg-slate-800/60 cursor-pointer text-slate-300 font-medium"
        >
          <span className="text-[10px] text-slate-500 w-3 text-center">{collapsed ? "▶" : "▼"}</span>
          <span>📁</span>
          <span className="truncate">{node.name}</span>
        </div>
        {!collapsed && node.children && (
          <div className="pl-4 border-l border-slate-800 ml-2">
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
        isSelected ? "bg-teal-500/20 text-teal-300" : "hover:bg-slate-800/40 text-slate-400 hover:text-slate-200"
      }`}
    >
      <div className="flex items-center gap-1.5 truncate">
        <span className="text-slate-500">📄</span>
        <span className="truncate">{node.name}</span>
      </div>
      <button
        type="button"
        title="Attach to chat"
        onClick={(e) => {
          e.stopPropagation();
          onAttachFile(node.path);
        }}
        className="opacity-0 group-hover:opacity-100 text-[10px] px-1.5 py-0.5 rounded bg-slate-700 hover:bg-teal-600 text-slate-200 transition-opacity"
      >
        +Attach
      </button>
    </div>
  );
}
