//! Markdown → terminal lines renderer (port of `MarkdownRenderer.tsx`,
//! `CodeBlock.tsx`, `Table.tsx`, `Blockquote.tsx`).
//!
//! Pure render pipeline: every function maps `(input, width)` onto a fresh
//! `Vec<Line<'static>>` with no wall-clock or terminal state (AGENTS.md §4
//! render discipline for agents G/H1/H2). Styles/colors come exclusively from
//! the locked `ui::theme`; widths are measured via `unicode_width` grapheme
//! iteration, scanning each text at most once.
//!
//! Spacing parity with the Ink/Yoga layout:
//! - `code_block` / `table` / `blockquote` / `horizontal_rule` carry an
//!   unconditional `marginY={1}` → one blank line before AND after;
//! - `paragraph` / `heading` only get a leading blank line when they are not
//!   the first block (`marginTop={idx > 0 ? 1 : 0}`);
//! - `list_item` carries no margins at all → consecutive items are adjacent.
//!
//! Yoga does not collapse margins, so a blank line may appear twice after a
//! code/table/quote block — this is reproduced faithfully by composing
//! `render_block_at` blocks one after another.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::types::{ContentBlock, InlineSegment, TableAlign, Token, TokenType};
use crate::ui::theme;

// ─────────────────────────────────────────────────────────────────────────────
// Text measurement
// ─────────────────────────────────────────────────────────────────────────────

/// Visible column width of `s`, measured one grapheme at a time.
pub(crate) fn str_width(s: &str) -> usize {
    s.graphemes(true).map(|g| g.width()).sum()
}

fn st(c: Color) -> Style {
    Style::new().fg(c)
}

fn blank_line() -> Line<'static> {
    Line::default()
}

// ─────────────────────────────────────────────────────────────────────────────
// Styled-run tokenizer & word wrapper
// ─────────────────────────────────────────────────────────────────────────────

/// One styled substring of a rendered line (a parsed `InlineSegment` may
/// expand into several runs, e.g. link text + dimmed url).
#[derive(Debug, Clone)]
pub struct Run {
    pub text: String,
    pub style: Style,
}

/// Wrapping atom: Word breaks lines, Space flows with words, Break is an
/// embedded hard newline (markdown `  \n` hard breaks survive normalization).
enum Piece {
    Word { text: String, style: Style },
    Space { text: String, style: Style },
    Break,
}

fn pieces(runs: &[Run]) -> Vec<Piece> {
    let mut out = Vec::new();
    for run in runs {
        push_marked_pieces(&run.text, run.style, &mut out);
    }
    out
}

/// Split run text on embedded newlines, then into whitespace / word runs.
fn push_marked_pieces(text: &str, style: Style, out: &mut Vec<Piece>) {
    let mut first = true;
    for part in text.split('\n') {
        if !first {
            out.push(Piece::Break);
        }
        first = false;
        push_ws_pieces(part, style, out);
    }
}

fn push_ws_pieces(part: &str, style: Style, out: &mut Vec<Piece>) {
    if part.is_empty() {
        return;
    }
    let mut start = 0usize;
    let mut is_ws = part.chars().next().is_some_and(char::is_whitespace);
    let mut pos = 0usize;
    for c in part.chars() {
        let ws = c.is_whitespace();
        if ws != is_ws {
            let text = part[start..pos].to_string();
            out.push(if is_ws { Piece::Space { text, style } } else { Piece::Word { text, style } });
            start = pos;
            is_ws = ws;
        }
        pos += c.len_utf8();
    }
    let text = part[start..].to_string();
    out.push(if is_ws { Piece::Space { text, style } } else { Piece::Word { text, style } });
}

/// Wrap styled runs into rows of spans at the given width. Word wrap on
/// unicode grapheme widths; a word wider than the row is hard-broken.
/// Leading spaces of wrapped rows and trailing spaces are dropped (Ink
/// `wrap="wrap"` behavior), embedded hard breaks become separate rows.
pub fn wrap_runs(runs: &[Run], width: usize) -> Vec<Line<'static>> {
    wrap_pieces(pieces(runs), width)
        .into_iter()
        .map(Line::from)
        .collect()
}

fn wrap_pieces(pieces: Vec<Piece>, width: usize) -> Vec<Vec<Span<'static>>> {
    let width = width.max(1);
    let mut rows: Vec<Vec<Span<'static>>> = Vec::new();
    let mut cur: Vec<Span<'static>> = Vec::new();
    let mut cur_w = 0usize;
    let mut pending: Vec<Span<'static>> = Vec::new();
    let mut pending_w = 0usize;

    for piece in pieces {
        match piece {
            Piece::Break => {
                // keeps interior blank rows; trailing empties trimmed below
                rows.push(std::mem::take(&mut cur));
                cur_w = 0;
                pending.clear();
                pending_w = 0;
            }
            Piece::Space { text, style } => {
                pending_w += str_width(&text);
                pending.push(Span::styled(text, style));
            }
            Piece::Word { text, style } => {
                let ww = str_width(&text);
                if !cur.is_empty() {
                    let need = pending_w + ww;
                    if cur_w + need > width {
                        rows.push(std::mem::take(&mut cur));
                        cur_w = 0;
                        pending.clear(); // drop the space at the wrap point
                        pending_w = 0;
                    } else {
                        cur_w += pending_w;
                        cur.append(&mut pending);
                        pending_w = 0;
                    }
                } else {
                    pending.clear();
                    pending_w = 0;
                }
                if ww > width {
                    push_broken_word(&text, style, width, &mut cur, &mut cur_w, &mut rows);
                } else if !text.is_empty() {
                    cur.push(Span::styled(text, style));
                    cur_w += ww;
                }
            }
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    while rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    }
    rows
}

/// Hard-break a single word that exceeds the row width, grapheme by grapheme.
fn push_broken_word(
    text: &str,
    style: Style,
    width: usize,
    cur: &mut Vec<Span<'static>>,
    cur_w: &mut usize,
    rows: &mut Vec<Vec<Span<'static>>>,
) {
    let mut acc = String::with_capacity(width * 4);
    let mut acc_w = 0usize;
    for g in text.graphemes(true) {
        let gw = str_width(g);
        if !acc.is_empty() && acc_w + gw > width {
            cur.push(Span::styled(std::mem::take(&mut acc), style));
            rows.push(std::mem::take(cur));
            *cur_w = 0;
            acc_w = 0;
        }
        acc.push_str(g);
        acc_w += gw;
    }
    if !acc.is_empty() {
        cur.push(Span::styled(acc, style));
        *cur_w += acc_w;
    }
}

