//! Transcript: one continuous thread. Every entry is a node on a
//! vertical rail — glyph + wrapped content, continuation lines carry
//! the rail, a bare rail line closes the node. User `○`, assistant
//! reply `◆`, tools by status, questions `?`, changes `≡`, and the
//! inline permission prompt `▲` (amber rail). Assistant text renders
//! through pulldown-cmark into logical lines that [`node`] wraps.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};
use serde_json::Value;

use crate::tui::app::{App, truncate};
use crate::tui::theme::Theme;
use crate::tui::ui::widgets::{pad_line, text_width, wrap_segments};
use crate::types::{HistoryItem, Message, Role, ToolCallEntry, ToolStatus};

/// Columns a node prefix occupies (`◆  ` / `│  `).
const PREFIX_W: usize = 3;
const CODE_PREVIEW_LINES: usize = 10;

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let width = (area.width as usize).max(1);
    let lines = build_lines(app, width);
    let total = lines.len();
    let visible = area.height as usize;
    // Refresh the reducer's geometry cache, then honor the reader's
    // scrollback position (`None` in the app = pinned to the tail).
    app.note_rendered(total, area.height);
    let max = total.saturating_sub(visible);
    let top = app.effective_top(max);
    let scroll = u16::try_from(top).unwrap_or(u16::MAX);
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), area);
    if max > 0 {
        let t = &app.theme;
        let mut state = ScrollbarState::new(total)
            .position(top)
            .viewport_content_length(visible);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .thumb_style(Style::new().fg(t.mute))
                .track_style(Style::new().fg(t.line)),
            area,
            &mut state,
        );
    }
}

pub fn build_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let cw = width.saturating_sub(PREFIX_W).max(1);
    let mut out: Vec<Line<'static>> = Vec::new();
    for item in &app.history {
        match item {
            HistoryItem::Welcome(_) => {}
            HistoryItem::Message(msg) => {
                push_message(&mut out, app, msg, cw);
            }
        }
    }
    // Live turn tail: thinking, tools, streaming draft, then any open
    // question / permission node.
    if app.thinking && app.draft.is_empty() && app.tools.is_empty() {
        let t = &app.theme;
        let secs = app.turn_elapsed().as_secs();
        let mut rows = vec![Line::from(Span::styled(
            format!("thinking · {secs}s"),
            Style::new().fg(t.mute),
        ))];
        if !app.thought.is_empty() {
            let first = truncate(app.thought.lines().next().unwrap_or(""), 90);
            rows.push(Line::from(Span::styled(
                first,
                Style::new().fg(t.mute).add_modifier(Modifier::ITALIC),
            )));
        }
        node(
            &mut out,
            app,
            app.glyphs.spinner(app.spinner),
            t.amber,
            t.line,
            &rows,
            width,
            false,
        );
    }
    for call in &app.tools {
        push_tool(&mut out, app, call, cw, width);
    }
    if !app.draft.is_empty() {
        let t = &app.theme;
        let rows = markdown_lines(t, &app.draft, cw);
        // The streaming cursor rides the last content line.
        node(&mut out, app, "◆", t.mint, t.line, &rows, width, true);
    }
    if let Some(rows) = question_rows(app, cw) {
        let t = &app.theme;
        node(&mut out, app, "?", t.amber, t.amber, &rows, width, false);
    }
    if let Some(front) = app.permissions.front() {
        let _ = front;
        let t = &app.theme;
        if let Some(rows) = crate::tui::ui::dialog::permission_lines(app, cw) {
            node(&mut out, app, "▲", t.amber, t.amber, &rows, width, false);
        }
    }
    out
}

/// The pending `ask_user` question as thread rows.
fn question_rows(app: &App, cw: usize) -> Option<Vec<Line<'static>>> {
    let t = &app.theme;
    let q = app.current_question()?;
    let mut rows = vec![Line::from(Span::styled(
        truncate(&q.question, cw),
        Style::new().fg(t.text),
    ))];
    if !q.options.is_empty() {
        let labels: Vec<&str> = q.options.iter().map(|o| o.label.as_str()).collect();
        rows.push(Line::from(Span::styled(
            format!("  {}", labels.join("  ·  ")),
            Style::new().fg(t.mute),
        )));
        let yes_no = labels.iter().any(|l| l.eq_ignore_ascii_case("yes"))
            && labels.iter().any(|l| l.eq_ignore_ascii_case("no"));
        rows.push(Line::from(Span::styled(
            if yes_no {
                "enter: yes or type something else"
            } else {
                "enter: answer · esc: skip"
            },
            Style::new().fg(t.mute),
        )));
    } else {
        rows.push(Line::from(Span::styled(
            "enter: answer · esc: skip",
            Style::new().fg(t.mute),
        )));
    }
    Some(rows)
}

