"use client";

import { useEffect, useState } from "react";
import {
  FolderTree,
  Folder,
  FolderOpen,
  FileCode,
  FileText,
  File,
  Globe,
  Paperclip,
  X,
  ChevronRight,
} from "lucide-react";
import { openHtmlInNewTab } from "@/lib/codex";
import { Button } from "@/components/ui/button";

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
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-5 bg-canvas/70 backdrop-blur-sm anim-fade"
      onClick={onClose}
    >
      <div
        className="h-[88vh] w-full max-w-4xl flex flex-col rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet outline-none sm:h-[80vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line px-6 py-4">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-fg-muted">
            <FolderTree className="h-4 w-4" />
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-sm font-semibold tracking-tight text-fg">Workspace file explorer</h2>
            <p className="mt-0.5 text-xs text-fg-subtle">
              Explore the directory structure, preview files, or attach to prompt
            </p>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close file explorer"
            className="text-fg-subtle hover:text-fg"
          >
            <X className="h-4 w-4" />
          </Button>
        </div>

        {/* Mobile tabs */}
        {selectedFile && (
          <div className="flex shrink-0 items-center gap-2 border-b border-line bg-surface-2 p-2 md:hidden">
            <button
              type="button"
              onClick={() => setMobileTab("tree")}
              aria-pressed={mobileTab === "tree"}
              className={`flex-1 rounded-lg py-1.5 text-center text-xs font-medium transition ${
                mobileTab === "tree" ? "bg-surface-1 text-fg shadow-sm" : "text-fg-muted"
              }`}
            >
              Tree view
            </button>
            <button
              type="button"
              onClick={() => setMobileTab("preview")}
              aria-pressed={mobileTab === "preview"}
              className={`flex-1 rounded-lg py-1.5 text-center text-xs font-medium transition ${
                mobileTab === "preview" ? "bg-surface-1 text-fg shadow-sm" : "text-fg-muted"
              }`}
            >
              Preview ({selectedFile.split("/").pop()})
            </button>
          </div>
        )}

        {/* Dual pane */}
        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          {/* Tree column */}
          <div
            className={`flex min-h-0 w-full flex-col border-r border-line overflow-y-auto p-2 font-mono text-xs text-fg-muted ${
              mobileTab === "tree" || !selectedFile ? "flex flex-1" : "hidden md:flex md:flex-col"
            }`}
            role="tree"
            aria-label="Workspace tree"
          >
            {loading ? (
              <div className="py-14 text-center text-fg-subtle">Scanning workspace directory…</div>
            ) : tree ? (
              <TreeNodeItem
                node={tree}
                selectedPath={selectedFile}
                onSelectFile={handleSelectFile}
                onAttachFile={onAttachFile}
                depth={0}
              />
            ) : (
              <div className="py-14 text-center text-fg-subtle">No tree data available.</div>
            )}
          </div>

          {/* Preview column */}
          <div
            className={`flex min-h-0 w-full flex-col overflow-hidden bg-surface-2/40 md:w-1/2 ${
              mobileTab === "preview" && selectedFile ? "flex" : "hidden md:flex"
            }`}
          >
            {selectedFile ? (
              <>
                <div className="flex items-center justify-between gap-3 border-b border-line bg-surface-1 px-4 py-3 sm:px-5">
                  <div className="flex items-center gap-2 min-w-0">
                    <FileGlyph name={selectedFile} />
                    <span className="truncate font-mono text-xs text-fg" title={selectedFile}>
                      {selectedFile}
                    </span>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    {/\.(html?|svg)$/i.test(selectedFile) && (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        onClick={() => openHtmlInNewTab(fileContent)}
                        className="gap-1.5 text-xs"
                        title="Preview rendered HTML in a new browser tab"
                      >
                        <Globe className="h-3.5 w-3.5" />
                        <span>Preview in browser</span>
                      </Button>
                    )}
                    <Button
                      type="button"
                      variant="default"
                      size="sm"
                      onClick={() => {
                        onAttachFile(selectedFile);
                        onClose();
                      }}
                      className="gap-1.5 text-xs"
                    >
                      <Paperclip className="h-3.5 w-3.5" />
                      <span>Attach</span>
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      onClick={() => setMobileTab("tree")}
                      className="text-fg-subtle hover:text-fg md:hidden"
                      aria-label="Back to tree"
                    >
                      <X className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
                <div className="flex-1 overflow-auto p-4 font-mono text-xs leading-relaxed whitespace-pre text-fg select-text">
                  {contentLoading ? "Loading file content…" : fileContent || "This file is empty."}
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-xs text-fg-subtle">
                Select a file from the workspace tree to preview
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-2 border-t border-line px-6 py-3">
          <span className="truncate text-xs text-fg-subtle">
            Ignored directories (.git, node_modules, target, dist, venv) are filtered.
          </span>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={onClose}
          >
            Close
          </Button>
        </div>
      </div>
    </div>
  );
}

function FileGlyph({ name }: { name: string }) {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "ts":
    case "tsx":
    case "js":
    case "jsx":
    case "py":
    case "rs":
    case "go":
      return <FileCode className="h-3.5 w-3.5 text-live" />;
    case "json":
    case "md":
    case "txt":
      return <FileText className="h-3.5 w-3.5 text-fg-muted" />;
    case "html":
    case "svg":
      return <Globe className="h-3.5 w-3.5 text-attn" />;
    default:
      return <File className="h-3.5 w-3.5 text-fg-subtle" />;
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
      <div className="select-none" style={{ marginLeft: depth > 0 ? 12 : 0 }}>
        <div
          onClick={() => setCollapsed(!collapsed)}
          role="treeitem"
          aria-expanded={isOpen}
          className="group flex cursor-pointer items-center gap-1.5 rounded-md py-1 px-1.5 text-fg font-medium transition hover:bg-surface-2"
        >
          <ChevronRight
            className={`h-3 w-3 text-fg-subtle transition-transform ${isOpen ? "rotate-90" : ""}`}
            aria-hidden="true"
          />
          {isOpen ? (
            <FolderOpen className="h-3.5 w-3.5 text-live" />
          ) : (
            <Folder className="h-3.5 w-3.5 text-fg-muted" />
          )}
          <span className="min-w-0 flex-1 truncate text-xs">{node.name}</span>
          {node.children && (
            <span className="rounded-full bg-surface-2 px-1.5 py-0.2 text-[9px] tabular-nums text-fg-subtle">
              {node.children.length}
            </span>
          )}
        </div>
        {isOpen && node.children && (
          <div className="mt-0.5 space-y-0.5 border-l border-line/60 pl-2">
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
      className={`group flex items-center justify-between gap-1.5 rounded-md py-1 px-1.5 cursor-pointer transition ${
        isSelected
          ? "bg-live-soft/20 text-fg font-medium"
          : "hover:bg-surface-2 text-fg-muted hover:text-fg"
      }`}
      style={{ marginLeft: depth > 0 ? 16 : 0 }}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <FileGlyph name={node.name} />
        <span className="truncate text-xs">{node.name}</span>
      </div>
      <button
        type="button"
        title="Attach to chat"
        aria-label={`Attach ${node.name} to chat`}
        onClick={(e) => {
          e.stopPropagation();
          onAttachFile(node.path);
        }}
        className="pointer-coarse:opacity-100 hidden rounded border border-line bg-surface-2 px-1 py-0.2 text-[9.5px] text-fg-subtle transition hover:bg-surface-3 hover:text-fg sm:group-hover:inline-block"
      >
        +
      </button>
    </div>
  );
}