/// Wrap styled runs with a fixed prefix on the first line and an indent of
/// the same width on continuation rows (hanging indent — parity with Ink
/// `flexShrink=0` prefix box + `flexShrink=1` content box).
pub fn wrap_with_prefix(
    prefix: Vec<Span<'static>>,
    runs: &[Run],
    width: usize,
) -> Vec<Line<'static>> {
    let pw: usize = prefix.iter().map(|s| str_width(&s.content)).sum();
    let cw = width.saturating_sub(pw).max(1);
    let rows = wrap_pieces(pieces(runs), cw);
    let mut out: Vec<Line<'static>> = Vec::with_capacity(rows.len());
    for (i, row) in rows.into_iter().enumerate() {
        let mut spans = if i == 0 {
            prefix.clone()
        } else if pw > 0 {
            vec![Span::raw(" ".repeat(pw))]
        } else {
            Vec::new()
        };
        spans.extend(row);
        out.push(Line::from(spans));
    }
    if out.is_empty() {
        out.push(Line::from(prefix));
    }
    out
}

/// Atomic wrapper for code tokens: whitespace inside tokens is preserved
/// verbatim; only tokens exceeding the width get broken. Keeps blank rows.
fn wrap_spans_atomic(spans: Vec<Span<'static>>, width: usize) -> Vec<Vec<Span<'static>>> {
    let width = width.max(1);
    let mut rows: Vec<Vec<Span<'static>>> = Vec::new();
    let mut cur: Vec<Span<'static>> = Vec::new();
    let mut cur_w = 0usize;
    for span in spans {
        let w = str_width(&span.content);
        if w == 0 {
            cur.push(span);
            continue;
        }
        if w > width {
            if !cur.is_empty() {
                rows.push(std::mem::take(&mut cur));
            }
            let style = span.style;
            let mut acc = String::with_capacity(width * 4);
            let mut acc_w = 0usize;
            for g in span.content.graphemes(true) {
                let gw = str_width(g);
                if acc_w + gw > width && !acc.is_empty() {
                    rows.push(vec![Span::styled(std::mem::take(&mut acc), style)]);
                    acc_w = 0;
                }
                acc.push_str(g);
                acc_w += gw;
            }
            cur.push(Span::styled(acc, style));
            cur_w = acc_w;
        } else {
            if !cur.is_empty() && cur_w + w > width {
                rows.push(std::mem::take(&mut cur));
                cur_w = 0;
            }
            cur.push(span);
            cur_w += w;
        }
    }
    rows.push(cur);
    rows
}

// ─────────────────────────────────────────────────────────────────────────────
// Inline styling (MarkdownRenderer InlineMarkdown / Table InlineCell /
// Blockquote InlineQuote — flavor differences per TS files)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineFlavor {
    /// Paragraphs, headings, list items (`InlineMarkdown`).
    Body,
    /// Table cells (`InlineCell`): italic uses textDim, code has no bg,
    /// links never show the url.
    Cell,
    /// Blockquote quotes (`InlineQuote`): plain text uses textDim, italic
    /// uses text; code bg and link url behave like `Body`.
    Quote,
}

fn flavor_text_color(flavor: InlineFlavor) -> Color {
    match flavor {
        InlineFlavor::Body | InlineFlavor::Cell => theme::colors::TEXT,
        InlineFlavor::Quote => theme::colors::TEXT_DIM,
    }
}

fn flavor_italic_color(flavor: InlineFlavor) -> Color {
    match flavor {
        InlineFlavor::Cell => theme::colors::TEXT_DIM,
        _ => theme::colors::TEXT,
    }
}

/// Tokenize `text` (via the shared inline parser) into styled runs.
fn inline_runs(text: &str, flavor: InlineFlavor) -> Vec<Run> {
    let segments = crate::utils::markdown::parse_inline(text);
    let mut runs = Vec::with_capacity(segments.len() * 2);
    for seg in &segments {
        push_segment_runs(seg, flavor, &mut runs);
    }
    runs
}

fn push_segment_runs(seg: &InlineSegment, flavor: InlineFlavor, out: &mut Vec<Run>) {
    match seg {
        InlineSegment::Text { content } => {
            out.push(Run { text: content.clone(), style: st(flavor_text_color(flavor)) });
        }
        InlineSegment::Bold { content } => {
            out.push(Run {
                text: content.clone(),
                style: st(theme::colors::TEXT).add_modifier(Modifier::BOLD),
            });
        }
        InlineSegment::Italic { content } => {
            out.push(Run {
                text: content.clone(),
                style: st(flavor_italic_color(flavor)).add_modifier(Modifier::ITALIC),
            });
        }
        InlineSegment::BoldItalic { content } => {
            out.push(Run {
                text: content.clone(),
                style: st(theme::colors::TEXT)
                    .add_modifier(Modifier::BOLD | Modifier::ITALIC),
            });
        }
        InlineSegment::Code { content } => {
            // `{' '}{seg.content}{' '}` — padded spaces carry the chip bg.
            out.push(Run {
                text: format!(" {content} "),
                style: Style::new()
                    .fg(theme::colors::ACCENT)
                    .bg(theme::colors::BORDER_DIM),
            });
        }
        InlineSegment::Strikethrough { content } => {
            out.push(Run {
                text: content.clone(),
                style: st(theme::colors::TEXT_MUTED).add_modifier(Modifier::CROSSED_OUT),
            });
        }
        InlineSegment::Link { content, url } => {
            out.push(Run {
                text: content.clone(),
                style: st(theme::colors::PRIMARY).add_modifier(Modifier::UNDERLINED),
            });
            if flavor != InlineFlavor::Cell && !url.is_empty() && url != content {
                out.push(Run { text: " ".into(), style: st(theme::colors::TEXT_MUTED) });
                out.push(Run {
                    text: format!("({url})"),
                    style: st(theme::colors::TEXT_MUTED).add_modifier(Modifier::DIM),
                });
            }
        }
    }
}

/// Spans of the runs of a single unwrapped row (cells are truncated, never
/// wrapped).
fn runs_to_spans(runs: &[Run], out: &mut Vec<Span<'static>>) {
    for run in runs {
        out.push(Span::styled(run.text.clone(), run.style));
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Block renderers
// ─────────────────────────────────────────────────────────────────────────────

/// Heading prefix glyphs/colors per level — exact port of MarkdownRenderer.tsx
/// (`heading` case): 1 → ◆ primaryBright, 2 → ▲ secondaryBright,
/// 3 → ▸ accent, ≥4 → • text. All bold.
fn heading_prefix(level: u8) -> (Span<'static>, Color) {
    let (icon, color): (&str, Color) = match level {
        2 => ("▲", theme::colors::SECONDARY_BRIGHT),
        3 => (theme::symbols::ARROW, theme::colors::ACCENT),
        4..=6 => (theme::symbols::BULLET_SM, theme::colors::TEXT),
        _ => (theme::symbols::DIAMOND, theme::colors::PRIMARY_BRIGHT),
    };
    (
        Span::styled(format!("{icon} "), st(color).add_modifier(Modifier::BOLD)),
        color,
    )
}

fn render_heading(level: u8, content: &str, width: usize) -> Vec<Line<'static>> {
    let (prefix, _) = heading_prefix(level);
    let runs = inline_runs(content, InlineFlavor::Body);
    wrap_with_prefix(vec![prefix], &runs, width)
}

fn render_paragraph(content: &str, width: usize) -> Vec<Line<'static>> {
    let runs = inline_runs(content, InlineFlavor::Body);
    wrap_runs(&runs, width)
}

