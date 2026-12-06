"use client";

import { useCallback, useEffect, useState } from "react";
import { api } from "@/lib/api";
import { isBuildMode } from "@/lib/modes";
import { pushToast, useNexus } from "@/lib/store";
import { FileTree } from "./FileTree";
import type { TreeNodeWire } from "@/types/wire";

export default function FileExplorerView() {
  const [tree, setTree] = useState<TreeNodeWire | null>(null);
  const [loading, setLoading] = useState(false);

  const previewFilePath = useNexus((x) => x.previewFilePath);
  const openFilePreview = useNexus((x) => x.openFilePreview);
  const closeSidePanel = useNexus((x) => x.closeSidePanel);
  const workspaceRoot = useNexus((x) => x.session?.cwd ?? x.welcome?.cwd ?? null);
  const codexOpen = useNexus((x) => x.codexOpen);
  const buildMode = useNexus((x) => isBuildMode(x.session?.mode ?? "code"));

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
    let alive = true;
    queueMicrotask(() => {
      if (alive) setLoading(true);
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
  }, []);

  const handleSelectFile = (node: TreeNodeWire) => {
    const isNarrowOrOverlay =
      (codexOpen && buildMode) ||
      (typeof window !== "undefined" && window.innerWidth < 1280);
    openFilePreview(node.path, node.size ?? null, isNarrowOrOverlay);
    if (isNarrowOrOverlay) {
      closeSidePanel();
    }
  };

  const handleAttachToComposer = (_node: TreeNodeWire, relPath: string) => {
    window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: `@${relPath} ` }));
    pushToast(`Attached @${relPath}`);
  };

  return (
    <FileTree
      tree={tree}
      loading={loading}
      workspaceRoot={workspaceRoot}
      activePath={previewFilePath}
      onSelectFile={handleSelectFile}
      onAttachFile={handleAttachToComposer}
      onRefresh={loadTree}
    />
  );
}
