//! Todo-list panel (Claude `TodoWrite` checklist rendering).
//!
//! A compact, pure render of the model-maintained task list shown in the
//! dynamic zone while at least one task is still open (`all_done` → hidden):
//!
//! ```text
//!  📋 Tasks · 2/4 done
//!  ▸ Fixing SSE parser null handling      ← in_progress (activeForm, bold)
//!    ✓ Design the structured message      ← completed (dim)
//!    □ Add regression tests               ← pending
//! ```
//!
//! One line per task, capped at [`TODO_PANEL_MAX_ROWS`] with a `+N more`
//! footer — a task list past that size would squeeze the streaming body.

use crate::types::TodoItem;
use ratatui::text::Line;
use crate::ui::tool_group::{sp, truncate_w};
use crate::ui::theme::{colors, symbols};

/// Visible rows before the `+N more` collapse (in_progress first priority
/// keeps the working row always visible).
pub const TODO_PANEL_MAX_ROWS: usize = 8;

/// Pure checklist render. Callers hide the panel when the list is empty or
/// entirely complete — rendering stays stateless.
pub fn render_todo_panel(todos: &[TodoItem], width: usize) -> Vec<Line<'static>> {
    render_todo_panel_capped(todos, width, TODO_PANEL_MAX_ROWS)
}

/// Configurable row-budget variant (tests hit both).
pub fn render_todo_panel_capped(
    todos: &[TodoItem],
    width: usize,
    max_rows: usize,
) -> Vec<Line<'static>> {
    if todos.is_empty() {
        return Vec::new();
    }
    let (done, total) = crate::services::todo::done_ratio(todos);
    let mut out: Vec<Line<'static>> = Vec::with_capacity(max_rows + 3);
    out.push(Line::from(vec![
        sp(" ", colors::TEXT_MUTED, false, false),
        sp("📋 Tasks", colors::PRIMARY, true, false),
        sp(
            format!(" · {done}/{total} done"),
            colors::TEXT_MUTED,
            false,
            true,
        ),
    ]));

    // Row priority for the visible window: the working row leads, then
    // visible-order pending rows, completed rows last (they carry the least
    // new information).
    let order: Vec<usize> = {
        let mut idx: Vec<usize> = (0..todos.len()).collect();
        idx.sort_by_key(|&i| match todos[i].status {
            crate::types::TodoStatus::InProgress => 0,
            crate::types::TodoStatus::Pending => 1,
            crate::types::TodoStatus::Completed => 2,
        });
        idx
    };

    let budget = width.saturating_sub(6);
    for (shown, &i) in order.iter().enumerate() {
        let todo = &todos[i];
        let text = match todo.status {
            crate::types::TodoStatus::InProgress => todo.active_form.clone(),
            _ => todo.content.clone(),
        };
        if shown >= max_rows {
            out.push(Line::from(vec![
                sp(" ".repeat(4), colors::TEXT_MUTED, false, false),
                sp(
                    format!(
                        "{} {more} more tasks",
                        symbols::ELLIPSIS,
                        more = todos.len() - shown
                    ),
                    colors::TEXT_MUTED,
                    false,
                    true,
                ),
            ]));
            break;
        }
        let row = match todo.status {
            crate::types::TodoStatus::InProgress => Line::from(vec![
                sp(" ", colors::TEXT_MUTED, false, false),
                sp(format!("{} ", symbols::ARROW), colors::SECONDARY, true, false),
                sp(
                    truncate_w(&text, budget),
                    colors::TEXT,
                    true,
                    false,
                ),
            ]),
            crate::types::TodoStatus::Completed => Line::from(vec![
                sp(" ".repeat(2), colors::TEXT_MUTED, false, false),
                sp(symbols::CHECK, colors::SUCCESS, false, false),
                sp(
                    format!(" {}", truncate_w(&text, budget)),
                    colors::TEXT_MUTED,
                    false,
                    true,
                ),
            ]),
            crate::types::TodoStatus::Pending => Line::from(vec![
                sp(" ".repeat(2), colors::TEXT_MUTED, false, false),
                sp(symbols::SQUARE_SMALL, colors::TEXT_MUTED, false, false),
                sp(
                    format!(" {}", truncate_w(&text, budget)),
                    colors::TEXT_DIM,
                    false,
                    false,
                ),
            ]),
        };
        out.push(row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TodoStatus;

    fn todos_fixture() -> Vec<TodoItem> {
        vec![
            TodoItem {
                content: "Design the structured message".into(),
                active_form: "Designing the structured message".into(),
                status: TodoStatus::Completed,
            },
            TodoItem {
                content: "Fix SSE parser null handling".into(),
                active_form: "Fixing SSE parser null handling".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "Add regression tests".into(),
                active_form: "Adding regression tests".into(),
                status: TodoStatus::Pending,
            },
        ]
    }

    fn text_of(lines: &[Line<'static>]) -> String {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.clone()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn header_shows_progress_ratio() {
        let body = text_of(&render_todo_panel(&todos_fixture(), 80));
        assert!(body.contains("📋 Tasks · 1/3 done"), "{body}");
    }

    #[test]
    fn working_row_leads_with_active_form() {
        let lines = render_todo_panel(&todos_fixture(), 80);
        // Row right after the header is the in_progress task (priority sort).
        let second: String = lines[1].spans.iter().map(|s| s.content.clone()).collect();
        assert!(second.contains("▸ Fixing SSE parser null handling"), "{second}");
        // Completed rows show the check + original content (dimmed).
        let body = text_of(&lines);
        assert!(body.contains("✓ Design the structured message"), "{body}");
        assert!(body.contains("□ Add regression tests"), "{body}");
    }

    #[test]
    fn empty_list_renders_nothing() {
        assert!(render_todo_panel(&[], 80).is_empty());
    }

    #[test]
    fn cap_folds_with_more_tasks_footer() {
        let many: Vec<TodoItem> = (0..12)
            .map(|i| TodoItem {
                content: format!("task {i}"),
                active_form: format!("task {i}"),
                status: TodoStatus::Pending,
            })
            .collect();
        let body = text_of(&render_todo_panel_capped(&many, 80, 4));
        assert!(body.contains("… 8 more tasks"), "{body}");
        // The 5th row (first hidden one) is folded away.
        assert!(!body.contains("task 4\n"), "{body}");
    }
}