/// Wrap logical rows behind a rail node and close it with a bare rail
/// line. `cursor` appends the streaming block to the last content line
/// (before the closing rail).
#[allow(clippy::too_many_arguments)]
fn node(
    out: &mut Vec<Line<'static>>,
    app: &App,
    glyph: &str,
    color: Color,
    rail: Color,
    rows: &[Line<'static>],
    width: usize,
    cursor: bool,
) {
    let t = &app.theme;
    let rail_span = || Span::styled("│  ".to_string(), Style::new().fg(rail));
    let start = out.len();
    let mut first = true;
    for row in rows {
        // Blank logical lines render as the bare rail.
        if row.spans.iter().all(|s| s.content.trim().is_empty()) {
            out.push(Line::from(Span::styled("│", Style::new().fg(rail))));
            continue;
        }
        let segs: Vec<(String, Style)> = row
            .spans
            .iter()
            .map(|s| (s.content.to_string(), s.style))
            .collect();
        let first_prefix = if first {
            vec![Span::styled(format!("{glyph}  "), Style::new().fg(color))]
        } else {
            vec![rail_span()]
        };
        let cont_prefix = vec![rail_span()];
        out.extend(wrap_segments(&segs, width, &first_prefix, &cont_prefix));
        first = false;
    }
    if cursor
        && let Some(last) = out[start..]
            .iter()
            .rposition(|l| l.spans.iter().any(|s| !s.content.trim().is_empty()))
    {
        let idx = start + last;
        out[idx].spans.push(Span::styled(
            app.glyphs.cursor.to_string(),
            Style::new().fg(t.violet),
        ));
    }
    out.push(Line::from(Span::styled("│", Style::new().fg(rail))));
}

fn push_message(out: &mut Vec<Line<'static>>, app: &App, msg: &Message, cw: usize) {
    let t = &app.theme;
    let width = cw + PREFIX_W;
    match msg.role {
        Role::User => {
            let rows: Vec<Line> = msg
                .content
                .lines()
                .map(|l| Line::from(Span::styled(l.to_string(), Style::new().fg(t.text))))
                .collect();
            if !rows.is_empty() {
                let rows = if rows.is_empty() {
                    vec![Line::raw("")]
                } else {
                    rows
                };
                node(out, app, "○", t.violet, t.line, &rows, width, false);
            }
        }
        Role::Assistant => {
            if !msg.content.trim().is_empty() {
                let mut rows = markdown_lines(t, &msg.content, cw);
                // Design headline: a short standalone first paragraph
                // ("Fixed. All 12 tests pass.") renders mint-bold.
                if rows.len() >= 2 && rows[1].spans.iter().all(|s| s.content.trim().is_empty()) {
                    let first_w: usize = rows[0].spans.iter().map(|s| text_width(&s.content)).sum();
                    let first_text: String =
                        rows[0].spans.iter().map(|s| s.content.as_ref()).collect();
                    if (1..=72).contains(&first_w) && !first_text.trim().is_empty() {
                        for span in &mut rows[0].spans {
                            span.style = Style::new().fg(t.mint).add_modifier(Modifier::BOLD);
                        }
                    }
                }
                node(out, app, "◆", t.mint, t.line, &rows, width, false);
            }
            for call in &msg.tool_calls {
                push_tool(out, app, call, cw, width);
            }
            if let Some(rows) = changes_rows(app, msg, cw) {
                node(out, app, "≡", t.violet, t.line, &rows, width, false);
            }
        }
        Role::System => {
            let rows: Vec<Line> = msg
                .content
                .lines()
                .map(|l| Line::from(Span::styled(l.to_string(), Style::new().fg(t.mute))))
                .collect();
            if !rows.is_empty() {
                node(out, app, "○", t.mute, t.line, &rows, width, false);
            }
        }
    }
}

/// `≡ Changes` node: a panel table (file · +a -d · status) for the files
/// this assistant message edited or wrote.
fn changes_rows(app: &App, msg: &Message, cw: usize) -> Option<Vec<Line<'static>>> {
    let t = &app.theme;
    let mut files: Vec<(String, String, &'static str)> = Vec::new();
    for call in &msg.tool_calls {
        let status = match call.name.as_str() {
            "edit_file" => "edited",
            "write_file" => "written",
            _ => continue,
        };
        let path = call
            .args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("unknown file")
            .to_string();
        let (add, del) = diffstat(call);
        let label = if add == 0 && del == 0 {
            "0".to_string()
        } else {
            format!("+{add} -{del}")
        };
        match files.iter_mut().find(|(p, _, _)| *p == path) {
            Some(slot) => slot.1 = label,
            None => files.push((path, label, status)),
        }
    }
    if files.is_empty() {
        return None;
    }
    let file_w = files
        .iter()
        .map(|(p, _, _)| text_width(p))
        .max()
        .unwrap_or(4)
        .max(4);
    let lines_w = files
        .iter()
        .map(|(_, l, _)| text_width(l))
        .max()
        .unwrap_or(5)
        .max(5);
    let status_w = files.iter().map(|(_, _, s)| s.len()).max().unwrap_or(6);
    let bw = (2 + file_w + 2 + lines_w + 2 + status_w)
        .clamp(20, cw.max(20))
        .min(cw.max(1));
    let panel = Style::new().bg(t.panel);
    let mut rows = vec![Line::from(Span::styled(
        "Changes",
        Style::new().fg(t.text).add_modifier(Modifier::BOLD),
    ))];
    let header = format!(
        " {:<fw$}  {:<lw$}  status",
        "file",
        "lines",
        fw = file_w,
        lw = lines_w
    );
    rows.push(pad_line(
        Line::from(Span::styled(
            truncate(&header, bw),
            Style::new().fg(t.mute).bg(t.panel),
        )),
        bw,
        panel,
    ));
    for (path, label, status) in &files {
        let (add, del) = label_counts(label);
        let mut spans: Vec<Span> = vec![Span::styled(
            format!(" {}  ", truncate(path, file_w)),
            Style::new().fg(t.text).bg(t.panel),
        )];
        // Re-pad the file column to the shared width.
        let cur: usize = spans.iter().map(|s| text_width(&s.content)).sum();
        let want = 1 + file_w + 2;
        if cur < want {
            spans.push(Span::styled(" ".repeat(want - cur), panel));
        }
        if add > 0 {
            spans.push(Span::styled(
                format!("+{add}"),
                Style::new().fg(t.mint).bg(t.panel),
            ));
        }
        if del > 0 {
            if add > 0 {
                spans.push(Span::styled(" ", panel));
            }
            spans.push(Span::styled(
                format!("-{del}"),
                Style::new().fg(t.rose).bg(t.panel),
            ));
        }
        if add == 0 && del == 0 {
            spans.push(Span::styled("0", Style::new().fg(t.mute).bg(t.panel)));
        }
        let cur: usize = spans.iter().map(|s| text_width(&s.content)).sum();
        let want = 1 + file_w + 2 + lines_w + 2;
        if cur < want {
            spans.push(Span::styled(" ".repeat(want - cur), panel));
        }
        spans.push(Span::styled(
            (*status).to_string(),
            Style::new().fg(t.text).bg(t.panel),
        ));
        rows.push(pad_line(Line::from(spans), bw, panel));
    }
    Some(rows)
}

fn label_counts(label: &str) -> (usize, usize) {
    let mut add = 0;
    let mut del = 0;
    for part in label.split_whitespace() {
        if let Some(n) = part.strip_prefix('+') {
            add = n.parse().unwrap_or(0);
        } else if let Some(n) = part.strip_prefix('-') {
            del = n.parse().unwrap_or(0);
        }
    }
    (add, del)
}

fn push_tool(
    out: &mut Vec<Line<'static>>,
    app: &App,
    call: &ToolCallEntry,
    cw: usize,
    width: usize,
) {
    let t = &app.theme;
    let (glyph, color) = match call.status {
        ToolStatus::Done => ("◆".to_string(), t.mint),
        ToolStatus::Running | ToolStatus::Awaiting => {
            (app.glyphs.spinner(app.spinner).to_string(), t.amber)
        }
        ToolStatus::Error => ("✗".to_string(), t.rose),
        ToolStatus::Pending => ("○".to_string(), t.mute),
    };
    let mut rows = vec![tool_row_line(app, call, cw)];
    if matches!(call.name.as_str(), "edit_file" | "write_file")
        && let Some(diff) = diff_block_lines(app, call, cw)
    {
        rows.extend(diff);
    }
    if call.name == "run_command"
        && let Some(output) = &call.output
    {
        rows.extend(command_output_rows(app, output, cw));
    }
    node(out, app, &glyph, color, t.line, &rows, width, false);
}

/// `run bun test running 4s` / `✓ adds an item` / `10 more, ctrl+o…`
fn command_output_rows(app: &App, output: &str, cw: usize) -> Vec<Line<'static>> {
    let t = &app.theme;
    let clean = crate::utils::tool_output::sanitize_tool_bytes(output);
    let lines: Vec<&str> = clean
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.trim().is_empty())
        .collect();
    let total = lines.len();
    let shown_limit = if app.expand { 100 } else { 2 };
    let mut rows: Vec<Line> = Vec::new();
    for line in lines.iter().take(shown_limit) {
        let text = truncate(line, cw);
        let mut spans: Vec<Span> = Vec::new();
        let mut chars = text.chars();
        match chars.next() {
            Some(c @ ('✓' | '✗' | '✘')) => {
                let color = if c == '✓' { t.mint } else { t.rose };
                spans.push(Span::styled(c.to_string(), Style::new().fg(color)));
                spans.push(Span::styled(
                    chars.as_str().to_string(),
                    Style::new().fg(t.text),
                ));
            }
            _ => spans.push(Span::styled(text, Style::new().fg(t.text))),
        }
        rows.push(Line::from(spans));
    }
    if total > shown_limit {
        rows.push(Line::from(Span::styled(
            if app.expand {
                format!("… {} more lines", total - shown_limit)
            } else {
                format!(
                    "{hidden} more, ctrl+o to expand",
                    hidden = total - shown_limit
                )
            },
            Style::new().fg(t.mute),
        )));
    }
    rows
}

