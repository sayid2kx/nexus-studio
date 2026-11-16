import { describe, expect, test } from "bun:test";
import { repairCompactPipeTables } from "../lib/markdown";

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
