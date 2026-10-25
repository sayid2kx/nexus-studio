//! Autonomous goal banner (port of `GoalDisplay.tsx`).
//!
//! The TS component wraps everything in an Ink `Box` with a round border
//! (`borderColor: colors.primary`, `paddingX: 1`, `marginY: 1`). ratatui
//! borders cannot be attached to a bare line vector, so `render_goal_display`
//! emits the border rows itself (round corners, primary color), the outer
//! blank lines from `marginY`, and interior content clamped to the TS
//! `interiorWidth = Math.max(20, terminalWidth - 6)`.
//!
//! The stub signature carries no clock parameter, so the spinner row uses the
//! frame at `now_ms = 0`; integrators who want the ticking version call
//! [`render_goal_display_with_tick`] — the same pure function of time.

use ratatui::style::Color;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::types::{GoalState, GoalStatus, StepStatus, ToolStatus};
use crate::ui::tool_group::{sp, spinner_frame, truncate_w};
use crate::ui::theme::{colors, symbols};

/// Steps' inner working statuses (TS `isWorking`).
fn is_working(status: GoalStatus) -> bool {
    matches!(
        status,
        GoalStatus::Planning | GoalStatus::Running | GoalStatus::Verifying
    )
}

fn status_text(status: GoalStatus) -> &'static str {
    match status {
        GoalStatus::Idle => "IDLE",
        GoalStatus::Planning => "PLANNING",
        GoalStatus::Running => "RUNNING",
        GoalStatus::Verifying => "VERIFYING",
        GoalStatus::Completed => "COMPLETED",
        GoalStatus::Failed => "FAILED",
        GoalStatus::Aborted => "ABORTED",
    }
}

/// Interior content width of the round border + paddingX 1 each side
/// (TS: `interiorWidth = Math.max(20, terminalWidth - 6)`).
fn interior_width(width: usize) -> usize {
    width.saturating_sub(6).max(20)
}

fn spans_w(spans: &[Span<'static>]) -> usize {
    spans.iter().map(|s| s.content.as_ref().width()).sum()
}

fn right_pad(n: usize) -> Span<'static> {
    sp(" ".repeat(n), colors::PRIMARY, false, false)
}

/// Wrap interior `content` spans in the vertical border, padding the middle
/// to `interior` columns: `│ <content><pad>│`.
fn border_row(mut content: Vec<Span<'static>>, interior: usize) -> Line<'static> {
    let pad = interior.saturating_sub(spans_w(&content));
    if pad > 0 {
        content.push(right_pad(pad));
    }
    let mut spans: Vec<Span<'static>> = Vec::with_capacity(content.len() + 2);
    spans.push(sp("│ ", colors::PRIMARY, false, false));
    spans.extend(content);
    spans.push(sp("│", colors::PRIMARY, false, false));
    Line::from(spans)
}

/// Two-column interior row (TS `justifyContent="space-between"`): `left`
/// flush-left, `right` flush-right after a 1-column gap (paddingLeft 1).
fn border_two_col(mut left: Vec<Span<'static>>, right: Vec<Span<'static>>, interior: usize) -> Line<'static> {
    let lw = spans_w(&left);
    let rw = spans_w(&right);
    let pad = interior.saturating_sub(lw + rw + 1).saturating_sub(
        // left never eats the gap: oversize lefts are truncated text rows,
        // which simply overflow (backend clips) as in Ink wrap mode.
        0,
    );
    if pad > 0 {
        left.push(right_pad(pad));
    }
    left.push(sp(" ", colors::PRIMARY, false, false));
    left.extend(right);
    border_row(left, interior)
}

/// Divider titled `Milestones` (port of `Divider.tsx` with `width` given):
/// 3 dashes, space, bold title, space, dashes to the effective width.
fn divider_milestones(interior: usize) -> Vec<Span<'static>> {
    let title = "Milestones";
    // TS: right = max(0, effectiveWidth - left(3) - title.length - 2)
    let right = interior.saturating_sub(3 + 1 + title.len() + 1);
    vec![
        sp("─".repeat(3), colors::BORDER_DIM, false, false),
        sp(" ", colors::BORDER_DIM, false, false),
        sp(title, colors::BORDER_DIM, true, false),
        sp(format!(" {}", "─".repeat(right)), colors::BORDER_DIM, false, false),
    ]
}

/// Pure renderer of `GoalDisplay.tsx`.
/// The wall clock only affects the spinner glyph; `now_ms = 0` pins `⠋`.
pub fn render_goal_display(state: &GoalState, width: usize) -> Vec<Line<'static>> {
    render_goal_display_with_tick(state, width, 0)
}

