"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  ChevronRight,
  File,
  FileCode,
  FileText,
  Folder,
  FolderOpen,
  Globe,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import { filterTree, formatFileSize, isTreeDir, toWorkspaceRelativePath } from "@/lib/files";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import type { TreeNodeWire } from "@/types/wire";

export interface FileTreeProps {
  tree: TreeNodeWire | null;
  loading?: boolean;
  workspaceRoot?: string | null;
  activePath?: string | null;
  selectedPaths?: ReadonlySet<string>;
  multiSelect?: boolean;
  onSelectFile: (node: TreeNodeWire, relativePath: string) => void;
  onAttachFile?: (node: TreeNodeWire, relativePath: string) => void;
  onRefresh?: () => void;
  emptyMessage?: string;
}

export function FileTree({
  tree,
  loading = false,
  workspaceRoot,
  activePath = null,
  selectedPaths,
  multiSelect = false,
  onSelectFile,
  onAttachFile,
  onRefresh,
  emptyMessage = "No workspace files found",
}: FileTreeProps) {
  const [query, setQuery] = useState("");
  const rootPath = workspaceRoot || tree?.path || null;

  const filteredTree = useMemo(() => {
    if (!tree) return null;
    if (!query.trim()) return tree;
    return filterTree(tree, query, rootPath, 0);
  }, [tree, query, rootPath]);

  const isFiltering = query.trim().length > 0;

  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* Search box at the top */}
      <div className="flex shrink-0 items-center gap-1.5 border-b border-line bg-surface-1 px-2.5 py-2">
        <div className="relative min-w-0 flex-1">
          <Search
            size={13}
            className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-fg-subtle"
            aria-hidden="true"
          />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter files…"
            aria-label="Filter workspace files"
            className="h-8 w-full rounded-md border border-field-edge bg-surface-2 pl-7 pr-7 text-xs text-fg placeholder:text-fg-subtle outline-none focus:border-live"
          />
          {query && (
            <button
              type="button"
              onClick={() => setQuery("")}
              aria-label="Clear file filter"
              className="absolute right-1.5 top-1/2 -translate-y-1/2 flex h-6 w-6 items-center justify-center rounded text-fg-subtle hover:bg-surface-3 hover:text-fg transition"
            >
              <X size={12} />
            </button>
          )}
        </div>

        {onRefresh && (
          <button
            type="button"
            onClick={onRefresh}
            disabled={loading}
            aria-label="Refresh file tree"
            title="Refresh file tree"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-line bg-surface-2 text-fg-muted hover:bg-surface-3 hover:text-fg transition disabled:opacity-50"
          >
            <RefreshCw size={13} className={loading ? "animate-spin text-live" : ""} />
          </button>
        )}
      </div>

      {/* Independent scrollable tree */}
      <div
        role="tree"
        aria-label="Workspace files"
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2 font-mono text-xs"
      >
        {loading && !tree ? (
          <div className="py-10 text-center text-xs text-fg-subtle">Scanning workspace…</div>
        ) : filteredTree ? (
          <TreeNodeRow
            node={filteredTree}
            depth={0}
            rootPath={rootPath}
            isFiltering={isFiltering}
            activePath={activePath}
            selectedPaths={selectedPaths}
            multiSelect={multiSelect}
            onSelectFile={onSelectFile}
            onAttachFile={onAttachFile}
          />
        ) : (
          <div className="py-10 text-center text-xs text-fg-muted">
            {isFiltering ? `No files match “${query.trim()}”` : emptyMessage}
          </div>
        )}
      </div>
    </div>
  );
}

