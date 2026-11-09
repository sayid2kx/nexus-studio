//! Wire conversion — engine [`ChatEvent`] → browser JSON envelopes.
//!
//! The engine types are intentionally not serde; the web layer maps each
//! event variant into one self-describing
//! envelope. Field names are camelCase, mirroring the serde attrs the
//! MongoDB-facing types already carry.
//!
//! Everything the browser learns about the session flows through
//! [`event_to_json`] (engine events) or the synthetic envelopes emitted by
//! the server itself (`sessionStarted`, `historyBatch`, `state`).

use crate::chat::{ChatEvent, PlanProposal};
use crate::types::{
    GoalState, GoalStatus, HistoryItem, PermissionDecision, PermissionRequest, StepStatus,
    ToolCallEntry,
};
use serde::Serialize;
use serde_json::{Value, json};

// ─────────────────────────────────────────────
// PermissionDecision (no serde in types.rs — string-only on the wire)
// ─────────────────────────────────────────────

/// Parse a browser decision string: `"once" | "always" | "no"`.
pub fn parse_decision(s: &str) -> Option<PermissionDecision> {
    match s {
        "once" => Some(PermissionDecision::Once),
        "always" => Some(PermissionDecision::Always),
        "no" => Some(PermissionDecision::No),
        _ => None,
    }
}

// ─────────────────────────────────────────────
// Event → envelope
// ─────────────────────────────────────────────

/// Convert one engine event into a self-describing JSON envelope. Returns
/// `None` for nothing today — every variant has a wire shape; the Option
/// keeps room for UI-only variants later without a call-site change.
pub fn event_to_json(ev: &ChatEvent) -> Value {
    match ev {
        ChatEvent::HistoryCommitted(item) => json!({
            "type": "historyCommitted",
            // Whole-item serialization keeps the enum's `type` tag
            // (`welcome`|`message`) intact — the browser maps off it.
            "item": serde_json::to_value(item.as_ref()).unwrap_or(Value::Null),
        }),
        ChatEvent::StreamDelta(text) => json!({ "type": "streamDelta", "text": text }),
        ChatEvent::ThoughtDelta(text) => json!({ "type": "thoughtDelta", "text": text }),
        ChatEvent::Thinking(active) => json!({ "type": "thinking", "active": active }),
        ChatEvent::ToolCallsUpdated(calls) => {
            json!({ "type": "toolCalls", "calls": serde_json::to_value(calls.as_ref()).unwrap_or_default() })
        }
        ChatEvent::TokensUpdated(used) => json!({ "type": "tokens", "used": used }),
        ChatEvent::PermissionRequested(req) => {
            let PermissionRequest {
                id,
                tool,
                action,
                target,
                preview,
            } = &**req;
            json!({
                "type": "permission",
                "id": id,
                "tool": tool,
                "action": action,
                "target": target,
                "preview": preview,
            })
        }
        ChatEvent::GoalUpdated(g) => json!({ "type": "goal", "state": goal_to_json(g) }),
        ChatEvent::TodoUpdated(todos) => json!({ "type": "todos", "todos": todos_to_json(todos) }),
        ChatEvent::QuestionAsked(req) => json!({
            "type": "question",
            "request": serde_json::to_value(req.as_ref()).unwrap_or(Value::Null),
        }),
        ChatEvent::PlanReady(p) => plan_ready(p),
        ChatEvent::TurnFinished => json!({ "type": "turnFinished" }),
        ChatEvent::PassthroughDone => json!({ "type": "passthroughDone" }),
        ChatEvent::SessionReset => json!({ "type": "sessionReset" }),
    }
}

