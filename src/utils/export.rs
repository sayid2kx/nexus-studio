//! Multi-format conversation export engine.
//!
//! Formats active or stored chat sessions into clean Markdown, standalone
//! styled HTML, or machine-readable JSON for publishing, archiving, and review.

use crate::types::{Message, Role, StoredSession};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Markdown,
    Html,
    Json,
}

impl ExportFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "md" | "markdown" => Some(ExportFormat::Markdown),
            "html" | "web" => Some(ExportFormat::Html),
            "json" => Some(ExportFormat::Json),
            _ => None,
        }
    }

    pub fn file_extension(&self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Html => "html",
            ExportFormat::Json => "json",
        }
    }
}

/// Export a [`StoredSession`] into the requested format string.
pub fn export_stored_session(session: &StoredSession, format: ExportFormat) -> String {
    match format {
        ExportFormat::Markdown => export_to_markdown(&session.title, &session.messages),
        ExportFormat::Html => export_to_html(&session.title, &session.messages),
        ExportFormat::Json => serde_json::to_string_pretty(session).unwrap_or_default(),
    }
}

/// Format conversation messages into a clean, portable Markdown document.
pub fn export_to_markdown(title: &str, messages: &[Message]) -> String {
    let mut out = String::with_capacity(messages.len() * 512);
    out.push_str(&format!("# {title}\n\n"));
    out.push_str(&format!("*Exported from Nexus on {}*\n\n---\n\n", chrono::Utc::now().format("%Y-%m-%d %H:%M UTC")));

    for msg in messages {
        let role_label = match msg.role {
            Role::User => "👤 **User**",
            Role::Assistant => "◆ **Nexus**",
            Role::System => "⚙️ **System**",
        };
        let time = msg.timestamp.format("%H:%M:%S");
        out.push_str(&format!("### {role_label} · *{time}*\n\n"));

        if !msg.attachments.is_empty() {
            out.push_str("**Attachments:** ");
            for (i, att) in msg.attachments.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!("`{}` ({})", att.file_name, att.formatted_size));
            }
            out.push_str("\n\n");
        }

        out.push_str(&msg.content);
        out.push_str("\n\n");

        if !msg.tool_calls.is_empty() {
            out.push_str("<details><summary>🔧 Tool Calls (");
            out.push_str(&msg.tool_calls.len().to_string());
            out.push_str(")</summary>\n\n");
            for tc in &msg.tool_calls {
                out.push_str(&format!("- **`{}`** (status: `{:?}`)\n", tc.name, tc.status));
                if tc.name == "run_code"
                    && let Some(code) = tc.args.get("code").and_then(|v| v.as_str())
                {
                    let lang = tc
                        .args
                        .get("language")
                        .and_then(|v| v.as_str())
                        .unwrap_or("python");
                    let fence = safe_markdown_fence(code);
                    out.push_str(&format!("\n  {fence}{lang}\n{code}\n  {fence}\n\n"));
                } else if tc.name == "calc_eval"
                    && let Some(expr) = tc.args.get("expression").and_then(|v| v.as_str())
                {
                    out.push_str(&format!("  - *Expression*: `{expr}`\n"));
                } else if tc.name == "run_command"
                    && let Some(cmd) = tc.args.get("command").and_then(|v| v.as_str())
                {
                    out.push_str(&format!("  - *Command*: `{cmd}`\n"));
                }
                if let Some(output) = &tc.output
                    && matches!(tc.name.as_str(), "run_code" | "calc_eval")
                {
                    let fence = safe_markdown_fence(output);
                    out.push_str(&format!("\n  {fence}text\n{output}\n  {fence}\n\n"));
                }
                if let Some(err) = &tc.error {
                    out.push_str(&format!("  - *Error*: `{err}`\n"));
                }
            }
            out.push_str("</details>\n\n");
        }

        out.push_str("---\n\n");
    }

    out
}

