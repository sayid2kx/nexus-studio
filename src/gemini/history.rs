//! Multi-turn history builder (port of `buildGeminiHistory` in useChat.ts) +
//! function-response wiring (port of `buildToolResponseParts` in
//! `utils/tool-protocol.ts`).

use std::borrow::Cow;

use serde_json::json;

use super::types::{Content, FunctionResponseWire, Part};
use crate::types::{Message, Role, ToolCall, ToolCallEntry, ToolResult};

/// TS `out.slice(0, 2000)` — char-level truncation cap for serialized tool output.
const TOOL_OUTPUT_CAP_CHARS: usize = 2000;
const TRUNCATION_SUFFIX: &str = "... [output truncated]";

/// Builds a validated, alternating Gemini `Content[]` history.
/// Enforces: system excluded, starts with user, strict alternation
/// (same-role messages merged as extra parts), trailing unfulfilled user
/// turns pruned, no empty parts, tool-call results serialized to text.
pub fn build_gemini_history(messages: &[Message]) -> Vec<Content> {
    build_gemini_history_opts(messages, false)
}

/// Variant with the trailing-prune rule opt-out. `keep_trailing_user = true`
/// is for callers that immediately append the fresh user prompt after
/// building (the send-message path): a carrier user turn right before it —
/// e.g. the compaction summary or `!` shell output — must survive instead of
/// being pruned as "unfulfilled".
pub fn build_gemini_history_opts(messages: &[Message], keep_trailing_user: bool) -> Vec<Content> {
    let mut contents: Vec<Content> = Vec::new();
    // The wire role of the last `Content` already in `contents`
    // ("user" | "model"), or "" before the first one.
    let mut last_role: &'static str = "";

    for (idx, m) in messages.iter().enumerate() {
        // 1. Gemini history only supports user/model turns.
        if m.role == Role::System {
            continue;
        }
        let role: &'static str = if m.role == Role::User {
            "user"
        } else {
            "model"
        };

        // Surgical context pruning: fold verbose outputs from older turns (unless pinned)
        let is_older = idx + 4 < messages.len();
        let fold_older = !m.is_pinned && is_older;

        // TS `(m.modelPrompt || m.content || '')` — a falsy empty-string
        // modelPrompt falls through to the message content.
        let raw = match m.model_prompt.as_deref() {
            Some(p) if !p.is_empty() => p,
            _ => m.content.as_str(),
        };
        let trimmed_raw = raw.trim();

        // 7. Preserve tool execution results alongside assistant messages so
        // context is retained: serialize each call as "[Executed {name}: {out}]"
        // (out truncated at 2000 chars) and prepend them before the own text.
        let text = if m.tool_calls.is_empty() {
            if trimmed_raw.is_empty() {
                "(empty)".to_string()
            } else {
                trimmed_raw.to_string()
            }
        } else {
            let mut summaries = serialize_tool_summaries(&m.tool_calls, fold_older);
            if !trimmed_raw.is_empty() {
                summaries.push_str("\n\n");
                summaries.push_str(trimmed_raw);
            }
            if summaries.is_empty() {
                "(empty)".to_string()
            } else {
                summaries
            }
        };

        if contents.is_empty() {
            // 2. History must start with a 'user' turn.
            if role != "user" {
                continue;
            }
            contents.push(Content {
                role: role.to_string(),
                parts: vec![Part::text(text)],
            });
            last_role = role;
        } else if role == last_role {
            // 4. Consecutive same-role messages append as an EXTRA text part
            // instead of concatenating into the existing one — re-copying a
            // growing string on every same-role continuation made history
            // building O(n²) on long sessions.
            let last_content = contents.last_mut().expect("checked non-empty");
            last_content.parts.push(Part::text(text));
        } else {
            contents.push(Content {
                role: role.to_string(),
                parts: vec![Part::text(text)],
            });
            last_role = role;
        }
    }

    // 5. History before sending a user message must end with a model response.
    //    Skipped when the caller appends the fresh user prompt itself.
    if !keep_trailing_user {
        while contents.last().is_some_and(|c| c.role != "model") {
            contents.pop();
        }
    }

    contents
}

