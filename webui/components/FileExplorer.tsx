"use client";

import { useCallback, useEffect, useId, useState } from "react";
import { FolderTree, Paperclip, PanelLeftOpen, X } from "lucide-react";
import { api } from "@/lib/api";
import { toWorkspaceRelativePath } from "@/lib/files";
import { pushToast, useNexus } from "@/lib/store";
import { useModalFocus } from "@/lib/use-modal-focus";
import { Button } from "@/components/ui/button";
import { FileTree } from "./FileTree";
import type { TreeNodeWire } from "@/types/wire";

interface FileExplorerProps {
  open: boolean;
  onClose: () => void;
  onAttachFile: (path: string) => void;
}

export function FileExplorer({ open, onClose, onAttachFile }: FileExplorerProps) {
  const titleId = useId();
  const panelRef = useModalFocus<HTMLDivElement>(open ? "attach-file-picker" : null);
  const workspaceRoot = useNexus((x) => x.session?.cwd ?? x.welcome?.cwd ?? null);
  const openSidePanel = useNexus((x) => x.openSidePanel);

  const [tree, setTree] = useState<TreeNodeWire | null>(null);
  const [loading, setLoading] = useState(false);
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);

  const loadTree = useCallback(() => {
    setLoading(true);
    api
      .tree(4)
      .then((data) => {
        if (data.ok && data.tree) setTree(data.tree);
      })
      .catch(() => {})
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (!alive) return;
      setSelectedPaths([]);
      setLoading(true);
    });
    api
      .tree(4)
      .then((data) => {
        if (alive && data.ok && data.tree) setTree(data.tree);
      })
      .catch(() => {})
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open]);

  if (!open) return null;

  const selectedSet = new Set(selectedPaths);
  const rootPath = workspaceRoot || tree?.path || null;

  const toggleSelection = (node: TreeNodeWire, relPath: string) => {
    const target = relPath || toWorkspaceRelativePath(node.path, rootPath);
    setSelectedPaths((prev) =>
      prev.includes(target) ? prev.filter((p) => p !== target) : [...prev, target],
    );
  };

  const handleQuickAttach = (_node: TreeNodeWire, relPath: string) => {
    onAttachFile(relPath);
    pushToast(`Attached @${relPath}`);
    onClose();
  };

  const handleAttachSelected = () => {
    if (selectedPaths.length === 0) return;
    onAttachFile(selectedPaths.join(" @"));
    pushToast(
      selectedPaths.length === 1
        ? `Attached @${selectedPaths[0]}`
        : `Attached ${selectedPaths.length} workspace files`,
    );
    onClose();
  };

  const handleOpenInSidebar = () => {
    onClose();
    openSidePanel("files");
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-5 bg-canvas/70 backdrop-blur-sm anim-fade"
      onClick={onClose}
    >
      <div
        ref={panelRef}
        tabIndex={-1}
        className="flex h-[min(80vh,620px)] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line px-5 py-4">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-live">
            <FolderTree className="h-4 w-4" />
          </span>
          <div className="min-w-0 flex-1">
            <h2 id={titleId} className="text-sm font-semibold tracking-tight text-fg">
              Attach workspace files
            </h2>
            <p className="mt-0.5 text-xs text-fg-subtle">
              Pick one or more files to reference in your prompt with @path
            </p>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close file picker"
            className="h-7 w-7 pointer-coarse:h-8 pointer-coarse:w-8 text-fg-subtle hover:text-fg"
          >
            <X className="h-4 w-4" />
          </Button>
        </div>

        {/* Searchable Tree Picker */}
        <div className="min-h-0 flex-1 overflow-hidden">
          <FileTree
            tree={tree}
            loading={loading}
            workspaceRoot={rootPath}
            selectedPaths={selectedSet}
            multiSelect
            onSelectFile={toggleSelection}
            onAttachFile={handleQuickAttach}
            onRefresh={loadTree}
          />
        </div>

        {/* Selected Chips */}
        {selectedPaths.length > 0 && (
          <div className="flex max-h-24 shrink-0 flex-wrap gap-1.5 overflow-y-auto border-t border-line bg-surface-2/50 px-4 py-2.5">
            {selectedPaths.map((p) => (
              <button
                key={p}
                type="button"
                onClick={() => setSelectedPaths((prev) => prev.filter((item) => item !== p))}
                aria-label={`Remove ${p}`}
                className="inline-flex h-6 pointer-coarse:h-8 max-w-full items-center gap-1.5 rounded-md border border-live/30 bg-live-soft px-2 font-mono text-[11px] text-fg hover:bg-live/20 transition"
              >
                <span className="truncate">@{p}</span>
                <X size={11} className="shrink-0 text-fg-muted" aria-hidden="true" />
              </button>
            ))}
          </div>
        )}

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line bg-surface-2/40 px-5 py-3">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={handleOpenInSidebar}
            className="gap-1.5 text-xs text-fg-muted hover:text-fg"
          >
            <PanelLeftOpen className="h-3.5 w-3.5" />
            <span>Browse &amp; preview in sidebar</span>
          </Button>

          <div className="flex items-center gap-2 ml-auto">
            <Button type="button" variant="secondary" size="sm" onClick={onClose}>
              Cancel
            </Button>
            <Button
              type="button"
              variant="default"
              size="sm"
              disabled={selectedPaths.length === 0}
              onClick={handleAttachSelected}
              className="gap-1.5"
            >
              <Paperclip className="h-3.5 w-3.5" />
              <span>
                {selectedPaths.length > 0
                  ? `Attach (${selectedPaths.length})`
                  : "Attach"}
              </span>
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
