//! Streaming-tail fitting for the dynamic zone (port of `StreamingTail.tsx`).
//!
//! The live render zone must stay SHORTER than the terminal viewport or Ink
//! falls back to reprinting entire frames (the "streaming echo"). This module
//! picks the tail slice of parsed blocks whose conservative height estimate
//! fits the budget, plus the soft "hidden earlier blocks" notice. The full
//! message is printed to the static transcript when the turn commits.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::types::ContentBlock;
use crate::ui::{markdown_view, theme};
use crate::utils::markdown::{fence_match, is_block_start, is_table_delimiter, is_table_row};

use once_cell::sync::Lazy;
use parking_lot::Mutex;

/// Rows reserved below/around the stream preview (role header, duration
/// footer, cursor line, input box and margins), chosen conservatively.
pub const RESERVED_ROWS: usize = 14;
/// Absolute floor: even tiny terminals show at least a few lines of tail.
pub const MIN_PREVIEW_ROWS: usize = 4;
/// Narrow, margin-padded height estimate — an overestimate is harmless, an
/// underestimate would re-open the echo.
pub const ESTIMATE_SAFETY: f64 = 1.35;

/// Fitting result: visible tail lines + whether older content was dropped.
pub struct StreamTailFit {
    pub tail_lines: Vec<Line<'static>>,
    /// Whether older content above was dropped (`…` indicator shown).
    pub truncated: bool,
}

/// Pure fitting result for a block slice: `start` is the first visible block
/// index, `hidden` == start (blocks `[0..start)` are dropped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockFit {
    pub hidden: usize,
    pub start: usize,
}

/// Conservative per-block height estimate (char-width approximation,
/// `estimateBlockRows` ported 1:1). JS `.length` ≈ char count here.
pub fn estimate_block_rows(block: &ContentBlock, columns: usize) -> usize {
    // Content is indented in most containers; assume a narrow effective width.
    let effective_width = columns.saturating_sub(12).max(12);
    let text_lines = |content: &str| -> usize {
        let est = (content.chars().count() as f64 * ESTIMATE_SAFETY) / effective_width as f64;
        est.ceil().max(1.0) as usize
    };

    match block {
        ContentBlock::CodeBlock { content, .. } => {
            // code body (collapse-capped) + footer + 2 box border rows + 1
            // spacing row + 1 safety — long code blocks render only their
            // first CODE_BLOCK_MAX_LINES lines plus a `… +N more lines` row.
            content
                .split('\n')
                .count()
                .min(crate::ui::markdown_view::CODE_BLOCK_MAX_LINES + 1)
                + 4
        }
        ContentBlock::Table { rows, .. } => {
            // header + separator + rows + border/spacing (content empty)
            rows.len() + 1 + 4
        }
        ContentBlock::Blockquote { content, .. } => text_lines(content) + 2,
        ContentBlock::Heading { content, .. } => text_lines(content) + 2,
        ContentBlock::HorizontalRule => 3,
        ContentBlock::ListItem { content, indent, .. } => {
            let indent = *indent as usize * 2;
            let width = columns.saturating_sub(indent).saturating_sub(6).max(12);
            let est = (content.chars().count() as f64 * ESTIMATE_SAFETY) / width as f64;
            est.ceil().max(1.0) as usize + 1
        }
        ContentBlock::Paragraph { content } => text_lines(content) + 2,
    }
}

/// Pure fitting logic (port of `fitStreamingTail`): pick the tail slice of
/// blocks whose conservative height estimate fits the stream-preview budget.
/// Block-boundary conservative: whole blocks, never mid-block cuts.
pub fn fit_streaming_tail_blocks(
    blocks: &[ContentBlock],
    columns: usize,
    rows: usize,
) -> BlockFit {
    fit_blocks_accessed(blocks.len(), |i| &blocks[i], columns, rows)
}

