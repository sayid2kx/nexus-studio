//! Transcript message renderers (port of `UserMessage.tsx`,
//! `AssistantMessage.tsx`, `SystemMessage.tsx`).
//!
//! Layout rules mirrored from the TS components (`Box paddingLeft={2}`,
//! `marginY={1}`): role header, then body, tool-call chips before the
//! assistant text, footer with timing/model/mode. Markdown bodies go through
//! `ui::markdown_view::render_markdown`; tool-call chips go through
//! `ui::tool_group::render_tool_calls`.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::types::{AttachedFileInfo, Message, TaskMode};
use crate::ui::markdown_view::render_markdown;
use crate::ui::status_bar::{mode_display_name, mode_icon};
use crate::ui::theme::{colors, symbols};
use crate::ui::tool_group::render_tool_calls;

fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

fn fg_bold(c: Color) -> Style {
    Style::new().fg(c).add_modifier(Modifier::BOLD)
}

fn fmt_time(ts: chrono::DateTime<chrono::Utc>) -> String {
    // `toLocaleTimeString('en-US', { hour: '2-digit', minute: '2-digit', hour12: false })`
    ts.with_timezone(&chrono::Local).format("%H:%M").to_string()
}

/// Local mirror of `formatBytes` (`{n} B` / `{x} KB` / `{x} MB`) so chips
/// don't depend on agent D's module mid-port.
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// Port of `Duration.tsx` `formatDuration` (exact TS math: `<1000ms →
/// "840ms"`, otherwise float-divided one-decimal seconds → "12.4s").
/// Mirrors `theme::format_duration` (i64 flavor with negative clamping).
pub fn format_duration(ms: i64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

/// `❯ you · 14:02` — the user's prompt chevron in role-blue, local time
/// as a fine muted middot chip.
fn user_header_spans(message: &Message) -> Vec<Span<'static>> {
    vec![
        Span::raw("  "),
        Span::styled(format!("{} you", symbols::CHEVRON), fg_bold(colors::USER)),
        Span::styled(
            format!(" {} {}", symbols::MIDDOT, fmt_time(message.timestamp)),
            fg(colors::TEXT_MUTED),
        ),
    ]
}

/// `◆ nexus · 14:02` (frosted violet identity) + streaming/thinking chips
/// as fine dim middot segments.
fn assistant_header_spans(message: &Message) -> Vec<Span<'static>> {
    let mut spans = vec![
        Span::raw("  "),
        Span::styled(
            format!("{} nexus", symbols::DIAMOND),
            fg_bold(colors::SECONDARY),
        ),
        Span::styled(
            format!(" {} {}", symbols::MIDDOT, fmt_time(message.timestamp)),
            fg(colors::TEXT_MUTED),
        ),
    ];
    if message.is_streaming {
        spans.push(Span::styled(
            format!(" {} streaming", symbols::MIDDOT),
            fg(colors::PRIMARY).add_modifier(Modifier::DIM),
        ));
    }
    if let Some(thinking_ms) = message.thinking_ms && thinking_ms > 0 {
        spans.push(Span::styled(
            format!(
                " {} {} {} think",
                symbols::MIDDOT,
                symbols::HOURGLASS,
                format_duration(thinking_ms.max(0))
            ),
            fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM),
        ));
    }
    spans
}

/// `⚡ system` header (colors.warning).
fn system_header_spans() -> Vec<Span<'static>> {
    vec![Span::raw("  "), Span::styled(
        format!("{} system", symbols::LIGHTNING),
        fg_bold(colors::WARNING),
    )]
}

/// One attachment chip: `[ icon name size · nL ]` (+ ` truncated`).
fn attachment_chip_spans(att: &AttachedFileInfo) -> Vec<Span<'static>> {
    let display_name = if att.file_name.chars().count() > 48 {
        let cut: String = att.file_name.chars().take(47).collect();
        format!("{cut}…")
    } else {
        att.file_name.clone()
    };
    let mut spans = vec![
        Span::styled("[", fg(colors::BORDER)),
        Span::styled(format!("{} ", att.icon.clone().unwrap_or_else(|| "📎".to_string())), Style::new()),
        Span::styled(display_name, fg_bold(colors::PRIMARY_BRIGHT)),
        Span::styled(
            format!(" {} {} · {}L", symbols::MIDDOT, att.formatted_size, att.line_count),
            fg(colors::TEXT_MUTED),
        ),
    ];
    if att.is_truncated.unwrap_or(false) {
        spans.push(Span::styled(" truncated", fg_bold(colors::WARNING)));
    }
    spans.push(Span::styled("]", fg(colors::BORDER)));
    spans
}