/// Display verb for a tool name (`run_command` → `run`).
pub fn tool_display_name(name: &str) -> &str {
    match name {
        "read_file" => "read",
        "write_file" => "write",
        "edit_file" => "edit",
        "run_command" => "run",
        "search_files" | "grep" => "search",
        "list_directory" => "list",
        "manage_process" => "proc",
        "web_fetch" => "fetch",
        other => other,
    }
}

/// One-line target summary for a tool call.
pub fn tool_target(call: &ToolCallEntry) -> String {
    let arg = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| call.args.get(*k).and_then(Value::as_str))
            .map(str::to_string)
    };
    let raw = match call.name.as_str() {
        "read_file" | "write_file" | "edit_file" => arg(&["path"]),
        "run_command" => arg(&["command"]),
        "grep" => {
            let pat = arg(&["pattern"]).unwrap_or_default();
            Some(match arg(&["path"]) {
                Some(p) if !p.is_empty() => format!("\"{pat}\" {p}"),
                _ => format!("\"{pat}\""),
            })
        }
        "search_files" => {
            let pat = arg(&["query", "pattern"]).unwrap_or_default();
            Some(match arg(&["path"]) {
                Some(p) if !p.is_empty() && p != "." => format!("{pat} {p}"),
                _ => pat,
            })
        }
        "list_directory" => arg(&["path"]).filter(|p| !p.is_empty()),
        "glob" => arg(&["pattern"]),
        "manage_process" => arg(&["command", "action"]),
        "web_fetch" => arg(&["url"]),
        _ => arg(&["path", "pattern", "command", "query", "url", "file", "name"]),
    };
    truncate(raw.as_deref().unwrap_or(""), 64)
}

fn tool_row_line(app: &App, call: &ToolCallEntry, cw: usize) -> Line<'static> {
    let t = &app.theme;
    let verb = tool_display_name(&call.name);
    let note = tool_note(app, call);
    let duration = tool_duration(app, call);
    let note_w: usize = note.iter().map(|s| text_width(&s.content)).sum();
    let dur_w = duration.as_ref().map_or(0, |s| text_width(s));
    let gaps = (note_w > 0) as usize * 3 + (dur_w > 0) as usize * 3;
    let target_avail = cw.saturating_sub(7 + gaps + note_w + dur_w).max(1);
    let target = truncate(&tool_target(call), target_avail);
    let mut spans: Vec<Span<'static>> = vec![
        Span::styled(format!("{verb:<7}"), Style::new().fg(t.text)),
        Span::styled(target, Style::new().fg(t.text)),
    ];
    if note_w > 0 {
        spans.push(Span::raw("   "));
        spans.extend(note);
    }
    if let Some(d) = duration {
        spans.push(Span::raw("   "));
        spans.push(Span::styled(d, Style::new().fg(t.mute)));
    }
    Line::from(spans)
}

