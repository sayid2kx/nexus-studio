"use client";

import { useEffect, useState } from "react";
import { openNexusStream, closeNexusStream } from "@/lib/sse";
import { api } from "@/lib/api";
import { pushToast, useNexus } from "@/lib/store";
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
          void api.cancel().catch((err: unknown) =>
            pushToast(err instanceof Error ? err.message : String(err)),
          );
        }
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        useNexus.getState().setVault(!useNexus.getState().vault);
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
        <div className="fixed left-1/2 top-4 z-50 -translate-x-1/2 anim-sheet">
          <div className="glass rounded-full px-4 py-2 text-[13px] font-medium text-ember">
            {toast}
          </div>
        </div>
      )}
      {conn === "reconnecting" && (
        <div className="fixed left-1/2 top-4 z-50 -translate-x-1/2 anim-sheet">
          <div className="glass rounded-full px-4 py-2 text-[13px] font-medium text-amber-hint anim-shimmer">
            reconnecting to workspace…
          </div>
        </div>
      )}
    </main>
  );
}

function BootSplash() {
  return (
    <div className="grid h-dvh place-items-center">
      <Spinner />
    </div>
  );
}

export function Spinner() {
  return (
    <div className="relative h-5 w-5">
      <div className="absolute inset-0 rounded-full border border-ink-700" />
      <div className="anim-orbit absolute inset-0">
        <span className="absolute left-1/2 top-[-1px] h-1 w-1 -translate-x-1/2 rounded-full bg-teal-bright shadow-[0_0_8px_2px_rgb(79_121_87/0.35)]" />
      </div>
    </div>
  );
}

function ConnectionError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <main className="grid h-dvh place-items-center px-4">
      <section className="glass w-full max-w-md rounded-dialog p-7 anim-sheet" role="alert">
        <div className="grid h-10 w-10 place-items-center rounded-full bg-ember/12 text-ember">
          <span aria-hidden="true">!</span>
        </div>
        <p className="mt-5 text-[11px] font-semibold uppercase tracking-[0.12em] text-ember">Workspace unavailable</p>
        <h1 className="mt-2 font-display text-[28px] tracking-tight text-frost">Couldn’t connect to Nexus</h1>
        <p className="mt-2 text-[13px] leading-relaxed text-frost-dim">
          Start the Rust server with <code className="font-mono text-teal-core">bun run dev</code>, then retry.
        </p>
        <p className="mt-3 break-words rounded-xl border border-line bg-surface-inset px-3 py-2 font-mono text-[11px] text-frost-faint">{message}</p>
        <button
          type="button"
          onClick={onRetry}
          className="mt-5 w-full rounded-[12px] bg-teal-core px-4 py-2.5 text-[14px] font-medium text-white transition hover:brightness-110 active:scale-[0.98]"
        >
          Retry connection
        </button>
      </section>
    </main>
  );
}