/// List prefix per TS (`list_item` case): checked status first, then ordered
/// numbering, then bullets. Widths are grapheme-accurate (✔/☐ are narrow).
fn render_list_item(
    content: &str,
    ordered: bool,
    number: u32,
    checked: Option<bool>,
    indent: u8,
    width: usize,
) -> Vec<Line<'static>> {
    let left_pad = indent as usize * 2 + 1; // paddingLeft={indent + 1}
    let prefix = match checked {
        Some(true) => Span::styled("✔ ", st(theme::colors::SUCCESS).add_modifier(Modifier::BOLD)),
        Some(false) => Span::styled("☐ ", st(theme::colors::TEXT_MUTED)),
        None if ordered => Span::styled(
            format!("{number}. "),
            st(theme::colors::PRIMARY).add_modifier(Modifier::BOLD),
        ),
        None => Span::styled(format!("{} ", theme::symbols::BULLET_SM), st(theme::colors::PRIMARY)),
    };
    let runs = inline_runs(content, InlineFlavor::Body);
    wrap_with_prefix(vec![Span::raw(" ".repeat(left_pad)), prefix], &runs, width)
}

fn rule_span(width: usize) -> Span<'static> {
    Span::styled(
        theme::symbols::DASH.repeat(width.max(10)),
        st(theme::colors::BORDER_DIM),
    )
}

/// Horizontal rule inside its `marginY={1}` box: ts uses
/// `<Divider width={max(10, terminalWidth - 4)} />`.
fn render_horizontal_rule(width: usize) -> Vec<Line<'static>> {
    vec![Line::from(rule_span(width.saturating_sub(4).max(10)))]
}

// ─────────────────────────────────────────────────────────────────────────────
// Code blocks (port of CodeBlock.tsx)
// ─────────────────────────────────────────────────────────────────────────────

/// One line of the code box: `│ <mid> │` with the content padded to
/// `content_w` (bg painted so the CODE_BG band is continuous).
fn code_inner_row(mid: Vec<Span<'static>>, content_w: usize, bg: Color, border: Style) -> Line<'static> {
    let mut mid = mid;
    let w: usize = mid.iter().map(|s| str_width(&s.content)).sum();
    if w < content_w {
        mid.push(Span::styled(" ".repeat(content_w - w), Style::new().bg(bg)));
    }
    let mut spans = Vec::with_capacity(mid.len() + 4);
    spans.push(Span::styled("│", border));
    spans.push(Span::styled(" ", border)); // paddingX = 1
    spans.extend(mid);
    spans.push(Span::styled(" ", border)); // paddingX = 1
    spans.push(Span::styled("│", border));
    Line::from(spans)
}

/// Syntax token → styled span (utils/syntax-highlight.ts `tokenStyles`):
/// color from the locked `theme::token_colors`, bold/italic flags 1:1.
fn token_span(tok: &Token) -> Span<'static> {
    let modifier = match tok.token_type {
        TokenType::Comment | TokenType::Decorator => Modifier::ITALIC,
        TokenType::Keyword | TokenType::Function | TokenType::Command => Modifier::BOLD,
        _ => Modifier::empty(),
    };
    Span::styled(
        tok.text.clone(),
        Style::new()
            .fg(theme::token_colors::of(tok.token_type))
            .bg(theme::colors::CODE_BG)
            .add_modifier(modifier),
    )
}

/// Fenced code block with round `Box` border, language badge, line numbers
/// (gutter only when more than one line) & syntax highlighting — port of
/// CodeBlock.tsx. Code is wrapped at the inner width (TS leaves this to Ink's
/// undefined flex behavior).
///
/// Spec deviation from the TS file (per the orchestrator's port instructions):
/// the border uses `theme::colors::BORDER_DIM` and the interior band is
/// painted with `theme::colors::CODE_BG`, while TS CodeBlock.tsx uses
/// `colors.border` and no background.
/// Long code blocks collapse: only the first [`CODE_BLOCK_MAX_LINES`] lines
/// render (the owner preference — a 1000-line dump in the transcript is
/// unreadable); the rest is summarized by a dim footer row. The full code
/// still lives in the session store and, for real edits, in the file itself.
pub const CODE_BLOCK_MAX_LINES: usize = 20;

pub fn render_code_block(code: &str, language: Option<&str>, width: usize) -> Vec<Line<'static>> {
    let full = width.max(2);
    let inner = full - 2; // border characters both sides
    let content_w = inner.saturating_sub(2).max(1); // paddingX = 1 both sides
    let border = st(theme::colors::BORDER_DIM);
    let bg = theme::colors::CODE_BG;

    let line_count = code.split('\n').count();
    // Collapse BEFORE highlighting — highlighting 1000 lines to show 20 is
    // the expensive part; the hidden tail never reaches the tokenizer.
    let shown_count = line_count.min(CODE_BLOCK_MAX_LINES);
    let shown_code = if shown_count == line_count {
        code.to_string()
    } else {
        code.split('\n').take(shown_count).collect::<Vec<_>>().join("\n")
    };
    let hidden = line_count - shown_count;
    let highlighted = crate::utils::syntax::highlight_all(&shown_code, language);

    let has_gutter = line_count > 1;
    let gutter_w = if has_gutter { line_count.to_string().len() + 1 } else { 0 };
    let gutter_total = if has_gutter { gutter_w + 3 } else { 0 }; // "N │ "
    let code_w = content_w.saturating_sub(gutter_total).max(1);
    let gutter_style = Style::new()
        .fg(theme::colors::CODE_LINE_NUM)
        .bg(bg)
        .add_modifier(Modifier::DIM);
    let badge_style = Style::new().fg(theme::colors::ACCENT).bg(bg).add_modifier(Modifier::BOLD);

    let mut out: Vec<Line<'static>> = Vec::with_capacity(shown_count + 4);

    let mut edge = String::with_capacity(full);
    edge.push_str(theme::symbols::BOX_TL);
    edge.push_str(&theme::symbols::BOX_H.repeat(inner));
    edge.push_str(theme::symbols::BOX_TR);
    out.push(Line::from(Span::styled(edge, border)));

    // Language badge row (inside the box top, bg band included).
    let badge_text = format!("{} {}", theme::symbols::TRIANGLE, language.unwrap_or("text"));
    out.push(code_inner_row(vec![Span::styled(badge_text, badge_style)], content_w, bg, border));

    for i in 0..shown_count {
        let tokens: &[Token] = highlighted.get(i).map(Vec::as_slice).unwrap_or(&[]);
        let is_empty = tokens.iter().all(|t| t.text.trim().is_empty());
        let gutter_span = has_gutter.then(|| {
            Span::styled(format!("{:>gw$} │ ", i + 1, gw = gutter_w), gutter_style)
        });

        let rows: Vec<Vec<Span<'static>>> = if is_empty && !has_gutter {
            vec![vec![Span::styled(" ".to_string(), Style::new().bg(bg))]]
        } else if is_empty {
            vec![Vec::new()]
        } else {
            let spans: Vec<Span<'static>> = tokens.iter().map(token_span).collect();
            let mut rows = wrap_spans_atomic(spans, code_w);
            if rows.is_empty() {
                rows.push(Vec::new());
            }
            rows
        };

        for (ri, row) in rows.into_iter().enumerate() {
            let mut mid: Vec<Span<'static>> = Vec::new();
            if ri == 0 {
                if let Some(g) = gutter_span.clone() {
                    mid.push(g);
                }
            } else if has_gutter {
                mid.push(Span::styled(" ".repeat(gutter_total), Style::new().bg(bg)));
            }
            mid.extend(row);
            out.push(code_inner_row(mid, content_w, bg, border));
        }
    }

    // Collapse footer (dim, gutter-aligned): `… +805 more lines`.
    if hidden > 0 {
        let pad = " ".repeat(gutter_total);
        out.push(code_inner_row(
            vec![Span::styled(
                format!("{pad}… +{hidden} more lines"),
                Style::new()
                    .fg(theme::colors::TEXT_MUTED)
                    .bg(bg)
                    .add_modifier(Modifier::DIM),
            )],
            content_w,
            bg,
            border,
        ));
    }

    let mut edge = String::with_capacity(full);
    edge.push_str(theme::symbols::BOX_BL);
    edge.push_str(&theme::symbols::BOX_H.repeat(inner));
    edge.push_str(theme::symbols::BOX_BR);
    out.push(Line::from(Span::styled(edge, border)));

    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Tables (port of Table.tsx)