/// Middle note column (`3 matches`, `84 lines`, `+3 -1`, `running 4s`).
fn tool_note(app: &App, call: &ToolCallEntry) -> Vec<Span<'static>> {
    let t = &app.theme;
    let mute = Style::new().fg(t.mute);
    if call.status == ToolStatus::Running {
        return vec![Span::styled(
            format!("running {}", fmt_running(elapsed_ms(call))),
            Style::new().fg(t.amber),
        )];
    }
    match call.name.as_str() {
        "read_file" => {
            let n = call.output.as_deref().map_or(0, |o| o.lines().count());
            if n > 0 {
                vec![Span::styled(format!("{n} lines"), mute)]
            } else {
                Vec::new()
            }
        }
        "grep" | "search_files" => {
            let n = call
                .output
                .as_deref()
                .map_or(0, |o| o.lines().filter(|l| !l.trim().is_empty()).count());
            if n > 0 {
                vec![Span::styled(format!("{n} matches"), mute)]
            } else {
                Vec::new()
            }
        }
        "edit_file" | "write_file" => {
            let (add, del) = diffstat(call);
            let mut spans = Vec::new();
            if add > 0 {
                spans.push(Span::styled(format!("+{add}"), Style::new().fg(t.mint)));
            }
            if del > 0 {
                if add > 0 {
                    spans.push(Span::raw(" "));
                }
                spans.push(Span::styled(format!("-{del}"), Style::new().fg(t.rose)));
            }
            spans
        }
        _ => Vec::new(),
    }
}

fn tool_duration(app: &App, call: &ToolCallEntry) -> Option<String> {
    let _ = app;
    if matches!(
        call.name.as_str(),
        "edit_file" | "write_file" | "run_command"
    ) {
        return None;
    }
    call.duration_ms.map(fmt_duration)
}

fn elapsed_ms(call: &ToolCallEntry) -> u64 {
    let Some(start) = call.started_at else {
        return 0;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(start);
    (now - start).max(0) as u64
}

fn fmt_duration(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else {
        format!("{:.1}s", ms as f64 / 1_000.0)
    }
}

fn fmt_running(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else {
        format!("{}s", ms / 1_000)
    }
}

/// Added/deleted line counts for edit/write calls.
fn diffstat(call: &ToolCallEntry) -> (usize, usize) {
    if let Some(output) = &call.output {
        let clean = crate::utils::tool_output::sanitize_tool_bytes(output);
        let (mut add, mut del) = (0usize, 0usize);
        for line in clean.lines() {
            if line.starts_with('+') && !line.starts_with("+++") {
                add += 1;
            } else if line.starts_with('-') && !line.starts_with("---") {
                del += 1;
            }
        }
        if add + del > 0 {
            return (add, del);
        }
    }
    let old = call
        .args
        .get("old_text")
        .and_then(Value::as_str)
        .unwrap_or("");
    let new = call
        .args
        .get("new_text")
        .or_else(|| call.args.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    (new.lines().count(), old.lines().count())
}

/// Diff panel under an edit tool row (panel bg, no frame; `12 -` red,
/// `12 +` mint, line numbers included).
fn diff_block_lines(app: &App, call: &ToolCallEntry, cw: usize) -> Option<Vec<Line<'static>>> {
    let t = &app.theme;
    let bw = cw.clamp(1, 96);
    let panel = Style::new().bg(t.panel);
    let mut rows: Vec<Line<'static>> = Vec::new();

    let from_output = call
        .output
        .as_deref()
        .map(crate::utils::tool_output::sanitize_tool_bytes);
    let mut rendered = false;
    if let Some(text) = &from_output {
        let lines: Vec<&str> = text.lines().collect();
        if let Some(start) = lines.iter().position(|l| l.starts_with("@@")) {
            rendered = true;
            let (mut old_n, mut new_n) = parse_hunk_numbers(lines[start]);
            rows.push(pad_line(
                Line::from(Span::styled(
                    truncate(lines[start], bw.saturating_sub(2)),
                    Style::new().fg(t.mute).bg(t.panel),
                )),
                bw,
                panel,
            ));
            let mut shown = 0usize;
            for raw in &lines[start + 1..] {
                if shown >= 14 {
                    break;
                }
                if raw.starts_with("@@") {
                    break;
                }
                let (num, sign, body, kind) = if let Some(rest) = raw.strip_prefix('+') {
                    let n = new_n;
                    new_n += 1;
                    (n, "+", rest, 1)
                } else if let Some(rest) = raw.strip_prefix('-') {
                    let n = old_n;
                    old_n += 1;
                    (n, "-", rest, 2)
                } else if let Some(rest) = raw.strip_prefix(' ') {
                    let n = new_n;
                    new_n += 1;
                    old_n += 1;
                    (n, " ", rest, 0)
                } else {
                    continue;
                };
                shown += 1;
                rows.push(diff_row(t, bw, num, sign, body, kind));
            }
        }
    }
    if !rendered {
        // Synthesize from edit args (old_text → new_text).
        let old = call.args.get("old_text").and_then(Value::as_str);
        let new = call
            .args
            .get("new_text")
            .or_else(|| call.args.get("content"))
            .and_then(Value::as_str);
        if old.is_none() && new.is_none() {
            return None;
        }
        let path = call.args.get("path").and_then(Value::as_str).unwrap_or("");
        let base = path.rsplit('/').next().unwrap_or(path);
        rows.push(pad_line(
            Line::from(Span::styled(
                truncate(&format!("@@ edit {base} @@"), bw.saturating_sub(2)),
                Style::new().fg(t.mute).bg(t.panel),
            )),
            bw,
            panel,
        ));
        if let Some(old_text) = old {
            for (i, line) in old_text.lines().take(6).enumerate() {
                rows.push(diff_row(t, bw, i + 1, "-", line, 2));
            }
        }
        if let Some(new_text) = new {
            for (i, line) in new_text.lines().take(6).enumerate() {
                rows.push(diff_row(t, bw, i + 1, "+", line, 1));
            }
        }
    }
    if rows.is_empty() { None } else { Some(rows) }
}

fn diff_row(t: &Theme, bw: usize, num: usize, sign: &str, body: &str, kind: u8) -> Line<'static> {
    let inner_w = bw.saturating_sub(2 + 4 + 1).max(4); // indent + number + sign
    let text = truncate(body, inner_w);
    let fg = match kind {
        1 => t.mint,
        2 => t.rose,
        _ => t.text,
    };
    let line = Line::from(vec![
        Span::styled(format!("  {num:>4} "), Style::new().fg(t.mute).bg(t.panel)),
        Span::styled(format!("{sign}{text}"), Style::new().fg(fg).bg(t.panel)),
    ]);
    pad_line(line, bw, Style::new().bg(t.panel))
}

