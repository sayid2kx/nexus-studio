"use client";

import { useEffect, useState } from "react";
import { Folder, FolderOpen, FileText, ChevronRight, ChevronDown, FileCode } from "lucide-react";
import { pushToast } from "@/lib/store";

interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  size?: number;
  children?: TreeNode[];
}

export default function FileExplorerView() {
  const [tree, setTree] = useState<TreeNode | null>(null);
  const [loading, setLoading] = useState(false);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [fileContent, setFileContent] = useState<string>("");
  const [contentLoading, setContentLoading] = useState(false);

  useEffect(() => {
    let alive = true;
    setLoading(true);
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
  }, []);

  const handleSelectFile = (path: string) => {
    setSelectedFile(path);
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

  const handleAttachToComposer = (filePath: string) => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: `@${filePath} ` }));
    pushToast(`Attached @${filePath}`);
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* File Tree List */}
      <div className="flex-1 min-h-0 overflow-y-auto p-2">
        {loading ? (
          <div className="p-4 text-center text-xs text-fg-subtle">Indexing files…</div>
        ) : tree?.children && tree.children.length > 0 ? (
          <div className="space-y-0.5">
            {tree.children.map((child) => (
              <TreeItem
                key={child.path}
                node={child}
                depth={0}
                selectedPath={selectedFile}
                onSelectFile={handleSelectFile}
                onAttachFile={handleAttachToComposer}
              />
            ))}
          </div>
        ) : (
          <div className="p-4 text-center text-xs text-fg-muted">No files found</div>
        )}
      </div>

      {/* File Preview Pane if a file is selected */}
      {selectedFile && (
        <div className="h-64 shrink-0 border-t border-line bg-surface-2/40 flex flex-col">
          <div className="flex h-8 items-center justify-between border-b border-line px-3 bg-surface-2 text-xs">
            <span className="font-mono text-2xs truncate text-fg-muted">{selectedFile}</span>
            <button
              onClick={() => handleAttachToComposer(selectedFile)}
              className="rounded bg-surface-3 px-2 py-0.5 text-2xs text-fg hover:bg-surface-1 transition"
            >
              Attach
            </button>
          </div>
          <div className="flex-1 overflow-auto p-2 font-mono text-2xs text-fg-muted leading-relaxed">
            {contentLoading ? (
              <span className="text-fg-subtle">Reading file…</span>
            ) : (
              <pre className="whitespace-pre">{fileContent}</pre>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function TreeItem({
  node,
  depth,
  selectedPath,
  onSelectFile,
  onAttachFile,
}: {
  node: TreeNode;
  depth: number;
  selectedPath: string | null;
  onSelectFile: (path: string) => void;
  onAttachFile: (path: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const isSelected = selectedPath === node.path;

  if (node.isDir) {
    return (
      <div>
        <button
          type="button"
          onClick={() => setOpen(!open)}
          style={{ paddingLeft: `${depth * 12 + 6}px` }}
          className="flex h-7 w-full items-center gap-1.5 rounded text-xs text-fg-muted hover:bg-surface-2 hover:text-fg transition"
        >
          {open ? (
            <ChevronDown size={14} className="shrink-0 text-fg-subtle" />
          ) : (
            <ChevronRight size={14} className="shrink-0 text-fg-subtle" />
          )}
          {open ? (
            <FolderOpen size={16} strokeWidth={1.5} className="shrink-0 text-live" />
          ) : (
            <Folder size={16} strokeWidth={1.5} className="shrink-0 text-fg-subtle" />
          )}
          <span className="truncate">{node.name}</span>
        </button>

        {open && node.children && (
          <div className="relative pl-3">
            {/* Indent guide as a hairline (Section 12) */}
            <div className="absolute left-2.5 top-0 bottom-0 w-px bg-line" />
            {node.children.map((child) => (
              <TreeItem
                key={child.path}
                node={child}
                depth={depth + 1}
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
      style={{ paddingLeft: `${depth * 12 + 20}px` }}
      onClick={() => onSelectFile(node.path)}
      className={`group flex h-7 items-center justify-between rounded pr-2 text-xs transition cursor-pointer ${
        isSelected
          ? "bg-surface-2 text-fg font-medium"
          : "text-fg-muted hover:bg-surface-2/60 hover:text-fg"
      }`}
    >
      <div className="flex items-center gap-1.5 min-w-0">
        <FileCode size={16} strokeWidth={1.5} className="shrink-0 text-fg-subtle" />
        <span className="truncate">{node.name}</span>
      </div>

      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          onAttachFile(node.path);
        }}
        className="hidden group-hover:block rounded px-1.5 py-0.5 text-2xs text-fg-subtle hover:bg-surface-3 hover:text-fg"
        title="Attach to composer"
      >
        +@
      </button>
    </div>
  );
}
