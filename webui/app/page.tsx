"use client";

import { useEffect, useState } from "react";
import { AlertCircle, Check, Info, X } from "lucide-react";
import { openNexusStream, closeNexusStream, resyncState } from "@/lib/sse";
import { api, ensureAuthToken } from "@/lib/api";
import { setCommandsCatalog } from "@/lib/commands";
import { syncVisualLangs } from "@/lib/fences";
import { syncCdnLibraries } from "@/lib/codex";
import { pauseToastTimer, pushToast, resumeToastTimer, useNexus, type LeftPanelTab } from "@/lib/store";
import Spinner from "@/components/Spinner";
import { TooltipProvider } from "@/components/ui/tooltip";

import Rail from "@/components/Rail";
import WorkspaceHeader from "@/components/Header";
import Transcript from "@/components/Transcript";
import Composer from "@/components/Composer";
import SidePanel from "@/components/SidePanel";
import CanvasPane from "@/components/CanvasPane";
import FilePreviewView from "@/components/FilePreviewView";
import Modals from "@/components/Modals";

type Phase = "boot" | "ready" | "error";

export default function NexusRoot() {
  const [phase, setPhase] = useState<Phase>("boot");
  const [connectionError, setConnectionError] = useState("");
  const conn = useNexus((s) => s.conn);
  const toast = useNexus((s) => s.toast);
  const toastTone = useNexus((s) => s.toastTone);
  const setToast = useNexus((s) => s.setToast);
  const previewFilePath = useNexus((s) => s.previewFilePath);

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
        if (e.defaultPrevented) return;
        // Close top-most blocking modal overlays first
        if (state.paletteOpen) { state.setPaletteOpen(false); return; }
        if (state.shortcutsModalOpen) { state.setShortcutsModalOpen(false); return; }
        if (state.exportModalOpen) { state.setExportModalOpen(false); return; }
        if (state.templatesModalOpen) { state.setTemplatesModalOpen(false); return; }
        if (state.computeModalOpen) { state.setComputeModalOpen(false); return; }
        if (state.fileExplorerOpen) { state.setFileExplorerOpen(false); return; }
        if (state.statsModalOpen) { state.setStatsModalOpen(false); return; }
        if (state.gitModalOpen) { state.setGitModalOpen(false); return; }
        if (state.scratchpadOpen) { state.setScratchpadOpen(false); return; }
        if (state.vault) { state.setVault(false); return; }
        if (state.permission || state.question) return;

        // Cancel running turn/plan/goal BEFORE closing non-blocking side panels
        // (prevents auto-opening Codex Canvas or sidebars from swallowing Esc)
        if (state.session?.busy || state.session?.planRunning || state.session?.goal?.status === "running") {
          e.preventDefault();
          void state.requestStop();
          return;
        }

        if (state.sidePanelTab) { state.closeSidePanel(); return; }
        if (state.codexFullscreen) { state.setCodexFullscreen(false); return; }
        if (state.codexOpen) { state.setCodexOpen(false); return; }
        if (state.previewFilePath) { state.closeFilePreview(); return; }
        if (state.searchBarOpen) { state.setSearchBarOpen(false); return; }
        if (state.workspacePanelOpen) { state.setWorkspacePanelOpen(false); return; }

        // Blur input if focused
        if (isInputActive) {
          activeEl?.blur();
          return;
        }
        return;
      }

      const togglePanel = (tab: LeftPanelTab) => {
        if (state.sidePanelTab === tab) state.closeSidePanel();
        else state.openSidePanel(tab);
      };

      // Modifiers: Cmd / Ctrl shortcuts
      if (isCmd && e.key.toLowerCase() === "k") {
        e.preventDefault();
        state.setPaletteOpen(!state.paletteOpen);
        return;
      }
      if (isCmd && e.key.toLowerCase() === "l") {
        e.preventDefault();
        togglePanel("sessions");
        return;
      }
      if (isCmd && e.key.toLowerCase() === "o") {
        e.preventDefault();
        togglePanel("files");
        return;
      }
      if (isCmd && e.key.toLowerCase() === "g") {
        e.preventDefault();
        togglePanel("git");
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
        togglePanel("stats");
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
        togglePanel("tasks");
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
      if (e.altKey && !isCmd && !e.shiftKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        togglePanel("security");
        return;
      }

      if (e.altKey && !e.shiftKey && e.key.toLowerCase() === "c") {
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
        if (e.key === "i") {
          e.preventDefault();
          const ta = document.querySelector('textarea[aria-label="Message Nexus"]') as HTMLTextAreaElement | null;
          ta?.focus();
          return;
        }
        if (e.key === "/" && !e.metaKey && !e.ctrlKey && !e.altKey) {
          e.preventDefault();
          const ta = document.querySelector('textarea[aria-label="Message Nexus"]') as HTMLTextAreaElement | null;
          if (ta) {
            ta.focus();
            if (!ta.value) {
              window.dispatchEvent(new CustomEvent("nexus-insert-text", { detail: "/" }));
            }
          }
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
            "Analyze read-only and design a scalable architectural plan for ",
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
    <TooltipProvider delayDuration={250}>
      <main className="relative flex h-dvh w-full overflow-hidden bg-canvas text-fg">
        {/* 56px Rail: expands to 232px on toggle */}
        <Rail />

        {/* Left Side Panel (Icon rail | Panel | Main); overlays in Medium/Narrow/Canvas */}
        <SidePanel />

        {/* Main Workspace Column */}
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
          {/* 44px Workspace Header with signature RunLine */}
          <WorkspaceHeader />

          {/* Main body: workspace file preview OR chat transcript + composer */}
          <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
            {previewFilePath && <FilePreviewView />}
            <div className={previewFilePath ? "hidden" : "flex min-h-0 flex-1 flex-col overflow-hidden"}>
              {/* Transcript: centered fixed max-width 46rem, 24px gaps, The Thread */}
              <Transcript />

              {/* Floating Composer Dock: 16px radius, 48rem max-width */}
              <Composer />
            </div>
          </div>
        </div>

        {/* Right-side Build Canvas workspace (no docked left panel in Canvas mode) */}
        <CanvasPane />

        {/* Dialogs and Modals (Command Palette ⌘K, Attach Picker, Destructive confirmations) */}
        <Modals />

        {/* Notifications region: stacked so toast & reconnecting never collide */}
        {(toast || conn === "reconnecting") && (
          <div
            className="pointer-events-none fixed left-1/2 top-14 z-[60] flex w-full max-w-md -translate-x-1/2 flex-col items-center gap-2 px-3"
            role="region"
            aria-label="Notifications"
          >
            {toast && (
              <div
                role={toastTone === "error" ? "alert" : "status"}
                onMouseEnter={pauseToastTimer}
                onMouseLeave={resumeToastTimer}
                onFocus={pauseToastTimer}
                onBlur={resumeToastTimer}
                className={`pointer-events-auto flex max-w-full items-center gap-2 rounded-full border bg-surface-1 px-3.5 py-1.5 text-xs font-medium shadow-float ${
                  toastTone === "error"
                    ? "border-err/35 text-err"
                    : toastTone === "success"
                      ? "border-ok/35 text-ok"
                      : "border-line-strong text-fg"
                }`}
              >
                <span className="shrink-0" aria-hidden="true">
                  {toastTone === "error" ? (
                    <AlertCircle size={13} />
                  ) : toastTone === "success" ? (
                    <Check size={13} />
                  ) : (
                    <Info size={13} className="text-live" />
                  )}
                </span>
                <span className="min-w-0 truncate">{toast}</span>
                <button
                  type="button"
                  onClick={() => setToast(null)}
                  aria-label="Dismiss notification"
                  className="ml-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-fg-subtle hover:bg-surface-2 hover:text-fg transition"
                >
                  <X size={12} />
                </button>
              </div>
            )}
            {conn === "reconnecting" && (
              <div
                role="status"
                className="pointer-events-auto flex items-center gap-2 rounded-full border border-attn/35 bg-surface-1 px-4 py-1.5 text-xs font-medium text-attn shadow-float"
              >
                <span className="h-2 w-2 rounded-full bg-attn anim-live-pulse" aria-hidden="true" />
                <span>Reconnecting to workspace…</span>
              </div>
            )}
          </div>
        )}
      </main>
    </TooltipProvider>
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