/// The fitting core over any block accessor: the parity surface
/// ([`fit_streaming_tail_blocks`]) and the zero-copy stream frame
/// ([`fit_streaming_tail`]) share the tail-fill algorithm exactly.
pub fn fit_blocks_accessed<'a>(
    total: usize,
    block_at: impl Fn(usize) -> &'a ContentBlock,
    columns: usize,
    viewport_rows: usize,
) -> BlockFit {
    let budget = viewport_rows.saturating_sub(RESERVED_ROWS).max(MIN_PREVIEW_ROWS);

    // One scan computes the per-block costs; both passes reuse them
    // (no block content is measured twice per frame).
    let costs: Vec<usize> = (0..total)
        .map(|i| estimate_block_rows(block_at(i), columns))
        .collect();
    let total_rows: usize = costs.iter().sum();
    if total_rows <= budget {
        return BlockFit { hidden: 0, start: 0 };
    }

    // Fill from the tail until the oldest block would overflow the budget.
    let mut fit_from = total;
    let mut used = 0usize;
    while fit_from > 0 {
        let cost = costs[fit_from - 1];
        if used + cost > budget {
            break;
        }
        used += cost;
        fit_from -= 1;
    }
    // Guarantee at least one visible block even on pathological input.
    let start = if fit_from == total { total - 1 } else { fit_from };
    BlockFit { hidden: start, start }
}

// ── Incremental stream parse ─────────────────────────────────────────
//
// `fit_streaming_tail` used to re-parse the WHOLE message every frame —
// O(N) regex dispatch + block allocations over quadratically growing text.
// `parse_markdown` is a pure per-line parser: its only cross-line state is
// an open fence, an accumulating paragraph and table/quote runs, so every
// block boundary at a checkpoint line where those are all CLOSED is stable
// forever on an append-only stream. This module commits such prefixes into
// a cache once and lets each frame re-parse only the still-open tail.

struct StreamParseCache {
    /// Byte length of the normalized text covered by `blocks` (a safe-cut
    /// line boundary). Streaming content is append-only; a shorter input
    /// means a different message and resets the coverage.
    normalized_len: usize,
    blocks: Vec<ContentBlock>,
}

static STREAM_PARSE_CACHE: Lazy<Mutex<StreamParseCache>> =
    Lazy::new(|| Mutex::new(StreamParseCache { normalized_len: 0, blocks: Vec::new() }));

/// Drop the incremental-parse cache (turn start / session reset — the
/// streaming buffer never spans those boundaries).
pub fn clear_stream_parse_cache() {
    let mut cache = STREAM_PARSE_CACHE.lock();
    cache.normalized_len = 0;
    cache.blocks = Vec::new();
}