/// Serialize hot event shapes directly.
///
/// This avoids a temporary `serde_json::Value` tree for streamed text and
/// tool-call snapshots. The Value mapper remains the fallback for less
/// frequent hand-shaped events and unexpected serializer failures.
pub fn event_to_json_string(ev: &ChatEvent) -> String {
    match ev {
        ChatEvent::StreamDelta(text) => serialize(
            &TextEnvelope {
                kind: "streamDelta",
                text,
            },
            ev,
        ),
        ChatEvent::ThoughtDelta(text) => serialize(
            &TextEnvelope {
                kind: "thoughtDelta",
                text,
            },
            ev,
        ),
        ChatEvent::Thinking(active) => serialize(
            &BoolEnvelope {
                kind: "thinking",
                active: *active,
            },
            ev,
        ),
        ChatEvent::TokensUpdated(used) => serialize(
            &TokensEnvelope {
                kind: "tokens",
                used: *used,
            },
            ev,
        ),
        ChatEvent::ToolCallsUpdated(calls) => serialize(
            &ToolCallsEnvelope {
                kind: "toolCalls",
                calls: calls.as_slice(),
            },
            ev,
        ),
        ChatEvent::HistoryCommitted(item) => serialize(
            &HistoryEnvelope {
                kind: "historyCommitted",
                item: item.as_ref(),
            },
            ev,
        ),
        ChatEvent::TurnFinished => r#"{"type":"turnFinished"}"#.to_string(),
        ChatEvent::PassthroughDone => r#"{"type":"passthroughDone"}"#.to_string(),
        ChatEvent::SessionReset => r#"{"type":"sessionReset"}"#.to_string(),
        _ => event_to_json(ev).to_string(),
    }
}

fn serialize<T: Serialize>(envelope: &T, fallback: &ChatEvent) -> String {
    serde_json::to_string(envelope).unwrap_or_else(|_| event_to_json(fallback).to_string())
}

#[derive(Serialize)]
struct TextEnvelope<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
}

#[derive(Serialize)]
struct BoolEnvelope {
    #[serde(rename = "type")]
    kind: &'static str,
    active: bool,
}

#[derive(Serialize)]
struct TokensEnvelope {
    #[serde(rename = "type")]
    kind: &'static str,
    used: i64,
}

#[derive(Serialize)]
struct ToolCallsEnvelope<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    calls: &'a [ToolCallEntry],
}

#[derive(Serialize)]
struct HistoryEnvelope<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    item: &'a HistoryItem,
}

/// Map todos to the browser wire shape: statuses ride the human canonical
/// form (`as_str`: "pending"|"in_progress"|"completed") — the enum's serde
/// rename is plain lowercase ("inprogress"), so anything serialized through
/// serde directly would desynchronize the panel styling. Used by the SSE
/// `todos` envelope AND the `/api/state` snapshot — one code path.
pub(crate) fn todos_to_json(todos: &[crate::types::TodoItem]) -> Vec<Value> {
    todos
        .iter()
        .map(|t| {
            json!({
                "content": t.content,
                "activeForm": t.active_form,
                "status": t.status.as_str(),
            })
        })
        .collect()
}

/// Record a `/plan` turn finished with a pending plan.
fn plan_ready(p: &PlanProposal) -> Value {
    json!({
        "type": "planReady",
        "objective": p.objective,
        "planText": p.plan_text,
    })
}

// ─────────────────────────────────────────────
// GoalState (no serde — statuses renamed to lowercase on the wire)
// ─────────────────────────────────────────────

/// GoalStatus → lowercase wire id (serde default would emit PascalCase,
/// which the UI design system doesn't use).
const fn goal_status_str(s: GoalStatus) -> &'static str {
    match s {
        GoalStatus::Idle => "idle",
        GoalStatus::Planning => "planning",
        GoalStatus::Running => "running",
        GoalStatus::Verifying => "verifying",
        GoalStatus::Completed => "completed",
        GoalStatus::Failed => "failed",
        GoalStatus::Aborted => "aborted",
    }
}

const fn step_status_str(s: StepStatus) -> &'static str {
    match s {
        StepStatus::Pending => "pending",
        StepStatus::Running => "running",
        StepStatus::Completed => "completed",
        StepStatus::Failed => "failed",
    }
}

