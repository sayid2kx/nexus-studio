"use client";

// Build Canvas — a full overlay sheet, not a docked right-hand pane.
// The transcript stays the single column underneath; Esc (globally handled)
// or the backdrop closes the canvas. CodexModal's own fullscreen toggle
// still expands to a true full-screen dialog above this sheet.

import { useNexus } from "@/lib/store";
import { isBuildMode } from "@/lib/modes";
import { CodexModal } from "./CodexModal";

export default function CanvasPane() {
  const codexOpen = useNexus((x) => x.codexOpen);
  const setCodexOpen = useNexus((x) => x.setCodexOpen);
  const buildMode = useNexus((x) => isBuildMode(x.session?.mode ?? "code"));

  if (!codexOpen || !buildMode) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Build canvas"
      className="fixed inset-0 z-40 bg-canvas/70 backdrop-blur-sm anim-fade p-2 sm:p-4"
      onClick={() => setCodexOpen(false)}
    >
      <div
        className="mx-auto h-full w-full max-w-[1440px] overflow-hidden rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        <CodexModal />
      </div>
    </div>
  );
}
