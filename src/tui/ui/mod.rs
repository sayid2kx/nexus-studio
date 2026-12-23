//! Screen composition: header / body / footer shell, home vs session
//! body, sidebar split, and dialog overlays.

pub mod composer;
pub mod dialog;
pub mod footer;
pub mod header;
pub mod home;
pub mod sidebar;
pub mod transcript;
pub mod widgets;
pub mod workbench;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, BorderType, Borders};
use ratatui::Frame;

use crate::tui::app::App;

pub fn draw(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let area = f.area();
    f.render_widget(Block::default().style(Style::new().bg(t.bg)), area);

    // Header/footer are 2 rows: one text row + one hairline border row.
    let chunks = Layout::vertical([
        Constraint::Length(2),
        Constraint::Fill(1),
        Constraint::Length(2),
    ])
    .split(area);
    let (header_area, body, footer_area) = (chunks[0], chunks[1], chunks[2]);
    header::draw(f, header_area, app);

    let suggestions = app.suggestions();
    // Cap at 8 so the longest value lists (7 modes, 8 commands) stay fully
    // visible while arrowing through them.
    let sugg_h = if suggestions.is_empty() || app.busy || !app.permissions.is_empty() {
        0
    } else {
        suggestions.len().min(8) as u16
    };
    let home = app.is_home() && app.permissions.is_empty();

    if !app.permissions.is_empty() {
        let approval_h = if app
            .permissions
            .front()
            .is_some_and(|request| request.preview.is_some())
        {
            7
        } else {
            6
        };
        let [workspace, approval] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(approval_h)]).areas(body);
        draw_workspace(f, workspace, app);
        dialog::draw_permission(f, approval, app);
    } else {
        let cols = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(sugg_h),
            Constraint::Length(composer::composer_height()),
        ])
        .split(body);
        if home {
            home::draw(f, cols[0], app);
        } else {
            draw_workspace(f, cols[0], app);
        }
        if sugg_h > 0 {
            let cw = if home {
                composer_width(body.width, true)
            } else {
                body.width
            };
            let cx = body.x + (body.width.saturating_sub(cw)) / 2;
            let srect = Rect {
                x: cx,
                width: cw,
                ..cols[1]
            };
            composer::draw_suggestions(f, srect, app, &suggestions);
        }
        let cw = if home {
            composer_width(body.width, true)
        } else {
            body.width
        };
        let cx = body.x + (body.width.saturating_sub(cw)) / 2;
        composer::draw(
            f,
            Rect {
                x: cx,
                width: cw,
                ..cols[2]
            },
            app,
        );
    }

    footer::draw(f, footer_area, app);

    if app.palette_open {
        dialog::draw_palette(f, area, app);
    }
}

fn draw_workspace(f: &mut Frame, area: Rect, app: &App) {
    let show_workbench =
        app.is_build_mode() && !app.is_home() && app.sidebar_visible && area.width >= 84;
    if show_workbench {
        let [conversation, workbench_area] =
            Layout::horizontal([Constraint::Percentage(42), Constraint::Percentage(58)])
                .areas(area);
        draw_conversation(f, conversation, app);
        workbench::draw(f, workbench_area, app);
        return;
    }

    let show_sidebar = !app.is_build_mode() && app.sidebar_visible && area.width >= 100;
    let main_area = if show_sidebar {
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(26)]).areas::<2>(area)[0]
    } else {
        area
    };
    draw_conversation(f, main_area, app);
    if show_sidebar {
        let side =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(26)]).areas::<2>(area)[1];
        sidebar::draw(f, side, app);
    }
}

fn draw_conversation(f: &mut Frame, area: Rect, app: &App) {
    let t = &app.theme;
    let block = Block::default()
        .title(" CONVERSATION ")
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::new().fg(t.line))
        .style(Style::new().bg(t.bg));
    let inner = block.inner(area);
    f.render_widget(block, area);
    transcript::draw(f, inner, app);
}

fn composer_width(body_width: u16, home: bool) -> u16 {
    if home {
        ((body_width as u32 * 9 / 10) as u16)
            .clamp(44, 140)
            .min(body_width)
    } else {
        body_width
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{App, CommandItem, PermissionView, STARTERS};
    use crate::types::{HistoryItem, Message, Role, ToolCallEntry, ToolStatus};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use serde_json::json;

    fn render(app: &App, w: u16, h: u16) -> String {
        let backend = TestBackend::new(w, h);
        let mut term = Terminal::new(backend).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        let buf = term.backend().buffer().clone();
        let area = buf.area();
        let mut out = String::new();
        for y in 0..area.height {
            let mut line = String::new();
            for x in 0..area.width {
                line.push_str(buf[(x, y)].symbol());
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    fn home_app() -> App {
        let mut a = App::default();
        a.cwd = "~/work/nexus-rs".into();
        a.branch = Some("main".into());
        a
    }

    fn session_app() -> App {
        let mut a = App::default();
        a.cwd = "/home/x/work/nexus-rs".into();
        a.branch = Some("main".into());
        a.session_title = "Fix busy-latch TOCTOU".into();
        a.tokens_used = 41_234;
        a.context_window = 131_072;
        a.busy = true;
        a.thinking = true;
        a.history = vec![
            HistoryItem::Message(Message::new(
                Role::User,
                "Fix the TOCTOU in handlers_settings.rs: claim the latch first.",
            )),
            HistoryItem::Message({
                let mut m = Message::new(Role::Assistant, "");
                let mut edit = ToolCallEntry::call(
                    "edit_file",
                    json!({"path": "src/web/handlers_settings.rs"}),
                );
                edit.status = ToolStatus::Done;
                edit.output = Some(
                    "@@ -23,6 +23,11 @@\n-    if state.busy() { return conflict(); }\n+    let _guard = state.claim_busy().ok_or_else(conflict)?;\n     let cfg = state.settings.write().await;"
                        .into(),
                );
                m.tool_calls = vec![edit];
                m
            }),
        ];
        a.draft = "Claiming the latch first closes the race; now updating the tests".into();
        a
    }

    #[test]
    fn home_at_100_cols() {
        insta::assert_snapshot!(render(&home_app(), 100, 40));
    }

    #[test]
    fn home_at_140_cols() {
        insta::assert_snapshot!(render(&home_app(), 140, 44));
    }

    #[test]
    fn session_at_100_cols() {
        insta::assert_snapshot!(render(&session_app(), 100, 40));
    }

    #[test]
    fn session_at_140_cols() {
        insta::assert_snapshot!(render(&session_app(), 140, 44));
    }

    #[test]
    fn permission_dialog_at_100_cols() {
        let mut a = session_app();
        a.permissions.push_back(PermissionView {
            id: "p1".into(),
            tool: "run_command".into(),
            action: "run command".into(),
            target: "cargo test settings".into(),
            preview: None,
        });
        insta::assert_snapshot!(render(&a, 100, 40));
    }

    #[test]
    fn starters_match_the_design_labels() {
        let labels: Vec<&str> = STARTERS.iter().map(|(l, _, _)| *l).collect();
        assert_eq!(
            labels,
            vec![
                "Build a feature",
                "Design a system",
                "Find a root cause",
                "Write documentation"
            ]
        );
        let _ = CommandItem {
            id: "x".into(),
            description: String::new(),
            syntax: "/x".into(),
        };
    }
}