/// Format conversation messages into a self-contained, standalone styled HTML file.
pub fn export_to_html(title: &str, messages: &[Message]) -> String {
    let mut out = String::with_capacity(messages.len() * 1024);
    out.push_str(r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>"#);
    out.push_str(&html_escape(title));
    out.push_str(r#" - Nexus</title>
<style>
  :root {
    --bg: #0d1117;
    --card: #161b22;
    --border: #30363d;
    --text: #e6edf3;
    --text-dim: #8b949e;
    --teal: #45e3c8;
    --violet: #b48cf2;
    --blue: #58a6ff;
  }
  body {
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif;
    background: var(--bg);
    color: var(--text);
    line-height: 1.6;
    max-width: 860px;
    margin: 0 auto;
    padding: 2rem 1rem;
  }
  h1 { font-size: 1.8rem; margin-bottom: 0.5rem; color: var(--text); }
  .meta { color: var(--text-dim); font-size: 0.85rem; margin-bottom: 2rem; border-bottom: 1px solid var(--border); padding-bottom: 1rem; }
  .turn { margin-bottom: 2rem; background: var(--card); border: 1px solid var(--border); border-radius: 12px; padding: 1.25rem; }
  .turn.user { border-left: 4px solid var(--blue); }
  .turn.assistant { border-left: 4px solid var(--violet); }
  .header { display: flex; justify-content: space-between; font-weight: 600; font-size: 0.9rem; margin-bottom: 0.75rem; }
  .header .role { color: var(--teal); }
  .header .time { color: var(--text-dim); font-weight: normal; font-size: 0.8rem; }
  .content { white-space: pre-wrap; font-size: 0.95rem; }
  code { font-family: ui-monospace, SFMono-Regular, Consolas, monospace; background: rgba(255,255,255,0.06); padding: 0.2em 0.4em; border-radius: 4px; font-size: 0.85em; }
</style>
</head>
<body>
<h1>"#);
    out.push_str(&html_escape(title));
    out.push_str("</h1>\n<div class=\"meta\">Exported from Nexus Workspace</div>\n");

    for msg in messages {
        let (role_class, role_name) = match msg.role {
            Role::User => ("user", "👤 User"),
            Role::Assistant => ("assistant", "◆ Nexus"),
            Role::System => ("system", "⚙️ System"),
        };
        out.push_str(&format!("<div class=\"turn {role_class}\">\n"));
        out.push_str(&format!(
            "  <div class=\"header\"><span class=\"role\">{}</span><span class=\"time\">{}</span></div>\n",
            role_name,
            msg.timestamp.format("%H:%M:%S")
        ));
        out.push_str("  <div class=\"content\">");
        out.push_str(&html_escape(&msg.content));
        out.push_str("</div>\n</div>\n");
    }

    out.push_str("</body>\n</html>");
    out
}

fn safe_markdown_fence(body: &str) -> &'static str {
    if body.contains("```") {
        "````"
    } else {
        "```"
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::GeminiModel;
    use crate::types::TaskMode;

    #[test]
    fn exports_session_to_markdown() {
        let session = StoredSession {
            id: "test1234".into(),
            title: "Test Session".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            token_count: 100,
            message_count: 2,
            messages: vec![
                Message::new(Role::User, "Hello from user"),
                Message::new(Role::Assistant, "Hello from assistant"),
            ],
        };

        let md = export_stored_session(&session, ExportFormat::Markdown);
        assert!(md.contains("# Test Session"));
        assert!(md.contains("Hello from user"));
        assert!(md.contains("Hello from assistant"));
    }

    #[test]
    fn exports_session_to_html() {
        let session = StoredSession {
            id: "test1234".into(),
            title: "HTML Session".into(),
            model: GeminiModel::FlashLiteLatest,
            mode: TaskMode::Code,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            token_count: 50,
            message_count: 1,
            messages: vec![Message::new(Role::User, "Code <test>")],
        };

        let html = export_stored_session(&session, ExportFormat::Html);
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("Code &lt;test&gt;"));
    }

    #[test]
    fn exports_run_code_source_and_output_in_markdown() {
        let mut tc = crate::types::ToolCallEntry::call(
            "run_code",
            serde_json::json!({
                "language": "python",
                "code": "print(sum(range(10)))",
            }),
        );
        tc.status = crate::types::ToolStatus::Done;
        tc.output = Some("Language: python (python3)\nExit code: 0\n\n--- stdout ---\n45".into());

        let mut msg = Message::new(Role::Assistant, "The sum is 45.");
        msg.tool_calls.push(tc);

        let md = export_to_markdown("Math", &[msg]);
        assert!(md.contains("python\nprint(sum(range(10)))"));
        assert!(md.contains("45"));
    }
}
