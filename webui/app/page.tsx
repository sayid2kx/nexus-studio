"use client";

import { useEffect, useState } from "react";
import { bootToken, openNexusStream, closeNexusStream } from "@/lib/sse";
import { api, persistToken } from "@/lib/api";
import { useNexus } from "@/lib/store";
import Rail from "@/components/Rail";
import Transcript from "@/components/Transcript";
import TodoPanel from "@/components/TodoPanel";
import Composer from "@/components/Composer";
import Modals from "@/components/Modals";
import Sessions from "@/components/Sessions";
import WorkspaceHeader from "@/components/WorkspaceHeader";

type Phase = "gate" | "boot" | "ready";

export default function NexusRoot() {
  const [phase, setPhase] = useState<Phase>("boot");
  const [authErr, setAuthErr] = useState("");
  const conn = useNexus((s) => s.conn);
  const toast = useNexus((s) => s.toast);

  useEffect(() => {
    if (phase !== "boot") return;
    // One snapshot request verifies auth before the stream opens. An empty
    // bearer is accepted by an unprotected localhost server.
    // Lifecycle rule: `closeNexusStream` may ONLY run on real unmount —
    // a phase-change cleanup must not kill the stream (that was the
    // "prompt sent but no response ever renders" bug of 2026-11-01).
    let alive = true;
    const hasToken = bootToken();
    api
      .state()
      .then(() => {
        if (!alive) return;
        openNexusStream();
        setPhase("ready");
      })
      .catch(() => {
        if (!alive) return;
        setAuthErr(
          hasToken
            ? "Workspace rejected that token — check NEXUS_WEB_TOKEN on the server."
            : "Could not connect to the workspace. Check the Rust server or enter its bearer token.",
        );
        setPhase("gate");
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
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        useNexus.getState().setVault(!useNexus.getState().vault);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [phase]);

  if (phase !== "ready") {
    return phase === "gate" ? (
      <TokenGate onOk={() => setPhase("boot")} authErr={authErr} />
    ) : (
      <BootSplash />
    );
  }

  return (
    <main className="relative flex h-dvh w-full">
      <Rail />
      <section className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        <WorkspaceHeader />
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

function TokenGate({
  onOk,
  authErr,
}: {
  onOk: () => void;
  authErr?: string;
}) {
  const [value, setValue] = useState("");
  const [tried, setTried] = useState("");
  const err = value.trim() === tried ? authErr : "";

  return (
    <div className="grid h-dvh place-items-center px-4">
      <form
        className="glass w-full max-w-[24rem] rounded-dialog p-8 anim-sheet"
        onSubmit={(ev) => {
          ev.preventDefault();
          setTried(value.trim());
          persistToken(value.trim());
          onOk();
        }}
      >
        <div className="grid h-12 w-12 place-items-center rounded-[16px] bg-gradient-to-br from-[#5d8c63] to-[#85aa83] text-white shadow-[0_10px_28px_-10px_rgb(79_121_87/0.42)]">
          <svg width="22" height="22" viewBox="0 0 18 18" fill="none">
            <path d="M9 1.5 16 6v6l-7 4.5L2 12V6l7-4.5Z" stroke="currentColor" strokeWidth="1.3" strokeLinejoin="round" opacity="0.95" />
            <circle cx="9" cy="9" r="2" fill="currentColor" opacity="0.95" />
          </svg>
        </div>
        <h1 className="mt-4 font-display text-[30px] italic tracking-tight text-gradteal">nexus</h1>
        <p className="mt-1.5 text-[13.5px] leading-relaxed text-frost-dim">
          Workspace bearer token — the one the server was launched with
          (<code className="font-mono text-[12px] text-teal-core">NEXUS_WEB_TOKEN</code>).
        </p>
        <input
          autoFocus
          type="password"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="token"
          className="mt-5 w-full rounded-[12px] border border-line bg-surface-inset px-3.5 py-2.5 font-mono text-[13.5px] text-frost outline-none transition placeholder:text-frost-faint focus:border-teal-core/60 focus:shadow-focus"
        />
        {err && <p className="mt-2 text-[12px] text-ember">{err}</p>}
        <button
          type="submit"
          className="mt-5 w-full rounded-[12px] bg-teal-core px-4 py-2.5 text-[14px] font-medium text-white transition hover:brightness-110 active:scale-[0.98] disabled:opacity-40"
          disabled={!value.trim()}
        >
          Enter workspace
        </button>
      </form>
    </div>
  );
}
