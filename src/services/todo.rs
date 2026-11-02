//! Todo-list model (Claude `TodoWrite`-style task tracking).
//!
//! The model maintains a structured task list through the `todo_write`
//! control tool; this module owns the pure side: arg parsing/validation,
//! the canonical ack string, model-facing renders of the current state and
//! the plan-text → todos fallback decomposition used by `/go` when the
//! planning turn did not record a list itself.

use crate::types::{TodoItem, TodoStatus};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;

/// Hard cap on list size — keeps the checklist panel and the model prompts
/// bounded (a "todo list" past this size is a plan mistake, not a task list).
pub const MAX_TODOS: usize = 20;

/// Canonical replacement-capture ack (Claude TodoWrite wording).
pub const TODO_ACK: &str = "Todos have been modified successfully. Ensure that you continue using the \
     todo list to track your progress.";

/// Parse + validate a `todo_write` call's args into `TodoItem`s.
///
/// Shape (Claude TodoWrite): `todos: [{ content, status, activeForm? }]` —
/// the tool REPLACES the whole list, so at least one entry is required.
/// Unknown/missing `status` defaults to `pending`; missing `activeForm`
/// falls back to the imperative `content`. Never panics on malformed input —
/// a descriptive error string comes back for the model to retry correctly.
pub fn parse_todo_args(args: &Value) -> Result<Vec<TodoItem>, String> {
    let todos = match args.get("todos").and_then(Value::as_array) {
        Some(t) => t,
        None => {
            return Err("todo_write requires a `todos` array argument \
                        (each item: { content, status, activeForm })"
                .into());
        }
    };
    if todos.is_empty() {
        return Err("todo_write received an empty `todos` array — send the \
                    complete list you want active (at least one task)"
            .into());
    }
    if todos.len() > MAX_TODOS {
        return Err(format!(
            "todo_write received {} tasks — the harness keeps todo lists at \
             most {MAX_TODOS} items; merge or prune before sending.",
            todos.len()
        ));
    }
    let mut items: Vec<TodoItem> = Vec::with_capacity(todos.len());
    for (i, entry) in todos.iter().enumerate() {
        let content = entry
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if content.is_empty() {
            return Err(format!(
                "todo_write item {i} has an empty `content` — every task \
                 needs an imperative, verifiable statement"
            ));
        }
        let active_form = entry
            .get("activeForm")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(content)
            .to_string();
        let status = entry
            .get("status")
            .and_then(Value::as_str)
            .and_then(TodoStatus::parse);
        items.push(TodoItem {
            content: content.to_string(),
            active_form,
            status: status.unwrap_or(TodoStatus::Pending),
        });
    }
    Ok(items)
}

/// Compact model-facing render of the current list state — used inside the
/// per-task execution prompts so the model sees exactly what the harness
/// considers done / running / upcoming.
pub fn render_prompt_state(todos: &[TodoItem]) -> String {
    let mut s = String::with_capacity(todos.len() * 48 + 64);
    for (i, t) in todos.iter().enumerate() {
        s.push_str(&format!(
            "{}. [{}] {}\n",
            i + 1,
            t.status.as_str(),
            t.content
        ));
    }
    s.trim_end().to_string()
}

/// Fallback decomposition: pull numbered plan lines out of a plan text when
/// the planning turn did not record a todo list itself (`todos_from_plan`).
/// Lines `1. …` / `2) …` become pending tasks; enough for the "plan listed
/// its tasks as prose" shape. Returns a single synthetic task holding the
/// objective when nothing parses.
pub fn todos_from_plan(plan: &str, fallback_title: &str) -> Vec<TodoItem> {
    static NUMBERED: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^\s*(\d{1,2})[.)]\s+(.+?)\s*$").unwrap());
    let mut out: Vec<TodoItem> = Vec::new();
    for cap in NUMBERED.captures_iter(plan) {
        let text = cap.get(2).map(|m| m.as_str()).unwrap_or("").trim();
        if text.is_empty() || out.len() >= MAX_TODOS {
            continue;
        }
        out.push(TodoItem {
            content: text.to_string(),
            active_form: text.to_string(),
            status: TodoStatus::Pending,
        });
    }
    if out.is_empty() {
        out.push(TodoItem {
            content: fallback_title.trim().to_string(),
            active_form: fallback_title.trim().to_string(),
            status: TodoStatus::Pending,
        });
    }
    out
}

/// Harness enforcement helpers used by the `/go` plan executor: re-mark the
/// list it observes around a fixed task snapshot (the queue), so the UI row
/// states always match what the harness is actually working on.
pub fn with_pending(todos: &[TodoItem]) -> Vec<TodoItem> {
    todos
        .iter()
        .cloned()
        .map(|mut t| {
            t.status = TodoStatus::Pending;
            t
        })
        .collect()
}

/// `[pending] → [in_progress]` at `idx` (clamped) over an all-pending list.
pub fn with_running(todos: &[TodoItem], idx: usize) -> Vec<TodoItem> {
    let mut rows = with_pending(todos);
    if let Some(r) = rows.get_mut(idx) {
        r.status = TodoStatus::InProgress;
    }
    rows
}

/// Rows 0..=idx completed, `idx` in_progress... actually exactly one state
/// shift: after finishing task `idx`, everything at or below it reads
/// completed and the list goes quiet (the next task flips itself on).
pub fn with_through(todos: &[TodoItem], idx: usize) -> Vec<TodoItem> {
    let mut rows = with_pending(todos);
    for r in rows.iter_mut().take(idx + 1) {
        r.status = TodoStatus::Completed;
    }
    rows
}