// ─────────────────────────────────────────────────────────────────────────────

/// Visible length in code units ~ `stripMarkdown(text).length` in TS;
/// char count is the closest lossless Rust equivalent.
fn visible_len(text: &str) -> usize {
    crate::utils::markdown::strip_markdown(text).chars().count()
}

/// `truncateCell` — returns (cell text to render, its visible length).
/// Fits return the original (markup intact); overflow strips markdown then
/// cuts, appending `…` when `max > 3`.
fn prepare_cell(text: &str, max_len: usize) -> (String, usize) {
    let visible = visible_len(text);
    if visible <= max_len {
        return (text.to_string(), visible);
    }
    let stripped = crate::utils::markdown::strip_markdown(text);
    let cut: String = stripped.chars().take(if max_len <= 3 { max_len } else { max_len - 1 }).collect();
    let v = cut.chars().count();
    if max_len <= 3 {
        (cut, v)
    } else {
        (format!("{cut}…"), v + 1)
    }
}

fn table_row(
    cells: &[String],
    is_header: bool,
    widths: &[usize],
    alignments: &[TableAlign],
    border: Style,
) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    spans.push(Span::styled(theme::symbols::BOX_V, border));
    for (col, &w) in widths.iter().enumerate() {
        let raw = cells.get(col).map(String::as_str).unwrap_or("");
        let (cell_text, visible) = prepare_cell(raw, w);
        let pad = w.saturating_sub(visible);
        let (left, right) = match alignments.get(col).copied().unwrap_or(TableAlign::Left) {
            TableAlign::Right => (1 + pad, 1),
            TableAlign::Center => {
                let half = pad / 2;
                (1 + half, 1 + (pad - half))
            }
            TableAlign::Left => (1, 1 + pad),
        };
        spans.push(Span::raw(" ".repeat(left)));
        if is_header {
            spans.push(Span::styled(
                cell_text,
                st(theme::colors::PRIMARY).add_modifier(Modifier::BOLD),
            ));
        } else {
            let runs = inline_runs(&cell_text, InlineFlavor::Cell);
            runs_to_spans(&runs, &mut spans);
        }
        spans.push(Span::raw(" ".repeat(right)));
        spans.push(Span::styled(theme::symbols::BOX_V, border));
    }
    Line::from(spans)
}

/// Wrap one data cell into physical span rows at column width `w`, keeping
/// inline markup (Cell flavor). Every output line is at most `w` columns
/// wide; a cell that fits is a single line, so this degrades gracefully to
/// the plain path.
fn wrap_cell(text: &str, w: usize) -> Vec<Vec<Span<'static>>> {
    let rows = wrap_runs(&inline_runs(text, InlineFlavor::Cell), w);
    if rows.is_empty() {
        vec![Vec::new()]
    } else {
        rows.into_iter().map(|l| l.spans).collect()
    }
}

fn spans_w(spans: &[Span<'static>]) -> usize {
    spans.iter().map(|s| str_width(s.content.as_ref())).sum()
}

/// One logical data row whose cells wrap onto multiple physical lines with
/// full column structure preserved (borders, padding and alignment per
/// physical line). Shorter cells pad out to the row height, so columns stay
/// aligned instead of the data hiding behind a hard `…` cut.
fn table_row_wrapped(
    cells: &[String],
    widths: &[usize],
    alignments: &[TableAlign],
    border: Style,
) -> Vec<Line<'static>> {
    let per_col: Vec<Vec<Vec<Span<'static>>>> = widths
        .iter()
        .enumerate()
        .map(|(col, &w)| wrap_cell(cells.get(col).map(String::as_str).unwrap_or(""), w))
        .collect();
    let height = per_col.iter().map(Vec::len).max().unwrap_or(1).max(1);

    let mut out = Vec::with_capacity(height);
    for j in 0..height {
        let mut spans: Vec<Span<'static>> = Vec::new();
        spans.push(Span::styled(theme::symbols::BOX_V, border));
        for col in 0..widths.len() {
            let w = widths[col];
            let line = per_col[col].get(j).cloned().unwrap_or_default();
            let lw = spans_w(&line);
            let pad = w.saturating_sub(lw);
            let (left, right) = match alignments.get(col).copied().unwrap_or(TableAlign::Left) {
                TableAlign::Right => (1 + pad, 1),
                TableAlign::Center => {
                    let half = pad / 2;
                    (1 + half, 1 + (pad - half))
                }
                TableAlign::Left => (1, 1 + pad),
            };
            spans.push(Span::raw(" ".repeat(left)));
            spans.extend(line);
            spans.push(Span::raw(" ".repeat(right)));
            spans.push(Span::styled(theme::symbols::BOX_V, border));
        }
        out.push(Line::from(spans));
    }
    out
}

