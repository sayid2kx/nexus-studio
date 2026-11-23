"use client";

import { useEffect, useMemo, useState } from "react";
import {
  FileText,
  X,
  Search,
  ArrowRight,
  Code2,
  Stethoscope,
  GraduationCap,
  BookOpen,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";

interface PromptTemplate {
  id: string;
  title: string;
  category: "coding" | "content" | "medical" | "education";
  description: string;
  icon?: string;
  template: string;
}

interface TemplatesModalProps {
  open: boolean;
  onClose: () => void;
  onSelectTemplate: (template: string) => void;
}

function CategoryIcon({ category }: { category: string }) {
  switch (category) {
    case "coding":
      return <Code2 className="h-4 w-4 text-live" />;
    case "medical":
      return <Stethoscope className="h-4 w-4 text-attn" />;
    case "education":
      return <GraduationCap className="h-4 w-4 text-ok" />;
    default:
      return <BookOpen className="h-4 w-4 text-fg-muted" />;
  }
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
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-5 bg-canvas/70 backdrop-blur-sm anim-fade"
      onClick={onClose}
    >
      <div
        className="w-full max-w-4xl h-[85vh] flex flex-col rounded-2xl border border-line bg-surface-1 shadow-modal anim-sheet outline-none"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-line px-6 py-4">
          <span className="grid h-9 w-9 shrink-0 place-items-center rounded-xl bg-surface-2 text-fg-muted">
            <FileText className="h-4 w-4" />
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-sm font-semibold tracking-tight text-fg">Domain prompt templates</h2>
            <p className="mt-0.5 text-xs text-fg-subtle">
              Curated frameworks for software, content, clinical medicine, and education
            </p>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            onClick={onClose}
            aria-label="Close templates"
            className="text-fg-subtle hover:text-fg"
          >
            <X className="h-4 w-4" />
          </Button>
        </div>

        {/* Filter bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line bg-surface-1 px-6 py-2.5">
          <div className="flex items-center gap-1 rounded-lg border border-line bg-surface-2 p-0.5 text-xs overflow-x-auto no-scrollbar">
            {["all", "coding", "content", "medical", "education"].map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                aria-pressed={category === cat}
                className={`h-7 shrink-0 rounded-md px-3 text-xs font-medium capitalize transition ${
                  category === cat
                    ? "bg-surface-1 text-fg shadow-sm"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                {cat === "all" ? "All" : cat}
              </button>
            ))}
          </div>

          <div className="relative w-full sm:w-56">
            <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-fg-subtle" />
            <Input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search templates…"
              className="h-8 pl-8 pr-7 text-xs"
              aria-label="Search templates"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch("")}
                className="absolute right-2 top-2 text-fg-subtle hover:text-fg"
                aria-label="Clear search"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </div>

        {/* Mobile tab switcher */}
        {selectedPreview && (
          <div className="flex items-center gap-2 border-b border-line bg-surface-2 p-2 md:hidden">
            <button
              type="button"
              onClick={() => setMobileView("list")}
              className={`flex-1 rounded-lg py-1.5 text-center text-xs font-medium transition ${
                mobileView === "list" ? "bg-surface-1 text-fg shadow-sm" : "text-fg-muted"
              }`}
            >
              Templates
            </button>
            <button
              type="button"
              onClick={() => setMobileView("preview")}
              className={`flex-1 rounded-lg py-1.5 text-center text-xs font-medium transition ${
                mobileView === "preview" ? "bg-surface-1 text-fg shadow-sm" : "text-fg-muted"
              }`}
            >
              Preview
            </button>
          </div>
        )}

        {/* Split layout */}
        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          {/* Template cards */}
          <div
            className={`flex min-h-0 w-full flex-col overflow-auto p-4 ${
              mobileView === "list" || !selectedPreview ? "flex" : "hidden md:flex md:w-1/2"
            }`}
          >
            {loading ? (
              <div className="flex flex-1 items-center justify-center py-16 text-xs text-fg-subtle">
                Loading prompt templates…
              </div>
            ) : filtered.length === 0 ? (
              <div className="flex flex-1 items-center justify-center py-16 text-xs text-fg-subtle">
                {search || category !== "all" ? "No matching templates found." : "No templates available."}
              </div>
            ) : (
              <div className="grid gap-2 sm:grid-cols-2">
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
                      className={`flex flex-col gap-1.5 rounded-xl border p-3 text-left transition active:scale-[0.99] ${
                        selected
                          ? "border-live/60 bg-live-soft/20 shadow-sm"
                          : "border-line bg-surface-2 hover:border-line-strong hover:bg-surface-3"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="flex min-w-0 items-center gap-2">
                          <CategoryIcon category={t.category} />
                          <span className="truncate text-xs font-medium text-fg">{t.title}</span>
                        </span>
                        <Badge variant="secondary" className="hidden sm:inline-flex text-[10px] uppercase font-mono">
                          {t.category}
                        </Badge>
                      </div>
                      <p className="text-[11.5px] leading-relaxed text-fg-subtle line-clamp-2">
                        {t.description}
                      </p>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Preview pane */}
          <div
            className={`flex min-h-0 w-full flex-col bg-surface-2/40 border-l border-line overflow-auto md:w-1/2 ${
              mobileView === "preview" && selectedPreview ? "flex" : "hidden md:flex"
            }`}
          >
            {selectedPreview ? (
              <>
                <div className="flex items-start justify-between gap-3 border-b border-line bg-surface-1 p-4">
                  <div className="min-w-0 flex-1">
                    <h3 className="truncate text-sm font-semibold text-fg">{selectedPreview.title}</h3>
                    <p className="mt-0.5 truncate text-xs text-fg-subtle">{selectedPreview.description}</p>
                    <Badge variant="secondary" className="mt-2 text-[10px] uppercase font-mono">
                      {selectedPreview.category}
                    </Badge>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <Button
                      type="button"
                      variant="default"
                      size="sm"
                      onClick={useTemplate}
                      className="gap-1.5"
                    >
                      <span>Use template</span>
                      <ArrowRight className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      onClick={() => setMobileView("list")}
                      className="text-fg-subtle hover:text-fg md:hidden"
                      aria-label="Back to list"
                    >
                      <X className="h-4 w-4" />
                    </Button>
                  </div>
                </div>
                <div className="flex-1 overflow-auto p-4 font-mono text-xs leading-relaxed text-fg whitespace-pre-wrap select-all">
                  {selectedPreview.template}
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-xs text-fg-subtle">
                Select a template to preview prompt
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-2 border-t border-line px-6 py-3">
          <span className="truncate text-xs text-fg-subtle">
            Selecting “Use template” inserts it directly into the composer.
          </span>
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={onClose}
          >
            Close
          </Button>
        </div>
      </div>
    </div>
  );
}
