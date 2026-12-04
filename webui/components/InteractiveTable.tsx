"use client";

import { memo, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { Download, Copy, ChevronUp, ChevronDown, Table as TableIcon, BarChart2 } from "lucide-react";
import { BlockShell } from "./BlockShell";
import { InteractiveChart } from "./InteractiveChart";
import type { ChartData } from "./InteractiveChart";

interface InteractiveTableProps {
  children?: ReactNode;
}

export const InteractiveTable = memo(function InteractiveTable({
  children,
}: InteractiveTableProps) {
  const [viewMode, setViewMode] = useState<"table" | "chart">("table");
  const [search, setSearch] = useState<string>("");
  const [sortCol, setSortCol] = useState<number | null>(null);
  const [sortAsc, setSortAsc] = useState<boolean>(true);

  // Parse table structure from React children
  const parsedTable = useMemo(() => {
    return extractTableData(children);
  }, [children]);

  const { headers, rows } = parsedTable;

  // Detect which columns are primarily numerical
  const numericCols = useMemo(() => {
    if (rows.length === 0) return [];
    return headers.map((_, colIdx) => {
      let numCount = 0;
      for (const row of rows) {
        const val = cleanNumber(row[colIdx]);
        if (!isNaN(val)) numCount += 1;
      }
      return numCount >= Math.ceil(rows.length * 0.6);
    });
  }, [headers, rows]);

  const hasNumericData = numericCols.slice(1).some(Boolean);

  // Filter and Sort rows
  const filteredRows = useMemo(() => {
    let result = [...rows];
    if (search.trim()) {
      const q = search.toLowerCase();
      result = result.filter((r) => r.some((c) => c.toLowerCase().includes(q)));
    }
    if (sortCol !== null && sortCol < headers.length) {
      const isNum = numericCols[sortCol];
      result.sort((a, b) => {
        const valA = a[sortCol] ?? "";
        const valB = b[sortCol] ?? "";
        if (isNum) {
          const nA = cleanNumber(valA);
          const nB = cleanNumber(valB);
          return sortAsc ? nA - nB : nB - nA;
        }
        return sortAsc ? valA.localeCompare(valB) : valB.localeCompare(valA);
      });
    }
    return result;
  }, [rows, search, sortCol, sortAsc, headers.length, numericCols]);

  // Convert table data to ChartData if numeric
  const chartData = useMemo<ChartData | null>(() => {
    if (!hasNumericData || rows.length === 0) return null;

    const labelColIdx = 0;
    const labels = rows.map((r) => r[labelColIdx] || `Row`);

    const series = headers
      .map((h, colIdx) => {
        if (colIdx === labelColIdx || !numericCols[colIdx]) return null;
        return {
          name: h,
          values: rows.map((r) => cleanNumber(r[colIdx])),
        };
      })
      .filter((s): s is { name: string; values: number[] } => s !== null);

    if (series.length === 0) return null;

    return {
      type: "bar",
      title: "Table data visualization",
      xAxis: headers[0] || "Category",
      labels,
      series,
    };
  }, [hasNumericData, rows, headers, numericCols]);

  const handleSort = (colIdx: number) => {
    if (sortCol === colIdx) {
      setSortAsc(!sortAsc);
    } else {
      setSortCol(colIdx);
      setSortAsc(true);
    }
  };

  const tsvSource = useMemo(
    () => [headers.join("\t"), ...rows.map((r) => r.join("\t"))].join("\n"),
    [headers, rows],
  );

  const downloadCsv = () => {
    const csv = [
      headers.map(escapeCsv).join(","),
      ...rows.map((r) => r.map(escapeCsv).join(",")),
    ].join("\n");
    const blob = new Blob([csv], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `table-export.csv`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  const markdownSource = useMemo(() => {
    const hdr = `| ${headers.join(" | ")} |`;
    const sep = `| ${headers.map((_, i) => (numericCols[i] ? "---:" : ":---")).join(" | ")} |`;
    const body = rows.map((r) => `| ${r.join(" | ")} |`).join("\n");
    return [hdr, sep, body].filter(Boolean).join("\n");
  }, [headers, rows, numericCols]);

  const [scrollTop, setScrollTop] = useState(0);
  const ROW_H = 34;
  const VIRTUALIZE_THRESHOLD = 300;
  const isVirtualized = filteredRows.length > VIRTUALIZE_THRESHOLD;
  const startRow = isVirtualized ? Math.max(0, Math.floor(scrollTop / ROW_H) - 10) : 0;
  const endRow = isVirtualized
    ? Math.min(filteredRows.length, startRow + 36)
    : filteredRows.length;
  const visibleRows = isVirtualized ? filteredRows.slice(startRow, endRow) : filteredRows;
  const topPad = isVirtualized ? startRow * ROW_H : 0;
  const bottomPad = isVirtualized ? Math.max(0, (filteredRows.length - endRow) * ROW_H) : 0;

  if (headers.length === 0 && rows.length === 0) {
    return (
      <div className="nexus-table-scroll" role="region" aria-label="Scrollable table" tabIndex={0}>
        <table>{children}</table>
      </div>
    );
  }

  return (
    <BlockShell
      kind="table"
      title="Data table"
      subtitle={`${rows.length} ${rows.length === 1 ? "row" : "rows"} · ${headers.length} cols`}
      icon={<TableIcon className="h-3.5 w-3.5 text-live" />}
      state="ready"
      source={tsvSource}
      actions={[
        {
          id: "download-csv",
          label: "Download CSV",
          icon: <Download className="h-3.5 w-3.5" />,
          run: downloadCsv,
        },
        {
          id: "copy-markdown",
          label: "Copy as Markdown",
          icon: <Copy className="h-3.5 w-3.5" />,
          run: () => void navigator.clipboard.writeText(markdownSource).catch(() => undefined),
        },
        {
          id: "copy-tsv",
          label: "Copy as TSV",
          icon: <Copy className="h-3.5 w-3.5" />,
          run: () => void navigator.clipboard.writeText(tsvSource).catch(() => undefined),
        },
      ]}
      headerExtra={
        <div className="flex flex-wrap items-center gap-1.5">
          {rows.length > 3 && (
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search table…"
              aria-label="Search table"
              className="h-7 w-28 @md:w-36 rounded-md border border-field-edge bg-surface-1 px-2.5 text-xs text-fg outline-none transition placeholder:text-fg-subtle focus:border-live"
            />
          )}

          {hasNumericData && chartData && (
            <div
              role="tablist"
              aria-label="Table view mode"
              className="flex items-center rounded-lg border border-line bg-surface-3 p-0.5 text-xs font-medium"
            >
              <button
                type="button"
                role="tab"
                aria-selected={viewMode === "table"}
                tabIndex={viewMode === "table" ? 0 : -1}
                onClick={() => setViewMode("table")}
                onKeyDown={(e) => {
                  if (e.key === "ArrowRight" || e.key === "ArrowLeft" || e.key === "End") {
                    e.preventDefault();
                    setViewMode("chart");
                    (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus();
                  }
                }}
                className={`flex items-center gap-1 rounded-md px-2 py-1 text-xs transition ${
                  viewMode === "table"
                    ? "bg-surface-1 text-fg shadow-sm font-medium"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                <TableIcon className="h-3 w-3" />
                <span>Table</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={viewMode === "chart"}
                tabIndex={viewMode === "chart" ? 0 : -1}
                onClick={() => setViewMode("chart")}
                onKeyDown={(e) => {
                  if (e.key === "ArrowLeft" || e.key === "ArrowRight" || e.key === "Home") {
                    e.preventDefault();
                    setViewMode("table");
                    (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus();
                  }
                }}
                className={`flex items-center gap-1 rounded-md px-2 py-1 text-xs transition ${
                  viewMode === "chart"
                    ? "bg-surface-1 text-fg shadow-sm font-medium"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                <BarChart2 className="h-3 w-3" />
                <span>Chart</span>
              </button>
            </div>
          )}
        </div>
      }
    >
      {/* Content: Either Interactive Chart or Sorted Table */}
      {viewMode === "chart" && chartData ? (
        <div className="p-3">
          <InteractiveChart initialData={chartData} embedded />
        </div>
      ) : (
        <div
          onScroll={isVirtualized ? (e) => setScrollTop(e.currentTarget.scrollTop) : undefined}
          className="nexus-table-scroll max-h-[60vh] border-0 rounded-none shadow-[inset_-12px_0_12px_-12px_rgba(0,0,0,0.18)]"
          role="region"
          aria-label="Scrollable data table"
          tabIndex={0}
        >
          <table className="w-full text-left">
            <thead className="sticky top-0 z-10 border-b border-line bg-surface-2 font-medium text-xs text-fg-subtle">
              <tr>
                {headers.map((h, i) => (
                  <th
                    key={i}
                    onClick={() => handleSort(i)}
                    className={`cursor-pointer select-none px-4 py-2 transition hover:bg-surface-3 ${
                      numericCols[i] ? "text-right" : "text-left"
                    }`}
                  >
                    <div className={`flex items-center gap-1 ${numericCols[i] ? "justify-end" : "justify-start"}`}>
                      <span>{h}</span>
                      {sortCol === i && (
                        sortAsc ? <ChevronUp className="h-3 w-3 text-live" /> : <ChevronDown className="h-3 w-3 text-live" />
                      )}
                    </div>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-line text-xs font-sans text-fg">
              {topPad > 0 && (
                <tr aria-hidden="true">
                  <td colSpan={Math.max(1, headers.length)} style={{ height: `${topPad}px`, padding: 0 }} />
                </tr>
              )}
              {visibleRows.map((row, rIdx) => (
                <tr key={startRow + rIdx} className="hover:bg-surface-2/40 transition-colors">
                  {row.map((cell, cIdx) => (
                    <td
                      key={cIdx}
                      className={`px-4 py-2 ${
                        numericCols[cIdx] ? "font-mono tabular-nums text-right text-fg" : "text-left text-fg-muted"
                      }`}
                    >
                      {cell}
                    </td>
                  ))}
                </tr>
              ))}
              {bottomPad > 0 && (
                <tr aria-hidden="true">
                  <td colSpan={Math.max(1, headers.length)} style={{ height: `${bottomPad}px`, padding: 0 }} />
                </tr>
              )}
            </tbody>
          </table>
        </div>
      )}
    </BlockShell>
  );
});

// ─────────────────────────────────────────────────────────────
// Table Children Text Parser
// ─────────────────────────────────────────────────────────────

function extractTableData(children: ReactNode): { headers: string[]; rows: string[][] } {
  const headers: string[] = [];
  const rows: string[][] = [];

  const walk = (node: ReactNode, inThead: boolean, inTr: boolean, currentRow: string[]) => {
    if (!node) return;
    if (typeof node === "string" || typeof node === "number") {
      return;
    }
    if (Array.isArray(node)) {
      for (const child of node) walk(child, inThead, inTr, currentRow);
      return;
    }

    const el = node as {
      type?: string | { name?: string };
      props?: { children?: ReactNode };
    };

    const typeName =
      typeof el.type === "string"
        ? el.type
        : el.type?.name || "";

    if (typeName === "thead") {
      walk(el.props?.children, true, false, []);
    } else if (typeName === "tbody") {
      walk(el.props?.children, false, false, []);
    } else if (typeName === "tr") {
      const row: string[] = [];
      walk(el.props?.children, inThead, true, row);
      if (inThead) {
        headers.push(...row);
      } else if (row.length > 0) {
        rows.push(row);
      }
    } else if (typeName === "th" || typeName === "td") {
      const text = extractText(el.props?.children).trim();
      currentRow.push(text);
    } else if (el.props?.children) {
      walk(el.props.children, inThead, inTr, currentRow);
    }
  };

  walk(children, false, false, []);
  return { headers, rows };
}

function extractText(node: ReactNode): string {
  if (node === null || node === undefined || typeof node === "boolean") return "";
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(extractText).join("");
  const el = node as { props?: { children?: ReactNode } } | null;
  if (el && typeof el === "object" && el.props?.children !== undefined) {
    return extractText(el.props.children);
  }
  return "";
}

function cleanNumber(str?: string): number {
  if (!str) return NaN;
  // strip currency, commas, percentage, spaces
  const clean = str.replace(/[$,€£%\s]/g, "").trim();
  const val = Number(clean);
  return isNaN(val) ? NaN : val;
}

function escapeCsv(str: string): string {
  if (str.includes(",") || str.includes('"') || str.includes("\n")) {
    return `"${str.replace(/"/g, '""')}"`;
  }
  return str;
}
