"use client";

import { memo, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { Download, Copy, Check, ChevronUp, ChevronDown, Table as TableIcon, BarChart2 } from "lucide-react";
import { InteractiveChart } from "./InteractiveChart";
import type { ChartData } from "./InteractiveChart";
import { Button } from "@/components/ui/button";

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
  const [copied, setCopied] = useState<boolean>(false);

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

  const copyCsv = async () => {
    const csv = [headers.join("\t"), ...rows.map((r) => r.join("\t"))].join("\n");
    try {
      await navigator.clipboard.writeText(csv);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {}
  };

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

  if (headers.length === 0 && rows.length === 0) {
    return (
      <div className="nexus-table-scroll" role="region" aria-label="Scrollable table" tabIndex={0}>
        <table>{children}</table>
      </div>
    );
  }

  return (
    <div className="my-4 overflow-hidden rounded-xl border border-line bg-surface-1 shadow-sm">
      {/* Table Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 border-b border-line bg-surface-2 px-4 py-2">
        <div className="flex items-center gap-2">
          <span className="text-xs font-semibold text-fg">Data table</span>
          <span className="rounded-full bg-surface-3 px-2 py-0.5 text-[10.5px] tabular-nums font-mono text-fg-subtle">
            {rows.length} {rows.length === 1 ? "row" : "rows"}
          </span>
          {headers.length > 0 && (
            <span className="text-[10px] text-fg-subtle">
              · {headers.length} cols
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          {/* Quick Search */}
          {rows.length > 3 && (
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search table…"
              className="h-7 w-32 rounded-md border border-field-edge bg-surface-1 px-2.5 text-xs text-fg outline-none transition placeholder:text-fg-subtle focus:border-live"
            />
          )}

          {/* Table / Chart Toggle */}
          {hasNumericData && chartData && (
            <div className="flex items-center rounded-lg border border-line bg-surface-3 p-0.5 text-xs font-medium">
              <button
                type="button"
                onClick={() => setViewMode("table")}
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
                onClick={() => setViewMode("chart")}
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

          {/* Download CSV */}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={downloadCsv}
            title="Download CSV file"
            className="h-7 px-2 text-xs gap-1 text-fg-subtle hover:text-fg"
          >
            <Download className="h-3 w-3" />
            <span>CSV</span>
          </Button>

          {/* Copy Table */}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={copyCsv}
            title="Copy table to clipboard"
            className="h-7 px-2 text-xs gap-1 text-fg-subtle hover:text-fg"
          >
            {copied ? <Check className="h-3 w-3 text-ok" /> : <Copy className="h-3 w-3" />}
            <span>Copy</span>
          </Button>
        </div>
      </div>

      {/* Content: Either Interactive Chart or Sorted Table */}
      {viewMode === "chart" && chartData ? (
        <div className="p-3">
          <InteractiveChart initialData={chartData} />
        </div>
      ) : (
        <div className="nexus-table-scroll max-h-[60vh]" role="region" aria-label="Scrollable data table" tabIndex={0}>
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
              {filteredRows.map((row, rIdx) => (
                <tr key={rIdx} className="hover:bg-surface-2/40 transition-colors">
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
            </tbody>
          </table>
        </div>
      )}
    </div>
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
