//! Transcript: user/assistant/system messages, live thinking + draft,
//! tool rows with right-aligned metadata, diff blocks, and command
//! output previews. Assistant text renders through pulldown-cmark.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;
use serde_json::Value;

use crate::tui::app::{App, truncate};
use crate::tui::theme::Theme;
use crate::tui::ui::widgets::{framed_lines, inset, pad_line, text_width, wrap_plain, wrap_segments};
use crate::types::{HistoryItem, Message, Role, ToolCallEntry, ToolStatus};

pub fn draw(f: &mut Frame, area: Rect, app: &App) {
    let inner = inset(area, 2, 1);
    let width = inner.width as usize;
    let lines = build_lines(app, width.max(1));
    let total = lines.len();
    let visible = inner.height as usize;
    let scroll = total.saturating_sub(visible) as u16;
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

fn arrow(app: &App) -> &'static str {
    if app.glyphs.hex == "⬡" {
        "▸"
    } else {
        ">"
    }
}

pub fn build_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let t = &app.theme;
    let mut out: Vec<Line<'static>> = Vec::new();
    for item in &app.history {
        match item {
            HistoryItem::Welcome(_) => {}
            HistoryItem::Message(msg) => {
                push_message(&mut out, app, msg, width);
                out.push(Line::raw(""));
            }
        }
    }
    // Live turn tail: thinking, tools, then the streaming draft.
    if app.thinking && app.draft.is_empty() && app.tools.is_empty() {
        let secs = app.turn_elapsed().as_secs();
        out.push(Line::from(vec![
            Span::styled(format!("{} ", arrow(app)), Style::new().fg(t.mute)),
            Span::styled(
                format!("thinking · {secs}s"),
                Style::new().fg(t.mute),
            ),
        ]));
        if !app.thought.is_empty() {
            let first = truncate(app.thought.lines().next().unwrap_or(""), 90);
            out.push(Line::from(Span::styled(
                format!("  {first}"),
                Style::new().fg(t.mute).add_modifier(Modifier::ITALIC),
            )));
        }
        out.push(Line::raw(""));
    }
    for call in &app.tools {
        push_tool(&mut out, app, call, width);
    }
    if !app.draft.is_empty() {
        out.push(Line::raw(""));
        out.push(Line::from(Span::styled(
            "nexus",
            Style::new().fg(t.violet).add_modifier(Modifier::BOLD),
        )));
        let mut md = markdown_lines(t, &app.draft, width);
        if let Some(last) = md.last_mut() {
            last.spans.push(Span::styled(
                app.glyphs.cursor.to_string(),
                Style::new().fg(t.violet),
            ));
        }
        out.extend(md);
    }
    out
}

fn push_message(out: &mut Vec<Line<'static>>, app: &App, msg: &Message, width: usize) {
    let t = &app.theme;
    match msg.role {
        Role::User => {
            out.push(Line::from(Span::styled(
                "you",
                Style::new().fg(t.cyan).add_modifier(Modifier::BOLD),
            )));
            out.extend(wrap_plain(&msg.content, Style::new().fg(t.text), width));
        }
        Role::Assistant => {
            out.push(Line::from(Span::styled(
                "nexus",
                Style::new().fg(t.violet).add_modifier(Modifier::BOLD),
            )));
            if !msg.content.trim().is_empty() {
                out.extend(markdown_lines(t, &msg.content, width));
            }
            for call in &msg.tool_calls {
                out.push(Line::raw(""));
                push_tool(out, app, call, width);
            }
        }
        Role::System => {
            out.extend(wrap_plain(
                &msg.content,
                Style::new().fg(t.mute),
                width,
            ));
        }
    }
}

fn push_tool(out: &mut Vec<Line<'static>>, app: &App, call: &ToolCallEntry, width: usize) {
    out.extend(tool_row_lines(app, call, width));
    if let Some(diff) = diff_block_lines(app, call, width) {
        out.extend(diff);
    }
    if call.name == "run_command"
        && let Some(output) = &call.output
    {
        let clean = crate::utils::tool_output::sanitize_tool_bytes(output);
        let mut shown = 0;
        for line in clean.lines() {
            if shown >= 2 {
                break;
            }
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            shown += 1;
            out.push(Line::from(Span::styled(
                format!("    {}", truncate(line, width.saturating_sub(4).max(1))),
                Style::new().fg(t_mute(app)),
            )));
        }
    }
}

fn t_mute(app: &App) -> ratatui::style::Color {
    app.theme.mute
}

