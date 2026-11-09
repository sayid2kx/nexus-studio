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
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm animate-in fade-in"
      onClick={onClose}
    >
      <div
        className="w-full max-w-4xl h-[85vh] flex flex-col rounded-2xl bg-slate-900/95 border border-slate-700/80 shadow-2xl overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-900/50">
          <div className="flex items-center gap-3">
            <span className="text-xl">📑</span>
            <div>
              <h2 className="text-base font-semibold text-slate-100">Domain Prompt Templates Library</h2>
              <p className="text-xs text-slate-400">Curated, battle-tested frameworks for Software, Content, Clinical Medicine, & Education</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 rounded-lg flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-slate-800 transition-colors"
          >
            ✕
          </button>
        </div>

        {/* Filter bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 px-6 py-3 border-b border-slate-800/80 bg-slate-900/30">
          <div className="flex items-center gap-1.5 p-1 bg-slate-800/80 rounded-lg border border-slate-700/50 text-xs">
            {["all", "coding", "finance", "content", "medical", "education"].map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                className={`px-3 py-1 font-medium rounded-md capitalize transition-all ${
                  category === cat
                    ? "bg-teal-500/20 text-teal-300 border border-teal-500/40"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                {cat}
              </button>
            ))}
          </div>

          <div className="relative w-64">
            <input
              type="text"
              placeholder="Search templates..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              className="w-full px-3 py-1.5 text-xs rounded-lg bg-slate-800/80 border border-slate-700 text-slate-200 placeholder-slate-500 focus:outline-none focus:border-teal-500/80"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch("")}
                className="absolute right-2.5 top-2 text-slate-500 hover:text-slate-300 text-xs"
              >
                ✕
              </button>
            )}
          </div>
        </div>

        {/* Split layout: Templates grid on left, preview on right */}
        <div className="flex-1 flex overflow-hidden">
          {/* Templates list */}
          <div className="w-1/2 border-r border-slate-800 overflow-y-auto p-4 space-y-2.5">
            {loading ? (
              <div className="py-20 text-center text-xs text-slate-500">Loading prompt templates...</div>
            ) : templates.length === 0 ? (
              <div className="py-20 text-center text-xs text-slate-500">No matching templates found.</div>
            ) : (
              templates.map((t) => {
                const isSelected = selectedPreview?.id === t.id;
                return (
                  <div
                    key={t.id}
                    onClick={() => setSelectedPreview(t)}
                    className={`p-3 rounded-xl border cursor-pointer transition-all ${
                      isSelected
                        ? "bg-teal-500/10 border-teal-500/50 shadow-sm"
                        : "bg-slate-800/30 border-slate-700/50 hover:bg-slate-800/60 hover:border-slate-600"
                    }`}
                  >
                    <div className="flex items-center justify-between">
                      <span className="text-xs font-semibold text-slate-200">{t.title}</span>
                      <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-slate-800 border border-slate-700 text-teal-400 capitalize">
                        {t.category}
                      </span>
                    </div>
                    <p className="text-[11px] text-slate-400 mt-1 line-clamp-2">{t.description}</p>
                  </div>
                );
              })
            )}
          </div>

          {/* Template preview */}
          <div className="w-1/2 flex flex-col bg-slate-950 overflow-hidden">
            {selectedPreview ? (
              <>
                <div className="p-4 border-b border-slate-800 bg-slate-900/40">
                  <div className="flex items-center justify-between">
                    <div>
                      <h3 className="text-sm font-semibold text-slate-100">{selectedPreview.title}</h3>
                      <p className="text-xs text-slate-400 mt-0.5">{selectedPreview.description}</p>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        onSelectTemplate(selectedPreview.template);
                        onClose();
                      }}
                      className="px-3.5 py-1.5 text-xs font-semibold rounded-lg bg-teal-500 hover:bg-teal-400 text-slate-950 transition-colors shadow-md flex items-center gap-1.5"
                    >
                      🚀 Use Template
                    </button>
                  </div>
                </div>

                <div className="flex-1 overflow-auto p-4 font-mono text-xs text-slate-300 whitespace-pre-wrap leading-relaxed select-all">
                  {selectedPreview.template}
                </div>
              </>
            ) : (
              <div className="flex-1 flex items-center justify-center text-xs text-slate-500">
                Select a template to preview prompt
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between px-6 py-2.5 border-t border-slate-800 bg-slate-900/50 text-xs text-slate-500">
          <span>Clicking &ldquo;Use Template&rdquo; populates the composer ready to fill parameters.</span>
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1 text-xs font-medium rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 transition-colors"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