/// Parse `@@ -a[,b] +c[,d] @@` into (old_start, new_start).
fn parse_hunk_numbers(header: &str) -> (usize, usize) {
    let nums: Vec<usize> = header
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    match nums.len() {
        0 => (1, 1),
        1 => (nums[0], nums[0]),
        2 => (nums[0], nums[1]),
        _ => (nums[0], nums[2]),
    }
}

// ─────────────────────────────────────────────
// Markdown → logical lines (pulldown-cmark)
// ─────────────────────────────────────────────

/// Parse markdown into logical (unwrapped) lines. `width` is the node
/// content width and only bounds code-block truncation/padding and
/// rules; [`node`] wraps everything else behind the rail.
pub fn markdown_lines(t: &Theme, text: &str, width: usize) -> Vec<Line<'static>> {
    use pulldown_cmark::{Options, Parser};

    let mut md = Md::new(t, width);
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for event in Parser::new_ext(text, options) {
        md.event(event);
    }
    md.flush();
    while matches!(md.lines.last(), Some(l) if l.spans.is_empty()) {
        md.lines.pop();
    }
    md.lines
}

struct Md<'a> {
    t: &'a Theme,
    width: usize,
    lines: Vec<Line<'static>>,
    segs: Vec<(String, Style)>,
    bold: usize,
    italic: usize,
    strike: usize,
    heading: Option<u8>,
    code: Option<Vec<String>>,
    code_lang: Option<String>,
    list_counter: Vec<Option<u64>>,
    item_continuations: Vec<Vec<Span<'static>>>,
    quote: usize,
    pending_first: Option<Vec<Span<'static>>>,
    pending_cont: Option<Vec<Span<'static>>>,
    table: Option<MdTable>,
}

#[derive(Default)]
struct MdTable {
    alignments: Vec<pulldown_cmark::Alignment>,
    header: Option<Vec<String>>,
    rows: Vec<Vec<String>>,
    current_row: Vec<String>,
    current_cell: Option<String>,
    in_header: bool,
}

impl<'a> Md<'a> {
    fn new(t: &'a Theme, width: usize) -> Self {
        Self {
            t,
            width: width.max(4),
            lines: Vec::new(),
            segs: Vec::new(),
            bold: 0,
            italic: 0,
            strike: 0,
            heading: None,
            code: None,
            code_lang: None,
            list_counter: Vec::new(),
            item_continuations: Vec::new(),
            quote: 0,
            pending_first: None,
            pending_cont: None,
            table: None,
        }
    }

    fn event(&mut self, event: pulldown_cmark::Event<'_>) {
        use pulldown_cmark::{Event, Tag};

        if self.table.is_some() {
            self.table_event(event);
            return;
        }

        match event {
            Event::Start(Tag::Table(alignments)) => {
                self.flush();
                self.table = Some(MdTable {
                    alignments,
                    ..MdTable::default()
                });
            }
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(s) => self.segs.push((s.to_string(), self.style())),
            Event::Code(s) => self
                .segs
                .push((s.to_string(), Style::new().fg(self.t.cyan))),
            Event::InlineMath(s) | Event::DisplayMath(s) => self
                .segs
                .push((s.to_string(), Style::new().fg(self.t.mint))),
            Event::SoftBreak => self.segs.push((" ".into(), self.style())),
            Event::HardBreak => self.segs.push(("\n".into(), self.style())),
            Event::Rule => {
                self.flush();
                self.lines.push(Line::from(Span::styled(
                    "─".repeat(self.width.clamp(1, 72)),
                    Style::new().fg(self.t.line),
                )));
                self.lines.push(Line::raw(""));
            }
            Event::FootnoteReference(s) => self
                .segs
                .push((format!("[{s}]"), Style::new().fg(self.t.mute))),
            Event::TaskListMarker(done) => {
                let marker = if done { "✓ " } else { "○ " };
                self.segs
                    .push((marker.to_string(), Style::new().fg(self.t.mute)));
            }
            _ => {}
        }
    }

