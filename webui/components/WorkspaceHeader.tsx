"use client";

import { api } from "@/lib/api";
import { resyncState } from "@/lib/sse";
import { pushToast, useNexus } from "@/lib/store";
import ThemeToggle from "./ThemeToggle";

export default function WorkspaceHeader() {
  const session = useNexus((x) => x.session);
  const conn = useNexus((x) => x.conn);
  const busy = session?.busy ?? false;
  const label = conn === "reconnecting" ? "Reconnecting" : busy ? "Working" : conn === "live" ? "Online" : "Connecting";
  const dot = conn === "reconnecting" ? "bg-amber-hint" : conn === "live" ? busy ? "bg-teal-bright" : "bg-mint" : "bg-frost-faint";

  const newChat = () => {
    void api.newSession()
      .then(() => resyncState())
      .catch((e) => pushToast(e instanceof Error ? e.message : String(e)));
  };

  return (
    <header className="relative z-20 flex h-[58px] shrink-0 items-center justify-between gap-4 border-b border-line bg-ink-950/65 px-4 backdrop-blur-2xl sm:px-6">
      <div className="flex min-w-0 items-center gap-3">
        <div className="min-w-0">
          <div className="hidden text-[9px] font-semibold uppercase tracking-[0.16em] text-frost-faint sm:block">
            Workspace
          </div>
          <div className="truncate text-[13.5px] font-semibold tracking-[-0.02em] text-frost">
            {session?.sessionTitle || "New conversation"}
          </div>
        </div>
        {session?.gitBranch && (
          <span className="hidden max-w-44 items-center gap-1.5 truncate rounded-full border border-line bg-panel-soft px-2.5 py-1 font-mono text-[10px] text-frost-dim lg:inline-flex" title={session.gitBranch}>
            <BranchGlyph />
            {session.gitBranch}
          </span>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-2.5">
        <div className="hidden items-center gap-2 rounded-full border border-line bg-panel-soft px-2.5 py-1.5 sm:flex">
          <span className={`h-1.5 w-1.5 rounded-full ${dot} ${conn !== "live" || busy ? "animate-pulse" : ""}`} />
          <span className="text-[11px] font-medium text-frost-dim">{label}</span>
        </div>
        <button
          type="button"
          onClick={newChat}
          disabled={busy}
          className="grid h-9 w-9 place-items-center rounded-full border border-line bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost active:scale-95 disabled:cursor-not-allowed disabled:opacity-40 md:hidden"
          aria-label="Start a new chat"
          title="New chat"
        >
          <PlusGlyph />
        </button>
        <ThemeToggle />
      </div>
    </header>
  );
}

function PlusGlyph() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" aria-hidden="true">
      <path d="M8 2.5v11M2.5 8h11" />
    </svg>
  );
}

function BranchGlyph() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" aria-hidden="true">
      <circle cx="4.5" cy="3.5" r="1.8" />
      <circle cx="4.5" cy="12.5" r="1.8" />
      <circle cx="11.5" cy="6.5" r="1.8" />
      <path d="M4.5 5.3v5.4M6.3 6.5h3.4c1 0 1.8.8 1.8 1.8v.2" />
    </svg>
  );
}