/// True when every task is completed.
pub fn all_done(todos: &[TodoItem]) -> bool {
    !todos.is_empty() && todos.iter().all(|t| t.status == TodoStatus::Completed)
}

/// `n/m` completed-progress counter for panels and notices.
pub fn done_ratio(todos: &[TodoItem]) -> (usize, usize) {
    let total = todos.len();
    let done = todos
        .iter()
        .filter(|t| t.status == TodoStatus::Completed)
        .count();
    (done, total)
}

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_valid_full_shape() {
        let todos = parse_todo_args(&json!({
            "todos": [
                { "content": "Fix SSE parser", "status": "completed", "activeForm": "Fixing SSE parser" },
                { "content": "Add regression test", "status": "in_progress" },
                { "content": "Update changelog" }
            ]
        }))
        .expect("parses");
        assert_eq!(todos.len(), 3);
        assert_eq!(todos[0].status, TodoStatus::Completed);
        assert_eq!(todos[0].active_form, "Fixing SSE parser");
        assert_eq!(todos[1].status, TodoStatus::InProgress);
        // activeForm defaults to the imperative content.
        assert_eq!(todos[1].active_form, "Add regression test");
        // missing status → pending.
        assert_eq!(todos[2].status, TodoStatus::Pending);
    }

    #[test]
    fn parse_rejects_bad_shapes() {
        let e = parse_todo_args(&json!({})).unwrap_err();
        assert!(e.contains("`todos` array"), "{e}");

        let e = parse_todo_args(&json!({ "todos": [] })).unwrap_err();
        assert!(e.contains("empty"), "{e}");

        let e = parse_todo_args(&json!({ "todos": [{ "status": "completed" }] })).unwrap_err();
        assert!(e.contains("item 0"), "{e}");

        let e = parse_todo_args(&json!({ "todos": [{ "content": "  " }] })).unwrap_err();
        assert!(e.contains("item 0"), "{e}");

        // Unknown status value degrades to pending, not an error (lenient).
        let todos =
            parse_todo_args(&json!({ "todos": [{ "content": "x", "status": "banana" }] })).unwrap();
        assert_eq!(todos[0].status, TodoStatus::Pending);
    }

    #[test]
    fn parse_caps_list_size() {
        let items: Vec<Value> = (0..MAX_TODOS + 1)
            .map(|i| json!({ "content": format!("task {i}") }))
            .collect();
        let err = parse_todo_args(&json!({ "todos": items })).unwrap_err();
        assert!(err.contains("at most"), "{err}");
    }

    #[test]
    fn prompt_state_uses_bracket_statuses() {
        let todos = vec![
            TodoItem {
                content: "a".into(),
                active_form: "a".into(),
                status: TodoStatus::Completed,
            },
            TodoItem {
                content: "b".into(),
                active_form: "b".into(),
                status: TodoStatus::InProgress,
            },
            TodoItem {
                content: "c".into(),
                active_form: "c".into(),
                status: TodoStatus::Pending,
            },
        ];
        let s = render_prompt_state(&todos);
        assert_eq!(s, "1. [completed] a\n2. [in_progress] b\n3. [pending] c");
    }

    #[test]
    fn plan_decomposition_numbered_lines() {
        let plan = "Intro text\n\n## Plan\n1. Read the parser module\n2. Fix the null path\n3) Add tests\nNot a task\n\n10. Overflow stays a task";
        let todos = todos_from_plan(plan, "untitled");
        assert_eq!(todos.len(), 4, "3 + the overflow line");
        assert_eq!(todos[0].content, "Read the parser module");
        assert_eq!(todos[2].content, "Add tests");
        assert_eq!(todos[3].content, "Overflow stays a task");
        assert!(todos.iter().all(|t| t.status == TodoStatus::Pending));
        // `N.` with no separating space (e.g. "1.5x faster") is NOT a task
        // marker — the regex requires whitespace after the number.
        assert_eq!(
            todos_from_plan("1.5x faster than before\n2.Broken", "f").len(),
            1
        );
    }

    #[test]
    fn plan_decomposition_fallback_single_task() {
        let todos = todos_from_plan("no numbered items here", "Ship the feature");
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].content, "Ship the feature");
    }

    #[test]
    fn queue_state_shifts() {
        let base: Vec<TodoItem> = ["a", "b", "c"]
            .iter()
            .map(|c| TodoItem {
                content: (*c).into(),
                active_form: (*c).into(),
                status: TodoStatus::Pending,
            })
            .collect();
        assert_eq!(with_running(&base, 1)[1].status, TodoStatus::InProgress);
        assert_eq!(with_running(&base, 1)[0].status, TodoStatus::Pending);
        let through = with_through(&base, 1);
        assert_eq!(through[0].status, TodoStatus::Completed);
        assert_eq!(through[1].status, TodoStatus::Completed);
        assert_eq!(through[2].status, TodoStatus::Pending);
        // all_done semantics
        assert!(!all_done(&base));
        assert!(all_done(&with_through(&base, 2)));
        assert!(!all_done(&[]), "an empty list is never 'all done'");
        assert_eq!(done_ratio(&with_through(&base, 1)), (2, 3));
        assert_eq!(done_ratio(&with_through(&base, 2)), (3, 3));
    }
}
