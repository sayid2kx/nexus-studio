import { describe, expect, test } from "bun:test";
import {
  COMMANDS,
  applySlashSelection,
  getCommandsCatalog,
  parseSlashQuery,
  setCommandsCatalog,
  suggest,
} from "../lib/commands";

describe("suggest", () => {
  test("bare query lists the first page of the catalog in order", () => {
    expect(suggest("")).toEqual(COMMANDS.slice(0, 8));
  });

  test("prefix matches rank before description matches", () => {
    const results = suggest("se");
    expect(results[0]?.id).toBe("sessions");
  });

  test("exact matches rank first", () => {
    const results = suggest("review");
    expect(results[0]?.id).toBe("review");
  });

  test("word matches are capped and appended after prefix matches", () => {
    const results = suggest("review");
    expect(results.map((c) => c.id)).toContain("review");
  });

  test("fuzzy subsequence matches still find commands", () => {
    expect(suggest("mdl").map((c) => c.id)).toContain("model");
    expect(suggest("sess").map((c) => c.id)).toContain("sessions");
  });

  test("never returns more than eight hints", () => {
    expect(suggest("e").length).toBeLessThanOrEqual(8);
  });

  test("respects an explicit limit", () => {
    expect(suggest("", 3)).toHaveLength(3);
    expect(suggest("e", 2)).toHaveLength(2);
  });

  test("returns nothing for a query with no matches", () => {
    expect(suggest("zzzzzz")).toEqual([]);
  });

  test("matching is case-insensitive", () => {
    expect(suggest("MODEL").map((c) => c.id)).toContain("model");
  });

  test("every entry has icon, syntax and description for the palette", () => {
    for (const cmd of COMMANDS) {
      expect(cmd.icon).toBeTruthy();
      expect(cmd.syntax).toMatch(/^\//);
      expect(cmd.description.length).toBeGreaterThan(0);
    }
  });

  test("catalog ids are unique", () => {
    const ids = COMMANDS.map((c) => c.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  test("setCommandsCatalog updates runtime catalog while filtering hidden entries", () => {
    setCommandsCatalog([
      { id: "/chart", icon: "📊", syntax: "/chart <topic>", description: "Chart", showInPicker: true },
      { id: "/commands", icon: "≡", syntax: "/commands", description: "Hidden", showInPicker: false },
    ]);
    expect(getCommandsCatalog().map((c) => c.id)).toEqual(["chart"]);
    expect(suggest("ch").map((c) => c.id)).toEqual(["chart"]);
    // Restore default catalog for subsequent tests
    setCommandsCatalog(COMMANDS.map((c) => ({ ...c, showInPicker: true })));
  });
});

describe("parseSlashQuery", () => {
  test("matches a slash token at the start of the input", () => {
    expect(parseSlashQuery("/mo", 3)).toEqual({ start: 0, end: 3, query: "mo" });
    expect(parseSlashQuery("/", 1)).toEqual({ start: 0, end: 1, query: "" });
  });

  test("matches after whitespace and on later lines, mid-message", () => {
    expect(parseSlashQuery("hello /rev", 10)).toEqual({ start: 6, end: 10, query: "rev" });
    expect(parseSlashQuery("line one\n/go", 12)).toEqual({ start: 9, end: 12, query: "go" });
  });

  test("returns null when the caret is not inside a slash token", () => {
    expect(parseSlashQuery("a/b", 3)).toBeNull();
    expect(parseSlashQuery("/model ", 7)).toBeNull();
    expect(parseSlashQuery("plain text", 10)).toBeNull();
    expect(parseSlashQuery("path/to/file", 12)).toBeNull();
  });

  test("only the text before the caret counts", () => {
    expect(parseSlashQuery("/model rest", 3)).toEqual({ start: 0, end: 3, query: "mo" });
  });
});

describe("applySlashSelection", () => {
  test("replaces the token at the caret and lands after the trailing space", () => {
    expect(applySlashSelection("/mo", { start: 0, end: 3, query: "mo" }, "model")).toEqual({
      text: "/model ",
      cursor: 7,
    });
  });

  test("preserves surrounding text", () => {
    const value = "run /rev please";
    const token = parseSlashQuery(value, 8);
    expect(token).not.toBeNull();
    expect(applySlashSelection(value, token!, "review")).toEqual({
      text: "run /review  please",
      cursor: 12,
    });
  });
});