    fn table_event(&mut self, event: pulldown_cmark::Event<'_>) {
        use pulldown_cmark::{Event, Tag, TagEnd};

        if matches!(event, Event::End(TagEnd::Table)) {
            if let Some(table) = self.table.take() {
                self.render_table(table);
            }
            return;
        }
        let Some(table) = &mut self.table else {
            return;
        };
        match event {
            Event::Start(Tag::TableHead) => {
                table.in_header = true;
                table.current_row.clear();
            }
            Event::Start(Tag::TableRow) => {
                table.in_header = false;
                table.current_row.clear();
            }
            Event::Start(Tag::TableCell) => table.current_cell = Some(String::new()),
            Event::Text(text) | Event::Code(text) => {
                if let Some(cell) = &mut table.current_cell {
                    cell.push_str(&text);
                }
            }
            Event::InlineMath(text) | Event::DisplayMath(text) | Event::Html(text) => {
                if let Some(cell) = &mut table.current_cell {
                    cell.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(cell) = &mut table.current_cell
                    && !cell.ends_with(' ')
                {
                    cell.push(' ');
                }
            }
            Event::TaskListMarker(done) => {
                if let Some(cell) = &mut table.current_cell {
                    cell.push_str(if done { "✓ " } else { "○ " });
                }
            }
            Event::End(TagEnd::TableCell) => {
                table.current_row.push(
                    table
                        .current_cell
                        .take()
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                );
            }
            Event::End(TagEnd::TableHead) | Event::End(TagEnd::TableRow) => {
                if table.current_row.is_empty() {
                    return;
                }
                let row = std::mem::take(&mut table.current_row);
                if table.in_header && table.header.is_none() {
                    table.header = Some(row);
                } else {
                    table.rows.push(row);
                }
                table.in_header = false;
            }
            _ => {}
        }
    }

    fn render_table(&mut self, table: MdTable) {
        let cols = table
            .alignments
            .len()
            .max(table.header.as_ref().map_or(0, Vec::len))
            .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
        if cols == 0 {
            return;
        }

        // A boxed table needs one visible cell column plus separators.
        // On narrow terminals render each row as labeled fields instead.
        if self.width < cols.saturating_mul(4).saturating_add(1) {
            self.render_stacked_table(table, cols);
            return;
        }

        let mut natural = vec![1usize; cols];
        if let Some(header) = &table.header {
            for (i, cell) in header.iter().enumerate().take(cols) {
                natural[i] = natural[i].max(text_width(cell));
            }
        }
        for row in &table.rows {
            for (i, cell) in row.iter().enumerate().take(cols) {
                natural[i] = natural[i].max(text_width(cell));
            }
        }

        let text_budget = self.width.saturating_sub(cols.saturating_mul(3) + 1);
        let mut widths = vec![1usize; cols];
        for _ in cols..text_budget {
            let Some(index) = (0..cols)
                .filter(|i| widths[*i] < natural[*i])
                .max_by_key(|i| natural[*i].saturating_sub(widths[*i]))
            else {
                break;
            };
            widths[index] += 1;
        }

        self.lines
            .push(table_border(&widths, '┌', '┬', '┐', self.t.line));
        if let Some(header) = &table.header {
            self.lines.push(table_row(
                header,
                &widths,
                &table.alignments,
                Style::new().fg(self.t.violet).add_modifier(Modifier::BOLD),
                self.t.line,
            ));
            self.lines
                .push(table_border(&widths, '├', '┼', '┤', self.t.line));
        }
        for row in &table.rows {
            self.lines.push(table_row(
                row,
                &widths,
                &table.alignments,
                Style::new().fg(self.t.text),
                self.t.line,
            ));
        }
        self.lines
            .push(table_border(&widths, '└', '┴', '┘', self.t.line));
        self.lines.push(Line::raw(""));
    }

    fn render_stacked_table(&mut self, table: MdTable, cols: usize) {
        let Some(header) = table.header else {
            for (row_index, row) in table.rows.iter().enumerate() {
                self.lines
                    .push(stacked_table_row(row, None, cols, row_index, self.t));
            }
            self.lines.push(Line::raw(""));
            return;
        };

        self.lines.push(Line::from(Span::styled(
            format!("Table · {}", header.join(" / ")),
            Style::new().fg(self.t.violet).add_modifier(Modifier::BOLD),
        )));
        for (row_index, row) in table.rows.iter().enumerate() {
            self.lines.push(stacked_table_row(
                row,
                Some(&header),
                cols,
                row_index,
                self.t,
            ));
        }
        self.lines.push(Line::raw(""));
    }

    const fn style(&self) -> Style {
        let mut s = Style::new().fg(self.t.text);
        if self.bold > 0 {
            s = s.add_modifier(Modifier::BOLD);
        }
        if self.italic > 0 {
            s = s.add_modifier(Modifier::ITALIC);
        }
        if self.strike > 0 {
            s = s.add_modifier(Modifier::CROSSED_OUT);
        }
        if let Some(level) = self.heading {
            s = s
                .fg(if level <= 1 {
                    self.t.violet
                } else {
                    self.t.cyan
                })
                .add_modifier(Modifier::BOLD);
        }
        s
    }

    fn quote_prefix(&self) -> Vec<Span<'static>> {
        (0..self.quote)
            .map(|_| Span::styled("│ ".to_string(), Style::new().fg(self.t.mute)))
            .collect()
    }