/// Manual `GoalState` mapper — the struct carries no serde derives.
pub fn goal_to_json(g: &GoalState) -> Value {
    json!({
        "goalId": g.goal_id,
        "objective": g.objective,
        "status": goal_status_str(g.status),
        "iteration": g.iteration,
        "maxIterations": g.max_iterations,
        "currentStepIndex": g.current_step_index,
        "currentAction": g.current_action,
        "steps": g.steps.iter().map(|s| json!({
            "id": s.id,
            "title": s.title,
            "status": step_status_str(s.status),
            "summary": s.summary,
        })).collect::<Vec<_>>(),
        "activeToolCalls": serde_json::to_value(&g.active_tool_calls).unwrap_or_default(),
        "logs": g.logs,
        "startTime": chrono::DateTime::to_rfc3339(&g.start_time),
        "endTime": g.end_time.as_ref().map(chrono::DateTime::to_rfc3339),
        "finalSummary": g.final_summary,
    })
}

// ─────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        HistoryItem, Message, QuestionOption, Role, TodoItem, ToolCallEntry, ToolStatus,
        UserQuestion,
    };
    use std::sync::Arc;

    #[test]
    fn parse_decision_covers_all_three_and_rejects_garbage() {
        assert_eq!(parse_decision("once"), Some(PermissionDecision::Once));
        assert_eq!(parse_decision("always"), Some(PermissionDecision::Always));
        assert_eq!(parse_decision("no"), Some(PermissionDecision::No));
        assert_eq!(parse_decision("Once"), None);
        assert_eq!(parse_decision(""), None);
        assert_eq!(parse_decision("yes"), None);
    }

    #[test]
    fn stream_deltas_keep_their_channel() {
        let text = json!(event_to_json(&ChatEvent::StreamDelta("hi".into())));
        assert_eq!(text["type"], "streamDelta");
        assert_eq!(text["text"], "hi");

        let thought = json!(event_to_json(&ChatEvent::ThoughtDelta("t".into())));
        assert_eq!(thought["type"], "thoughtDelta");
        assert_eq!(thought["text"], "t");

        let spin = json!(event_to_json(&ChatEvent::Thinking(true)));
        assert_eq!(spin["type"], "thinking");
        assert_eq!(spin["active"], true);

        assert_eq!(
            json!(event_to_json(&ChatEvent::TurnFinished))["type"],
            "turnFinished"
        );
        assert_eq!(
            json!(event_to_json(&ChatEvent::PassthroughDone))["type"],
            "passthroughDone"
        );
        assert_eq!(
            json!(event_to_json(&ChatEvent::SessionReset))["type"],
            "sessionReset"
        );
    }

    #[test]
    fn direct_hot_event_serialization_matches_the_value_mapper() {
        let call = ToolCallEntry::call("read_file", json!({"path": "a.rs"}));
        let events = [
            ChatEvent::StreamDelta("snow ☃ and \"quotes\"".into()),
            ChatEvent::ThoughtDelta("thinking".into()),
            ChatEvent::Thinking(true),
            ChatEvent::TokensUpdated(42),
            ChatEvent::ToolCallsUpdated(Arc::new(vec![call])),
            ChatEvent::HistoryCommitted(Box::new(HistoryItem::Message(Message::new(
                Role::User,
                "hello",
            )))),
        ];
        for event in &events {
            let direct: Value = serde_json::from_str(&event_to_json_string(event)).unwrap();
            assert_eq!(direct, event_to_json(event));
        }
    }

    #[test]
    fn history_committed_wraps_the_serde_ready_item() {
        let ev = ChatEvent::HistoryCommitted(Box::new(HistoryItem::Message(Message::new(
            Role::User,
            "yo",
        ))));
        let v = json!(event_to_json(&ev));
        assert_eq!(v["type"], "historyCommitted");
        // Inner HistoryItem serde tag stays intact for the Mongo-facing shape.
        assert_eq!(v["item"]["type"], "message");
        assert_eq!(v["item"]["content"], "yo");
        assert_eq!(v["item"]["role"], "user");
    }

    #[test]
    fn tool_calls_and_todos_serialize_snapshots() {
        let mut call = ToolCallEntry::call("read_file", serde_json::json!({"path": "a.rs"}));
        call.status = ToolStatus::Running;
        let v = json!(event_to_json(&ChatEvent::ToolCallsUpdated(Arc::new(vec![
            call.clone()
        ]))));
        assert_eq!(v["type"], "toolCalls");
        assert_eq!(v["calls"][0]["name"], "read_file");
        assert_eq!(v["calls"][0]["status"], "running");
        assert_eq!(v["calls"][0]["args"]["path"], "a.rs");

        let todo = TodoItem {
            content: "Ship it".into(),
            active_form: "Shipping it".into(),
            status: crate::types::TodoStatus::InProgress,
        };
        let v = json!(event_to_json(&ChatEvent::TodoUpdated(Arc::new(vec![todo]))));
        assert_eq!(v["type"], "todos");
        assert_eq!(v["todos"][0]["content"], "Ship it");
        assert_eq!(v["todos"][0]["activeForm"], "Shipping it");
        assert_eq!(v["todos"][0]["status"], "in_progress");
    }

    #[test]
    fn permission_request_maps_every_field() {
        let req = PermissionRequest {
            id: "p1".into(),
            tool: "write_file".into(),
            action: "write file".into(),
            target: "/tmp/opencode/x.rs".into(),
            preview: Some("fn main() {}".into()),
        };
        let v = json!(event_to_json(&ChatEvent::PermissionRequested(Box::new(
            req
        ))));
        assert_eq!(v["type"], "permission");
        assert_eq!(v["id"], "p1");
        assert_eq!(v["tool"], "write_file");
        assert_eq!(v["action"], "write file");
        assert_eq!(v["target"], "/tmp/opencode/x.rs");
        assert_eq!(v["preview"], "fn main() {}");
    }

    #[test]
    fn question_request_uses_the_serde_shape() {
        let req = crate::types::QuestionRequest {
            id: "q1".into(),
            questions: vec![UserQuestion {
                header: "Framework".into(),
                question: "Which stack?".into(),
                options: vec![QuestionOption {
                    label: "Next".into(),
                    description: Some("React meta-framework".into()),
                }],
                multi_select: false,
            }],
        };
        let v = json!(event_to_json(&ChatEvent::QuestionAsked(Box::new(req))));
        assert_eq!(v["type"], "question");
        assert_eq!(v["request"]["questions"][0]["header"], "Framework");
        // serde question shape keeps snake_case field names (types.rs Verbatim).
        assert_eq!(v["request"]["questions"][0]["options"][0]["label"], "Next");
    }

    #[test]
    fn plan_ready_carries_objective_and_text() {
        let v = json!(event_to_json(&ChatEvent::PlanReady(Box::new(
            PlanProposal {
                objective: "Refactor SSE".into(),
                plan_text: "1. do x".into(),
            }
        ))));
        assert_eq!(v["type"], "planReady");
        assert_eq!(v["objective"], "Refactor SSE");
        assert_eq!(v["planText"], "1. do x");
    }

    #[test]
    fn goal_state_maps_statuses_to_lowercase_wire_ids() {
        let g = GoalState {
            goal_id: "g1".into(),
            objective: "obj".into(),
            status: GoalStatus::Running,
            iteration: 2,
            max_iterations: 5,
            current_step_index: 1,
            current_action: "act".into(),
            steps: vec![crate::types::GoalStep {
                id: "s1".into(),
                title: "step".into(),
                status: StepStatus::Running,
                summary: None,
            }],
            active_tool_calls: Vec::new(),
            logs: vec!["log".into()],
            start_time: chrono::Utc::now(),
            end_time: None,
            final_summary: None,
        };
        let v = goal_to_json(&g);
        assert_eq!(v["status"], "running");
        assert_eq!(v["steps"][0]["status"], "running");
        assert_eq!(v["iteration"], 2);
        assert_eq!(v["maxIterations"], 5);
        assert!(
            v["startTime"]
                .as_str()
                .map(|s| s.contains('T'))
                .unwrap_or(false)
        );
        assert_eq!(v["endTime"], serde_json::Value::Null);
    }
}
