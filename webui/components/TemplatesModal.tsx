"use client";

import { useEffect, useMemo, useState } from "react";

interface PromptTemplate {
  id: string;
  title: string;
  category: "coding" | "content" | "medical" | "education";
  description: string;
  icon: string;
  template: string;
}

interface TemplatesModalProps {
  open: boolean;
  onClose: () => void;
  onSelectTemplate: (template: string) => void;
}

export function TemplatesModal({ open, onClose, onSelectTemplate }: TemplatesModalProps) {
  const [templates, setTemplates] = useState<PromptTemplate[]>([]);
  const [category, setCategory] = useState<string>("all");
  const [search, setSearch] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(false);
  const [selectedPreview, setSelectedPreview] = useState<PromptTemplate | null>(null);
  const [mobileView, setMobileView] = useState<"list" | "preview">("list");

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return templates.filter(
      (t) =>
        (category === "all" || t.category === category) &&
        (!q || t.title.toLowerCase().includes(q) || t.description.toLowerCase().includes(q)),
    );
  }, [templates, category, search]);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    queueMicrotask(() => {
      if (alive) setLoading(true);
    });
    const url = `/api/templates?category=${category !== "all" ? category : ""}&query=${encodeURIComponent(search)}`;
    fetch(url)
      .then((res) => res.json())
      .then((data) => {
        if (!alive) return;
        if (data.ok && data.templates) {
          setTemplates(data.templates);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open, category, search]);

  if (!open) return null;

  const useTemplate = () => {
    if (!selectedPreview) return;
    onSelectTemplate(selectedPreview.template);
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Domain prompt templates library"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass glass-card w-full max-w-4xl h-[88vh] flex flex-col rounded-[26px] shadow-2xl anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line bg-panel-soft/40 px-6 py-4 sm:px-7">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-[13px] bg-violet-frost/12 text-[18px] text-violet-frost">
            📑
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold tracking-[-0.02em] text-frost">Domain Prompt Templates Library</h2>
            <p className="mt-0.5 text-[11.5px] text-frost-dim">
              Curated frameworks for Software, Content, Clinical Medicine & Education
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close templates"
            className="grid h-8 w-8 shrink-0 place-items-center rounded-full text-frost-dim transition hover:bg-panel-soft hover:text-frost"
          >
            ✕
          </button>
        </div>

        {/* Filter bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line bg-panel-soft/30 px-6 py-3">
          <div className="flex items-center gap-1 rounded-[12px] border border-line bg-surface-inset p-1 text-[12px] overflow-x-auto no-scrollbar">
            {["all", "coding", "content", "medical", "education"].map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                aria-pressed={category === cat}
                className={`spring-press shrink-0 rounded-[9px] px-3 py-1.5 font-medium capitalize transition ${
                  category === cat
                    ? "bg-teal-bright/15 text-teal-bright shadow-sm ring-1 ring-teal-bright/25"
                    : "text-frost-dim hover:bg-panel-soft hover:text-frost"
                }`}
              >
                {cat === "all" ? "All Templates" : cat}
              </button>
            ))}
          </div>

          <div className="relative w-full sm:w-56">
            <GlyphSearch className="pointer-events-none absolute left-2.5 top-2.5 text-frost-faint" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search templates…"
              className="w-full rounded-[12px] border border-line bg-surface-inset py-2 pl-8 pr-7 text-[12.5px] text-frost outline-none transition focus:border-teal-bright/60"
              aria-label="Search templates"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch("")}
                className="absolute right-2 top-2 text-frost-faint hover:text-frost"
                aria-label="Clear search"
              >
                ✕
              </button>
            )}
          </div>
        </div>

        {/* Mobile tab switcher */}
        {selectedPreview && (
          <div className="flex items-center gap-2 border-b border-line bg-panel-soft/80 p-2 md:hidden">
            <button
              type="button"
              onClick={() => setMobileView("list")}
              className={`flex-1 rounded-[10px] py-1.5 text-center text-[11.5px] font-medium transition ${mobileView === "list" ? "bg-teal-bright/15 text-teal-bright" : "text-frost-dim"}`}
            >
              📑 Templates
            </button>
            <button
              type="button"
              onClick={() => setMobileView("preview")}
              className={`flex-1 rounded-[10px] py-1.5 text-center text-[11.5px] font-medium transition ${mobileView === "preview" ? "bg-teal-bright/15 text-teal-bright" : "text-frost-dim"}`}
            >
              👁️ Preview
            </button>
          </div>
        )}

        {/* Split layout */}
        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          {/* Template cards */}
          <div
            className={`flex min-h-0 w-full flex-col overflow-auto p-4 sm:p-5 ${
              mobileView === "list" || !selectedPreview ? "flex" : "hidden md:flex md:w-1/2"
            }`}
          >
            {loading ? (
              <div className="flex flex-1 items-center justify-center py-16 text-[12px] text-frost-faint">Loading prompt templates…</div>
            ) : filtered.length === 0 ? (
              <div className="flex flex-1 items-center justify-center py-16 text-[12px] text-frost-faint">
                {search || category !== "all" ? "No matching templates found." : "No templates available."}
              </div>
            ) : (
              <div className="grid gap-2.5 sm:grid-cols-2">
                {filtered.map((t) => {
                  const selected = selectedPreview?.id === t.id;
                  return (
                    <button
                      key={t.id}
                      type="button"
                      onClick={() => {
                        setSelectedPreview(t);
                        setMobileView("preview");
                      }}
                      aria-pressed={selected}
                      className={`group flex flex-col gap-1.5 rounded-[16px] border p-3.5 text-left transition active:scale-[0.983] ${
                        selected
                          ? "border-teal-bright/50 bg-teal-bright/10 shadow-sm ring-1 ring-teal-bright/25"
                          : "border-line bg-panel-soft hover:border-teal-bright/30 hover:bg-panel-hover"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="flex min-w-0 items-center gap-2">
                          <span className="text-[14px]">{t.icon}</span>
                          <span className="truncate text-[12.5px] font-medium text-frost">{t.title}</span>
                        </span>
                        <span className="hidden sm:inline shrink-0 rounded-full border border-line bg-panel-soft px-2 py-0.5 font-mono text-[9.5px] uppercase text-frost-faint">
                          {t.category}
                        </span>
                      </div>
                      <p className="text-[11px] leading-relaxed text-frost-dim line-clamp-2">{t.description}</p>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Preview pane */}
          <div
            className={`flex min-h-0 w-full flex-col bg-surface-inset/60 overflow-auto md:w-1/2 ${
              mobileView === "preview" && selectedPreview ? "flex" : "hidden md:flex"
            }`}
          >
            {selectedPreview ? (
              <>
                <div className="flex items-start justify-between gap-3 border-b border-line bg-panel-soft/40 p-4 sm:p-5">
                  <div className="min-w-0 flex-1">
                    <h3 className="truncate text-[14px] font-semibold text-frost">{selectedPreview.title}</h3>
                    <p className="mt-0.5 truncate text-[11.5px] text-frost-faint">{selectedPreview.description}</p>
                    <span className="mt-2 inline-block rounded-full border border-line bg-panel-soft px-2.5 py-0.5 font-mono text-[9.5px] uppercase text-frost-faint">
                      {selectedPreview.category}
                    </span>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <button
                      type="button"
                      onClick={useTemplate}
                      className="spring-press flex items-center gap-1.5 rounded-full bg-teal-bright px-4 py-2 text-[12.5px] font-medium text-white shadow-send transition hover:brightness-110 active:scale-95"
                    >
                      <span>🚀 Use Template</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setMobileView("list")}
                      className="grid h-8 w-8 place-items-center rounded-full bg-panel-soft text-frost-dim transition hover:bg-panel-hover hover:text-frost md:hidden"
                      aria-label="Back to list"
                    >
                      ✕
                    </button>
                  </div>
                </div>
                <div className="flex-1 overflow-auto p-5 font-mono text-[12.5px] leading-relaxed text-frost whitespace-pre-wrap select-all">
                  {selectedPreview.template}
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-[12px] text-frost-faint">
                Select a template to preview its prompt
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-2 border-t border-line bg-panel-soft/40 px-6 py-3">
          <span className="truncate text-[11px] text-frost-faint">
            Clicking “Use Template” populates the composer ready to fill parameters.
          </span>
          <button
            type="button"
            onClick={onClose}
            className="spring-press rounded-[12px] bg-panel-soft px-4 py-2 text-[12px] font-medium text-frost-dim transition hover:bg-panel-hover hover:text-frost"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}

function GlyphSearch({ className = "" }: { className?: string }) {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" className={className}>
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}