/// Display verb for a tool name (`run_command` → `bash`).
pub fn tool_display_name(name: &str) -> &str {
    match name {
        "read_file" => "read",
        "write_file" => "write",
        "edit_file" => "edit",
        "run_command" => "bash",
        "search_files" => "search",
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

fn tool_row_lines(app: &App, call: &ToolCallEntry, width: usize) -> Vec<Line<'static>> {
    let t = &app.theme;
    let (glyph, glyph_color) = match call.status {
        ToolStatus::Done => (app.glyphs.check.to_string(), t.mint),
        ToolStatus::Running => (
            app.glyphs.spinner(app.spinner).to_string(),
            t.amber,
        ),
        ToolStatus::Error => (app.glyphs.cross.to_string(), t.rose),
        ToolStatus::Awaiting => (app.glyphs.waiting.to_string(), t.amber),
        ToolStatus::Pending => (app.glyphs.circle.to_string(), t.mute),
    };
    let name = tool_display_name(&call.name).to_string();
    let meta = tool_meta(app, call);
    let meta_w: usize = meta.iter().map(|s| text_width(&s.content)).sum();

    let fixed = 2 + text_width(&name) + 2; // glyph+space, name, gap
    let target_avail = width
        .saturating_sub(fixed + meta_w + if meta_w > 0 { 2 } else { 0 })
        .max(1);
    let target = truncate(&tool_target(call), target_avail);

    let mut spans: Vec<Span<'static>> = vec![
        Span::styled(glyph, Style::new().fg(glyph_color)),
        Span::raw(" "),
        Span::styled(name, Style::new().fg(t.cyan)),
        Span::raw("  "),
        Span::styled(target, Style::new().fg(t.text)),
    ];
    let used: usize = spans.iter().map(|s| text_width(&s.content)).sum();
    if meta_w > 0 && used + 2 + meta_w <= width {
        let pad = width - used - meta_w;
        spans.push(Span::raw(" ".repeat(pad)));
        spans.extend(meta);
    }
    vec![Line::from(spans)]
}