/// Pack chips (each separated by `marginRight={2}`) into wrapped lines.
fn pack_chips(message: &Message, width: usize) -> Vec<Line<'static>> {
    if message.attachments.is_empty() {
        return Vec::new();
    }
    let budget = width.saturating_sub(4).max(1); // paddingLeft 2 + inner pad
    let chips: Vec<Vec<Span<'static>>> = message
        .attachments
        .iter()
        .map(attachment_chip_spans)
        .collect();
    // Width of each chip including its trailing marginRight.
    let chip_w = |spans: &[Span<'static>]| -> usize {
        spans.iter().map(|s| s.content.width()).sum::<usize>() + 2
    };

    let mut lines = Vec::new();
    let mut cur: Vec<Span<'static>> = Vec::with_capacity(8);
    let mut cur_w = 0usize;
    for chip in &chips {
        let w = chip_w(chip);
        if !cur.is_empty() && cur_w + w > budget {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0;
        }
        cur_w += w;
        cur.extend(chip.iter().cloned());
        cur.push(Span::raw("  "));
    }
    if !cur.is_empty() {
        cur.pop(); // drop trailing marginRight
        lines.push(cur);
    }
    // paddingLeft={2} on each chip row.
    lines
        .into_iter()
        .map(|spans| {
            let mut row = vec![Span::raw("  ")];
            row.extend(spans);
            Line::from(row)
        })
        .collect()
}

/// Turn footer: `▸ {duration}` (`▸ {live}` while streaming), then
/// ` │ ⚙ {modelId}` and ` │ {icon} {name}`. Port of the TS footer —
/// `now_ms` is epoch ms for the live Duration ticks.
fn footer_spans(message: &Message, now_ms: i64) -> Option<Vec<Span<'static>>> {
    let mode_config = message
        .mode_id
        .as_deref()
        .and_then(TaskMode::parse);

    let show_footer = message.is_streaming
        || message.total_ms.is_some()
        || message.model_id.is_some()
        || mode_config.is_some();
    if !show_footer {
        return None;
    }

    let mut spans = vec![Span::raw("  ")];
    let muted = fg(colors::TEXT_MUTED).add_modifier(Modifier::DIM);
    // Live ticks while streaming; frozen total once committed to <Static>.
    if message.is_streaming {
        if let Some(started_at) = message.turn_started_at {
            let live = (now_ms.saturating_sub(started_at)).max(0) as u64;
            spans.push(Span::styled(
                format!("{} {}", symbols::ARROW, format_duration(live as i64)),
                muted,
            ));
        }
    } else if let Some(total_ms) = message.total_ms {
        spans.push(Span::styled(
            format!(
                "{} {}",
                symbols::ARROW,
                format_duration(total_ms.max(0))
            ),
            muted,
        ));
    }
    if let Some(model_id) = &message.model_id {
        spans.push(Span::styled(
            format!(" {} {} {}", symbols::MIDDOT, symbols::GEAR, model_id),
            muted,
        ));
    }
    // Real thinking time chip (first reasoning byte → first answer token).
    if let Some(thinking_ms) = message.thinking_ms && thinking_ms > 0 {
        spans.push(Span::styled(
            format!(
                " {} {} {} think",
                symbols::MIDDOT,
                symbols::HOURGLASS,
                format_duration(thinking_ms.max(0))
            ),
            muted,
        ));
    }
    if let Some(mode) = mode_config {
        spans.push(Span::styled(
            format!(
                " {} {} {}",
                symbols::MIDDOT,
                mode_icon(mode),
                mode_display_name(mode)
            ),
            muted,
        ));
    }
    Some(spans)
}

/// Markdown content via the full `markdown_view` pipeline (parse → inline
/// styling → wrap), as in TS where every body always goes through the
/// markdown renderer.
fn content_lines(content: &str, width: usize) -> Vec<Line<'static>> {
    render_markdown(content, width)
}

/// Prefix each rendered content row with `paddingLeft={2}`.
fn indented(lines: Vec<Line<'static>>) -> Vec<Line<'static>> {
    lines
        .into_iter()
        .map(|l| {
            let mut spans: Vec<Span<'static>> = vec![Span::raw("  ")];
            spans.extend(l.spans);
            Line::from(spans)
        })
        .collect()
}

/// Tool-call chips row before the response text (Agent H2's ToolCallGroup).
fn tool_call_lines(message: &Message, now_ms: u64) -> Vec<Line<'static>> {
    if message.tool_calls.is_empty() {
        return Vec::new();
    }
    render_tool_calls(&message.tool_calls, 80, now_ms)
}