    fn start(&mut self, tag: pulldown_cmark::Tag) {
        use pulldown_cmark::Tag::*;
        match tag {
            Paragraph => {
                if self.pending_first.is_none() {
                    let prefix = self
                        .item_continuations
                        .last()
                        .cloned()
                        .unwrap_or_else(|| self.paragraph_prefix());
                    self.pending_first = Some(prefix.clone());
                    self.pending_cont = Some(prefix);
                }
            }
            Heading { level, .. } => {
                self.heading = Some(match level {
                    pulldown_cmark::HeadingLevel::H1 => 1,
                    pulldown_cmark::HeadingLevel::H2 => 2,
                    pulldown_cmark::HeadingLevel::H3 => 3,
                    pulldown_cmark::HeadingLevel::H4 => 4,
                    pulldown_cmark::HeadingLevel::H5 => 5,
                    pulldown_cmark::HeadingLevel::H6 => 6,
                });
            }
            Strong => self.bold += 1,
            Emphasis => self.italic += 1,
            Strikethrough => self.strike += 1,
            BlockQuote(_) => {
                self.flush();
                self.quote += 1;
            }
            CodeBlock(kind) => {
                self.flush();
                self.code = Some(Vec::new());
                self.code_lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().map(str::to_string)
                    }
                    pulldown_cmark::CodeBlockKind::Indented => None,
                };
            }
            List(start) => self.list_counter.push(start),
            Item => {
                let nesting = self.list_counter.len().saturating_sub(1);
                let mut first = self.quote_prefix();
                if nesting > 0 {
                    first.push(Span::raw("  ".repeat(nesting)));
                }
                let marker = match self.list_counter.last_mut() {
                    Some(Some(n)) => {
                        let marker = format!("{n}. ");
                        *n += 1;
                        marker
                    }
                    Some(None) => "• ".into(),
                    None => String::new(),
                };
                first.push(Span::styled(marker.clone(), Style::new().fg(self.t.violet)));
                let mut continuation = self.quote_prefix();
                if nesting > 0 {
                    continuation.push(Span::raw("  ".repeat(nesting)));
                }
                continuation.push(Span::raw(" ".repeat(text_width(&marker))));
                self.item_continuations.push(continuation.clone());
                self.pending_first = Some(first);
                self.pending_cont = Some(continuation);
            }
            Table(_) => {}
            TableCell | TableHead | TableRow => {}
            _ => {}
        }
    }

    fn end(&mut self, tag: pulldown_cmark::TagEnd) {
        use pulldown_cmark::TagEnd::*;
        match tag {
            Paragraph => {
                self.flush();
                self.lines.push(Line::raw(""));
            }
            Heading(_) => {
                self.flush();
                self.heading = None;
                self.lines.push(Line::raw(""));
            }
            Strong => self.bold = self.bold.saturating_sub(1),
            Emphasis => self.italic = self.italic.saturating_sub(1),
            Strikethrough => self.strike = self.strike.saturating_sub(1),
            BlockQuote(_) => {
                self.quote = self.quote.saturating_sub(1);
            }
            CodeBlock => {
                // Drain any fenced text collected in `segs` first.
                self.flush();
                if let Some(lines) = self.code.take() {
                    self.lines.extend(render_code_block(
                        self.t,
                        &lines,
                        self.code_lang.take().as_deref(),
                        self.width,
                    ));
                }
            }
            List(_) => {
                self.list_counter.pop();
            }
            Item => {
                self.flush();
                self.item_continuations.pop();
            }
            TableCell | TableRow | TableHead | Table => {}
            _ => {}
        }
    }

    fn flush(&mut self) {
        if let Some(code) = &mut self.code {
            // Text events inside a fence arrived while `code` was Some:
            // they were routed to `segs` by the Text handler — collect.
            if !self.segs.is_empty() {
                let joined: String = self.segs.iter().map(|(s, _)| s.as_str()).collect();
                code.extend(joined.lines().map(str::to_string));
                self.segs.clear();
            }
            return;
        }
        if self.segs.is_empty() {
            self.pending_first = None;
            return;
        }
        let mut first_prefix = self.pending_first.take().unwrap_or_default();
        if first_prefix.is_empty() {
            first_prefix = self.paragraph_prefix();
        }
        let cont_prefix = self
            .pending_cont
            .take()
            .or_else(|| self.item_continuations.last().cloned())
            .unwrap_or_else(|| self.paragraph_prefix());
        // Split hard lines (explicit breaks); each becomes one logical
        // line. Wrapping happens later, behind the thread rail.
        let mut hard: Vec<Vec<(String, Style)>> = vec![Vec::new()];
        for (text, style) in self.segs.drain(..) {
            for (i, part) in text.split('\n').enumerate() {
                if i > 0 {
                    hard.push(Vec::new());
                }
                if !part.is_empty() {
                    hard.last_mut().unwrap().push((part.to_string(), style));
                }
            }
        }
        for (i, segs) in hard.into_iter().enumerate() {
            let prefix: Vec<Span<'static>> = if i == 0 {
                std::mem::take(&mut first_prefix)
            } else {
                cont_prefix.clone()
            };
            self.lines
                .extend(wrap_segments(&segs, self.width, &prefix, &cont_prefix));
        }
    }

    fn paragraph_prefix(&self) -> Vec<Span<'static>> {
        let mut prefix = self.quote_prefix();
        prefix.push(Span::raw("  ".to_string()));
        prefix
    }
}

fn render_code_block(
    t: &Theme,
    lines: &[String],
    language: Option<&str>,
    width: usize,
) -> Vec<Line<'static>> {
    let shown = lines.len().min(CODE_PREVIEW_LINES);
    let omitted = lines.len().saturating_sub(shown);
    let max_line_width = lines
        .iter()
        .take(shown)
        .map(|line| text_width(line))
        .max()
        .unwrap_or(0);
    let lang_width = language.map_or(0, text_width);
    let block_width = max_line_width
        .max(lang_width.saturating_add(4))
        .saturating_add(4)
        .clamp(width.min(4), width.max(4));

    if block_width < 8 {
        let mut out = lines
            .iter()
            .take(shown)
            .map(|line| {
                Line::from(Span::styled(
                    truncate_cells(line, block_width),
                    Style::new().fg(t.cyan),
                ))
            })
            .collect::<Vec<_>>();
        if omitted > 0 {
            out.push(Line::from(Span::styled(
                format!("… {omitted} more lines"),
                Style::new().fg(t.mute).add_modifier(Modifier::ITALIC),
            )));
        }
        out.push(Line::raw(""));
        return out;
    }

    let inner_width = block_width.saturating_sub(4);
    let border_style = Style::new().fg(t.cyan);
    let code_style = Style::new().fg(t.text).bg(t.panel);
    let mut top = String::from("╭");
    let top_inner = block_width.saturating_sub(2);
    let label = language
        .map(|lang| truncate_cells(lang, top_inner.saturating_sub(3)))
        .filter(|lang| !lang.is_empty());
    if let Some(label) = label {
        let shown_label = format!("─ {label} ");
        let used = text_width(&shown_label).min(top_inner);
        top.push_str(&shown_label);
        top.push_str(&"─".repeat(top_inner.saturating_sub(used)));
    } else {
        top.push_str(&"─".repeat(top_inner));
    }
    top.push('╮');

    let mut out = vec![Line::from(Span::styled(top, border_style))];
    for line in lines.iter().take(shown) {
        let body = truncate_cells(line, inner_width);
        let padding = inner_width.saturating_sub(text_width(&body));
        out.push(Line::from(vec![
            Span::styled("│ ".to_string(), border_style),
            Span::styled(format!("{body}{}", " ".repeat(padding)), code_style),
            Span::styled(" │".to_string(), border_style),
        ]));
    }
    if omitted > 0 {
        let note = format!("… {omitted} more lines");
        let note = truncate_cells(&note, inner_width);
        let padding = inner_width.saturating_sub(text_width(&note));
        out.push(Line::from(vec![
            Span::styled("│ ".to_string(), border_style),
            Span::styled(
                format!("{note}{}", " ".repeat(padding)),
                Style::new()
                    .fg(t.mute)
                    .bg(t.panel)
                    .add_modifier(Modifier::ITALIC),
            ),
            Span::styled(" │".to_string(), border_style),
        ]));
    }
    out.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(block_width.saturating_sub(2))),
        border_style,
    )));
    out.push(Line::raw(""));
    out
}

