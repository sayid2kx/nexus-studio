"use client";

import { useEffect, useState } from "react";
import { openNexusStream, closeNexusStream, resyncState } from "@/lib/sse";
import { api, ensureAuthToken } from "@/lib/api";
import { setCommandsCatalog } from "@/lib/commands";
import { syncVisualLangs } from "@/lib/fences";
import { syncCdnLibraries } from "@/lib/codex";
import { pushToast, useNexus } from "@/lib/store";
import Spinner from "@/components/Spinner";

import Rail from "@/components/Rail";
import WorkspaceHeader from "@/components/Header";
import Transcript from "@/components/Transcript";
import Composer from "@/components/Composer";
import SidePanel from "@/components/SidePanel";
import Modals from "@/components/Modals";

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
        void api.commands().then((res) => {
          if (alive && res?.commands) setCommandsCatalog(res.commands);
        }).catch(() => undefined);
        void api.renderConfig().then((res) => {
          if (!alive) return;
          if (res?.visualFences) syncVisualLangs(res.visualFences);
          if (res?.libraries) syncCdnLibraries(res.libraries);
        }).catch(() => undefined);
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

  // If the SSE connection or a test harness transitions conn to live, ensure ready phase
  useEffect(() => {
    if (conn === "live" && phase === "boot") {
      setPhase("ready");
    }
  }, [conn, phase]);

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
        if (
          !e.metaKey &&
          !e.ctrlKey &&
          !e.altKey &&
          e.key >= "1" &&
          e.key <= "4" &&
          (!state.session || state.session.history.length === 0)
        ) {
          e.preventDefault();
          const prompts = [
            "Architect a clean implementation for ",
            "/plan Design a scalable architectural plan for ",
            "Debug the following issue: ",
            "Draft comprehensive technical documentation for ",
          ];
          const idx = parseInt(e.key, 10) - 1;
          const prompt = prompts[idx];
          if (prompt) {
            window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: prompt }));
            return;
          }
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
    <main className="relative flex h-dvh w-full overflow-hidden bg-canvas text-fg">
      {/* 56px Rail: expands to 232px on hover or pin */}
      <Rail />

      {/* Main Workspace Column */}
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
        {/* 44px Workspace Header with signature RunLine */}
        <WorkspaceHeader />

        {/* Transcript: left-aligned column, max-width 46rem, 24px gaps, The Thread */}
        <Transcript />

        {/* Floating Composer Dock: 22px radius, 48rem max-width, 20px above bottom */}
        <Composer />
      </div>

      {/* 420 to 640 px Side Panel (Canvas, Git, Files, Tasks, Sessions) */}
      <SidePanel />

      {/* Dialogs and Modals (Command Palette ⌘K, Destructive confirmations) */}
      <Modals />

      {/* Transient Toasts */}
      {toast && (
        <FloatingPill className="text-err border-err/30 bg-err-soft" role="status">
          {toast}
        </FloatingPill>
      )}
      {conn === "reconnecting" && (
        <FloatingPill className="text-attn border-attn/30 bg-attn-soft" role="status">
          Reconnecting to workspace…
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
    <div className="fixed left-1/2 top-4 z-50 -translate-x-1/2" role={role}>
      <div className={`glass flex items-center gap-2 rounded-full px-4 py-1.5 text-xs font-medium border shadow-float ${className}`}>
        {children}
      </div>
    </div>
  );
}

function BootSplash() {
  return (
    <div className="grid h-dvh place-items-center bg-canvas text-fg">
      <div className="flex flex-col items-center gap-3">
        <div className="flex h-12 w-12 items-center justify-center rounded-xl border border-line bg-surface-2 text-live">
          <svg width="24" height="24" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6">
            <path d="M8 1.5 14.5 5.2v5.6L8 14.5 1.5 10.8V5.2L8 1.5Z" strokeLinejoin="round" />
            <circle cx="8" cy="8" r="1.8" fill="currentColor" />
          </svg>
        </div>
        <div className="flex items-center gap-2 text-xs font-medium text-fg-muted">
          <span className="h-2 w-2 rounded-full bg-live anim-live-pulse" />
          <span>Starting workspace…</span>
        </div>
      </div>
    </div>
  );
}

function ConnectionError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <main className="grid h-dvh place-items-center px-4 bg-canvas text-fg">
      <section className="w-full max-w-md rounded-2xl border border-line bg-surface-1 p-7 shadow-modal" role="alert">
        <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-err-soft text-err text-sm font-bold border border-err/20">
          !
        </div>
        <p className="mt-4 text-xs font-medium text-err">Workspace offline</p>
        <h1 className="mt-1 text-xl font-semibold text-fg tracking-tight">Could not connect to Nexus Studio</h1>
        <p className="mt-2 text-xs leading-relaxed text-fg-muted">
          Start the local server, then retry the connection.
        </p>
        <p className="mt-3.5 break-words rounded-lg border border-line bg-surface-2 px-3 py-2 font-mono text-2xs text-fg-subtle">
          {message}
        </p>
        <button
          type="button"
          onClick={onRetry}
          className="mt-5 w-full rounded-md bg-primary px-4 py-2 text-xs font-medium text-primary-fg hover:opacity-90 active:scale-[0.98] transition"
        >
          Retry connection
        </button>
      </section>
    </main>
  );
}