/// Markdown table with determined column widths — port of Table.tsx,
/// upgraded: proportions scale first (parity), then data cells that still
/// overflow their column *wrap* onto extra physical lines instead of being
/// chopped at `…` — wide table content stays fully readable. Headers keep
/// the one-line ellipsis truncation. When any data row wrapped, thin dim
/// separators are drawn between logical rows so wrapped row blocks don't
/// blur together; tables whose rows all fit render exactly as before.
pub fn render_table(
    headers: &[String],
    alignments: &[crate::types::TableAlign],
    rows: &[Vec<String>],
    width: usize,
) -> Vec<Line<'static>> {
    let col_count = headers
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    if col_count == 0 {
        return Vec::new();
    }

    let natural: Vec<usize> = (0..col_count)
        .map(|i| {
            let h_len = headers.get(i).map(|h| visible_len(h)).unwrap_or(0);
            let r_len = rows
                .iter()
                .map(|r| r.get(i).map(|c| visible_len(c)).unwrap_or(0))
                .max()
                .unwrap_or(0);
            h_len.max(r_len).max(3)
        })
        .collect();

    // (colCount + 1) vertical bars + (colCount * 2) spaces
    let border_overhead = 3 * col_count + 1;
    let available = width
        .saturating_sub(4)
        .saturating_sub(border_overhead)
        .max(col_count * 3);

    let total_natural: usize = natural.iter().sum();
    let mut widths = natural.clone();
    if total_natural > available {
        let min_col_width = 3;
        let mut scaled: Vec<usize> = natural
            .iter()
            .map(|&w| {
                let s = ((w as f64 / total_natural as f64) * available as f64).floor() as usize;
                s.max(min_col_width)
            })
            .collect();
        while scaled.iter().sum::<usize>() > available {
            let mut widest_index = None;
            let mut widest = min_col_width;
            for (i, &w) in scaled.iter().enumerate() {
                if w > widest {
                    widest = w;
                    widest_index = Some(i);
                }
            }
            match widest_index {
                Some(i) => scaled[i] -= 1, // every column already at minimum → break
                None => break,
            }
        }
        widths = scaled;
    }

    let border = st(theme::colors::BORDER);
    let border_line = |tl: &str, joint: &str, tr: &str| {
        let mut s = String::with_capacity(widths.iter().sum::<usize>() + widths.len() * 2 + 2);
        s.push_str(tl);
        for (i, &w) in widths.iter().enumerate() {
            if i > 0 {
                s.push_str(joint);
            }
            s.push_str(&theme::symbols::BOX_H.repeat(w + 2));
        }
        s.push_str(tr);
        Line::from(Span::styled(s, border))
    };

    let mut out = Vec::with_capacity(rows.len() + 4);
    // Locked `theme::symbols` omits the TS box.left/right glyphs (├ ┤).
    const BOX_L: &str = "├";
    const BOX_R: &str = "┤";
    out.push(border_line(theme::symbols::BOX_TL, "┬", theme::symbols::BOX_TR));
    out.push(table_row(headers, true, &widths, alignments, border));
    out.push(border_line(BOX_L, "┼", BOX_R));

    // Pre-compute each data row's wrapped height (a cell overflowing its
    // column after scaling becomes a wrapped physical row). When at least
    // one row wraps we draw thin dim separators between logical rows;
    // otherwise the table renders exactly like the TS original.
    let heights: Vec<usize> = rows
        .iter()
        .map(|row| {
            widths
                .iter()
                .enumerate()
                .map(|(col, &w)| wrap_cell(row.get(col).map(String::as_str).unwrap_or(""), w).len())
                .max()
                .unwrap_or(1)
                .max(1)
        })
        .collect();
    let any_wrapped = heights.iter().any(|&h| h > 1);
    if !any_wrapped {
        for row in rows {
            out.push(table_row(row, false, &widths, alignments, border));
        }
        out.push(border_line(theme::symbols::BOX_BL, "┴", theme::symbols::BOX_BR));
        return out;
    }

    let dim_border = st(theme::colors::BORDER_DIM);
    let sep_line = |tl: &str, joint: &str| {
        let mut s = String::with_capacity(widths.iter().sum::<usize>() + widths.len() * 2 + 2);
        s.push_str(tl);
        for (i, &w) in widths.iter().enumerate() {
            if i > 0 {
                s.push_str(joint);
            }
            s.push_str(&theme::symbols::BOX_H.repeat(w + 2));
        }
        s.push_str(BOX_R);
        Line::from(Span::styled(s, dim_border))
    };

    for (idx, row) in rows.iter().enumerate() {
        out.extend(table_row_wrapped(row, &widths, alignments, border));
        if idx + 1 < rows.len() {
            out.push(sep_line(BOX_L, "┼"));
        }
    }
    out.push(border_line(theme::symbols::BOX_BL, "┴", theme::symbols::BOX_BR));
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Blockquotes (port of Blockquote.tsx)
// ─────────────────────────────────────────────────────────────────────────────

/// GitHub alert config: (bar/label color, icon, label) — exact per TS.
fn alert_config(alert_type: &str) -> Option<(Color, &'static str, &'static str)> {
    match alert_type.to_ascii_uppercase().as_str() {
        crate::types::ALERT_NOTE => Some((theme::colors::INFO, "ℹ", "NOTE")),
        crate::types::ALERT_TIP => Some((theme::colors::SUCCESS, "✦", "TIP")),
        crate::types::ALERT_IMPORTANT => Some((theme::colors::SECONDARY, "★", "IMPORTANT")),
        crate::types::ALERT_WARNING => Some((theme::colors::WARNING, "⚡", "WARNING")),
        crate::types::ALERT_CAUTION => Some((theme::colors::ERROR, "⚠", "CAUTION")),
        _ => None,
    }
}