fn tool_meta(app: &App, call: &ToolCallEntry) -> Vec<Span<'static>> {
    let t = &app.theme;
    let mute = Style::new().fg(t.mute);
    match call.name.as_str() {
        "read_file" => {
            let n = call
                .output
                .as_deref()
                .map(|o| o.lines().count())
                .unwrap_or(0);
            if n > 0 {
                vec![Span::styled(format!("L1-{n}"), mute)]
            } else {
                Vec::new()
            }
        }
        "grep" => {
            let n = call
                .output
                .as_deref()
                .map(|o| o.lines().filter(|l| !l.trim().is_empty()).count())
                .unwrap_or(0);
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
        "run_command" => match call.duration_ms {
            Some(ms) => vec![Span::styled(
                fmt_duration(ms),
                Style::new().fg(if call.status == ToolStatus::Running {
                    t.amber
                } else {
                    t.mute
                }),
            )],
            None if call.status == ToolStatus::Running => {
                vec![Span::styled(fmt_duration(elapsed_ms(call)), Style::new().fg(t.amber))]
            }
            None => Vec::new(),
        },
        _ => match call.duration_ms {
            Some(ms) => vec![Span::styled(fmt_duration(ms), mute)],
            None => Vec::new(),
        },
    }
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
    let old = call.args.get("old_text").and_then(Value::as_str).unwrap_or("");
    let new = call
        .args
        .get("new_text")
        .or_else(|| call.args.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("");
    (
        new.lines().count(),
        old.lines().count(),
    )
}

/// Diff block under an edit tool row, when usable diff data exists.
fn diff_block_lines(app: &App, call: &ToolCallEntry, width: usize) -> Option<Vec<Line<'static>>> {
    let t = &app.theme;
    let bw = width.saturating_sub(4).clamp(20, 96);
    let mut rows: Vec<Line<'static>> = Vec::new();

    let from_output = call.output.as_deref().map(|o| {
        crate::utils::tool_output::sanitize_tool_bytes(o)
    });
    let mut rendered = false;
    if let Some(text) = &from_output {
        let lines: Vec<&str> = text.lines().collect();
        if let Some(start) = lines.iter().position(|l| l.starts_with("@@")) {
            rendered = true;
            let (mut old_n, mut new_n) = parse_hunk_numbers(lines[start]);
            rows.push(Line::from(Span::styled(
                truncate(lines[start], bw - 4),
                Style::new().fg(t.mute),
            )));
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
        rows.push(Line::from(Span::styled(
            format!("@@ edit {base} @@"),
            Style::new().fg(t.mute),
        )));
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
    if rows.is_empty() {
        return None;
    }
    let _ = rendered;
    Some(framed_lines(
        rows,
        bw,
        Style::new().fg(t.line),
        Style::new().bg(t.panel),
    ))
}

fn diff_row(t: &Theme, bw: usize, num: usize, sign: &str, body: &str, kind: u8) -> Line<'static> {
    let inner_w = bw.saturating_sub(2 + 4 + 1).max(4); // border + number + sign
    let text = truncate(body, inner_w);
    let (bg, fg) = match kind {
        1 => (t.add_bg, t.mint),
        2 => (t.del_bg, t.rose),
        _ => (t.panel, t.text),
    };
    let style = Style::new().bg(bg);
    let line = Line::from(vec![
        Span::styled(format!("{num:>4} "), Style::new().fg(t.mute).bg(bg)),
        Span::styled(format!("{sign}{text}"), Style::new().fg(fg).bg(bg)),
    ]);
    pad_line(line, bw.saturating_sub(2), style)
}

/// Parse `@@ -a[,b] +c[,d] @@` into (old_start, new_start).
fn parse_hunk_numbers(header: &str) -> (usize, usize) {
    let nums: Vec<usize> = header
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    // nums: [old_start, old_count?, new_start, new_count?] or with counts omitted.
    match nums.len() {
        0 => (1, 1),
        1 => (nums[0], nums[0]),
        2 => (nums[0], nums[1]),
        _ => (nums[0], nums[2]),
    }
}

// ─────────────────────────────────────────────
// Markdown → spans (pulldown-cmark)
// ─────────────────────────────────────────────

pub fn markdown_lines(t: &Theme, text: &str, width: usize) -> Vec<Line<'static>> {
    use pulldown_cmark::{Event, Parser};

    let mut md = Md::new(t, width);
    for event in Parser::new(text) {
        match event {
            Event::Start(tag) => md.start(tag),
            Event::End(tag) => md.end(tag),
            Event::Text(s) => md.segs.push((s.to_string(), md.style())),
            Event::Code(s) => md.segs.push((
                s.to_string(),
                Style::new().fg(t.cyan),
            )),
            Event::InlineMath(s) | Event::DisplayMath(s) => {
                md.segs.push((s.to_string(), Style::new().fg(t.mint)))
            }
            Event::SoftBreak => md.segs.push((" ".into(), md.style())),
            Event::HardBreak => md.segs.push(("\n".into(), md.style())),
            Event::Rule => {
                md.flush();
                md.lines.push(Line::from(Span::styled(
                    "─".repeat(width.max(1)),
                    Style::new().fg(t.line),
                )));
            }
            Event::FootnoteReference(s) => {
                md.segs.push((format!("[{s}]"), Style::new().fg(t.mute)))
            }
            Event::TaskListMarker(done) => {
                let g = if done { "✓" } else { "○" };
                md.segs.push((format!("{g} "), Style::new().fg(t.mute)));
            }
            _ => {}
        }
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
    list_counter: Vec<Option<u64>>,
    quote: usize,
    pending_first: Option<Vec<Span<'static>>>,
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
            list_counter: Vec::new(),
            quote: 0,
            pending_first: None,
        }
    }

    fn style(&self) -> Style {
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
                .fg(if level <= 1 { self.t.violet } else { self.t.cyan })
                .add_modifier(Modifier::BOLD);
        }
        s
    }

    fn quote_prefix(&self) -> Vec<Span<'static>> {
        (0..self.quote)
            .map(|_| Span::styled("│ ", Style::new().fg(self.t.mute)))
            .collect()
    }

    fn start(&mut self, tag: pulldown_cmark::Tag) {
        use pulldown_cmark::Tag::*;
        match tag {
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
            CodeBlock(_) => {
                self.flush();
                self.code = Some(Vec::new());
            }
            List(start) => self.list_counter.push(start),
            Item => {
                let mut first = self.quote_prefix();
                match self.list_counter.last_mut() {
                    Some(Some(n)) => {
                        first.push(Span::styled(
                            format!("{n}. "),
                            Style::new().fg(self.t.violet),
                        ));
                        *n += 1;
                    }
                    Some(None) => {
                        first.push(Span::styled("• ", Style::new().fg(self.t.violet)));
                    }
                    None => {}
                }
                self.pending_first = Some(first);
            }
            TableCell => {}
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
                    for line in lines {
                        let s = Style::new().fg(self.t.text).bg(self.t.panel);
                        let l = Line::from(Span::styled(truncate(&line, self.width), s));
                        self.lines.push(pad_line(l, self.width, s));
                    }
                }
                self.lines.push(Line::raw(""));
            }
            List(_) => {
                self.list_counter.pop();
            }
            Item => self.flush(),
            TableCell => self.segs.push((" | ".into(), Style::new().fg(self.t.mute))),
            TableRow => self.flush(),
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
        let first_prefix = self.pending_first.take().unwrap_or_else(|| self.quote_prefix());
        let cont_prefix = self.quote_prefix();
        // Split hard lines (explicit breaks) before wrapping.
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
            let fp = if i == 0 { &first_prefix } else { &cont_prefix };
            self.lines
                .extend(wrap_segments(&segs, self.width, fp, &cont_prefix));
        }
    }
}
