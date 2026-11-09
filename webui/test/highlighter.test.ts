import { describe, expect, test } from "bun:test";
import { getCachedHighlight, highlightCode } from "../lib/highlighter";

describe("highlightCode", () => {
  test("highlights rust code to a shiki block", async () => {
    const html = await highlightCode('fn main() { println!("hi"); }', "rust");
    expect(html).toContain('<pre class="shiki');
    expect(html).toContain("main");
  }, 30_000);

  test("highlights typescript and emits light-dark() colors", async () => {
    const html = await highlightCode("const answer: number = 42;", "typescript");
    expect(html).toContain("light-dark(");
  }, 30_000);

  test("unknown languages degrade to null (plain pre rendering)", async () => {
    expect(await highlightCode("whatever", "not-a-language")).toBeNull();
  });

  test("plain text is never sent through shiki", async () => {
    expect(await highlightCode("whatever", "text")).toBeNull();
  });

  test("repeated calls reuse the highlighter and registered grammars", async () => {
    const first = await highlightCode("print('a')", "python");
    const second = await highlightCode("print('b')", "python");
    expect(first).toContain("shiki");
    expect(second).toContain("shiki");
  }, 30_000);

  test("caches highlighted html for synchronous instant lookup", async () => {
    const code = "let x = 100;";
    expect(getCachedHighlight(code, "rust")).toBeNull();
    const html = await highlightCode(code, "rust");
    expect(html).not.toBeNull();
    expect(getCachedHighlight(code, "rust")).toBe(html);
  });
});
