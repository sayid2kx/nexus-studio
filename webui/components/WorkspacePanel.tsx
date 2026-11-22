"use client";

// Right-side workspace dock — search toggle, todos, goal.
// Opened with ⌘W or the Rail "Workspace" toggle.

import { useNexus } from "@/lib/store";
import { TodoList } from "./TodoPanel";
import { GoalCard } from "./GoalPanel";
import { Button } from "@/components/ui/button";

export default function WorkspacePanel() {
  const open = useNexus((x) => x.workspacePanelOpen);
  const setOpen = useNexus((x) => x.setWorkspacePanelOpen);
  const setSearchBarOpen = useNexus((x) => x.setSearchBarOpen);
  const searchBarOpen = useNexus((x) => x.searchBarOpen);
  const todos = useNexus((x) => x.session?.todos);
  const goal = useNexus((x) => x.session?.goal);

  if (!open) return null;

  return (
    <aside
      className="glass hidden w-[340px] shrink-0 flex-col overflow-hidden border-l border-line lg:flex anim-sheet"
      aria-label="Workspace panel"
    >
      {/* Header */}
      <div className="flex items-center justify-between border-b border-line px-4 py-3">
        <span className="text-[11.5px] font-semibold uppercase tracking-[0.14em] text-frost-faint">Workspace</span>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          onClick={() => setOpen(false)}
          className="rounded-full text-frost-dim hover:bg-panel-hover hover:text-frost"
          title="Close workspace (⌘W)"
          aria-label="Close workspace"
        >
          <GlyphClose />
        </Button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-4">
        {/* Transcript search toggle */}
        <button
          type="button"
          onClick={() => setSearchBarOpen(!searchBarOpen)}
          className={`flex h-9 items-center gap-2.5 rounded-[12px] border px-3.5 transition ${
            searchBarOpen
              ? "border-teal-bright/60 bg-teal-bright/10 text-teal-bright shadow-sm"
              : "border-line bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost"
          }`}
          aria-label="Search conversation"
        >
          <GlyphSearch />
          <span className="flex-1 text-left text-[12.5px]">
            {searchBarOpen ? "Searching transcript…" : "Search conversation"}
          </span>
          <kbd className="kbd">⌘F</kbd>
        </button>

        {/* Todos */}
        <TodoList todos={todos ?? []} />

        {/* Goal */}
        <GoalCard goal={goal ?? null} />
      </div>
    </aside>
  );
}

function GlyphClose() {
  return (
    <svg width="11" height="11" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
      <path d="M3.5 3.5 12.5 12.5M12.5 3.5 3.5 12.5" />
    </svg>
  );
}

function GlyphSearch() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}