function TreeNodeRow({
  node,
  depth,
  rootPath,
  isFiltering,
  activePath,
  selectedPaths,
  multiSelect,
  onSelectFile,
  onAttachFile,
}: {
  node: TreeNodeWire;
  depth: number;
  rootPath: string | null;
  isFiltering: boolean;
  activePath: string | null;
  selectedPaths?: ReadonlySet<string>;
  multiSelect: boolean;
  onSelectFile: (node: TreeNodeWire, relativePath: string) => void;
  onAttachFile?: (node: TreeNodeWire, relativePath: string) => void;
}) {
  // Only the root (depth === 0) is expanded by default
  const [expanded, setExpanded] = useState<boolean>(depth === 0);
  const isDir = isTreeDir(node);
  const isOpen = isFiltering ? true : expanded;
  const relPath = toWorkspaceRelativePath(node.path, rootPath);

  if (isDir) {
    const children = node.children ?? [];
    return (
      <div role="treeitem" aria-expanded={isOpen} aria-selected={false} className="select-none">
        <TruncatedRowButton
          tooltipText={relPath === "." ? node.name : relPath}
          text={node.name}
          onClick={() => setExpanded((v) => !v)}
          paddingLeft={depth * 12 + 6}
          className="flex min-h-7 pointer-coarse:min-h-8 w-full items-center gap-1.5 rounded-md pr-2 py-0.5 text-left text-xs font-medium text-fg hover:bg-surface-2 transition"
          prefix={
            <>
              <ChevronRight
                size={13}
                className={`shrink-0 text-fg-subtle transition-transform duration-150 ${
                  isOpen ? "rotate-90" : ""
                }`}
                aria-hidden="true"
              />
              {isOpen ? (
                <FolderOpen size={15} strokeWidth={1.6} className="shrink-0 text-live" aria-hidden="true" />
              ) : (
                <Folder size={15} strokeWidth={1.6} className="shrink-0 text-fg-muted" aria-hidden="true" />
              )}
            </>
          }
          suffix={
            children.length > 0 ? (
              <span className="shrink-0 rounded-full bg-surface-2 px-1.5 py-0.5 text-[10px] tabular-nums text-fg-subtle">
                {children.length}
              </span>
            ) : null
          }
        />

        {isOpen && children.length > 0 && (
          <div role="group" className="relative">
            <div
              className="pointer-events-none absolute top-0 bottom-0 w-px bg-line/70"
              style={{ left: `${depth * 12 + 12}px` }}
              aria-hidden="true"
            />
            {children.map((child, idx) => (
              <TreeNodeRow
                key={child.path || `${node.path}-more-${idx}`}
                node={child}
                depth={depth + 1}
                rootPath={rootPath}
                isFiltering={isFiltering}
                activePath={activePath}
                selectedPaths={selectedPaths}
                multiSelect={multiSelect}
                onSelectFile={onSelectFile}
                onAttachFile={onAttachFile}
              />
            ))}
          </div>
        )}
      </div>
    );
  }

  // Non-clickable overflow indicator row emitted by backend tree builder
  if (!node.path) {
    return (
      <div
        style={{ paddingLeft: `${depth * 12 + 22}px` }}
        className="py-1 pr-2 text-[11px] italic text-fg-subtle"
      >
        {node.name}
      </div>
    );
  }

  const isActive = activePath === node.path;
  const isChecked = selectedPaths?.has(node.path) || selectedPaths?.has(relPath) || false;

  return (
    <div
      role="treeitem"
      aria-selected={isActive || isChecked}
      className={`group flex items-center gap-1 rounded-md pr-1 transition ${
        isActive || isChecked
          ? "bg-live-soft text-fg font-medium"
          : "text-fg-muted hover:bg-surface-2 hover:text-fg"
      }`}
    >
      <TruncatedRowButton
        tooltipText={node.size !== undefined ? `${relPath} (${formatFileSize(node.size)})` : relPath}
        text={node.name}
        onClick={() => onSelectFile(node, relPath)}
        paddingLeft={depth * 12 + 18}
        className="flex min-h-7 pointer-coarse:min-h-8 min-w-0 flex-1 items-center gap-1.5 py-0.5 pr-1 text-left text-xs"
        prefix={
          <>
            {multiSelect && (
              <span
                aria-hidden="true"
                className={`grid h-3.5 w-3.5 shrink-0 place-items-center rounded border transition ${
                  isChecked
                    ? "border-live bg-live text-canvas"
                    : "border-line-strong bg-surface-1"
                }`}
              >
                {isChecked && <Check size={10} strokeWidth={3} />}
              </span>
            )}
            <FileGlyph name={node.name} />
          </>
        }
      />

      {onAttachFile && (
        <button
          type="button"
          onClick={() => onAttachFile(node, relPath)}
          aria-label={`Attach ${relPath} to prompt`}
          title={`Attach @${relPath}`}
          className="flex h-6 min-w-6 pointer-coarse:h-8 pointer-coarse:min-w-8 shrink-0 items-center justify-center rounded border border-transparent px-1 font-mono text-[11px] text-fg-subtle opacity-0 pointer-coarse:opacity-100 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 hover:border-line hover:bg-surface-3 hover:text-fg transition"
        >
          +
        </button>
      )}
    </div>
  );
}

/** Tree row button that keeps full text in DOM and shows a Radix Tooltip only when truncated. */
function TruncatedRowButton({
  text,
  tooltipText,
  onClick,
  paddingLeft,
  className,
  prefix,
  suffix,
}: {
  text: string;
  tooltipText: string;
  onClick: () => void;
  paddingLeft: number;
  className: string;
  prefix?: React.ReactNode;
  suffix?: React.ReactNode;
}) {
  const spanRef = useRef<HTMLSpanElement>(null);
  const [truncated, setTruncated] = useState(false);
  const [tipOpen, setTipOpen] = useState(false);

  useEffect(() => {
    const el = spanRef.current;
    if (!el) return;
    const measure = () => {
      setTruncated(el.scrollWidth > el.clientWidth + 1);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(measure);
    obs.observe(el);
    return () => obs.disconnect();
  }, [text]);

  return (
    <Tooltip open={truncated && tipOpen} onOpenChange={setTipOpen}>
      <TooltipTrigger asChild>
        <button
          type="button"
          onClick={onClick}
          style={{ paddingLeft: `${paddingLeft}px` }}
          className={className}
        >
          {prefix}
          <span ref={spanRef} className="min-w-0 flex-1 truncate">
            {text}
          </span>
          {suffix}
        </button>
      </TooltipTrigger>
      <TooltipContent side="right" className="max-w-xs break-all font-mono text-[11px]">
        {tooltipText}
      </TooltipContent>
    </Tooltip>
  );
}

export function FileGlyph({ name }: { name: string }) {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "ts":
    case "tsx":
    case "js":
    case "jsx":
    case "py":
    case "rs":
    case "go":
    case "c":
    case "cpp":
    case "java":
    case "swift":
    case "kt":
    case "rb":
    case "php":
      return <FileCode size={14} strokeWidth={1.6} className="shrink-0 text-live" aria-hidden="true" />;
    case "json":
    case "md":
    case "txt":
    case "toml":
    case "yaml":
    case "yml":
      return <FileText size={14} strokeWidth={1.6} className="shrink-0 text-fg-muted" aria-hidden="true" />;
    case "html":
    case "htm":
    case "svg":
      return <Globe size={14} strokeWidth={1.6} className="shrink-0 text-attn" aria-hidden="true" />;
    default:
      return <File size={14} strokeWidth={1.6} className="shrink-0 text-fg-subtle" aria-hidden="true" />;
  }
}
