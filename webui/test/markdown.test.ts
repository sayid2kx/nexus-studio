import { describe, expect, test } from "bun:test";
import { repairCompactPipeTables, prepareLatexMath } from "../lib/markdown";

describe("repairCompactPipeTables", () => {
  test("passes plain text through untouched", () => {
    expect(repairCompactPipeTables("hello world")).toBe("hello world");
    expect(repairCompactPipeTables("a > b & c < d")).toBe("a > b & c < d");
  });

  test("passes well-formed tables through unchanged", () => {
    const input = "| a | b |\n| --- | --- |\n| 1 | 2 |";
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("accepts aligned (colon) delimiter rows", () => {
    const input = "| a | b |\n| :--- | ---: |\n| 1 | 2 |";
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("splits rows packed behind a '| |' separator", () => {
    expect(
      repairCompactPipeTables("| Name | Age |\n| --- | --- |\n| Ann | 3 | | Bob | 4 |"),
    ).toBe("| Name | Age |\n| --- | --- |\n| Ann | 3 \n| Bob | 4 |");
  });

  test("splits rows packed behind a '||' separator", () => {
    expect(
      repairCompactPipeTables("| H1 | H2 |\n| --- | --- |\n| a | 1 || b | 2 |"),
    ).toBe("| H1 | H2 |\n| --- | --- |\n| a | 1 \n| b | 2 |");
  });

  test("splits the header+delimiter packed on one line", () => {
    expect(
      repairCompactPipeTables("| Name | Age | | --- | --- |\n| Ann | 3 | | Bob | 4 |"),
    ).toBe("| Name | Age |\n| --- | --- |\n| Ann | 3 \n| Bob | 4 |");
  });

  test("splits the delimiter+rows packed on one line", () => {
    expect(
      repairCompactPipeTables("| Name | Age |\n| --- | --- | | Ann | 3 | | Bob | 4 |"),
    ).toBe("| Name | Age |\n| --- | --- |\n| Ann | 3 \n| Bob | 4 |");
  });

  test("extracts a leading title cell that sits outside the pipes", () => {
    expect(
      repairCompactPipeTables("Quarterly report | a | b |\n| --- | --- |\n| 1 | 2 |"),
    ).toBe("Quarterly report\n| a | b |\n| --- | --- |\n| 1 | 2 |");
  });

  test("keeps rows whose cell count does not match the header", () => {
    const input = "| a | b |\n| --- | --- |\n| 1 | 2 | 3 |";
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("ignores tables with fewer than two columns", () => {
    const input = "| a |\n| --- |\n| 1 |";
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("requires delimiter cells of at least three dashes", () => {
    const input = "| a | b |\n| -- | -- |\n| 1 | 2 |";
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("leaves fenced code blocks untouched (backticks and tildes)", () => {
    const fence = "```\n| a | b | | --- | --- |\n```";
    expect(repairCompactPipeTables(fence)).toBe(fence);
    const tilde = "~~~\n| a | b | | --- | --- |\n~~~";
    expect(repairCompactPipeTables(tilde)).toBe(tilde);
  });

  test("keeps prose after the table intact", () => {
    expect(
      repairCompactPipeTables("| a | b |\n| --- | --- |\n| 1 | 2 |\nDone!"),
    ).toBe("| a | b |\n| --- | --- |\n| 1 | 2 |\nDone!");
  });

  test("does not repair a single-line input (no delimiter line to anchor on)", () => {
    const input = "| a | b | | --- | --- |";
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  // Regression: a valid delimiter row must never be mistaken for a packed
  // header+delimiter line. When it was, the row was split in two and the
  // whole table stopped being a GFM table — it rendered as raw pipe text.
  test("keeps a valid 5-column delimiter row intact", () => {
    const input = [
      "| Microservice | Language | RPS Throughput | P99 Latency | Status |",
      "| :--- | :--- | :--- | :--- | :--- |",
      "| Core SSE Bus | Rust | 145,000 | 0.8ms | Healthy |",
      "| UI Renderer | TypeScript | 32,000 | 1.2ms | Healthy |",
    ].join("\n");
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("keeps a valid plain delimiter row of 3+ columns intact", () => {
    const input = [
      "| a | b | c | d |",
      "| --- | --- | --- | --- |",
      "| 1 | 2 | 3 | 4 |",
    ].join("\n");
    expect(repairCompactPipeTables(input)).toBe(input);
  });

  test("keeps a colon-aligned delimiter row intact after a plain one", () => {
    const input = [
      "| a | b | c |",
      "| --- | --- | --- |",
      "| 1 | 2 | 3 |",
      "| x | y | z |",
      "| :--- | :--- | :--- |",
      "| 4 | 5 | 6 |",
    ].join("\n");
    expect(repairCompactPipeTables(input)).toBe(input);
  });
});

describe("prepareLatexMath", () => {
  test("escapes standalone currency dollars to prevent accidental math rendering", () => {
    const input = "Price is $50 and fee is $10.50";
    expect(prepareLatexMath(input)).toBe("Price is \\$50 and fee is \\$10.50");
  });

  test("passes plain text without currency through untouched", () => {
    const input = "Plain words with no special math or money symbols";
    expect(prepareLatexMath(input)).toBe(input);
  });

  test("converts bracketed display math \\[ ... \\] to $$ ... $$", () => {
    const input = "Formula:\n\\[ E = mc^2 \\]";
    expect(prepareLatexMath(input)).toBe("Formula:\n\n$$\nE = mc^2\n$$\n\n");
  });

  test("converts parenthesized inline math \\( ... \\) to $ ... $", () => {
    const input = "Given \\( a^2 + b^2 = c^2 \\), find c.";
    expect(prepareLatexMath(input)).toBe("Given $a^2 + b^2 = c^2$, find c.");
  });

  test("wraps single-line $$ ... $$ with blank lines", () => {
    const input = "The equation is $$a + b = c$$ in text";
    expect(prepareLatexMath(input)).toBe("The equation is \n\n$$\na + b = c\n$$\n\n in text");
  });

  test("leaves code fences untouched", () => {
    const input = "```rust\nlet x = vec!\\[1, 2, 3\\];\nlet cost = \"$50\";\n```\nFormula: \\[ x = 1 \\]";
    const output = prepareLatexMath(input);
    expect(output).toContain("let x = vec!\\[1, 2, 3\\];");
    expect(output).toContain("let cost = \"$50\";");
    expect(output).toContain("$$\nx = 1\n$$");
  });

  test("leaves inline code spans untouched", () => {
    const input = "Run `command \\(test\\)` with cost `$100` and \\[ y = 2 \\]";
    const output = prepareLatexMath(input);
    expect(output).toContain("`command \\(test\\)`");
    expect(output).toContain("`$100`");
    expect(output).toContain("$$\ny = 2\n$$");
  });
});