fn table_border(
    widths: &[usize],
    left: char,
    middle: char,
    right: char,
    color: Color,
) -> Line<'static> {
    let mut line = String::new();
    line.push(left);
    for (index, width) in widths.iter().enumerate() {
        line.push_str(&"─".repeat(width.saturating_add(2)));
        line.push(if index + 1 == widths.len() {
            right
        } else {
            middle
        });
    }
    Line::from(Span::styled(line, Style::new().fg(color)))
}

fn table_row(
    cells: &[String],
    widths: &[usize],
    alignments: &[pulldown_cmark::Alignment],
    cell_style: Style,
    border_color: Color,
) -> Line<'static> {
    let mut spans = Vec::with_capacity(widths.len().saturating_mul(3) + 1);
    let border_style = Style::new().fg(border_color);
    for (index, width) in widths.iter().enumerate() {
        spans.push(Span::styled("│ ".to_string(), border_style));
        let text = cells.get(index).map_or("", String::as_str);
        let text = truncate_cells(text, *width);
        let padding = width.saturating_sub(text_width(&text));
        let alignment = alignments
            .get(index)
            .copied()
            .unwrap_or(pulldown_cmark::Alignment::None);
        let (left, right) = match alignment {
            pulldown_cmark::Alignment::Right => (padding, 0),
            pulldown_cmark::Alignment::Center => (padding / 2, padding - padding / 2),
            pulldown_cmark::Alignment::Left | pulldown_cmark::Alignment::None => (0, padding),
        };
        spans.push(Span::styled(
            format!("{}{}{}", " ".repeat(left), text, " ".repeat(right)),
            cell_style,
        ));
        spans.push(Span::styled(" ".to_string(), border_style));
    }
    spans.push(Span::styled("│".to_string(), border_style));
    Line::from(spans)
}

fn stacked_table_row(
    cells: &[String],
    header: Option<&[String]>,
    cols: usize,
    row_index: usize,
    t: &Theme,
) -> Line<'static> {
    let mut spans = vec![Span::styled(
        if row_index == 0 { "• " } else { "  " },
        Style::new().fg(t.violet),
    )];
    for index in 0..cols {
        if index > 0 {
            spans.push(Span::styled("  ·  ".to_string(), Style::new().fg(t.mute)));
        }
        let label = header
            .and_then(|labels| labels.get(index))
            .map(String::as_str)
            .unwrap_or("value");
        spans.push(Span::styled(
            format!("{label}: "),
            Style::new().fg(t.mute).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            cells.get(index).cloned().unwrap_or_default(),
            Style::new().fg(t.text),
        ));
    }
    Line::from(spans)
}

fn truncate_cells(text: &str, width: usize) -> String {
    if text_width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let content_width = width.saturating_sub(1);
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let char_width = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if used.saturating_add(char_width) > content_width {
            break;
        }
        out.push(ch);
        used += char_width;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod markdown_tests {
    use super::*;
    use crate::tui::theme::NIGHT;

    fn plain(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    #[test]
    fn fenced_code_shows_ten_lines_then_a_hidden_line_count() {
        let body = (1..=14)
            .map(|n| format!("let item_{n} = {n};"))
            .collect::<Vec<_>>()
            .join("\n");
        let markdown = format!("```rust\n{body}\n```");
        let rendered = markdown_lines(&NIGHT, &markdown, 60)
            .iter()
            .map(plain)
            .collect::<Vec<_>>()
            .join("\n");

        for n in 1..=10 {
            assert!(
                rendered.contains(&format!("let item_{n} = {n};")),
                "{rendered}"
            );
        }
        assert!(!rendered.contains("let item_11"), "{rendered}");
        assert!(!rendered.contains("let item_14"), "{rendered}");
        assert!(rendered.contains("4 more lines"), "{rendered}");
        assert!(rendered.contains("rust"), "{rendered}");
    }

    #[test]
    fn paragraphs_are_indented_and_separated() {
        let lines = markdown_lines(&NIGHT, "First paragraph.\n\nSecond paragraph.", 60);
        assert!(plain(&lines[0]).starts_with("  First paragraph."));
        assert!(plain(&lines[1]).is_empty());
        assert!(plain(&lines[2]).starts_with("  Second paragraph."));
    }

    #[test]
    fn table_uses_a_box_when_it_fits() {
        let markdown = "| Name | Status |\n| :--- | ---: |\n| worker | ready |";
        let rendered = markdown_lines(&NIGHT, markdown, 40)
            .iter()
            .map(plain)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("┌"), "{rendered}");
        assert!(rendered.contains("│ Name"), "{rendered}");
        assert!(rendered.contains("worker"), "{rendered}");
        assert!(rendered.contains("ready"), "{rendered}");
    }

    #[test]
    fn narrow_table_uses_labeled_rows() {
        let markdown = "| Name | Status |\n| --- | --- |\n| worker | ready |";
        let rendered = markdown_lines(&NIGHT, markdown, 8)
            .iter()
            .map(plain)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("Table · Name / Status"), "{rendered}");
        assert!(rendered.contains("Name: worker"), "{rendered}");
        assert!(rendered.contains("Status: ready"), "{rendered}");
    }

    #[test]
    fn wrapped_bullet_continuations_keep_their_indent() {
        let rows = markdown_lines(
            &NIGHT,
            "- one long bullet item that wraps to a second line",
            12,
        );
        let mut rendered = Vec::new();
        let app = App::default();
        node(
            &mut rendered,
            &app,
            "◆",
            NIGHT.mint,
            NIGHT.line,
            &rows,
            15,
            false,
        );
        let text = rendered.iter().map(plain).collect::<Vec<_>>();
        assert!(text.iter().any(|line| line.contains("• one")), "{text:?}");
        assert!(
            text.iter().any(|line| line.starts_with("│    ")),
            "continuation indent missing: {text:?}"
        );
    }
}
