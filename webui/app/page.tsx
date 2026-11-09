"use client";

import { useEffect, useState } from "react";
import { openNexusStream, closeNexusStream, resyncState } from "@/lib/sse";
import { api } from "@/lib/api";
import { pushToast, useNexus } from "@/lib/store";
import Spinner from "@/components/Spinner";

import Rail from "@/components/Rail";
import Transcript from "@/components/Transcript";
import TodoPanel from "@/components/TodoPanel";
import Composer from "@/components/Composer";
import Modals from "@/components/Modals";
import Sessions from "@/components/Sessions";
import WorkspaceHeader from "@/components/WorkspaceHeader";
import GoalPanel from "@/components/GoalPanel";

type Phase = "boot" | "ready" | "error";

export default function NexusRoot() {
  const [phase, setPhase] = useState<Phase>("boot");
  const [connectionError, setConnectionError] = useState("");
  const conn = useNexus((s) => s.conn);
  const toast = useNexus((s) => s.toast);

  useEffect(() => {
    if (phase !== "boot") return;
    // Probe the backend cheaply; the first SSE frame carries the session
    // snapshot, so boot must not fetch and discard a second full state body.
    // Lifecycle rule: `closeNexusStream` may ONLY run on real unmount —
    // a phase-change cleanup must not kill the stream (that was the
    // "prompt sent but no response ever renders" bug of 2026-11-01).
    let alive = true;
    api
      .health()
      .then(() => {
        if (!alive) return;
        openNexusStream();
        setPhase("ready");
      })
      .catch((err: unknown) => {
        if (!alive) return;
        setConnectionError(err instanceof Error ? err.message : "The Rust server is not responding.");
        setPhase("error");
      });
    return () => {
      alive = false;
    };
  }, [phase]);

  // Real unmount is the only place that tears down the stream.
  useEffect(() => () => closeNexusStream(), []);

  // Chats vault shortcut: ⌘K / Ctrl+K — spotlights every stored chat.
  useEffect(() => {
    if (phase !== "ready") return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        const state = useNexus.getState();
        // Open dialogs own Escape (deny, skip, or close) before it can stop a turn.
        if (state.permission || state.question || state.vault) return;
        if (state.session?.busy || state.session?.planRunning) {
          e.preventDefault();
          void api.cancel()
            .catch((err: unknown) =>
              pushToast(err instanceof Error ? err.message : String(err)),
            )
            .finally(() => resyncState().catch(() => undefined));
        }
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        useNexus.getState().setVault(!useNexus.getState().vault);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "e") {
        e.preventDefault();
        useNexus.getState().setExportModalOpen(true);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        useNexus.getState().setStatsModalOpen(true);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        useNexus.getState().setFileExplorerOpen(true);
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        useNexus.getState().setSearchBarOpen(!useNexus.getState().searchBarOpen);
        return;
      }
      if (e.key === "?" && !["input", "textarea"].includes((e.target as HTMLElement)?.tagName?.toLowerCase())) {
        e.preventDefault();
        useNexus.getState().setShortcutsModalOpen(true);
        return;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [phase]);

  if (phase === "boot") return <BootSplash />;
  if (phase === "error") {
    return <ConnectionError message={connectionError} onRetry={() => setPhase("boot")} />;
  }

  return (
    <main className="relative flex h-dvh w-full">
      <Rail />
      <section className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        <WorkspaceHeader />
        <GoalPanel />
        <Transcript />
        <TodoPanel />
        <Composer />
      </section>
      <Modals />
      <Sessions />
      {toast && (
        <FloatingPill className="text-ember" role="status">
          {toast}
        </FloatingPill>
      )}
      {conn === "reconnecting" && (
        <FloatingPill className="text-amber-hint anim-shimmer" role="status">
          reconnecting to workspace…
        </FloatingPill>
      )}
    </main>
  );
}

function FloatingPill({
  children,
  className = "",
  role,
}: {
  children: React.ReactNode;
  className?: string;
  role?: "status" | "alert";
}) {
  return (
    <div className="fixed left-1/2 top-4 z-50 -translate-x-1/2 anim-sheet" role={role}>
      <div className={`glass flex items-center gap-2 rounded-full px-4 py-1.5 text-[12.5px] font-medium shadow-composer ${className}`}>
        {children}
      </div>
    </div>
  );
}

function BootSplash() {
  return (
    <div className="grid h-dvh place-items-center">
      <div className="flex flex-col items-center gap-3">
        <div className="grid h-12 w-12 place-items-center rounded-[16px] bg-gradient-to-br from-[#007aff] via-[#5856d6] to-[#af52de] text-white shadow-[0_8px_24px_rgba(0,122,255,0.4)] anim-rise">
          <svg width="22" height="22" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path
              d="M8 1.5 14.5 5.2v5.6L8 14.5 1.5 10.8V5.2L8 1.5Z"
              stroke="currentColor"
              strokeWidth="1.4"
              strokeLinejoin="round"
            />
            <circle cx="8" cy="8" r="1.8" fill="currentColor" />
          </svg>
        </div>
        <div className="flex items-center gap-2 text-[13px] font-medium text-frost-dim">
          <Spinner />
          <span>Starting Workspace…</span>
        </div>
      </div>
    </div>
  );
}

function ConnectionError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <main className="grid h-dvh place-items-center px-4">
      <section className="glass w-full max-w-md rounded-[26px] p-7 shadow-2xl anim-sheet" role="alert">
        <div className="grid h-10 w-10 place-items-center rounded-full bg-ember/14 text-ember text-[16px] font-bold">
          <span aria-hidden="true">!</span>
        </div>
        <p className="mt-5 text-[10.5px] font-semibold uppercase tracking-[0.14em] text-ember">Workspace Offline</p>
        <h1 className="mt-1 text-[24px] font-semibold tracking-tight text-frost">Couldn&apos;t connect to Nexus Studio</h1>
        <p className="mt-2 text-[13px] leading-relaxed text-frost-dim">
          Start the Rust server with <code className="font-mono text-teal-bright bg-teal-core/10 px-1.5 py-0.5 rounded">bun run dev</code>, then retry.
        </p>
        <p className="mt-3.5 break-words rounded-[14px] border border-line bg-surface-inset px-3 py-2 font-mono text-[11px] text-frost-faint">{message}</p>
        <button
          type="button"
          onClick={onRetry}
          className="spring-press mt-5 w-full rounded-[14px] bg-teal-core px-4 py-2.5 text-[13.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-[0.98]"
        >
          Retry Connection
        </button>
      </section>
    </main>
  );
}