/// Blockquote with alert styling — port of Blockquote.tsx (`marginY={1}` +
/// `paddingLeft={1}` handled by `render_block_at`). Quote lines wrap aligned
/// past the `▎ ` bar.
pub fn render_blockquote(content: &str, alert_type: Option<&str>, width: usize) -> Vec<Line<'static>> {
    let cfg = alert_type.and_then(alert_config);
    let bar_color = cfg.map_or(theme::colors::PRIMARY, |(color, _, _)| color);
    let bar = vec![
        Span::raw(" "), // paddingLeft = 1
        Span::styled("▎ ", st(bar_color).add_modifier(Modifier::BOLD)),
    ];
    let bar_w: usize = bar.iter().map(|s| str_width(&s.content)).sum();
    let cw = width.saturating_sub(bar_w).max(1);

    let mut out = Vec::new();
    if let Some((color, icon, label)) = cfg {
        let mut spans = bar.clone();
        spans.push(Span::styled(
            format!("{icon} {label}"),
            st(color).add_modifier(Modifier::BOLD),
        ));
        out.push(Line::from(spans));
    }
    for line in content.split('\n') {
        let runs = inline_runs(line, InlineFlavor::Quote);
        for (i, row) in wrap_pieces(pieces(&runs), cw).into_iter().enumerate() {
            let mut spans = bar.clone();
            if i > 0 {
                spans.push(Span::raw(" ".repeat(cw)));
            }
            spans.extend(row);
            out.push(Line::from(spans));
        }
    }
    if out.is_empty() {
        out.push(Line::from(bar));
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Block dispatch & document rendering
// ─────────────────────────────────────────────────────────────────────────────

/// Render one block including its Ink box margins: `is_first` suppresses the
/// paragraph/heading `marginTop` (idx 0 in MarkdownBlocks).
pub fn render_block_at(block: &ContentBlock, width: usize, is_first: bool) -> Vec<Line<'static>> {
    let (lead, body, tail): (bool, Vec<Line<'static>>, bool) = match block {
        ContentBlock::Paragraph { content } => {
            (!is_first, render_paragraph(content, width), false)
        }
        ContentBlock::Heading { level, content } => {
            (!is_first, render_heading(*level, content, width), false)
        }
        ContentBlock::ListItem { content, ordered, number, checked, indent } => {
            (false, render_list_item(content, *ordered, *number, *checked, *indent, width), false)
        }
        ContentBlock::CodeBlock { language, content } => (
            true,
            render_code_block(content, language.as_deref(), width),
            true,
        ),
        ContentBlock::Table { headers, alignments, rows } => (
            true,
            render_table(headers, alignments, rows, width),
            true,
        ),
        ContentBlock::Blockquote { content, alert_type } => (
            true,
            render_blockquote(content, alert_type.as_deref(), width),
            true,
        ),
        ContentBlock::HorizontalRule => (true, render_horizontal_rule(width), true),
    };

    let mut out = Vec::with_capacity(body.len() + 2);
    if lead {
        out.push(blank_line());
    }
    out.extend(body);
    if tail {
        out.push(blank_line());
    }
    out
}

/// Render one markdown block to `width`-wrapped static lines (margins
/// included; treated as the first block in a document, i.e. no leading
/// paragraph/heading blank line).
pub fn render_block(block: &ContentBlock, width: usize) -> Vec<Line<'static>> {
    render_block_at(block, width, true)
}

/// Render a full markdown document: parse → render every block with exact
/// TS block spacing.
pub fn render_markdown(text: &str, width: usize) -> Vec<Line<'static>> {
    let blocks = crate::utils::markdown::parse_markdown(text);
    let mut out = Vec::new();
    for (idx, block) in blocks.iter().enumerate() {
        out.extend(render_block_at(block, width, idx == 0));
    }
    out
}

