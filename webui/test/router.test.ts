import { describe, expect, test } from "bun:test";
import { isCodingPrompt, isHtmlPrompt } from "../lib/codex";
import { useNexus } from "../lib/store";

describe("Cognitive Router classification", () => {
  test("routes easy/factual questions to fast path intent", () => {
    const q1 = "What is the difference between let and var?";
    expect(isHtmlPrompt(q1)).toBe(false);
  });

  test("routes coding queries to Codex feature activation", () => {
    expect(isCodingPrompt("write a python script to download files")).toBe(true);
    expect(isCodingPrompt("implement a thread-safe cache in rust")).toBe(true);
    expect(isCodingPrompt("create a typescript interface for user")).toBe(true);
    expect(isCodingPrompt("build an api in golang")).toBe(true);
    expect(isCodingPrompt("generate an html page from this data")).toBe(true);
  });

  test("manages router mode in store", () => {
    const setRouterMode = useNexus.getState().setRouterMode;
    expect(useNexus.getState().routerMode).toBe("auto");

    setRouterMode("fast");
    expect(useNexus.getState().routerMode).toBe("fast");

    setRouterMode("deep");
    expect(useNexus.getState().routerMode).toBe("deep");

    setRouterMode("codex");
    expect(useNexus.getState().routerMode).toBe("codex");

    setRouterMode("chart");
    expect(useNexus.getState().routerMode).toBe("chart");

    setRouterMode("auto");
    expect(useNexus.getState().routerMode).toBe("auto");
  });

  test("manages mobile tab in store", () => {
    const setMobileTab = useNexus.getState().setMobileTab;
    expect(useNexus.getState().mobileTab).toBe("chat");

    setMobileTab("codex");
    expect(useNexus.getState().mobileTab).toBe("codex");

    setMobileTab("chat");
    expect(useNexus.getState().mobileTab).toBe("chat");
  });

  test("manages dual-pane split ratio with bounds", () => {
    const setSplitRatio = useNexus.getState().setSplitRatio;
    setSplitRatio(60);
    expect(useNexus.getState().splitRatio).toBe(60);

    // Below min bound (25)
    setSplitRatio(10);
    expect(useNexus.getState().splitRatio).toBe(25);

    // Above max bound (75)
    setSplitRatio(90);
    expect(useNexus.getState().splitRatio).toBe(75);

    // Reset to 50
    setSplitRatio(50);
    expect(useNexus.getState().splitRatio).toBe(50);
  });
});