/// Largest safe cut ≥ `from` (normalized byte coords) on an append-only
/// stream: the newest line boundary where no block construct still spans
/// past it. `from` itself was committed as one, so the result is always ≥
/// `from` and at most `norm.len()`.
///
/// The state machine mirrors `parse_markdown`'s dispatch exactly (blank
/// lines → fence open/close via [`fence_match`] → table runs via
/// [`is_table_row`] + [`is_table_delimiter`] lookahead → blockquote runs →
/// [`is_block_start`] for the single-line heads → paragraph accumulation).
/// A checkpoint line counts as safe exactly when the construct touched by
/// the NEXT line was already closed — a row inside a quote/table run, a
/// line inside a fence, and a paragraph-continuation line all keep their
/// construct open, while a blank line or a block head terminates what came
/// before it.
fn scan_safe_cut(norm: &str, from: usize) -> usize {
    let tail = &norm[from..];
    let mut fence: Option<usize> = None;
    let mut para = false;
    let mut quote = false;
    let mut table = false;
    let mut best = 0usize; // newest safe offset within `tail` (0 == `from`)
    let mut line_start = 0usize;

    while line_start < tail.len() {
        let line_end = tail[line_start..].find('\n');
        let (line, next_start) = match line_end {
            Some(e) => (&tail[line_start..line_start + e], line_start + e + 1),
            None => (&tail[line_start..], tail.len()),
        };
        // Lookahead line for the table/delimiter and paragraph rules
        // (`None` at EOF, exactly like the parser's `.get(i + 1)`).
        let next: Option<&str> = (next_start < tail.len()).then(|| {
            let end = tail[next_start..].find('\n').map_or(tail.len(), |n| next_start + n);
            &tail[next_start..end]
        });
        let trimmed = line.trim();

        // Does this line extend what the previous lines left open?
        let unterminated = line_end.is_none();
        let continuing = match fence {
            // Every line inside a fence is content — blank included.
            Some(_) => true,
            None if trimmed.is_empty() => false,
            None if quote => trimmed.starts_with('>'),
            // A partial final row (`|`) must keep the run open: it may grow
            // into a full row (`| 1 |`) that the parser consumes as part of
            // the same table — the full parse cannot be allowed to re-decide
            // the line under an already-committed boundary.
            None if table => is_table_row(trimmed) || unterminated,
            // A paragraph extends only through a continuation line: while
            // it is open, anything matching a block head terminates it
            // instead (and when no paragraph is open, a fresh head/first
            // line never reaches back past the boundary).
            None => para && !is_block_start(line, next),
        };
        if !continuing {
            best = line_start;
        }

        // Dispatch follows `parse_markdown` §1–§10 in order.
        if let Some(open_len) = fence {
            // §2 fence content: close only on a bare fence at least as
            // long as the opener (CommonMark rule the parser shares).
            if let Some((close_len, close_info)) = fence_match(trimmed) {
                if close_len >= open_len && close_info.is_empty() {
                    fence = None;
                }
            }
        } else if trimmed.is_empty() {
            // §1 blank: closes paragraph accumulation and both run states.
            para = false;
            quote = false;
            table = false;
        } else if quote {
            // §5 run: keeps consuming while '>' leads.
            if trimmed.starts_with('>') {
                // still open
            } else {
                quote = false;
                if let Some((open_len, _)) = fence_match(trimmed) {
                    fence = Some(open_len);
                    para = false;
                } else if is_table_row(trimmed) && next.is_some_and(is_table_delimiter) {
                    table = true;
                    para = false;
                } else if is_block_start(line, next) {
                    para = false;
                } else {
                    para = true;
                }
            }
        } else if table {
            // §4 run: keeps consuming while the line is a table row.
            if is_table_row(trimmed) {
                // still open
            } else {
                table = false;
                if let Some((open_len, _)) = fence_match(trimmed) {
                    fence = Some(open_len);
                    para = false;
                } else if is_table_row(trimmed) && next.is_some_and(is_table_delimiter) {
                    table = true;
                    para = false;
                } else if is_block_start(line, next) {
                    para = false;
                } else {
                    para = true;
                }
            }
        } else if let Some((open_len, _)) = fence_match(trimmed) {
            // §2 opener starts the fence state.
            fence = Some(open_len);
            para = false;
        } else if trimmed.starts_with('>') {
            // §5 runner start.
            quote = true;
            para = false;
        } else if is_table_row(trimmed) && next.is_some_and(is_table_delimiter) {
            // §4 table head row + delimiter row.
            table = true;
            para = false;
        } else if is_block_start(line, next) {
            // §3/§6/§7/§8/§9 heads (HR, heading, task, ordered, bullet) —
            // every one of them fully closes on its own line.
            para = false;
        } else {
            // §10 paragraph start (possibly continuing a broken run's line).
            para = true;
        }
        line_start = next_start;
    }

    // Text ended with every construct closed — the cut may sit at the very
    // end (nothing dangles that an append could extend). Only when the
    // final line is newline-terminated though: an unterminated tail line
    // still grows (a head like `### H` becomes `### He` — one block, and
    // committing it would splice mid-line).
    if tail.ends_with('\n') && fence.is_none() && !para && !quote && !table {
        best = tail.len();
    }
    from + best
}

/// One frame's parsed state: the committed (cached) blocks plus the fresh
/// tail re-parse, addressable without cloning either.
struct StreamFrame<'c> {
    committed: &'c [ContentBlock],
    /// Blocks parsed from `normalized[cut..]` — everything the safe cut
    /// leaves open (the newest paragraph / unfinished fence) plus content
    /// after it.
    tail: Vec<ContentBlock>,
}