// ── Public renderers (documented stub signatures) ────────────

/// `▸ you` bullet header + wrapped text + optional attachment chips
/// (📎 name formatted_size · nL icon).
pub fn render_user_message(message: &Message, width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = vec![Line::from(user_header_spans(message))];
    // marginTop={1} between header and the chips row.
    if !message.attachments.is_empty() {
        lines.push(Line::from(Span::raw("")));
        lines.extend(pack_chips(message, width));
    }
    // paddingLeft={2} body. (marginTop 1 keeps TS block spacing parity.)
    lines.push(Line::from(Span::raw("")));
    let budget = width.saturating_sub(2);
    lines.extend(indented(content_lines(&message.content, budget)));
    lines
}

/// Assistant markdown + footer (model · mode · 🔧 tool chips · timing).
/// Convenience wrapper reading the wall clock for live Duration ticks;
/// prefer `render_assistant_message_at` from the throttled event loop.
pub fn render_assistant_message(message: &Message, width: usize) -> Vec<Line<'static>> {
    render_assistant_message_at(message, width, chrono::Utc::now().timestamp_millis())
}

/// Pure `(message, width, now_ms) -> rows` variant for the app renderer.
pub fn render_assistant_message_at(
    message: &Message,
    width: usize,
    now_ms: i64,
) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = vec![Line::from(assistant_header_spans(message))];

    // ── Associated tool calls (rendered before response text) ──
    if !message.tool_calls.is_empty() {
        lines.extend(tool_call_lines(message, now_ms.max(0) as u64));
    }

    // ── Content blocks ──────────────────────────────────────
    if !message.content.is_empty() {
        // marginTop={1} after tool calls so the body separates from them.
        if !message.tool_calls.is_empty() {
            lines.push(Line::from(Span::raw("")));
        }
        let budget = width.saturating_sub(2);
        lines.extend(indented(content_lines(&message.content, budget)));
    }
    if message.is_streaming {
        // ── Streaming cursor ─────────────────────────────────
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("▊", fg_bold(colors::PRIMARY)),
        ]));
    } else if message.content.is_empty() {
        // (empty + not streaming) nothing — parity with the TS ternary.
    }

    // ── Turn footer: completion time + model + mode (bottom) ──
    if let Some(spans) = footer_spans(message, now_ms) {
        lines.push(Line::from(Span::raw("")));
        lines.push(Line::from(spans));
    }
    lines
}

