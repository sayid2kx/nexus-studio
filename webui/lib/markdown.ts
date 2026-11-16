/** Repair compact pipe tables whose newlines were flattened by a model. */
export function repairCompactPipeTables(markdown: string): string {
  if (!markdown.includes("|") || !markdown.includes("---")) return markdown;

  const lines = markdown.split("\n");
  let fence: { marker: string; size: number } | null = null;

  for (let i = 0; i < lines.length - 1; i += 1) {
    const fenceMatch = lines[i].match(/^\s{0,3}(`{3,}|~{3,})/);
    if (fenceMatch) {
      const marker = fenceMatch[1][0];
      if (!fence) fence = { marker, size: fenceMatch[1].length };
      else if (fence.marker === marker && fenceMatch[1].length >= fence.size) fence = null;
      continue;
    }
    if (fence) continue;

    let delimiter = parseDelimiterRow(lines[i + 1]);
    if (!delimiter) {
      const inline = splitInlineTableLine(lines[i]);
      if (inline) {
        lines.splice(i, 1, inline.header, inline.delimiterLine);
        delimiter = parseDelimiterRow(lines[i + 1]);
      }
    }
    if (!delimiter) continue;

    const headerCells = tableCells(lines[i]);
    let title: string | null = null;
    if (headerCells.length === delimiter.columns + 1 && !lines[i].trimStart().startsWith("|")) {
      title = headerCells.shift() ?? null;
    }
    if (headerCells.length !== delimiter.columns) continue;

    if (title?.trim()) {
      lines[i] = `| ${headerCells.join(" | ")} |`;
      lines.splice(i, 0, title.trim());
      i += 1;
    }

    lines[i + 1] = delimiter.row;
    if (delimiter.tail.trimStart().startsWith("|")) {
      lines.splice(i + 2, 0, ...splitCompactRows(delimiter.tail.trimStart(), delimiter.columns));
    }

    let row = i + 2;
    while (row < lines.length && lines[row].trim() && lines[row].includes("|")) {
      const repaired = splitCompactRows(lines[row], delimiter.columns);
      if (repaired.length > 1) {
        lines.splice(row, 1, ...repaired);
        row += repaired.length;
      } else {
        row += 1;
      }
    }
  }

  return lines.join("\n");
}

/** Split a flattened header + delimiter + body into two markdown lines. */
function splitInlineTableLine(line: string): { header: string; delimiterLine: string } | null {
  // A line that is ALREADY a valid delimiter row must never be "repaired" —
  // scanning its pipes would find a spurious header/delimiter pairing and
  // split the row in two, which breaks the whole table (remark-gfm then
  // refuses the block and it renders as raw pipe text).
  if (parseDelimiterRow(line)) return null;

  for (let pipe = line.indexOf("|"); pipe >= 0; pipe = line.indexOf("|", pipe + 1)) {
    const header = line.slice(0, pipe).trimEnd();
    const delimiter = parseDelimiterRow(line.slice(pipe));
    if (!delimiter) continue;
    const headerCount = tableCells(header).length;
    if (headerCount !== delimiter.columns && headerCount !== delimiter.columns + 1) continue;
    return { header, delimiterLine: `${delimiter.row}${delimiter.tail}` };
  }
  return null;
}

function tableCells(row: string): string[] {
  const trimmed = row.trim();
  const cells = trimmed.split("|");
  if (trimmed.startsWith("|")) cells.shift();
  if (trimmed.endsWith("|")) cells.pop();
  return cells.map((cell) => cell.trim());
}

function parseDelimiterRow(row: string): { columns: number; row: string; tail: string } | null {
  let cursor = 0;
  while (/\s/.test(row[cursor] ?? "")) cursor += 1;
  if (row[cursor] === "|") cursor += 1;

  let end = cursor;
  let columns = 0;
  while (cursor <= row.length) {
    const pipe = row.indexOf("|", cursor);
    const cellEnd = pipe < 0 ? row.length : pipe;
    if (!/^:?-{3,}:?$/.test(row.slice(cursor, cellEnd).trim())) break;
    columns += 1;
    end = pipe < 0 ? cellEnd : pipe + 1;
    if (pipe < 0) break;
    cursor = pipe + 1;
  }

  if (columns < 2) return null;
  return { columns, row: row.slice(0, end).trimEnd(), tail: row.slice(end) };
}

function splitCompactRows(row: string, columns: number): string[] {
  const split = row.replace(/\|\s*\|/g, "\n|").split("\n");
  if (split.length < 2 || split.some((part) => tableCells(part).length !== columns)) return [row];
  return split;
}