/// Same render with the spinner derived from `now_ms` (dots interval 80 ms).
pub fn render_goal_display_with_tick(
    state: &GoalState,
    width: usize,
    now_ms: u64,
) -> Vec<Line<'static>> {
    let working = is_working(state.status);
    let interior = interior_width(width);

    let mut out: Vec<Line<'static>> = Vec::with_capacity(state.steps.len() + 10);
    out.push(Line::from(Vec::<Span<'static>>::new())); // marginY 1

    // Round border top.
    out.push(Line::from(vec![sp(
        format!("╭{}╮", "─".repeat(interior)),
        colors::PRIMARY,
        false,
        false,
    )]));

    // ── Title Row ──
    // Left: `🎯 GOAL ` + objective · Right: `[Iteration i/max · Step s/n]`
    let steps_len = state.steps.len().max(1) as u32;
    let step_num = (state.current_step_index + 1).min(steps_len as usize) as u32;
    let right_text = format!(
        "[Iteration {}/{} · Step {}/{}]",
        state.iteration, state.max_iterations, step_num, steps_len
    );
    const PREFIX: &str = "🎯 GOAL ";
    let right_w = right_text.chars().count() + 1; // paddingLeft 1 on the right box
    let objective =
        truncate_w(&state.objective, interior.saturating_sub(PREFIX.chars().count() + right_w));
    out.push(border_two_col(
        vec![
            sp(PREFIX, colors::PRIMARY_BRIGHT, true, false),
            sp(objective, colors::TEXT, true, false),
        ],
        vec![sp(right_text, colors::ACCENT, true, false)],
        interior,
    ));

    // ── Current Action Row ── `[⠋ ]Status: RUNNING  •  <action>`
    const LABEL: &str = "Status: ";
    let sep = format!("  {}  ", symbols::BULLET_SM);
    let action_budget = interior
        .saturating_sub(if working { 2 } else { 0 }) // spinner glyph + space
        .saturating_sub(LABEL.chars().count() + sep.chars().count());
    let action = truncate_w(&state.current_action, action_budget.max(4));
    let mut act: Vec<Span<'static>> = Vec::with_capacity(6);
    if working {
        act.push(sp(
            format!("{} ", spinner_frame(now_ms)),
            colors::PRIMARY_BRIGHT,
            false,
            false,
        ));
    }
    act.push(sp(LABEL, colors::TEXT_DIM, false, false));
    act.push(sp(status_text(state.status), colors::ACCENT_BRIGHT, false, false));
    act.push(sp(sep, colors::TEXT_DIM, false, false));
    act.push(sp(action, colors::TEXT_DIM, false, false));
    out.push(border_row(act, interior));

    // ── Running Tools Row ──
    let running_tools: Vec<&str> = state
        .active_tool_calls
        .iter()
        .filter(|t| t.status == ToolStatus::Running)
        .map(|t| t.name.as_str())
        .collect();
    if !running_tools.is_empty() {
        let text = format!("Running: {}", running_tools.join(", "));
        out.push(border_row(
            vec![sp(truncate_w(&text, interior), colors::PRIMARY, false, true)],
            interior,
        ));
    }

    // ── Milestones Checklist ──
    if !state.steps.is_empty() {
        out.push(Line::from(Vec::<Span<'static>>::new())); // marginY 1 top
        out.push(border_row(divider_milestones(interior), interior));
        for (idx, step) in state.steps.iter().enumerate() {
            let (icon, icon_color, text_bold, text_color): (&str, Color, bool, Color) =
                match step.status {
                    StepStatus::Completed => (symbols::CHECK, colors::SUCCESS, false, colors::TEXT_DIM),
                    StepStatus::Running => (symbols::TRIANGLE, colors::PRIMARY_BRIGHT, true, colors::TEXT),
                    StepStatus::Failed => (symbols::CROSS, colors::ERROR, false, colors::ERROR),
                    StepStatus::Pending => {
                        (symbols::CIRCLE_SMALL, colors::TEXT_MUTED, false, colors::TEXT_DIM)
                    }
                };
            let icon_w = icon.width();
            let numbered = truncate_w(
                &format!("{}. {}", idx + 1, step.title),
                interior.saturating_sub(1 + icon_w + 1), // paddingLeft 1 + icon + gap
            );
            out.push(border_row(
                vec![
                    right_pad(1), // paddingLeft 1
                    sp(format!("{icon} "), icon_color, true, false),
                    sp(numbered, text_color, text_bold, false),
                ],
                interior,
            ));
        }
        out.push(Line::from(Vec::<Span<'static>>::new())); // marginY 1 bottom
    }

    // ── Footer / Abort Hint (right aligned) ──
    if working {
        const FOOT: &str = "Press [Esc] to cancel goal";
        out.push(border_two_col(
            vec![sp(FOOT, colors::TEXT_MUTED, false, true)],
            Vec::new(),
            interior,
        ));
    }

    // Round border bottom.
    out.push(Line::from(vec![sp(
        format!("╰{}╯", "─".repeat(interior)),
        colors::PRIMARY,
        false,
        false,
    )]));
    out.push(Line::from(Vec::<Span<'static>>::new())); // marginY 1
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{GoalStep, ToolCallEntry};
    use serde_json::json;

    fn line_text(l: &Line<'_>) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn sample() -> GoalState {
        GoalState {
            goal_id: "g1".into(),
            objective: "ship the thing".into(),
            status: GoalStatus::Running,
            iteration: 2,
            max_iterations: 5,
            current_step_index: 2,
            current_action: "running tests".into(),
            steps: vec![
                GoalStep { id: "s1".into(), title: "plan".into(), status: StepStatus::Completed, summary: None },
                GoalStep { id: "s2".into(), title: "edit".into(), status: StepStatus::Running, summary: None },
                GoalStep { id: "s3".into(), title: "verify".into(), status: StepStatus::Pending, summary: None },
                GoalStep { id: "s4".into(), title: "cleanup".into(), status: StepStatus::Failed, summary: None },
            ],
            active_tool_calls: {
                let mut c = ToolCallEntry::call("run_command", json!({}));
                c.status = ToolStatus::Running;
                vec![c]
            },
            logs: vec![],
            start_time: chrono::Utc::now(),
            end_time: None,
            final_summary: None,
        }
    }

    #[test]
    fn header_and_iteration_line() {
        let lines = render_goal_display(&sample(), 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts[0].is_empty()); // marginY
        assert!(texts[1].starts_with('╭'), "{texts:?}");
        let title = &texts[2];
        assert!(title.contains("🎯 GOAL "), "{title}");
        assert!(title.contains("ship the thing"), "{title}");
        assert!(title.contains("[Iteration 2/5 · Step 3/4]"), "{title}");
        assert!(title.trim_end().ends_with('│'), "{title}");
    }

    #[test]
    fn current_action_row_shows_status_and_action() {
        let lines = render_goal_display(&sample(), 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        let act = texts.iter().find(|t| t.contains("Status: ")).expect("action row");
        assert!(act.contains("RUNNING"), "{act}");
        assert!(act.contains('•'), "{act}");
        assert!(act.contains("running tests"), "{act}");
        assert!(act.contains("⠋"), "{act}"); // working → spinner frame at now=0
    }

    #[test]
    fn current_action_step_clamps_beyond_last() {
        // TS: Step min(currentStepIndex+1, max(steps,1))
        let mut state = sample();
        state.current_step_index = 50;
        let lines = render_goal_display(&state, 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        let title = &texts[2];
        assert!(title.contains("Step 4/4"), "{title}");
    }

    #[test]
    fn running_tools_row() {
        let lines = render_goal_display(&sample(), 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts.iter().any(|t| t.contains("Running: run_command")), "{texts:?}");
    }

    #[test]
    fn milestone_icons_by_status() {
        let lines = render_goal_display(&sample(), 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        let joined = texts.join("\n");
        assert!(texts.iter().any(|t| t.contains("─── Milestones")), "{joined}");
        assert!(texts.iter().any(|t| t.contains("✓ 1. plan")));
        assert!(texts.iter().any(|t| t.contains("▸ 2. edit")));
        assert!(texts.iter().any(|t| t.contains("○ 3. verify")));
        assert!(texts.iter().any(|t| t.contains("✗ 4. cleanup")));
        assert!(!texts.iter().any(|t| t.contains("5.")));
    }

    #[test]
    fn abort_hint_only_while_working() {
        let lines = render_goal_display(&sample(), 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(texts.iter().any(|t| t.contains("Press [Esc] to cancel goal")));
        assert!(texts.last().map(|t| t.is_empty()).unwrap_or(false)); // marginY

        let mut aborted = sample();
        aborted.status = GoalStatus::Aborted;
        let lines = render_goal_display(&aborted, 80);
        let texts: Vec<String> = lines.iter().map(line_text).collect();
        assert!(!texts.iter().any(|t| t.contains("Press [Esc]")));
        assert!(texts.iter().any(|t| t.contains("Status: ABORTED")));
        assert!(!texts.iter().any(|t| t.contains("⠋")));
    }

    #[test]
    fn interior_width_matches_ts_formula() {
        assert_eq!(interior_width(80), 74);
        assert_eq!(interior_width(10), 20); // Math.max(20, …)
    }
}