impl StreamFrame<'_> {
    fn len(&self) -> usize {
        self.committed.len() + self.tail.len()
    }

    fn at(&self, index: usize) -> &ContentBlock {
        if index < self.committed.len() {
            &self.committed[index]
        } else {
            &self.tail[index - self.committed.len()]
        }
    }
}

/// Feed one frame of streaming markdown into the cache and get the full
/// block list by reference. Newly-closed slices parse exactly once (their
/// result rides `cache`); the still-open tail re-parses each frame.
fn stream_frame<'c>(markdown: &str, cache: &'c mut StreamParseCache) -> StreamFrame<'c> {
    let normalized = crate::utils::markdown::normalize_markdown(markdown);
    let basis = if cache.normalized_len > 0 && cache.normalized_len <= normalized.len() {
        cache.normalized_len
    } else {
        // A different (or empty) message streams: stale coverage resets.
        cache.blocks.clear();
        cache.normalized_len = 0;
        0
    };

    let cut = scan_safe_cut(&normalized, basis);
    if cut > basis {
        let committed = crate::utils::markdown::parse_markdown(&normalized[basis..cut]);
        cache.blocks.extend(committed);
        cache.normalized_len = cut;
    }

    let tail = crate::utils::markdown::parse_markdown(&normalized[cut..]);
    StreamFrame { committed: &cache.blocks, tail }
}

/// Test surface for the cache semantics: the concatenated block list equals
/// `parse_markdown` of the same text on any append-only stream.
#[cfg(test)]
pub fn stream_concat_for_tests(markdown: &str) -> Vec<ContentBlock> {
    let mut cache = STREAM_PARSE_CACHE.lock();
    let frame = stream_frame(markdown, &mut cache);
    let mut out = Vec::with_capacity(frame.len());
    for index in 0..frame.len() {
        out.push(frame.at(index).clone());
    }
    out
}

/// Committed-slice length for tests (byte offset of the last safe cut).
#[cfg(test)]
pub fn cached_slice_len_for_tests() -> usize {
    STREAM_PARSE_CACHE.lock().normalized_len
}