/// `toolCalls.map(tc => "[Executed {name}: {out}]").join("\n")` with the TS
/// output precedence `tc.output || (tc.error ? "Error: {error}" : "success")`.
/// Folds long output on older unpinned turns to prune token overhead surgically.
fn serialize_tool_summaries(tool_calls: &[ToolCallEntry], fold_older: bool) -> String {
    let mut summaries = String::with_capacity(256);
    for (i, tc) in tool_calls.iter().enumerate() {
        if i > 0 {
            summaries.push('\n');
        }
        summaries.push_str("[Executed ");
        summaries.push_str(&tc.name);
        summaries.push_str(": ");
        let out = tool_output_of(tc);
        if fold_older && (out.len() > 250 || out.lines().count() > 6) {
            summaries.push_str(&format!(
                "(output folded — {} chars, ground truth preserved)",
                out.len()
            ));
        } else {
            push_truncated(&mut summaries, &out);
        }
        summaries.push(']');
    }
    summaries
}

fn tool_output_of(tc: &ToolCallEntry) -> Cow<'_, str> {
    if let Some(output) = tc.output.as_deref()
        && !output.is_empty()
    {
        return Cow::Borrowed(output);
    }
    match tc.error.as_deref() {
        Some(error) if !error.is_empty() => Cow::Owned(format!("Error: {error}")),
        _ => Cow::Borrowed("success"),
    }
}

/// `out.slice(0, 2000) + "... [output truncated]"` — slices at 2000 *chars*
/// (TS slice semantics), never mid-codepoint.
fn push_truncated(out: &mut String, src: &str) {
    if src.len() <= TOOL_OUTPUT_CAP_CHARS {
        out.push_str(src);
        return;
    }
    // ASCII fast path: byte 2,000 is char 2,000 — no 2,000-step char walk.
    if src.is_ascii() {
        out.push_str(&src[..TOOL_OUTPUT_CAP_CHARS]);
        out.push_str(TRUNCATION_SUFFIX);
        return;
    }
    if let Some((idx, _)) = src.char_indices().nth(TOOL_OUTPUT_CAP_CHARS) {
        out.push_str(&src[..idx]);
        out.push_str(TRUNCATION_SUFFIX);
    } else {
        out.push_str(src);
    }
}