/// Word-wrap plain text on unicode grapheme widths (hard-broken only when a
/// word exceeds `width`); existing newlines are kept.
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    wrap_runs(&[Run { text: text.to_string(), style: Style::default() }], width)
        .into_iter()
        .map(|line| {
            let mut s = String::new();
            for span in line.spans {
                s.push_str(&span.content);
            }
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{render_block, render_block_at, render_blockquote, render_code_block, render_markdown, render_table, wrap_runs, wrap_text, wrap_with_prefix, st, CODE_BLOCK_MAX_LINES, Run};
    use crate::types::ContentBlock;
    use crate::ui::theme;
    use ratatui::style::{Color, Modifier};
    use ratatui::text::Span;

    fn plain(text: &str) -> Run {
        Run { text: text.to_string(), style: st(theme::colors::TEXT) }
    }

    fn line_text(line: &ratatui::text::Line) -> String {
        line.spans.iter().map(|s| s.content.clone().into_owned()).collect()
    }

    // ───────────────────────── wrapping (pure, green) ─────────────────────────

    #[test]
    fn wrap_text_wraps_on_spaces_within_width() {
        assert_eq!(wrap_text("the quick brown fox", 9), vec!["the quick", "brown fox"]);
    }

    #[test]
    fn wrap_text_hard_breaks_words_that_exceed_the_width() {
        assert_eq!(wrap_text("abcdefgh", 3), vec!["abc", "def", "gh"]);
    }

    #[test]
    fn wrap_text_keeps_explicit_newlines() {
        assert_eq!(wrap_text("one\ntwo", 40), vec!["one", "two"]);
    }

    #[test]
    fn wrap_text_measures_unicode_grapheme_width() {
        assert_eq!(wrap_text("你好世界月", 5), vec!["你好", "世界", "月"]);
    }

    #[test]
    fn wrap_text_empty_text_is_empty() {
        assert!(wrap_text("", 20).is_empty());
    }

    #[test]
    fn wrap_runs_keeps_styles_across_rows() {
        let runs = vec![
            plain("the "),
            Run { text: "quick brown".into(), style: st(theme::colors::ACCENT) },
        ];
        let lines = wrap_runs(&runs, 10);
        assert_eq!(lines.len(), 2);
        assert_eq!(line_text(&lines[0]), "the quick");
        assert_eq!(line_text(&lines[1]), "brown");
        assert_eq!(lines[1].spans[0].style.fg, Some(theme::colors::ACCENT));
    }

    #[test]
    fn wrap_with_prefix_hangs_continuation_past_the_prefix() {
        let prefix = vec![Span::styled("3. ", st(theme::colors::PRIMARY))];
        let runs = vec![plain("alpha beta gamma")];
        let lines = wrap_with_prefix(prefix, &runs, 10);
        assert_eq!(line_text(&lines[0]), "3. alpha");
        assert_eq!(line_text(&lines[1]), "   beta");
        assert_eq!(line_text(&lines[2]), "   gamma");
    }

    #[test]
    fn horizontal_rule_has_margin_blanks_and_dim_dash_line() {
        let lines = render_block_at(&ContentBlock::HorizontalRule, 20, true);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].spans.is_empty());
        assert_eq!(line_text(&lines[1]), "─".repeat(16));
        assert_eq!(lines[1].spans[0].style.fg, Some(theme::colors::BORDER_DIM));
        assert!(lines[2].spans.is_empty());
    }

    // ───────────── TS parity locks (integration pending: agent C) ─────────────

    #[test]
    fn heading_prefix_glyphs_and_colors_per_level() {
        let cases: [(u8, &str, Color); 5] = [
            (1, "◆ ", theme::colors::PRIMARY_BRIGHT),
            (2, "▲ ", theme::colors::SECONDARY_BRIGHT),
            (3, "▸ ", theme::colors::ACCENT),
            (4, "• ", theme::colors::TEXT),
            (6, "• ", theme::colors::TEXT),
        ];
        for (level, icon, color) in cases {
            let lines = render_block(&ContentBlock::Heading { level, content: "Title".into() }, 40);
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].spans[0].content, icon);
            assert_eq!(lines[0].spans[0].style.fg, Some(color));
            assert!(lines[0].spans[0].style.add_modifier.contains(Modifier::BOLD));
        }
    }

    #[test]
    fn list_prefixes_match_ts() {
        // bullet
        let lines = render_block(
            &ContentBlock::ListItem { content: "item".into(), ordered: false, number: 1, checked: None, indent: 0 },
            40,
        );
        assert_eq!(lines[0].spans[0].content, " ");
        assert_eq!(lines[0].spans[1].content, "• ");
        assert_eq!(lines[0].spans[1].style.fg, Some(theme::colors::PRIMARY));
        assert!(!lines[0].spans[1].style.add_modifier.contains(Modifier::BOLD));
        // ordered
        let lines = render_block(
            &ContentBlock::ListItem { content: "item".into(), ordered: true, number: 3, checked: None, indent: 0 },
            40,
        );
        assert_eq!(lines[0].spans[1].content, "3. ");
        assert_eq!(lines[0].spans[1].style.fg, Some(theme::colors::PRIMARY));
        assert!(lines[0].spans[1].style.add_modifier.contains(Modifier::BOLD));
        // checked / unchecked (✔ bold success / ☐ muted, exact TS glyphs)
        let lines = render_block(
            &ContentBlock::ListItem { content: "task".into(), ordered: false, number: 1, checked: Some(true), indent: 0 },
            40,
        );
        assert_eq!(lines[0].spans[1].content, "✔ ");
        assert_eq!(lines[0].spans[1].style.fg, Some(theme::colors::SUCCESS));
        assert!(lines[0].spans[1].style.add_modifier.contains(Modifier::BOLD));
        let lines = render_block(
            &ContentBlock::ListItem { content: "task".into(), ordered: false, number: 1, checked: Some(false), indent: 0 },
            40,
        );
        assert_eq!(lines[0].spans[1].content, "☐ ");
        assert_eq!(lines[0].spans[1].style.fg, Some(theme::colors::TEXT_MUTED));
    }

    #[test]
    fn list_wrapped_continuation_aligns_past_prefix() {
        let lines = render_block(
            &ContentBlock::ListItem { content: "alpha beta".into(), ordered: false, number: 1, checked: None, indent: 0 },
            10,
        );
        // prefix 1 space + "• " → continuation aligned at column 3
        assert_eq!(lines.len(), 2);
        assert!(line_text(&lines[1]).starts_with("   "));
        assert!(line_text(&lines[1]).ends_with("beta"));
    }

    #[test]
    fn paragraph_plain_text_uses_text_color() {
        let lines = render_block(&ContentBlock::Paragraph { content: "plain".into() }, 40);
        assert_eq!(lines[0].spans[0].content, "plain");
        assert_eq!(lines[0].spans[0].style.fg, Some(theme::colors::TEXT));
    }

    #[test]
    fn inline_code_chip_is_padded_accent_on_dim_bg() {
        let lines = render_block(&ContentBlock::Paragraph { content: "run `ls` now".into() }, 40);
        // The padded chip run contains the trailing text space, so the word
        // wrapper keeps it as `Space("") + Word("ls") + Space("")` — same
        // visual as Ink's single padded span.
        let span = lines[0].spans.iter().find(|s| s.content.trim() == "ls").expect("chip");
        assert_eq!(span.content, "ls");
        assert_eq!(span.style.fg, Some(theme::colors::ACCENT));
        assert_eq!(span.style.bg, Some(theme::colors::BORDER_DIM));
        assert!(lines[0]
            .spans
            .iter()
            .any(|s| s.content == " " && s.style.bg == Some(theme::colors::BORDER_DIM)));
        // bold / italic apply
        let lines = render_block(&ContentBlock::Paragraph { content: "**hot** and *cold*".into() }, 40);
        assert!(lines[0].spans.iter().any(|s| s.content == "hot" && s.style.add_modifier.contains(Modifier::BOLD)));
        assert!(lines[0].spans.iter().any(|s| s.content == "cold" && s.style.add_modifier.contains(Modifier::ITALIC)));
    }

    #[test]
    fn link_shows_url_dimmed_and_self_links_do_not() {
        let lines = render_block(&ContentBlock::Paragraph { content: "see [docs](https://x.dev)".into() }, 40);
        let link = lines[0].spans.iter().find(|s| s.content == "docs").unwrap();
        assert_eq!(link.style.fg, Some(theme::colors::PRIMARY));
        assert!(link.style.add_modifier.contains(Modifier::UNDERLINED));
        let tail = line_text(&lines[0]);
        assert!(tail.contains(" (https://x.dev)"));

        // url == content → no url suffix
        let lines = render_block(&ContentBlock::Paragraph { content: "[https://x.dev](https://x.dev)".into() }, 40);
        let tail = line_text(&lines[0]);
        assert_eq!(tail.matches("https://x.dev").count(), 1);
    }

    #[test]
    fn paragraph_spacing_blanks_between_blocks() {
        let lines = render_markdown("one\n\ntwo", 40);
        assert_eq!(line_text(&lines[0]), "one");
        assert!(lines[1].spans.is_empty());
        assert_eq!(line_text(&lines[2]), "two");
    }

    // ───────────────────────── table parity locks ─────────────────────────

    fn table_inputs() -> (Vec<String>, Vec<Vec<String>>) {
        (
            vec!["Feature".to_string(), "Status".to_string()],
            vec![vec!["wrap".to_string(), "ok".to_string()]],
        )
    }

    #[test]
    fn table_borders_header_and_cells_match_ts() {
        let (headers, rows) = table_inputs();
        let lines = render_table(&headers, &[], &rows, 80);
        assert_eq!(line_text(&lines[0]), "╭─────────┬────────╮");
        assert_eq!(line_text(&lines[1]), "│ Feature │ Status │");
        assert_eq!(line_text(&lines[2]), "├─────────┼────────┤");
        assert_eq!(line_text(&lines[3]), "│ wrap    │ ok     │");
        assert_eq!(line_text(&lines[4]), "╰─────────┴────────╯");
        assert!(lines[1]
            .spans
            .iter()
            .any(|s| s.content == "Feature" && s.style.fg == Some(theme::colors::PRIMARY)
                && s.style.add_modifier.contains(Modifier::BOLD)));
    }

    #[test]
    fn table_scales_narrow_terminal_proportionally() {
        let headers = vec!["a".repeat(26), "b".repeat(3)];
        // natural [26,3] total 29; available = 35 - 4 - 7 = 24 → [21,3]
        let lines = render_table(&headers, &[], Vec::<Vec<String>>::new().as_slice(), 35);
        assert_eq!(line_text(&lines[0]), format!("╭{}┬{}╮", "─".repeat(23), "─".repeat(5)));
    }

    #[test]
    fn table_truncates_overflowing_cells_with_ellipsis() {
        let headers = vec!["longheader".to_string()];
        // natural [10]; available = max(3, 16-4-4) = 8 → strip + cut 7 + …
        let lines = render_table(&headers, &[], Vec::<Vec<String>>::new().as_slice(), 16);
        assert_eq!(line_text(&lines[1]), "│ longhea… │");
    }

    #[test]
    fn table_alignment_pads_left_right_center() {
        let headers = vec!["Hxxxx".to_string()];
        let rows = vec![vec!["abc".to_string()]];
        let aligns = [crate::types::TableAlign::Right];
        let lines = render_table(&headers, &aligns, &rows, 60);
        assert_eq!(line_text(&lines[3]), "│   abc │");
        let aligns = [crate::types::TableAlign::Center];
        let lines = render_table(&headers, &aligns, &rows, 60);
        assert_eq!(line_text(&lines[3]), "│  abc  │");
    }

    // ───────────────────────── table wrap upgrades ─────────────────────────


    #[test]
    fn table_wraps_overflowing_data_cell_into_full_structure() {
        let headers = vec!["A".to_string()];
        let rows = vec![vec!["some very long cell content".to_string()]];
        let lines = render_table(&headers, &[], &rows, 24);
        // Widths scale to 16, the 27-char cell wraps to 2 physical lines
        // instead of being `…`-cut.
        assert_eq!(lines.len(), 6, "{:?}", lines.iter().map(line_text).collect::<Vec<_>>());
        for l in &lines[3..=4] {
            let t = line_text(l);
            assert!(t.starts_with('│') && t.ends_with('│'), "{t}");
        }
        assert!(line_text(&lines[3]).contains("some very long"), "{:?}", line_text(&lines[3]));
        assert!(line_text(&lines[4]).contains("cell content"), "{:?}", line_text(&lines[4]));
        assert_eq!(line_text(&lines[5]), format!("╰{}╯", "─".repeat(16 + 2)));
    }

    #[test]
    fn table_wrapped_rows_get_dim_separators() {
        use crate::ui::theme::colors as tc;
        let headers = vec!["A".to_string(), "B".to_string()];
        let rows = vec![
            vec!["aaaa bbbb cccc dddd eeee ffff gggg hhhh".to_string(), "x".to_string()],
            vec!["done".to_string(), "ok".to_string()],
        ];
        let lines = render_table(&headers, &[], &rows, 30);
        // Row 1 wraps to 3 physical lines → dim separator between the two
        // logical rows.
        assert_eq!(lines.len(), 9, "{:?}", lines.iter().map(line_text).collect::<Vec<_>>());
        let sep = line_text(&lines[6]);
        let expected = format!("├{}┼{}┤", "─".repeat(18), "─".repeat(5));
        assert_eq!(sep, expected, "{:?}", lines.iter().map(line_text).collect::<Vec<_>>());
        assert!(
            lines[6].spans.iter().any(|s| s.style.fg == Some(tc::BORDER_DIM)),
            "{:?}",
            lines[6]
        );
        assert_eq!(line_text(&lines[7]), "│ done             │ ok  │");
        assert_eq!(line_text(&lines[8]), "╰──────────────────┴─────╯");
    }

    #[test]
    fn table_single_line_rows_keep_parity_no_separators() {
        let headers = vec!["A".to_string()];
        let rows = vec![vec!["r1".to_string()], vec!["r2".to_string()]];
        let lines = render_table(&headers, &[], &rows, 30);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        // 6 lines: the single header separator, no dim separators between
        // the single-line rows.
        assert_eq!(texts.len(), 6, "{texts:?}");
        assert_eq!(texts.iter().filter(|t| t.starts_with("├")).count(), 1, "{texts:?}");
    }

    // ───────────────────── blockquote & code parity locks ─────────────────────

    #[test]
    fn blockquote_alert_labels_icons_and_colors() {
        let cases: [(&str, &str, Color); 5] = [
            ("NOTE", "ℹ", theme::colors::INFO),
            ("TIP", "✦", theme::colors::SUCCESS),
            ("IMPORTANT", "★", theme::colors::SECONDARY),
            ("WARNING", "⚡", theme::colors::WARNING),
            ("CAUTION", "⚠", theme::colors::ERROR),
        ];
        for (label, icon, color) in cases {
            let lines = render_blockquote("text", Some(label), 40);
            assert!(lines.len() >= 2);
            assert_eq!(lines[0].spans[1].content, "▎ ");
            assert_eq!(lines[0].spans[1].style.fg, Some(color));
            assert_eq!(lines[0].spans[2].content, format!("{icon} {label}"));
            assert_eq!(lines[0].spans[2].style.fg, Some(color));
            assert!(line_text(&lines[1]).contains("text"));
        }
        // no/unknown alert → plain primary bar, no label row
        let lines = render_blockquote("text", None, 40);
        assert_eq!(lines[0].spans[1].style.fg, Some(theme::colors::PRIMARY));
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn code_block_borders_badge_and_gutter() {
        let lines = render_code_block("fn main() {}", None, 40);
        assert_eq!(lines.len(), 4); // top, badge, one code row, bottom
        assert_eq!(line_text(&lines[0]), format!("╭{}╮", "─".repeat(38)));
        assert!(line_text(&lines[1]).contains("▸ text"));
        assert_eq!(line_text(&lines[3]), format!("╰{}╯", "─".repeat(38)));

        let lines = render_code_block("x = 1;\ny = 2;", Some("py"), 40);
        assert_eq!(lines.len(), 5);
        // gutter numbers right-aligned to digits+1, then " │ " (after the
        // border + paddingX spans)
        assert_eq!(lines[2].spans[2].content, " 1 │ ");
        assert_eq!(lines[2].spans[2].style.fg, Some(theme::colors::CODE_LINE_NUM));
        assert_eq!(lines[3].spans[2].content, " 2 │ ");
    }

    #[test]
    fn code_block_collapses_long_bodies_with_footer() {
        // 35 logical lines → first 20 shown, footer names the hidden tail.
        let code: String = (1..=35).map(|i| format!("line{i}")).collect::<Vec<_>>().join("\n");
        let lines = render_code_block(&code, Some("rs"), 60);
        // top + badge + 20 rows + footer + bottom
        assert_eq!(lines.len(), 2 + 20 + 1 + 1);
        let texts: Vec<String> = lines.iter().map(|l| line_text(l)).collect();
        // First line rendered, line 21 does not.
        assert!(texts.iter().any(|t| t.contains(" line1")));
        assert!(!texts.iter().any(|t| t.contains("line21")));
        // Collapse footer inside the box, before the bottom border.
        assert!(texts[texts.len() - 2].contains("… +15 more lines"));
        // Bottom border is still the last row.
        assert!(texts[texts.len() - 1].starts_with("╰"));
    }

    #[test]
    fn code_block_at_cap_shows_every_line_without_footer() {
        let code: String = (1..=CODE_BLOCK_MAX_LINES)
            .map(|i| format!("l{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let lines = render_code_block(&code, None, 50);
        // top + badge + 20 rows + bottom — no footer row
        assert_eq!(lines.len(), 2 + CODE_BLOCK_MAX_LINES + 1);
        let last = line_text(&lines[lines.len() - 2]);
        assert!(last.contains(&format!("l{}", CODE_BLOCK_MAX_LINES)));
        assert!(!last.contains("more lines"));
    }
}

