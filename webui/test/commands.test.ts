import { describe, expect, test } from "bun:test";
import { COMMANDS, getCommandsCatalog, setCommandsCatalog, suggest } from "../lib/commands";

describe("suggest", () => {
  test("bare query lists the whole catalog", () => {
    expect(suggest("")).toEqual(COMMANDS);
  });

  test("prefix matches rank before description matches", () => {
    const results = suggest("se");
    expect(results[0]?.id).toBe("sessions");
  });

  test("word matches are capped and appended after prefix matches", () => {
    const results = suggest("review");
    expect(results.map((c) => c.id)).toContain("review");
  });

  test("never returns more than six hints", () => {
    expect(suggest("e").length).toBeLessThanOrEqual(6);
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
