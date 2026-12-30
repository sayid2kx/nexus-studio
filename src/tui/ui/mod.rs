//! Screen composition: margin-wrapped thread body, composer slot,
//! and a one-line footer. Home renders its own block (composer
//! inline); an open permission prompt hides the composer — the
//! prompt lives in the thread. Overlays: `^K` palette.

pub mod composer;
pub mod dialog;
pub mod footer;
pub mod home;
pub mod transcript;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin};
use ratatui::style::Style;
use ratatui::widgets::Block;

use crate::tui::app::App;

pub fn draw(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().fg(t.text).bg(t.bg)), area);
    let inner = area.inner(Margin::new(2, 1));

    let [body, footer] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);

    let suggestions = app.suggestions();
    let home = app.is_home() && app.permissions.is_empty() && app.pending_question.is_none();
    let sugg_h = if suggestions.is_empty() || app.busy || !app.permissions.is_empty() || home {
        0
    } else {
        (suggestions.len().min(8) as u16).min(
            body.height
                .saturating_sub(composer::composer_height(app, body.width)),
        )
    };

    if !app.permissions.is_empty() {
        // Permission owns the bottom of the thread; no composer.
        transcript::draw(f, body, app);
    } else if home {
        home::draw(f, body, app, &suggestions);
    } else {
        let comp_h = composer::composer_height(app, body.width);
        let [thread, sugg, comp] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(sugg_h),
            Constraint::Length(comp_h),
        ])
        .areas(body);
        transcript::draw(f, thread, app);
        if sugg_h > 0 {
            composer::draw_suggestions(f, sugg, app, &suggestions);
        }
        composer::draw(f, comp, app);
    }

    footer::draw(f, footer, app);

    if app.palette_open {
        dialog::draw_palette(f, area, app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{App, CommandItem, PermissionView};
    use crate::types::{HistoryItem, Message, Role, ToolCallEntry, ToolStatus};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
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
    fn short_terminal_keeps_home_input_modes_and_quick_commands_visible() {
        let s = render(&home_app(), 80, 12);
        assert!(s.contains("◆ nexus"), "wordmark:\n{s}");
        assert!(s.contains("~/work/nexus-rs"), "workspace:\n{s}");
        assert!(s.contains("Describe a task"), "composer:\n{s}");
        assert!(s.contains("build"), "mode selector:\n{s}");
        assert!(
            s.contains("/resume") && s.contains("/init") && s.contains("/help"),
            "quick commands:\n{s}"
        );
    }

    #[test]
    fn short_terminal_keeps_selected_slash_suggestion_in_view() {
        let mut a = home_app();
        a.composer = "/".into();
        a.cursor = 1;
        a.commands = (0..8)
            .map(|i| CommandItem {
                id: format!("cmd{i}"),
                description: format!("command {i}"),
                syntax: format!("/cmd{i}"),
            })
            .collect();
        a.sugg_index = 7;

        let s = render(&a, 80, 12);
        assert!(s.contains("/cmd7"), "selected suggestion:\n{s}");
        assert!(!s.contains("/cmd0"), "list scrolls to selection:\n{s}");
        assert!(s.contains("enter complete"), "suggestion key help:\n{s}");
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
    fn welcome_shows_the_design_home_screen() {
        let s = render(&home_app(), 100, 40);
        assert!(s.contains("◆ nexus"), "wordmark:\n{s}");
        assert!(s.contains("What are we building today?"));
        assert!(s.contains("~/work/nexus-rs"));
        assert!(s.contains("main"));
        assert!(s.contains("model:"));
        assert!(s.contains("Describe a task, or type / for commands"));
        assert!(s.contains("build"), "build pill:\n{s}");
        assert!(s.contains("/resume"), "quick commands:\n{s}");
        assert!(s.contains("continue last session"));
        assert!(s.contains("tab: switch mode"));
        assert!(s.contains("ctrl+c: quit"));
    }

    #[test]
    fn thread_shows_rail_tools_diff_and_steer_box() {
        let s = render(&session_app(), 140, 44);
        assert!(s.contains("○  Fix the TOCTOU"), "user node:\n{s}");
        assert!(s.contains("◆    Claim"), "draft node glyph:\n{s}");
        assert!(s.contains("edit"), "tool row:\n{s}");
        assert!(s.contains("handlers_settings.rs"));
        assert!(s.contains("+1 -1"), "diffstat note:\n{s}");
        assert!(s.contains("│"), "rail:\n{s}");
        assert!(
            s.contains("Type to steer while nexus works"),
            "steer placeholder:\n{s}"
        );
        assert!(s.contains("context 31%"), "footer context:\n{s}");
        assert!(s.contains("flash lite"), "active model:\n{s}");
        assert!(s.contains("esc stop"));
    }

    #[test]
    fn permission_node_matches_the_design_strip() {
        let mut a = session_app();
        a.permissions.push_back(PermissionView {
            id: "p1".into(),
            tool: "run_command".into(),
            action: "run command".into(),
            target: "rm -rf dist node_modules && bun install".into(),
            preview: Some("Deletes 2 folders, then downloads packages.".into()),
        });
        let s = render(&a, 140, 44);
        assert!(s.contains("▲"), "permission glyph:\n{s}");
        assert!(s.contains("nexus needs your OK to run this"));
        assert!(s.contains("$ rm -rf dist"));
        assert!(s.contains("Risk:"));
        assert!(s.contains("Allow once"));
        assert!(s.contains("Always allow this exact command here"));
        assert!(s.contains("Edit the command"));
        assert!(s.contains("No, and tell nexus what to do instead"));
        assert!(s.contains("↑↓ move"));
        assert!(s.contains("esc cancel"));
    }

    #[test]
    fn finished_turn_shows_done_summary_footer() {
        let mut a = session_app();
        a.busy = false;
        a.thinking = false;
        a.draft.clear();
        let mut assistant = Message::new(Role::Assistant, "Fixed. All 12 tests pass.");
        assistant.total_ms = Some(14_000);
        let mut read = ToolCallEntry::call("read_file", json!({"path": "src/cart.ts"}));
        read.status = ToolStatus::Done;
        let mut edit = ToolCallEntry::call("edit_file", json!({"path": "src/cart.ts"}));
        edit.status = ToolStatus::Done;
        assistant.tool_calls = vec![read, edit];
        a.history.push(HistoryItem::Message(assistant));
        let s = render(&a, 140, 44);
        assert!(s.contains("done in 14s"), "done summary:\n{s}");
        assert!(s.contains("1 file read"));
        assert!(s.contains("1 edited"));
        assert!(s.contains("/undo reverts the edit"));
        assert!(s.contains("Changes"), "changes node:\n{s}");
        assert!(s.contains("≡"), "changes glyph:\n{s}");
    }

    #[test]
    fn long_answer_scrolls_back_to_its_start() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers as Km};

        let mut body = String::from("STARTMARKER");
        for i in 0..30 {
            body.push_str(&format!("\n\nfiller line {i}"));
        }
        body.push_str("\n\nENDMARKER");
        let mut a = App::default();
        a.history = vec![
            HistoryItem::Message(Message::new(Role::User, "give me the long version")),
            HistoryItem::Message(Message::new(Role::Assistant, body)),
        ];

        let tail = render(&a, 100, 24);
        assert!(
            tail.contains("ENDMARKER"),
            "starts pinned to the tail:\n{tail}"
        );
        assert!(
            !tail.contains("STARTMARKER"),
            "start is above the fold:\n{tail}"
        );

        for _ in 0..3 {
            a.on_key(KeyEvent::new(KeyCode::PageUp, Km::NONE));
        }
        let scrolled = render(&a, 100, 24);
        assert!(
            scrolled.contains("STARTMARKER"),
            "page-ups reach the start:\n{scrolled}"
        );
        assert!(
            scrolled.contains("scrolled"),
            "footer offers the way back:\n{scrolled}"
        );

        a.on_key(KeyEvent::new(KeyCode::End, Km::CONTROL));
        let back = render(&a, 100, 24);
        assert!(
            back.contains("ENDMARKER"),
            "ctrl+end returns to the tail:\n{back}"
        );
        assert!(
            !back.contains("scrolled"),
            "scroll hint clears at the tail:\n{back}"
        );
    }

    #[test]
    fn command_items_construct() {
        let _ = CommandItem {
            id: "x".into(),
            description: String::new(),
            syntax: "/x".into(),
        };
    }
}
