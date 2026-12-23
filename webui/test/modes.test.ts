import { beforeEach, describe, expect, test } from "bun:test";
import {
  MODES,
  defaultModeForIntent,
  getModeDefinition,
  intentForMode,
  isBuildMode,
  nextComposerIntent,
  readConversationIntent,
  resolveModeForIntent,
  saveConversationIntent,
  shortModelName,
} from "../lib/modes";

function createMemoryStorage(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear() {
      data.clear();
    },
    getItem(key: string) {
      return data.get(key) ?? null;
    },
    key(index: number) {
      return Array.from(data.keys())[index] ?? null;
    },
    removeItem(key: string) {
      data.delete(key);
    },
    setItem(key: string, value: string) {
      data.set(key, String(value));
    },
  };
}

describe("composer modes, intents, and per-conversation memory", () => {
  beforeEach(() => {
    const store = createMemoryStorage();
    (globalThis as unknown as { window?: { localStorage: Storage } }).window = {
      localStorage: store,
    };
  });

  test("maps modes accurately to Ask / Plan / Build intents", () => {
    expect(intentForMode("general")).toBe("ask");
    expect(intentForMode("creative")).toBe("ask");
    expect(intentForMode("medical")).toBe("ask");
    expect(intentForMode("tutor")).toBe("ask");
    expect(intentForMode("architect")).toBe("plan");
    expect(intentForMode("code")).toBe("build");
    expect(intentForMode("debug")).toBe("build");

    expect(isBuildMode("code")).toBe(true);
    expect(isBuildMode("debug")).toBe(true);
    expect(isBuildMode("architect")).toBe(false);
    expect(isBuildMode("general")).toBe(false);
  });

  test("cycles Shift+Tab intents cleanly Ask -> Plan -> Build -> Ask", () => {
    expect(nextComposerIntent("ask")).toBe("plan");
    expect(nextComposerIntent("plan")).toBe("build");
    expect(nextComposerIntent("build")).toBe("ask");
  });

  test("every mode carries real non-empty Nexus caption and description", () => {
    for (const m of MODES) {
      expect(m.caption.length).toBeGreaterThan(8);
      expect(m.description.length).toBeGreaterThan(12);
      expect(m.caption.toLowerCase()).not.toContain("example");
    }
    expect(getModeDefinition("architect").caption.toLowerCase()).toContain("read-only");
    expect(getModeDefinition("architect").description.toLowerCase()).toContain("tour");
    expect(getModeDefinition("architect").description.toLowerCase()).toContain("house");
    expect(getModeDefinition("architect").description.toLowerCase()).toContain("career");
    expect(getModeDefinition("code").description.toLowerCase()).toContain("programming");
    expect(getModeDefinition("general").caption.toLowerCase()).toContain("knowledge");
    expect(getModeDefinition("general").caption.toLowerCase()).not.toContain("read-only");
  });

  test("remembers last Ask, Plan, and Build choice independently per conversation", () => {
    saveConversationIntent("conv-a", "creative");
    saveConversationIntent("conv-a", "debug");
    saveConversationIntent("conv-b", "architect");

    expect(readConversationIntent("conv-a")?.intent).toBe("build");
    expect(resolveModeForIntent("conv-a", "ask")).toBe("creative");
    expect(resolveModeForIntent("conv-a", "build")).toBe("debug");
    expect(resolveModeForIntent("conv-a", "plan")).toBe("architect");

    expect(readConversationIntent("conv-b")?.intent).toBe("plan");
    expect(resolveModeForIntent("conv-b", "ask")).toBe(defaultModeForIntent("ask"));
    expect(resolveModeForIntent("conv-b", "build")).toBe(defaultModeForIntent("build"));
  });

  test("formats short model names for grouped selector and Auto response badge", () => {
    expect(shortModelName("gemini-flash-lite-latest")).toBe("Flash Lite");
    expect(shortModelName("gemini-helium")).toBe("Helium");
    expect(shortModelName("Gemini Helium")).toBe("Helium");
    expect(shortModelName("Gemini Flash Lite Latest")).toBe("Flash Lite");
    expect(shortModelName("gemini-4-hydrogen")).toBe("4 Hydrogen");
    expect(shortModelName("Gemini 4 Hydrogen")).toBe("4 Hydrogen");
  });
});