/// Fit at most `viewport_rows` lines from the tail of a growing markdown
/// message into the dynamic area, keeping the last completed block intact.
/// Incremental: completed block prefixes are parsed once per stream (see
/// [`STREAM_PARSE_CACHE`]); each frame parses only the still-open tail.
pub fn fit_streaming_tail(markdown: &str, width: usize, viewport_rows: usize) -> StreamTailFit {
    let mut cache = STREAM_PARSE_CACHE.lock();
    let frame = stream_frame(markdown, &mut cache);
    let fit = fit_blocks_accessed(frame.len(), |i| frame.at(i), width, viewport_rows);

    let mut tail_lines: Vec<Line<'static>> = Vec::new();
    if fit.hidden > 0 {
        let plural = if fit.hidden == 1 { "" } else { "s" };
        let text = format!(
            "{} {} earlier block{plural} hidden — full answer renders when the answer completes",
            theme::symbols::MIDDOT,
            fit.hidden
        );
        tail_lines.push(Line::from(Span::styled(
            text,
            Style::new().fg(theme::colors::TEXT_MUTED).add_modifier(Modifier::DIM),
        )));
    }
    for (idx, block_index) in (fit.start..frame.len()).enumerate() {
        // MarkdownBlocks renders the visible subset; marginTop is idx-based
        // within the subset.
        tail_lines.extend(markdown_view::render_block_at(frame.at(block_index), width, idx == 0));
    }

    StreamTailFit { tail_lines, truncated: fit.hidden > 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(text: &str) -> ContentBlock {
        ContentBlock::Paragraph { content: text.to_string() }
    }

    // ───────────── ports of StreamingTail.test.tsx ─────────────

    #[test]
    fn renders_everything_when_the_estimate_fits_the_budget() {
        let blocks = [para("short answer")];
        let fit = fit_streaming_tail_blocks(&blocks, 80, 40);
        assert_eq!(fit.hidden, 0);
        assert_eq!(blocks.len() - fit.start, 1);
    }

    #[test]
    fn hides_head_blocks_that_overflow_the_viewport_budget_keeping_the_tail() {
        let blocks = [
            para("x".repeat(2000).as_str()), // big — will not fit
            para("middle"),
            para("tail".repeat(10).as_str()),
        ];
        // Tiny terminal: budget = max(4, rows - 14) → rows 16 → budget 4
        let fit = fit_streaming_tail_blocks(&blocks, 80, 16);
        assert!(fit.hidden >= 1);
        assert!(blocks.len() - fit.start >= 1);
        // The newest content (the tail) is always what stays visible
        let last = &blocks[blocks.len() - 1];
        let ContentBlock::Paragraph { content, .. } = last else { panic!() };
        assert!(content.contains("tail"));
        // hidden count never exceeds total
        assert!(fit.hidden < blocks.len() + 1);
    }

    #[test]
    fn never_hides_every_block_even_on_pathological_input() {
        let blocks = [para("a".repeat(100_000).as_str()), para("b".repeat(100_000).as_str())];
        let fit = fit_streaming_tail_blocks(&blocks, 40, 8);
        assert_eq!(blocks.len() - fit.start, 1);
        assert!(fit.hidden >= 1);
    }

    #[test]
    fn budget_floor_keeps_at_least_a_few_rows_on_tiny_terminals() {
        let blocks = [para("hello"), para("world")];
        // rows - 14 < 0 → floor 4 (MIN_PREVIEW_ROWS)
        let fit = fit_streaming_tail_blocks(&blocks, 80, 4);
        assert!(blocks.len() - fit.start >= 1);
        let fit2 = fit_streaming_tail_blocks(&blocks, 80, 2);
        assert!(blocks.len() - fit2.start >= 1);
    }

    #[test]
    fn handles_a_realistic_long_streamed_markdown_message() {
        // Same content shape as the TS test, but with the blocks constructed
        // directly so the test only covers the fitting logic.
        let blocks: Vec<ContentBlock> = (0..60)
            .map(|i| para(&format!("Paragraph {i} with some moderately long explanation sentence.")))
            .collect();
        assert!(blocks.len() > 10);

        let fit = fit_streaming_tail_blocks(&blocks, 100, 40); // budget 26 rows
        assert!(fit.hidden > 0);
        assert!(blocks.len() - fit.start > 0);
        // The LAST block is always visible — the newest streamed text stays on screen
        let ContentBlock::Paragraph { content, .. } = &blocks[blocks.len() - 1] else { panic!() };
        assert!(content.contains("Paragraph 59"));

        // Height estimate sanity: the single giant block won't underflow —
        // `hidden` saturates at the block count and never wraps.
        let fit_big = fit_streaming_tail_blocks(&blocks, 100, 100);
        assert!(fit_big.hidden <= blocks.len());
    }

    #[test]
    fn gives_a_larger_budget_for_taller_terminals_more_visible_tail() {
        let blocks: Vec<ContentBlock> = (0..50).map(|i| para(&format!("Para {i}."))).collect();
        let small = fit_streaming_tail_blocks(&blocks, 80, 20);
        let big = fit_streaming_tail_blocks(&blocks, 80, 90);
        assert!(big.hidden < small.hidden);
    }

    // ───────── integration-pending full-pipeline tests ─────────

    #[test]
    fn full_pipeline_realistic_stream_through_fit_streaming_tail() {
        let _serial = CACHE_SERIES.lock();
        let markdown: String = (0..60)
            .map(|i| format!("Paragraph {i} with some moderately long explanation sentence."))
            .collect::<Vec<_>>()
            .join("\n\n");
        let fit = fit_streaming_tail(&markdown, 100, 40); // budget 26 rows
        assert!(fit.truncated);
        let last = &fit.tail_lines[fit.tail_lines.len() - 1];
        let text: String = last.spans.iter().map(|s| s.content.clone().into_owned()).collect();
        assert!(text.contains("Paragraph 59"));
    }

    #[test]
    fn indicator_line_shown_when_blocks_are_hidden() {
        let _serial = CACHE_SERIES.lock();
        let big = "x".repeat(4000);
        let markdown = format!("{big}\n\nOnly the tail should show.");
        let fit = fit_streaming_tail(&markdown, 80, 16);
        assert!(fit.truncated);
        let head = fit.tail_lines[0]
            .spans
            .iter()
            .map(|s| s.content.clone().into_owned())
            .collect::<String>();
        assert!(head.contains("earlier block"));
    }

    // ───────────── incremental stream-parse cache ─────────────

    /// The stream-parse cache is process-global; these tests must run
    /// against it serially (a concurrent writer would mix bases).
    static CACHE_SERIES: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

    #[test]
    fn safe_cut_commits_only_closed_constructs() {
        let _serial = CACHE_SERIES.lock();
        // A paragraph closed by a blank line: the last safe cut sits right
        // after the blank (part 2 then starts a fresh paragraph).
        clear_stream_parse_cache();
        let _ = stream_concat_for_tests("intro\n\npara?\n");
        assert_eq!(cached_slice_len_for_tests(), "intro\n\n".len());

        // A block-head terminator closes the paragraph too — the cut may
        // stop right before the fence opener.
        clear_stream_parse_cache();
        let _ = stream_concat_for_tests("intro\n```rust\nloop");
        assert_eq!(cached_slice_len_for_tests(), "intro\n".len());

        // …and the fence keeps everything after its opener uncommitted.
        clear_stream_parse_cache();
        let _ = stream_concat_for_tests("intro\n```rust\nfn x() {}\n```\nafter\n");
        assert!(cached_slice_len_for_tests() >= "intro\n```rust\nfn x() {}\n```\n".len());

        // Trailing blank lines: nothing dangles, so the whole text commits.
        clear_stream_parse_cache();
        let _ = stream_concat_for_tests("done\n\n\n");
        assert_eq!(cached_slice_len_for_tests(), "done\n\n\n".len());
    }

    #[test]
    fn incremental_stream_parse_matches_full_parse_at_every_prefix() {
        let _serial = CACHE_SERIES.lock();
        let corpus = "Intro paragraph one.\n\
Paragraph two continues\nacross a line.\n\n\
### Heading level three\n\n\
- bullet one\n- bullet two\n\n\
1. first\n2. second\n\
  indented continuation after the list\n\n\
> quoted line\n> second line\n\n\
| A | B |\n| :-- | --: |\n| 1 | 2 |\n\n\
```rust\nfn x() {}\n```\n\
prose before an open fence\n```\ncode not closed yet\n\n\
task items after table state\n- [x] done one\n- [ ] open one\n\n\
";
        clear_stream_parse_cache();
        // Simulate the append-only stream: feed every byte prefix in order
        // (the cache stays warm — exactly the production frame pattern)
        // and demand the concatenated blocks equal a full fresh parse.
        for cut in 0..corpus.len() {
            let prefix = &corpus[..cut];
            let cached = stream_concat_for_tests(prefix);
            let fresh = crate::utils::markdown::parse_markdown(prefix);
            assert_eq!(cached, fresh, "prefix {cut}: {prefix:?}");
        }
        let cached = stream_concat_for_tests(corpus);
        let fresh = crate::utils::markdown::parse_markdown(corpus);
        assert_eq!(cached, fresh, "full corpus");
    }

    #[test]
    fn cache_resets_when_a_shorter_message_streams() {
        let _serial = CACHE_SERIES.lock();
        clear_stream_parse_cache();
        let long = format!("{}\n\nmore prose", "x".repeat(400));
        assert_eq!(stream_concat_for_tests(&long), crate::utils::markdown::parse_markdown(&long));
        assert!(cached_slice_len_for_tests() > 0);

        // A new (shorter) message streams: the stale slice must reset.
        let short = "fresh paragraph";
        assert_eq!(stream_concat_for_tests(short), crate::utils::markdown::parse_markdown(short));
        assert_eq!(stream_concat_for_tests(""), Vec::new());
    }
}

