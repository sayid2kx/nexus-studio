"use client";

import { useEffect, useState } from "react";
import { openNexusStream, closeNexusStream, resyncState } from "@/lib/sse";
import { api, ensureAuthToken } from "@/lib/api";
import { pushToast, useNexus } from "@/lib/store";
import Spinner from "@/components/Spinner";

import Rail from "@/components/Rail";
import Transcript from "@/components/Transcript";
import Composer from "@/components/Composer";
import Modals from "@/components/Modals";
import Sessions from "@/components/Sessions";
import WorkspacePanel from "@/components/WorkspacePanel";

type Phase = "boot" | "ready" | "error";

export default function NexusRoot() {
  const [phase, setPhase] = useState<Phase>("boot");
  const [connectionError, setConnectionError] = useState("");
  const conn = useNexus((s) => s.conn);
  const toast = useNexus((s) => s.toast);
  const sidebarOpen = useNexus((s) => s.sidebarOpen);
  const setSidebarOpen = useNexus((s) => s.setSidebarOpen);

  useEffect(() => {
    if (phase !== "boot") return;
    let alive = true;
    ensureAuthToken()
      .then(() => api.health())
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

  // Global Keyboard Navigation & Shortcuts Controller
  useEffect(() => {
    if (phase !== "ready") return;
    const onKey = (e: KeyboardEvent) => {
      const activeEl = document.activeElement as HTMLElement | null;
      const isInputActive = activeEl && ["input", "textarea"].includes(activeEl.tagName.toLowerCase());
      const isCmd = e.metaKey || e.ctrlKey;
      const state = useNexus.getState();

      // Escape key hierarchy
      if (e.key === "Escape") {
        if (state.paletteOpen) { state.setPaletteOpen(false); return; }
        if (state.codexFullscreen) { state.setCodexFullscreen(false); return; }
        if (state.codexOpen) { state.setCodexOpen(false); return; }
        if (state.vault) { state.setVault(false); return; }
        if (state.shortcutsModalOpen) { state.setShortcutsModalOpen(false); return; }
        if (state.scratchpadOpen) { state.setScratchpadOpen(false); return; }
        if (state.exportModalOpen) { state.setExportModalOpen(false); return; }
        if (state.statsModalOpen) { state.setStatsModalOpen(false); return; }
        if (state.fileExplorerOpen) { state.setFileExplorerOpen(false); return; }
        if (state.templatesModalOpen) { state.setTemplatesModalOpen(false); return; }
        if (state.computeModalOpen) { state.setComputeModalOpen(false); return; }
        if (state.searchBarOpen) { state.setSearchBarOpen(false); return; }
        if (state.workspacePanelOpen) { state.setWorkspacePanelOpen(false); return; }
        if (state.permission || state.question) return;

        // Cancel running turn if busy
        if (state.session?.busy || state.session?.planRunning) {
          e.preventDefault();
          void api.cancel()
            .catch((err: unknown) =>
              pushToast(err instanceof Error ? err.message : String(err)),
            )
            .finally(() => resyncState().catch(() => undefined));
          return;
        }

        // Blur input if focused
        if (isInputActive) {
          activeEl?.blur();
          return;
        }
        return;
      }

      // Modifiers: Cmd / Ctrl shortcuts
      if (isCmd && e.key.toLowerCase() === "k") {
        e.preventDefault();
        state.setPaletteOpen(!state.paletteOpen);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "l") {
        e.preventDefault();
        state.setVault(!state.vault);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "b") {
        e.preventDefault();
        state.toggleSidebar();
        return;
      }
      if (isCmd && e.key.toLowerCase() === "f") {
        e.preventDefault();
        state.setSearchBarOpen(!state.searchBarOpen);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "e") {
        e.preventDefault();
        state.setExportModalOpen(true);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "s") {
        e.preventDefault();
        state.setStatsModalOpen(true);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "t") {
        e.preventDefault();
        state.setTemplatesModalOpen(true);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "n") {
        e.preventDefault();
        void api.newSession().then(() => resyncState()).catch((err) => pushToast(String(err)));
        return;
      }
      if (isCmd && e.key.toLowerCase() === "w") {
        e.preventDefault();
        state.setWorkspacePanelOpen(!state.workspacePanelOpen);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "u") {
        e.preventDefault();
        state.setScratchpadOpen(!state.scratchpadOpen);
        return;
      }
      if (isCmd && (e.key === "\\" || e.key === "|")) {
        e.preventDefault();
        state.setScratchpadOpen(!state.scratchpadOpen);
        return;
      }
      if ((isCmd && e.shiftKey && e.key.toLowerCase() === "z") || (e.altKey && e.key.toLowerCase() === "u")) {
        e.preventDefault();
        void api.undo()
          .then((r) => {
            pushToast(r.message || (r.ok ? "Restored file checkpoint" : "No checkpoints found"));
            void resyncState().catch(() => undefined);
          })
          .catch((err: unknown) => pushToast(err instanceof Error ? err.message : String(err)));
        return;
      }
      if (isCmd && e.shiftKey && e.key.toLowerCase() === "r") {
        e.preventDefault();
        void api.message("/redo").catch((err) => pushToast(String(err)));
        return;
      }
      if (isCmd && e.shiftKey && e.key.toLowerCase() === "d") {
        e.preventDefault();
        const root = document.documentElement;
        const next = root.dataset.theme === "dark" ? "light" : "dark";
        root.dataset.theme = next;
        root.style.colorScheme = next;
        try { localStorage.setItem("nexus-theme", next); } catch {}
        return;
      }
      if (isCmd && e.altKey && e.key.toLowerCase() === "c") {
        e.preventDefault();
        state.setCodexOpen(!state.codexOpen);
        return;
      }
      if (isCmd && e.shiftKey && e.key.toLowerCase() === "c") {
        e.preventDefault();
        const codeCards = document.querySelectorAll("pre code");
        if (codeCards.length > 0) {
          const lastCode = codeCards[codeCards.length - 1].textContent || "";
          if (lastCode) {
            void navigator.clipboard.writeText(lastCode).then(() => {
              pushToast("✓ Latest code copied to clipboard");
            });
          }
        }
        return;
      }

      // Single-key navigation (when outside inputs & dialogs)
      if (!isInputActive) {
        if (e.key === "?" || (isCmd && e.key === "/")) {
          e.preventDefault();
          state.setShortcutsModalOpen(true);
          return;
        }
        if (e.key === "i" || e.key === "/") {
          e.preventDefault();
          const ta = document.querySelector('textarea[aria-label="Message Nexus"]') as HTMLTextAreaElement | null;
          ta?.focus();
          return;
        }
        if (e.key === "j" || (e.altKey && e.key === "ArrowDown")) {
          e.preventDefault();
          const transcript = document.getElementById("transcript-scroll");
          transcript?.scrollBy({ top: 220, behavior: "smooth" });
          return;
        }
        if (e.key === "k" || (e.altKey && e.key === "ArrowUp")) {
          e.preventDefault();
          const transcript = document.getElementById("transcript-scroll");
          transcript?.scrollBy({ top: -220, behavior: "smooth" });
          return;
        }
        if (e.key === "G" && e.shiftKey) {
          e.preventDefault();
          const transcript = document.getElementById("transcript-scroll");
          transcript?.scrollTo({ top: transcript.scrollHeight, behavior: "smooth" });
          return;
        }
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
    <main className="relative flex h-dvh w-full overflow-hidden">
      <Rail />
      <section className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {!sidebarOpen && (
          <button
            type="button"
            onClick={() => setSidebarOpen(true)}
            aria-label="Expand sidebar"
            title="Expand sidebar (⌘B)"
            className="spring-press absolute left-4 top-3.5 z-30 flex h-8 items-center gap-2 rounded-[10px] border border-line bg-panel-soft/90 px-2.5 text-[12px] font-medium text-frost-dim backdrop-blur-xl transition hover:border-teal-bright/30 hover:bg-panel-hover hover:text-frost shadow-sm cursor-pointer"
          >
            <GlyphSidebarExpand />
            <span className="hidden sm:inline">Chats</span>
          </button>
        )}
        <Transcript />
        <Composer />
      </section>

      <WorkspacePanel />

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

function GlyphSidebarExpand() {
  return (
    <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="2" y="2.5" width="12" height="11" rx="2" />
      <path d="M6 2.5v11M8 6l2 2-2 2" />
    </svg>
  );
}