/// Dimmed system notice rendered as a markdown block (SystemMessage.tsx:
/// warning-toned header + normal MarkdownRenderer content).
pub fn render_system_message(message: &Message, width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = vec![Line::from(system_header_spans())];
    lines.push(Line::from(Span::raw("")));
    let budget = width.saturating_sub(2);
    lines.extend(indented(content_lines(&message.content, budget)));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AttachedFileInfo, Message, Role, ToolCallEntry};

    fn msg(role: Role, content: &str) -> Message {
        Message::new(role, content)
    }

    fn att(name: &str) -> AttachedFileInfo {
        AttachedFileInfo {
            file_name: name.to_string(),
            file_path: format!("/workspace/{name}"),
            formatted_size: format_bytes(1024),
            line_count: 12,
            extension: "md".into(),
            language: "markdown".into(),
            icon: None,
            is_truncated: None,
        }
    }

    fn spans_text(line: &Line<'static>) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect::<String>()
    }

    #[test]
    fn user_header_uses_chevron_you_and_time() {
        let m = msg(Role::User, "hello");
        let header = user_header_spans(&m);
        let text: String = header.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with("  ❯ you"));
        assert!(text.contains("·")); // middot before the HH:MM time chip
        assert!(text.contains(":")); // HH:MM time segment present
    }

    #[test]
    fn assistant_header_carries_streaming_and_thinking_labels() {
        let mut m = msg(Role::Assistant, "hi");
        m.is_streaming = true;
        m.thinking_ms = Some(840);
        let text: String = assistant_header_spans(&m)
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(text.contains("◆ nexus"));
        assert!(text.contains("· streaming"));
        assert!(text.contains("840ms think"));

        m.thinking_ms = Some(12_400);
        let text = assistant_header_spans(&m)
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>();
        assert!(text.contains("12.4s think"));
    }

    #[test]
    fn assistant_header_has_no_thinking_segment_when_zero_or_absent() {
        let m = msg(Role::Assistant, "hi");
        let text: String = assistant_header_spans(&m)
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(!text.contains("think"));

        let mut m2 = msg(Role::Assistant, "hi");
        m2.thinking_ms = Some(0);
        let text: String = assistant_header_spans(&m2)
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(!text.contains("think"));
    }

    #[test]
    fn attachment_chip_format_matches_ts() {
        let mut m = msg(Role::User, "look");
        m.attachments.push(att("README.md"));
        let chip = attachment_chip_spans(&m.attachments[0]);
        let text: String = chip.iter().map(|s| s.content.as_ref()).collect();
        // Frost chip spans: `[` + `{icon} ` + bold name + ` · {size} · {n}L` + `]`.
        assert_eq!(
            text,
            format!("[📎 README.md · {} · 12L]", format_bytes(1024))
        );
        assert_eq!(format_bytes(1024), "1.0 KB");

        let mut long = att(&"f".repeat(49));
        long.is_truncated = Some(true);
        let chip = attachment_chip_spans(&long);
        let text: String = chip.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains(&format!("{}… ", "f".repeat(47))));
        assert!(text.contains(" truncated"));
    }

    #[test]
    fn chips_line_wrap_on_narrow_width() {
        let mut m = msg(Role::User, "look");
        m.attachments.push(att("README.md"));
        m.attachments.push(att("main.ts"));
        let lines = pack_chips(&m, 30);
        // 2 chips cannot fit one 30-col row → wrapped into 2 lines.
        assert_eq!(lines.len(), 2);
        assert!(lines[0].spans.iter().map(|s| s.content.as_ref()).collect::<String>().contains("README.md"));
    }

    #[test]
    fn no_chips_row_without_attachments() {
        let m = msg(Role::User, "plain");
        assert!(pack_chips(&m, 80).is_empty());
    }

    #[test]
    fn footer_appears_only_when_metadata_present() {
        let m = msg(Role::Assistant, "hi");
        assert!(footer_spans(&m, 0).is_none());

        let mut m2 = msg(Role::Assistant, "hi");
        m2.total_ms = Some(2_450);
        m2.model_id = Some("gemini-flash-lite-latest".into());
        m2.mode_id = Some("code".into());
        let text: String = footer_spans(&m2, 0)
            .unwrap()
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(text.contains("▸ 2.5s"));
        assert!(text.contains("· ⚙ gemini-flash-lite-latest"));
        assert!(text.contains("· ⚡ Coding"));
    }

    #[test]
    fn footer_unknown_mode_ids_are_ignored() {
        let mut m = msg(Role::Assistant, "hi");
        m.mode_id = Some("hacker".into());
        assert!(footer_spans(&m, 0).is_none());
    }

    #[test]
    fn footer_live_duration_ticks_while_streaming() {
        let mut m = msg(Role::Assistant, "");
        m.is_streaming = true;
        m.turn_started_at = Some(1_000_000);
        let spans = footer_spans(&m, 1_002_300).unwrap();
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("▸ 2.3s"));

        let now = 1_015_000;
        let text: String = footer_spans(&m, now)
            .unwrap()
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(text.contains("15.0s"));
    }

    #[test]
    fn tool_call_fallback_chips_named() {
        let mut m = msg(Role::Assistant, "");
        m.tool_calls.push(ToolCallEntry::call(
            "read_file",
            serde_json::json!({"path": "x"}),
        ));
        let lines = tool_call_lines(&m, 0);
        assert!(!lines.is_empty());
        let text: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.as_ref()))
            .collect();
        assert!(text.contains("read_file"));
    }

    #[test]
    fn system_header_uses_lightning_system_warning() {
        let text: String = system_header_spans()
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(text, "  ⚡ system".to_string());
    }

    /// Markdown bodies flow through the real `markdown_view` pipeline
    /// (user/system/assistant), styled spans included — not plain text.
    #[test]
    fn bodies_render_through_markdown_pipeline() {
        // User body: bold spans keep the BOLD modifier through the pipeline.
        let m = msg(Role::User, "**bold** ok");
        let lines = render_user_message(&m, 80);
        let body = &lines[2]; // header, blank, body
        assert!(body.spans.iter().any(|s| s.content == "bold"
            && s.style.add_modifier.contains(Modifier::BOLD)));
        let joined: String = body.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(joined.contains("bold ok"));

        // System body: header + blank + rendered content rows.
        let sm = msg(Role::System, "note");
        let lines = render_system_message(&sm, 80);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().any(|l| spans_text(l).contains("note")));

        // Assistant body: headings render with the heading pipeline glyph.
        let am = msg(Role::Assistant, "# Heading");
        let lines = render_assistant_message_at(&am, 80, 0);
        assert!(lines
            .iter()
            .any(|l| spans_text(l).contains("◆ ")
                && spans_text(l).contains("Heading")));
    }
}
