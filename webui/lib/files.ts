import type { TreeNodeWire } from "@/types/wire";

/** Convert an absolute or nested file path to a workspace-relative display path. */
export function toWorkspaceRelativePath(fullPath: string, rootPath?: string | null): string {
  if (!fullPath) return "";
  if (!rootPath) return fullPath;
  const normalizedRoot = rootPath.replace(/\/+$/, "");
  if (!normalizedRoot) return fullPath;
  if (fullPath === normalizedRoot) return ".";
  const prefix = `${normalizedRoot}/`;
  if (fullPath.startsWith(prefix)) {
    return fullPath.slice(prefix.length);
  }
  return fullPath;
}

/**
 * Split a relative path into its directory prefix (with trailing slash) and filename.
 * Used with CSS truncation on the prefix so the path middle-truncates while keeping
 * the leading segment visible, the full path in the DOM, and the filename readable.
 */
export function splitMiddleTruncatedPath(relPath: string): {
  dirPrefix: string;
  fileName: string;
} {
  const clean = relPath.trim();
  const slashIdx = clean.lastIndexOf("/");
  if (slashIdx < 0) {
    return { dirPrefix: "", fileName: clean };
  }
  return {
    dirPrefix: clean.slice(0, slashIdx + 1),
    fileName: clean.slice(slashIdx + 1),
  };
}

/** Format byte size into a compact, readable label. */
export function formatFileSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** Return true when a tree node represents a directory. */
export function isTreeDir(node: TreeNodeWire): boolean {
  return Boolean(node.is_dir ?? node.isDir);
}

/**
 * Filter a tree hierarchy by substring match against file/folder name or relative path.
 * Preserves ancestor directories of matching descendants and returns null if nothing matches.
 */
export function filterTree(
  node: TreeNodeWire,
  query: string,
  rootPath?: string | null,
  depth = 0,
): TreeNodeWire | null {
  const q = query.trim().toLowerCase();
  if (!q) return node;

  const isDir = isTreeDir(node);
  const relPath = toWorkspaceRelativePath(node.path, rootPath).toLowerCase();
  const nameMatch = node.name.toLowerCase().includes(q) || (node.path !== "" && relPath.includes(q));

  if (!isDir) {
    if (!node.path) return null; // skip synthetic "… and N more entries" rows during search
    return nameMatch ? node : null;
  }

  const filteredChildren = (node.children ?? [])
    .map((child) => filterTree(child, q, rootPath, depth + 1))
    .filter((child): child is TreeNodeWire => child !== null);

  if (filteredChildren.length > 0) {
    return { ...node, children: filteredChildren };
  }

  if (depth > 0 && nameMatch) {
    return node;
  }

  return null;
}
