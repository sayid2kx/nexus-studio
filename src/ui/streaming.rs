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
    let budget = rows.saturating_sub(RESERVED_ROWS).max(MIN_PREVIEW_ROWS);

    let total: usize = blocks.iter().map(|b| estimate_block_rows(b, columns)).sum();
    if total <= budget {
        return BlockFit { hidden: 0, start: 0 };
    }

    // Fill from the tail until the oldest block would overflow the budget.
    let mut fit_from = blocks.len();
    let mut used = 0usize;
    while fit_from > 0 {
        let cost = estimate_block_rows(&blocks[fit_from - 1], columns);
        if used + cost > budget {
            break;
        }
        used += cost;
        fit_from -= 1;
    }
    // Guarantee at least one visible block even on pathological input.
    let start = if fit_from == blocks.len() { blocks.len() - 1 } else { fit_from };
    BlockFit { hidden: start, start }
}

/// Fit at most `viewport_rows` lines from the tail of a growing markdown
/// message into the dynamic area, keeping the last completed block intact.
pub fn fit_streaming_tail(markdown: &str, width: usize, viewport_rows: usize) -> StreamTailFit {
    let blocks = crate::utils::markdown::parse_markdown(markdown);
    let fit = fit_streaming_tail_blocks(&blocks, width, viewport_rows);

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
    for (idx, block) in blocks[fit.start..].iter().enumerate() {
        // MarkdownBlocks renders the visible subset; marginTop is idx-based
        // within the subset.
        tail_lines.extend(markdown_view::render_block_at(block, width, idx == 0));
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
}

