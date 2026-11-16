"use client";

import { useEffect, useState } from "react";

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
          if (data.templates.length > 0 && !selectedPreview) {
            setSelectedPreview(data.templates[0]);
          }
        }
      })
      .catch(() => {})
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open, category, search, selectedPreview]);

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      className="fixed inset-0 z-50 flex items-center justify-center p-2 sm:p-4 bg-overlay backdrop-blur-md anim-fade"
      onClick={onClose}
    >
      <div
        className="glass w-full max-w-4xl h-[90vh] sm:h-[85vh] flex flex-col rounded-2xl border border-line shadow-2xl overflow-hidden anim-sheet"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-4 sm:px-6 py-3.5 border-b border-line bg-panel-soft/60">
          <div className="flex items-center gap-2.5">
            <span className="text-xl">📑</span>
            <div>
              <h2 className="text-[14px] sm:text-base font-semibold text-frost">Domain Prompt Templates Library</h2>
              <p className="text-[11px] sm:text-xs text-frost-dim">Curated, battle-tested frameworks for Software, Content, Clinical Medicine, & Education</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-frost-dim hover:text-frost hover:bg-panel-soft transition-colors"
          >
            ✕
          </button>
        </div>

        {/* Filter bar */}
        <div className="flex flex-wrap items-center justify-between gap-2.5 px-4 sm:px-6 py-2.5 border-b border-line bg-panel-soft/30">
          <div className="flex items-center gap-1.5 p-1 bg-surface-inset rounded-xl border border-line text-xs overflow-x-auto no-scrollbar max-w-full">
            {["all", "coding", "finance", "content", "medical", "education"].map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                className={`px-3 py-1 font-medium rounded-lg capitalize transition-all shrink-0 ${
                  category === cat
                    ? "bg-teal-core text-white shadow-sm font-semibold"
                    : "text-frost-dim hover:text-frost"
                }`}
              >
                {cat}
              </button>
            ))}
          </div>

          <div className="relative w-full sm:w-60">
            <input
              type="text"
              placeholder="Search templates..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              className="w-full px-3 py-1.5 text-xs rounded-xl bg-surface-inset border border-line text-frost placeholder:text-frost-faint focus:outline-none focus:border-teal-bright"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch("")}
                className="absolute right-2.5 top-2 text-frost-faint hover:text-frost text-xs"
              >
                ✕
              </button>
            )}
          </div>
        </div>

        {/* Mobile Tab Indicator (only shown on small screens when a template is selected) */}
        {selectedPreview && (
          <div className="flex md:hidden items-center border-b border-line bg-panel-soft/80 p-1 text-xs">
            <button
              type="button"
              onClick={() => setMobileView("list")}
              className={`flex-1 py-1.5 rounded-lg text-center font-medium transition ${
                mobileView === "list" ? "bg-teal-core text-white shadow-sm" : "text-frost-dim hover:text-frost"
              }`}
            >
              📑 Templates List
            </button>
            <button
              type="button"
              onClick={() => setMobileView("preview")}
              className={`flex-1 py-1.5 rounded-lg text-center font-medium transition ${
                mobileView === "preview" ? "bg-teal-core text-white shadow-sm" : "text-frost-dim hover:text-frost"
              }`}
            >
              👁️ Preview ({selectedPreview.title.slice(0, 18)}…)
            </button>
          </div>
        )}

        {/* Split layout: Templates grid on left, preview on right */}
        <div className="flex-1 flex flex-col md:flex-row overflow-hidden min-h-0">
          {/* Templates list */}
          <div
            className={`w-full md:w-1/2 border-r border-line overflow-y-auto p-3 sm:p-4 space-y-2.5 ${
              mobileView === "list" || !selectedPreview ? "flex flex-col flex-1" : "hidden md:flex md:flex-col"
            }`}
          >
            {loading ? (
              <div className="py-20 text-center text-xs text-frost-faint">Loading prompt templates...</div>
            ) : templates.length === 0 ? (
              <div className="py-20 text-center text-xs text-frost-faint">No matching templates found.</div>
            ) : (
              templates.map((t) => {
                const isSelected = selectedPreview?.id === t.id;
                return (
                  <div
                    key={t.id}
                    onClick={() => {
                      setSelectedPreview(t);
                      setMobileView("preview");
                    }}
                    className={`p-3 rounded-xl border cursor-pointer transition-all ${
                      isSelected
                        ? "bg-teal-core/15 border-teal-core/50 shadow-sm"
                        : "bg-panel-soft border-line hover:bg-panel-hover"
                    }`}
                  >
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold text-frost">{t.title}</span>
                      <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-panel-soft border border-line text-teal-bright capitalize">
                        {t.category}
                      </span>
                    </div>
                    <p className="text-[11px] text-frost-dim mt-1 line-clamp-2">{t.description}</p>
                  </div>
                );
              })
            )}
          </div>

          {/* Template preview */}
          <div
            className={`w-full md:w-1/2 flex flex-col bg-surface-inset overflow-hidden ${
              mobileView === "preview" && selectedPreview ? "flex flex-1" : "hidden md:flex"
            }`}
          >
            {selectedPreview ? (
              <>
                <div className="p-3.5 sm:p-4 border-b border-line bg-panel-soft/50">
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0 flex-1">
                      <h3 className="text-xs sm:text-sm font-semibold text-frost truncate">{selectedPreview.title}</h3>
                      <p className="text-[11px] text-frost-dim mt-0.5 truncate">{selectedPreview.description}</p>
                    </div>
                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        onClick={() => setMobileView("list")}
                        className="md:hidden px-2 py-1 text-xs rounded-lg border border-line bg-panel-soft text-frost-dim hover:text-frost"
                      >
                        ← Back
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          onSelectTemplate(selectedPreview.template);
                          onClose();
                        }}
                        className="px-3 py-1.5 text-xs font-semibold rounded-lg bg-teal-core hover:brightness-110 text-white transition shadow-sm flex items-center gap-1.5"
                      >
                        🚀 Use Template
                      </button>
                    </div>
                  </div>
                </div>

                <div className="flex-1 overflow-auto p-4 font-mono text-xs text-frost whitespace-pre-wrap leading-relaxed select-all">
                  {selectedPreview.template}
                </div>
              </>
            ) : (
              <div className="flex-1 flex items-center justify-center text-xs text-frost-faint">
                Select a template to preview prompt
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between px-4 sm:px-6 py-2.5 border-t border-line bg-panel-soft/60 text-[11px] sm:text-xs text-frost-faint">
          <span className="truncate">Clicking &ldquo;Use Template&rdquo; populates the composer ready to fill parameters.</span>
          <button
            type="button"
            onClick={onClose}
            className="spring-press px-3 py-1 text-xs font-medium rounded-lg border border-line bg-panel-soft hover:bg-panel-hover text-frost-dim transition"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