/// One `functionResponse` part per tool call, in the original call order —
/// port of `tool-protocol.ts` `buildToolResponseParts` (sent as the next
/// user turn). `results_by_index[i]` may be missing; TS optionality is kept:
/// success without output → `success`, failure without error → `unknown error`.
pub fn build_tool_response_parts(calls: &[ToolCall], results_by_index: &[ToolResult]) -> Vec<Part> {
    calls
        .iter()
        .enumerate()
        .map(|(i, call)| {
            let output = match results_by_index.get(i) {
                Some(r) if r.success => {
                    // TS `output ?? 'success'` — nullish check keeps "" intact.
                    r.output.clone().unwrap_or_else(|| "success".to_string())
                }
                Some(r) => {
                    // TS `Error: ${error ?? 'unknown error'}`.
                    format!("Error: {}", r.error.as_deref().unwrap_or("unknown error"))
                }
                None => "Error: unknown error".to_string(),
            };
            Part {
                text: None,
                function_call: None,
                function_response: Some(FunctionResponseWire {
                    name: call.name.clone(),
                    response: json!({ "output": output }),
                }),
                thought_signature: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ToolCallEntry, ToolStatus};
    use serde_json::json;

    fn msg(role: Role, content: &str) -> Message {
        Message::new(role, content)
    }

    fn done_call(name: &str, output: &str) -> ToolCallEntry {
        let mut tc = ToolCallEntry::call(name, json!({}));
        tc.status = ToolStatus::Done;
        tc.output = Some(output.to_string());
        tc
    }

    fn part_text(content: &Content, index: usize) -> &str {
        content.parts[index].text.as_deref().expect("text part")
    }

    // ── build_gemini_history ──────────────────────────────────────────

    #[test]
    fn skips_system_messages() {
        let out = build_gemini_history(&[
            msg(Role::System, "loading model…"),
            msg(Role::User, "hello"),
            msg(Role::Assistant, "hi"),
            msg(Role::System, "**Error:** boom"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].role, "user");
        assert_eq!(out[1].role, "model");
    }

    #[test]
    fn leading_non_user_turns_are_skipped() {
        // A restored session whose first raw message is an assistant reply:
        // it is skipped, and the trailing unanswered user turn is pruned, so
        // nothing usable remains.
        let out = build_gemini_history(&[msg(Role::Assistant, "hi"), msg(Role::User, "next")]);
        assert!(out.is_empty());

        // A leading assistant turn inside a longer conversation is skipped
        // too, while the rest survives.
        let out = build_gemini_history(&[
            msg(Role::Assistant, "orphan"),
            msg(Role::User, "next"),
            msg(Role::Assistant, "reply"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].role, "user");
        assert_eq!(out[1].role, "model");
    }

    #[test]
    fn consecutive_same_role_merge_as_extra_parts() {
        let out = build_gemini_history(&[
            msg(Role::User, "first"),
            msg(Role::User, "second"),
            msg(Role::Assistant, "ok"),
        ]);
        // The unfulfilled model turn is last, so both turns survive pruning.
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].role, "user");
        // Merged as an extra part — the text is never re-copied/concatenated.
        assert_eq!(out[0].parts.len(), 2);
        assert_eq!(part_text(&out[0], 0), "first");
        assert_eq!(part_text(&out[0], 1), "second");

        // Same for consecutive model turns after a user start.
        let out = build_gemini_history(&[
            msg(Role::User, "q"),
            msg(Role::Assistant, "a1"),
            msg(Role::Assistant, "a2"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].role, "model");
        assert_eq!(out[1].parts.len(), 2);
    }

    #[test]
    fn trailing_non_model_turns_pruned() {
        // History must end with a model turn before the next user message;
        // the newest (still unanswered) user message is excluded by pruning.
        let out = build_gemini_history(&[
            msg(Role::User, "q1"),
            msg(Role::Assistant, "a1"),
            msg(Role::User, "q2"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].role, "model");

        // …or the whole history when nothing was answered yet.
        let out = build_gemini_history(&[msg(Role::User, "q")]);
        assert!(out.is_empty());
    }

    #[test]
    fn empty_text_falls_back_to_empty_placeholder() {
        let out = build_gemini_history(&[msg(Role::User, ""), msg(Role::Assistant, "")]);
        assert_eq!(part_text(&out[0], 0), "(empty)");
        assert_eq!(part_text(&out[1], 0), "(empty)");
    }

    #[test]
    fn model_prompt_wins_over_content() {
        let mut m = msg(Role::User, "displayed text");
        m.model_prompt = Some("bridged prompt".to_string());
        let out = build_gemini_history(&[m, msg(Role::Assistant, "ok")]);
        assert_eq!(part_text(&out[0], 0), "bridged prompt");

        // TS falsiness: an empty-string modelPrompt falls back to content.
        let mut m = msg(Role::User, "displayed text");
        m.model_prompt = Some(String::new());
        let out = build_gemini_history(&[m, msg(Role::Assistant, "ok")]);
        assert_eq!(part_text(&out[0], 0), "displayed text");
    }

    #[test]
    fn tool_summaries_prepend_before_text_with_summary_format() {
        let mut m = msg(Role::Assistant, "Here is what I found.");
        m.tool_calls = vec![
            done_call("read_file", "alpha"),
            done_call("list_directory", "beta"),
        ];
        let out = build_gemini_history(&[msg(Role::User, "go on"), m]);
        let text = part_text(&out[1], 0);
        assert_eq!(
            text,
            "[Executed read_file: alpha]\n[Executed list_directory: beta]\n\nHere is what I found."
        );
    }

    // Role mapping: anything non-system is a `model` turn; a trailing
    // model turn survives pruning only when a user turn leads the history.
    fn run_case_helper(m: &mut Message, tool_calls: Vec<ToolCallEntry>, expected: &str) {
        m.tool_calls = tool_calls;
        let out = build_gemini_history(&[msg(Role::User, "trigger"), m.clone()]);
        assert_eq!(part_text(&out[1], 0), expected);
    }

    #[test]
    fn tool_summaries_error_precedence_matches_ts() {
        let mut m = msg(Role::Assistant, "");
        // Empty output → falsy in TS → falls through: no error → "success".
        run_case_helper(
            &mut m,
            vec![done_call("run_command", "")],
            "[Executed run_command: success]",
        );

        // Empty output + error → `Error: {error}`.
        let mut err_call = done_call("run_command", "");
        err_call.error = Some("exit 1".to_string());
        run_case_helper(
            &mut m,
            vec![err_call],
            "[Executed run_command: Error: exit 1]",
        );
    }

    #[test]
    fn tool_output_truncated_at_2000_chars_ts_slice_semantics() {
        let long = "\u{00e9}".repeat(2050); // 2050 multi-byte chars ≠ 2050 bytes
        let mut m = msg(Role::Assistant, "");
        m.tool_calls = vec![done_call("search_files", &long)];
        let out = build_gemini_history(&[msg(Role::User, "trigger"), m]);
        let text = part_text(&out[1], 0);
        let expected = format!(
            "[Executed search_files: {}]",
            format_args!("{}{}", "é".repeat(2000), "... [output truncated]")
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn short_tool_output_not_truncated() {
        let mut m = msg(Role::Assistant, "");
        let tool_calls = vec![done_call("read_file", "src/main.rs")];
        run_case_helper(&mut m, tool_calls, "[Executed read_file: src/main.rs]");
    }

    // ── build_tool_response_parts ─────────────────────────────────────

    fn call(name: &str) -> ToolCall {
        ToolCall {
            name: name.to_string(),
            args: json!({}),
        }
    }

    #[test]
    fn one_function_response_part_per_call_in_call_order() {
        let calls = [call("read_file"), call("list_directory")];
        let results = [ToolResult::ok("alpha", 1), ToolResult::ok("beta", 2)];
        let parts = build_tool_response_parts(&calls, &results);
        assert_eq!(parts.len(), 2);
        for (i, name) in ["read_file", "list_directory"].iter().enumerate() {
            let fr = parts[i]
                .function_response
                .as_ref()
                .expect("functionResponse part");
            assert_eq!(fr.name, *name);
            let expected_output = if i == 0 { "alpha" } else { "beta" };
            assert_eq!(fr.response, json!({ "output": expected_output }));
            assert!(parts[i].text.is_none());
        }
    }

    #[test]
    fn success_without_output_falls_back_to_success() {
        let calls = [call("read_file")];
        let results = [ToolResult {
            success: true,
            output: None,
            error: None,
            duration_ms: 3,
        }];
        let parts = build_tool_response_parts(&calls, &results);
        assert_eq!(
            parts[0].function_response.as_ref().unwrap().response,
            json!({ "output": "success" })
        );
    }

    #[test]
    fn failure_becomes_prefixed_error() {
        let calls = [call("write_file")];
        let results = [ToolResult::err("permission denied", 9)];
        let parts = build_tool_response_parts(&calls, &results);
        assert_eq!(
            parts[0].function_response.as_ref().unwrap().response,
            json!({ "output": "Error: permission denied" })
        );
    }

    #[test]
    fn missing_result_entry_yields_unknown_error() {
        let calls = [call("read_file"), call("run_command")];
        let results = [ToolResult::ok("alpha", 1)];
        let parts = build_tool_response_parts(&calls, &results);
        assert_eq!(
            parts[1].function_response.as_ref().unwrap().response,
            json!({ "output": "Error: unknown error" })
        );
        // Battery: missing error message on an existing failure entry also maps
        // to the TS nullish fallback.
        let parts = build_tool_response_parts(
            &calls[..1],
            &[ToolResult {
                success: false,
                output: None,
                error: None,
                duration_ms: 1,
            }],
        );
        assert_eq!(
            parts[0].function_response.as_ref().unwrap().response,
            json!({ "output": "Error: unknown error" })
        );
    }

    #[test]
    fn surgical_pruning_folds_older_unpinned_tool_outputs_and_keeps_pinned() {
        let long_output = "a".repeat(400);
        let mut old_m = Message::new(Role::Assistant, "older reply");
        old_m.tool_calls.push(done_call("read_file", &long_output));

        let mut pinned_m = Message::new(Role::Assistant, "pinned reply");
        pinned_m.is_pinned = true;
        pinned_m.tool_calls.push(done_call("read_file", &long_output));

        let messages = vec![
            Message::new(Role::User, "q1"),
            old_m,
            Message::new(Role::User, "q2"),
            pinned_m,
            Message::new(Role::User, "q3"),
            Message::new(Role::Assistant, "recent reply 1"),
            Message::new(Role::User, "q4"),
            Message::new(Role::Assistant, "recent reply 2"),
        ];

        let history = build_gemini_history(&messages);
        // Turn 1 (old_m at model index 0) should be folded
        let old_text = part_text(&history[1], 0);
        assert!(old_text.contains("output folded"));

        // Turn 3 (pinned_m at model index 1) should retain full output
        let pinned_text = part_text(&history[3], 0);
        assert!(!pinned_text.contains("output folded"));
        assert!(pinned_text.contains(&long_output));
    }
}
