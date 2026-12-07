"use client";

import { useState, type ReactNode } from "react";
import {
  Check,
  Copy,
  Maximize2,
  MoreHorizontal,
  Sparkles,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { api } from "@/lib/api";
import { pushToast, useNexus } from "@/lib/store";

export interface BlockAction {
  id: string;
  label: string;
  icon?: ReactNode;
  run: () => void;
}

export interface BlockShellProps {
  kind: string;
  title?: string;
  subtitle?: string;
  icon?: ReactNode;
  state: "streaming" | "ready" | "error";
  error?: string;
  source?: string;
  headerExtra?: ReactNode;
  actions?: BlockAction[];
  expandable?: boolean;
  expandContent?: ReactNode;
  onFix?: () => void;
  children?: ReactNode;
}

export function BlockShell({
  kind,
  title,
  subtitle,
  icon,
  state,
  error,
  source,
  headerExtra,
  actions = [],
  expandable = true,
  expandContent,
  onFix,
  children,
}: BlockShellProps) {
  const [copied, setCopied] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const busy = useNexus((s) => s.session?.busy ?? false);

  const copySource = async () => {
    if (!source) return;
    try {
      await navigator.clipboard.writeText(source);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      pushToast("Clipboard unavailable");
    }
  };

  const handleFixWithAi = () => {
    if (onFix) {
      onFix();
      return;
    }
    if (!source || busy) return;
    const prompt = [
      `Fix the \`${kind}\` block below. It failed to render with error: ${error ?? "invalid syntax"}.`,
      `Emit only the corrected \`\`\`${kind} block and a 1-line summary.`,
      "",
      `\`\`\`${kind}`,
      source.slice(0, 4000),
      "```",
    ].join("\n");
    void api.message(prompt).catch((err) => {
      pushToast(err instanceof Error ? err.message : String(err));
    });
  };

  const hasMenuItems = Boolean(source) || actions.length > 0 || (expandable && state === "ready");

  return (
    <figure
      className="@container group relative my-4 overflow-hidden rounded-xl border border-line bg-surface-1 shadow-sm transition-all"
      role="region"
      aria-label={`${title || kind} block`}
    >
      {/* Unified Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line bg-surface-2 px-3.5 py-2">
        <div className="flex min-w-0 items-center gap-2">
          {icon ? (
            <span className="grid h-6 w-6 shrink-0 place-items-center rounded-md bg-surface-3 text-fg-muted">
              {icon}
            </span>
          ) : null}
          <span className="shrink-0 rounded border border-line bg-surface-3 px-1.5 py-0.5 font-mono text-[10px] uppercase tracking-wider text-fg-subtle">
            {kind}
          </span>
          <div className="min-w-0">
            <figcaption className="truncate text-xs font-semibold text-fg">
              {title || kind}
            </figcaption>
            {subtitle && (
              <p className="truncate text-[11px] text-fg-subtle">{subtitle}</p>
            )}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {headerExtra}

          {source && (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => void copySource()}
              aria-label={copied ? `${kind} copied` : `Copy ${kind} source`}
              className="h-7 px-2 text-xs gap-1 text-fg-subtle hover:text-fg"
            >
              {copied ? <Check className="h-3 w-3 text-ok" /> : <Copy className="h-3 w-3" />}
              <span className="hidden @md:inline">{copied ? "Copied" : "Copy"}</span>
            </Button>
          )}

          {expandable && state === "ready" && (
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              onClick={() => setExpanded(true)}
              title="Expand fullscreen"
              aria-label={`Expand ${title || kind}`}
              className="h-8 w-8 pointer-fine:h-7 pointer-fine:w-7 text-fg-subtle hover:text-fg"
            >
              <Maximize2 className="h-3.5 w-3.5" />
            </Button>
          )}

          {hasMenuItems && (
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label="Block actions"
                  className="h-8 w-8 pointer-fine:h-7 pointer-fine:w-7 text-fg-subtle hover:text-fg"
                >
                  <MoreHorizontal className="h-3.5 w-3.5" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="min-w-[11rem]">
                {actions.map((act) => (
                  <DropdownMenuItem key={act.id} onSelect={act.run}>
                    {act.icon}
                    <span>{act.label}</span>
                  </DropdownMenuItem>
                ))}
                {actions.length > 0 && (source || expandable) && <DropdownMenuSeparator />}
                {source && (
                  <DropdownMenuItem onSelect={() => void copySource()}>
                    <Copy className="h-3.5 w-3.5" />
                    <span>Copy source</span>
                  </DropdownMenuItem>
                )}
                {expandable && state === "ready" && (
                  <DropdownMenuItem onSelect={() => setExpanded(true)}>
                    <Maximize2 className="h-3.5 w-3.5" />
                    <span>Expand fullscreen</span>
                  </DropdownMenuItem>
                )}
              </DropdownMenuContent>
            </DropdownMenu>
          )}
        </div>
      </div>

      {/* Body Slot */}
      {state === "streaming" ? (
        <div className="space-y-3 p-4" role="status" aria-live="polite">
          <div className="flex items-center gap-2 text-xs text-fg-muted">
            <span className="h-2 w-2 rounded-full bg-live anim-live-pulse" />
            <span>Streaming {kind}…</span>
          </div>
          <Skeleton className="h-4 w-1/3 anim-skeleton" />
          <Skeleton className="h-40 w-full rounded-lg anim-skeleton" />
        </div>
      ) : state === "error" ? (
        <div className="p-4">
          <div className="rounded-lg border border-err/25 bg-err-soft p-3.5 text-xs">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="font-semibold text-err">Unable to render {kind} block</p>
              {source && (
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  disabled={busy}
                  onClick={handleFixWithAi}
                  className="h-7 gap-1.5 text-xs"
                >
                  <Sparkles className="h-3 w-3 text-live" />
                  <span>Fix with AI</span>
                </Button>
              )}
            </div>
            {error && <p className="mt-1 font-mono text-[11px] text-fg-muted">{error}</p>}
            {source && (
              <details className="mt-2.5">
                <summary className="cursor-pointer select-none text-[11px] font-medium text-fg-subtle hover:text-fg">
                  Show raw source
                </summary>
                <pre className="mt-2 max-h-56 overflow-auto rounded-md bg-surface-2 p-2.5 font-mono text-[11px] text-fg-muted">
                  <code>{source}</code>
                </pre>
              </details>
            )}
          </div>
        </div>
      ) : (
        children
      )}

      {/* Fullscreen Expand Dialog */}
      {expandable && (
        <Dialog open={expanded} onOpenChange={setExpanded}>
          <DialogContent className="max-w-[94vw] w-[94vw] max-h-[90vh] h-[90vh] flex flex-col gap-0 p-0 overflow-hidden">
            <div className="flex shrink-0 items-center justify-between border-b border-line bg-surface-2 px-4 py-3">
              <div className="min-w-0 flex items-center gap-2">
                <span className="rounded border border-line bg-surface-3 px-1.5 py-0.5 font-mono text-[10px] uppercase tracking-wider text-fg-subtle">
                  {kind}
                </span>
                <DialogTitle className="truncate text-sm font-semibold">
                  {title || kind}
                </DialogTitle>
                <DialogDescription className="sr-only">
                  Expanded fullscreen view for {title || kind}
                </DialogDescription>
              </div>
              <DialogClose asChild>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label="Close expanded view"
                >
                  <X className="h-4 w-4" />
                </Button>
              </DialogClose>
            </div>
            <div className="min-h-0 flex-1 overflow-auto p-4">
              {expandContent ?? children}
            </div>
          </DialogContent>
        </Dialog>
      )}
    </figure>
  );
}
