use super::routes::ConsoleResult;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use super::state::{self, AppState};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde_json::{json, Value};
use std::sync::Arc;

// ─────────────────────────────────────────────
// Reads
// ─────────────────────────────────────────────

pub(crate) async fn get_state(State(st): State<Arc<AppState>>) -> Json<Value> {
    Json(state::build_state(&st).await)
}

/// Lightweight boot probe; the initial SSE frame carries the actual state.
pub(crate) async fn get_health() -> Json<Value> {
    Json(json!({ "ok": true }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryQuery {
    pub(crate) session_id: String,
    pub(crate) before: usize,
    #[serde(default)]
    pub(crate) limit: Option<usize>,
}

pub(crate) async fn get_history(
    State(st): State<Arc<AppState>>,
    Query(query): Query<HistoryQuery>,
) -> ConsoleResult {
    let active_id = st.engine.session_id_snapshot();
    if query.session_id != active_id {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "The active session changed while loading history".into(),
        );
    }
    let page = st.engine.snapshot_history_page(
        Some(query.before),
        query.limit.unwrap_or(state::HISTORY_PAGE_SIZE),
    );
    if st.engine.session_id_snapshot() != active_id {
        return ConsoleResult::err_code(
            StatusCode::CONFLICT,
            "The active session changed while loading history".into(),
        );
    }
    ConsoleResult::json(state::history_page_value(active_id, page))
}

pub(crate) async fn list_sessions(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ConsoleResult {
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(20);
    match state::session_summaries(&st, limit).await {
        Ok(sessions) => ConsoleResult::Json(json!({ "sessions": sessions })),
        Err(e) => ConsoleResult::err(format!("Could not list sessions: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportQuery {
    #[serde(default)]
    pub(crate) format: Option<String>,
    #[serde(default)]
    pub(crate) sign: Option<bool>,
}

pub(crate) async fn get_export(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ExportQuery>,
) -> ConsoleResult {
    let fmt_str = q.format.unwrap_or_else(|| "md".to_string());
    let export_format = match fmt_str.to_lowercase().as_str() {
        "html" => crate::utils::export::ExportFormat::Html,
        "json" => crate::utils::export::ExportFormat::Json,
        _ => crate::utils::export::ExportFormat::Markdown,
    };

    let history = st.engine.snapshot_history();
    let session = crate::types::StoredSession {
        id: st.engine.session_id_snapshot(),
        title: st.engine.session_title(),
        messages: history.clone(),
        model: *st.engine.model.read(),
        mode: *st.engine.mode.read(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        token_count: st.engine.token_count(),
        message_count: history.len() as i64,
    };

    let exported = crate::utils::export::export_stored_session(&session, export_format);
    let digest_sha3_256 = crate::crypto::pqc::sha3_256_hex(exported.as_bytes());
    let mut signature: Option<crate::crypto::pqc::SignedEnvelopeV1> = None;
    if q.sign.unwrap_or(false) {
        let bytes = exported.as_bytes().to_vec();
        if let Ok(Ok(sig)) = tokio::task::spawn_blocking(move || {
            crate::crypto::keystore::sign_with_studio_key(
                &bytes,
                "nexus-studio-session-export-v1",
                None,
            )
        })
        .await
        {
            signature = Some(sig);
        }
    }

    ConsoleResult::json(json!({
        "ok": true,
        "format": fmt_str,
        "title": session.title,
        "content": exported,
        "sha3_256": digest_sha3_256,
        "signature": signature,
    }))
}

pub(crate) async fn get_stats(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let history = st.engine.snapshot_history();
    let total_messages = history.len();
    let mut user_messages = 0;
    let mut assistant_messages = 0;
    let mut system_messages = 0;
    let mut tool_calls_count = 0;
    let mut tool_breakdown: HashMap<String, usize> = HashMap::new();
    let mut total_latency_ms: u64 = 0;
    let mut turns_with_latency: u64 = 0;
    let mut total_thinking_ms: u64 = 0;
    let mut turns_with_thinking: u64 = 0;

    for m in &history {
        match m.role {
            crate::types::Role::User => user_messages += 1,
            crate::types::Role::Assistant => {
                assistant_messages += 1;
                if let Some(t) = m.total_ms
                    && t > 0 {
                        total_latency_ms += t as u64;
                        turns_with_latency += 1;
                    }
                if let Some(th) = m.thinking_ms
                    && th > 0 {
                        total_thinking_ms += th as u64;
                        turns_with_thinking += 1;
                    }
            }
            crate::types::Role::System => system_messages += 1,
        }
        for tc in &m.tool_calls {
            tool_calls_count += 1;
            *tool_breakdown.entry(tc.name.clone()).or_insert(0) += 1;
        }
    }

    let avg_latency_ms = total_latency_ms.checked_div(turns_with_latency).unwrap_or(0);
    let avg_thinking_ms = total_thinking_ms.checked_div(turns_with_thinking).unwrap_or(0);

    ConsoleResult::json(json!({
        "ok": true,
        "sessionId": st.engine.session_id_snapshot(),
        "title": st.engine.session_title(),
        "mode": st.engine.mode.read().as_str(),
        "model": st.engine.model.read().as_str(),
        "tokenCount": st.engine.token_count(),
        "contextUsagePct": st.engine.context_usage_pct(),
        "totalMessages": total_messages,
        "userMessages": user_messages,
        "assistantMessages": assistant_messages,
        "systemMessages": system_messages,
        "toolCallsCount": tool_calls_count,
        "toolBreakdown": tool_breakdown,
        "avgLatencyMs": avg_latency_ms,
        "avgThinkingMs": avg_thinking_ms,
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TreeQuery {
    #[serde(default)]
    pub(crate) path: Option<String>,
    #[serde(default)]
    pub(crate) max_depth: Option<usize>,
}

pub(crate) async fn get_tree(
    State(st): State<Arc<AppState>>,
    Query(q): Query<TreeQuery>,
) -> ConsoleResult {
    let target_path = if let Some(p) = q.path.as_deref() {
        if Path::new(p).is_absolute() {
            PathBuf::from(p)
        } else {
            st.cwd.join(p)
        }
    } else {
        st.cwd.clone()
    };

    let opts = crate::utils::tree::TreeOptions {
        max_depth: q.max_depth.unwrap_or(3).min(5),
        include_hidden: false,
        max_entries_per_dir: 100,
    };

    let build_res = tokio::task::spawn_blocking(move || {
        crate::utils::tree::build_tree(&target_path, &opts)
    })
    .await;

    match build_res {
        Ok(Ok(tree)) => ConsoleResult::json(json!({
            "ok": true,
            "tree": tree,
            "ascii": crate::utils::tree::render_ascii_tree(&tree),
        })),
        Ok(Err(e)) => ConsoleResult::err(format!("Failed to build directory tree: {e}")),
        Err(e) => ConsoleResult::err(format!("Tree task failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileReadQuery {
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) offset: Option<usize>,
    #[serde(default)]
    pub(crate) limit: Option<usize>,
}

pub(crate) async fn get_file_read(
    State(st): State<Arc<AppState>>,
    Query(q): Query<FileReadQuery>,
) -> ConsoleResult {
    let file_path = if Path::new(&q.path).is_absolute() {
        PathBuf::from(&q.path)
    } else {
        st.cwd.join(&q.path)
    };

    // Cap preview file size at 1MB to prevent memory exhaustion
    const MAX_PREVIEW_BYTES: u64 = 1_048_576;
    if let Ok(meta) = tokio::fs::metadata(&file_path).await
        && meta.len() > MAX_PREVIEW_BYTES {
            return ConsoleResult::err(format!(
                "File too large for preview ({:.1}MB). Maximum allowed is 1MB.",
                meta.len() as f64 / (1024.0 * 1024.0)
            ));
        }

    match tokio::fs::read_to_string(&file_path).await {
        Ok(content) => {
            let lines: Vec<&str> = content.lines().collect();
            let total_lines = lines.len();
            let offset = q.offset.unwrap_or(1).max(1);
            let limit = q.limit.unwrap_or(total_lines);

            let start_idx = (offset - 1).min(total_lines);
            let end_idx = (start_idx + limit).min(total_lines);
            let slice = &lines[start_idx..end_idx];

            ConsoleResult::json(json!({
                "ok": true,
                "path": q.path,
                "content": slice.join("\n"),
                "totalLines": total_lines,
                "offset": offset,
                "limit": limit,
            }))
        }
        Err(e) => ConsoleResult::err(format!("Failed to read file '{}': {e}", q.path)),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TemplatesQuery {
    #[serde(default)]
    pub(crate) category: Option<String>,
    #[serde(default)]
    pub(crate) query: Option<String>,
}

pub(crate) async fn get_templates(Query(q): Query<TemplatesQuery>) -> ConsoleResult {
    let templates = crate::utils::templates::search_templates(q.category.as_deref(), q.query.as_deref());
    ConsoleResult::json(json!({ "ok": true, "templates": templates }))
}

pub(crate) async fn get_commands(
    axum::extract::State(st): axum::extract::State<std::sync::Arc<super::state::AppState>>,
) -> ConsoleResult {
    let mut commands: Vec<serde_json::Value> = crate::config::commands::SLASH_COMMANDS
        .iter()
        .map(|cmd| {
            json!({
                "id": cmd.id.trim_start_matches('/'),
                "name": cmd.name,
                "syntax": cmd.syntax,
                "icon": cmd.icon,
                "description": cmd.description,
                "detailedHelp": cmd.detailed_help,
                "aliases": cmd.aliases,
                "showInPicker": cmd.show_in_picker,
                "custom": false,
            })
        })
        .collect();
    // User-defined `.nexus/commands/*.md` templates join the catalog
    // (built-ins win on id collisions).
    for cmd in crate::services::custom_commands::discover_custom_commands(&st.cwd) {
        if commands.iter().any(|c| c["id"] == cmd.name) {
            continue;
        }
        let syntax = if cmd.argument_hint.is_empty() {
            format!("/{}", cmd.name)
        } else {
            format!("/{} {}", cmd.name, cmd.argument_hint)
        };
        commands.push(json!({
            "id": cmd.name,
            "name": cmd.name,
            "syntax": syntax,
            "icon": "⌘",
            "description": cmd.description,
            "detailedHelp": null,
            "aliases": [],
            "showInPicker": true,
            "custom": true,
        }));
    }
    ConsoleResult::json(json!({ "ok": true, "commands": commands }))
}

pub(crate) async fn get_render_config() -> ConsoleResult {
    let kinds: Vec<serde_json::Value> = crate::render::REGISTRY
        .iter()
        .map(|k| {
            json!({
                "id": k.id,
                "fences": k.fences,
                "holdDuringStream": k.hold_during_stream,
            })
        })
        .collect();
    let libraries: Vec<serde_json::Value> = crate::render::LIBRARIES
        .iter()
        .map(|l| {
            json!({
                "name": l.name,
                "category": l.category,
                "host": l.host,
                "tag": l.tag,
                "description": l.description,
            })
        })
        .collect();
    ConsoleResult::json(json!({
        "ok": true,
        "kinds": kinds,
        "visualFences": crate::render::visual_holdback_fences(),
        "libraries": libraries,
    }))
}

#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum RenderTelemetryPayload {
    Batch {
        events: Vec<crate::render::RenderTelemetryEvent>,
    },
    Single(crate::render::RenderTelemetryEvent),
}

pub(crate) async fn post_render_telemetry(Json(payload): Json<RenderTelemetryPayload>) -> ConsoleResult {
    let events = match payload {
        RenderTelemetryPayload::Batch { events } => events,
        RenderTelemetryPayload::Single(ev) => vec![ev],
    };
    let mut accepted = 0usize;
    for ev in events.into_iter().take(50) {
        crate::render::record_render_event(&ev);
        accepted += 1;
    }
    ConsoleResult::json(json!({ "ok": true, "accepted": accepted }))
}

pub(crate) async fn get_render_telemetry() -> ConsoleResult {
    ConsoleResult::json(json!({
        "ok": true,
        "summary": crate::render::telemetry_snapshot(),
    }))
}

pub(crate) async fn get_tools() -> ConsoleResult {
    let decls = crate::tools::definitions::tool_declarations_with_control();
    let mut tools = Vec::new();

    for d in decls {
        let info = crate::tools::definitions::get_tool_info(&d.name);
        tools.push(json!({
            "name": d.name,
            "description": d.description,
            "icon": info.as_ref().map(|i| i.icon).unwrap_or("🛠️"),
            "category": info.as_ref().map(|i| match i.category {
                crate::tools::definitions::ToolCategory::Filesystem => "filesystem",
                crate::tools::definitions::ToolCategory::Code => "code",
                crate::tools::definitions::ToolCategory::System => "system",
                crate::tools::definitions::ToolCategory::Web => "web",
            }).unwrap_or("system"),
            "dangerLevel": info.as_ref().map(|i| match i.danger_level {
                crate::tools::definitions::DangerLevel::Safe => "safe",
                crate::tools::definitions::DangerLevel::Moderate => "moderate",
                crate::tools::definitions::DangerLevel::Dangerous => "dangerous",
            }).unwrap_or("safe"),
            "parameters": d.parameters,
        }));
    }

    ConsoleResult::json(json!({ "ok": true, "tools": tools }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContentAnalyzeBody {
    pub(crate) text: String,
}

pub(crate) async fn post_content_analyze(Json(body): Json<ContentAnalyzeBody>) -> ConsoleResult {
    let metrics = crate::utils::content::analyze_content(&body.text);
    let report = crate::utils::content::format_content_report(&metrics);
    ConsoleResult::json(json!({
        "ok": true,
        "metrics": metrics,
        "report": report,
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CalcEvalBody {
    pub(crate) expression: String,
}

pub(crate) async fn post_calc_eval(Json(body): Json<CalcEvalBody>) -> ConsoleResult {
    match crate::utils::calc::evaluate_expression(&body.expression) {
        Ok(res) => ConsoleResult::json(json!({ "ok": true, "result": res })),
        Err(e) => ConsoleResult::err(e),
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct ComputeAnalyzeBody {
    pub(crate) text: String,
}

pub(crate) async fn post_compute_analyze(Json(body): Json<ComputeAnalyzeBody>) -> ConsoleResult {
    let stats = crate::utils::compute::analyze_text(&body.text);
    let checksum = crate::utils::compute::compute_simple_checksum(&body.text);
    let crc32 = crate::utils::compute::compute_crc32(body.text.as_bytes());
    let sha256 = crate::utils::compute::compute_sha256(body.text.as_bytes());
    let sha3_256 = crate::utils::compute::compute_sha3_256(body.text.as_bytes());
    let sha3_512 = crate::utils::compute::compute_sha3_512(body.text.as_bytes());
    ConsoleResult::json(json!({
        "ok": true,
        "stats": stats,
        "checksum": checksum,
        "crc32": format!("{:08x}", crc32),
        "sha256": sha256,
        "sha3_256": sha3_256,
        "sha3_512": sha3_512,
    }))
}

#[derive(serde::Deserialize)]
pub(crate) struct ComputeComplexityBody {
    pub(crate) code: String,
}

pub(crate) async fn post_compute_complexity(Json(body): Json<ComputeComplexityBody>) -> ConsoleResult {
    let report = crate::utils::compute::analyze_code_complexity(&body.code);
    ConsoleResult::json(json!({ "ok": true, "report": report }))
}

#[derive(serde::Deserialize)]
pub(crate) struct ComputeDiffBody {
    pub(crate) a: String,
    pub(crate) b: String,
}

pub(crate) async fn post_compute_diff(Json(body): Json<ComputeDiffBody>) -> ConsoleResult {
    let dist = crate::utils::compute::levenshtein_distance(&body.a, &body.b);
    let sim = crate::utils::compute::similarity_ratio(&body.a, &body.b);
    ConsoleResult::json(json!({ "ok": true, "distance": dist, "similarity": sim }))
}

#[derive(serde::Deserialize)]
pub(crate) struct ComputeCsvBody {
    pub(crate) csv: String,
}

pub(crate) async fn post_compute_csv2md(Json(body): Json<ComputeCsvBody>) -> ConsoleResult {
    let md = crate::utils::compute::csv_to_markdown_table(&body.csv);
    ConsoleResult::json(json!({ "ok": true, "markdown": md }))
}

#[derive(serde::Deserialize)]
pub(crate) struct ComputeBase64Body {
    pub(crate) data: String,
    pub(crate) mode: String,
}

pub(crate) async fn post_compute_base64(Json(body): Json<ComputeBase64Body>) -> ConsoleResult {
    if body.mode == "decode" {
        match crate::utils::compute::decode_base64(&body.data) {
            Ok(bytes) => {
                let text = String::from_utf8(bytes.clone())
                    .unwrap_or_else(|_| format!("<binary: {} bytes>", bytes.len()));
                ConsoleResult::json(json!({ "ok": true, "text": text, "bytes": bytes.len() }))
            }
            Err(e) => ConsoleResult::err(e),
        }
    } else {
        let enc = crate::utils::compute::encode_base64(body.data.as_bytes());
        ConsoleResult::json(json!({ "ok": true, "encoded": enc }))
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClinicalLookupQuery {
    #[serde(default)]
    pub(crate) lab: Option<String>,
    #[serde(default)]
    pub(crate) abbr: Option<String>,
    #[serde(default)]
    pub(crate) meds: Option<String>,
}

pub(crate) async fn get_clinical_lookup(Query(q): Query<ClinicalLookupQuery>) -> ConsoleResult {
    let abbr_result = q.abbr.as_deref().and_then(|a| {
        crate::utils::medical::lookup_medical_abbreviation(a).map(|m| json!({ "abbreviation": a, "meaning": m }))
    });

    let lab_results = q.lab.as_deref().map(crate::utils::medical::search_lab_references);

    let drug_alerts = q.meds.as_deref().map(|m| {
        let list: Vec<&str> = m.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        crate::utils::medical::check_drug_interactions(&list)
    });

    ConsoleResult::json(json!({
        "ok": true,
        "abbreviation": abbr_result,
        "labs": lab_results,
        "drugAlerts": drug_alerts,
    }))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QuizGenerateBody {
    pub(crate) topic: String,
    #[serde(default)]
    pub(crate) difficulty: Option<String>,
}

pub(crate) async fn post_education_quiz(Json(body): Json<QuizGenerateBody>) -> ConsoleResult {
    let diff = body.difficulty.unwrap_or_else(|| "Intermediate".to_string());
    let deck = crate::utils::education::QuizDeck {
        title: format!("Interactive Mastery Quiz: {}", body.topic),
        topic: body.topic.clone(),
        questions: vec![
            crate::utils::education::QuizQuestion {
                id: "q1".to_string(),
                question: format!("Which of the following describes a foundational concept of {}?", body.topic),
                question_type: crate::utils::education::QuizQuestionType::MultipleChoice,
                options: vec![
                    format!("Core mechanism of {}", body.topic),
                    format!("Common misunderstanding in {}", body.topic),
                    "An outdated deprecated pattern".to_string(),
                    "Irrelevant peripheral detail".to_string(),
                ],
                correct_index: 0,
                explanation: format!("Option A correctly states the core mechanism for {}.", body.topic),
                distractor_rationales: vec![
                    "Option B represents a common misconception.".to_string(),
                    "Option C and D are not current best practices.".to_string(),
                ],
                difficulty: diff,
                topic: body.topic,
            }
        ],
    };
    let md = crate::utils::education::format_quiz_markdown(&deck);
    ConsoleResult::json(json!({
        "ok": true,
        "quiz": deck,
        "markdown": md,
    }))
}

#[derive(serde::Deserialize)]
pub(crate) struct BlastQuery {
    pub(crate) file: String,
    #[serde(default)]
    pub(crate) symbol: Option<String>,
}

pub(crate) async fn get_blast_radius(
    State(st): State<Arc<AppState>>,
    Query(q): Query<BlastQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let target = if Path::new(&q.file).is_absolute() {
        PathBuf::from(&q.file)
    } else {
        st.cwd.join(&q.file)
    };

    let sym_filter = q.symbol.clone();
    let res = tokio::task::spawn_blocking(move || {
        let sym_slice: Option<Vec<&str>> = sym_filter.as_deref().map(|s| vec![s]);
        crate::utils::symbols::calculate_blast_radius(
            &cwd,
            &target,
            sym_slice.as_deref(),
        )
    })
    .await;

    match res {
        Ok(report) => ConsoleResult::json(json!({
            "ok": true,
            "report": report,
            "summary": report.summary_line(),
            "markdown": report.markdown_report(),
        })),
        Err(e) => ConsoleResult::err(format!("Blast radius failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct SymbolsQuery {
    #[serde(default)]
    pub(crate) q: Option<String>,
    #[serde(default)]
    pub(crate) limit: Option<usize>,
}

#[derive(serde::Serialize)]
pub(crate) struct WorkspaceSymbolItem {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) signature: String,
}

pub(crate) async fn get_symbols(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SymbolsQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let query_filter = q.q.map(|s| s.to_lowercase());
    let max_limit = q.limit.unwrap_or(50).min(100);

    let res = tokio::task::spawn_blocking(move || {
        let mut symbols = Vec::new();
        for entry in walkdir::WalkDir::new(&cwd)
            .max_depth(6)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if e.file_type().is_dir() {
                    !matches!(
                        name.as_ref(),
                        ".git"
                            | "target"
                            | "node_modules"
                            | "dist"
                            | ".next"
                            | "build"
                            | "venv"
                            | ".venv"
                    )
                } else {
                    true
                }
            })
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(
                ext.to_lowercase().as_str(),
                "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go"
            ) {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && meta.len() > 256 * 1024 {
                    continue;
                }
            let Ok(content) = std::fs::read_to_string(p) else {
                continue;
            };
            let rel_path = p.strip_prefix(&cwd).unwrap_or(p).to_string_lossy().to_string();
            let file_symbols = crate::utils::symbols::extract_symbols(&content, ext);
            for s in file_symbols {
                if let Some(ref qf) = query_filter
                    && !s.name.to_lowercase().contains(qf) {
                        continue;
                    }
                let kind_str = match s.kind {
                    crate::utils::symbols::SymbolKind::Function
                    | crate::utils::symbols::SymbolKind::Method => "function",
                    crate::utils::symbols::SymbolKind::Struct => "struct",
                    crate::utils::symbols::SymbolKind::Class => "class",
                    crate::utils::symbols::SymbolKind::Interface => "interface",
                    crate::utils::symbols::SymbolKind::Trait => "trait",
                    crate::utils::symbols::SymbolKind::Enum => "enum",
                    crate::utils::symbols::SymbolKind::Type => "type",
                    crate::utils::symbols::SymbolKind::Constant => "constant",
                };
                symbols.push(WorkspaceSymbolItem {
                    name: s.name,
                    kind: kind_str.to_string(),
                    file: rel_path.clone(),
                    line: s.line,
                    signature: s.signature,
                });
                if symbols.len() >= max_limit {
                    break;
                }
            }
            if symbols.len() >= max_limit {
                break;
            }
        }
        symbols
    })
    .await;

    match res {
        Ok(syms) => ConsoleResult::json(json!({ "symbols": syms })),
        Err(e) => ConsoleResult::err(format!("Symbol scan failed: {e}")),
    }
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct UndoBody {
    #[serde(default)]
    pub(crate) file: Option<String>,
}

pub(crate) async fn post_undo(
    State(st): State<Arc<AppState>>,
    body: Option<Json<UndoBody>>,
) -> ConsoleResult {
    let session_id = st.engine.session_id_snapshot();
    let target_file = body.and_then(|b| b.file.clone());
    let cp_opt = match target_file {
        Some(ref f) => {
            let list = crate::services::checkpoints::list(&session_id);
            list.into_iter().find(|cp| cp.original.ends_with(f) || &cp.original == f)
        }
        None => crate::services::checkpoints::pop_latest(&session_id),
    };
    match cp_opt {
        None => ConsoleResult::json(json!({
            "ok": false,
            "message": "No file edit checkpoints found to restore for this session."
        })),
        Some(cp) => match crate::services::checkpoints::restore(&cp, &session_id) {
            Ok(msg) => {
                st.engine.add_system_message(format!(
                    "⏪ **File Restored From Checkpoint**\n\n- File: `{}`\n- Tool: `{}`\n- Timestamp: {}\n- {msg}",
                    cp.original,
                    cp.tool,
                    cp.at.format("%H:%M:%S UTC")
                ));
                ConsoleResult::json(json!({
                    "ok": true,
                    "message": format!("Restored {}", cp.original),
                    "file": cp.original
                }))
            }
            Err(err) => ConsoleResult::err(format!("Failed to restore checkpoint: {err}")),
        },
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct GitDiffQuery {
    #[serde(default)]
    pub(crate) path: Option<String>,
}

pub(crate) async fn get_git_diff(
    State(st): State<Arc<AppState>>,
    Query(q): Query<GitDiffQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let subpath = q.path.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::get_working_tree_diff(&cwd, subpath.as_deref())
    })
    .await;

    match res {
        Ok(Ok(diff_info)) => ConsoleResult::json(json!({
            "ok": true,
            "isRepo": diff_info.is_repo,
            "branch": diff_info.branch,
            "hasChanges": diff_info.has_changes,
            "statSummary": diff_info.stat_summary,
            "diff": diff_info.diff,
            "filesChanged": diff_info.files_changed,
        })),
        Ok(Err(err)) => ConsoleResult::json(json!({
            "ok": false,
            "error": format!("{err}"),
            "hasChanges": false,
            "isRepo": false,
        })),
        Err(e) => ConsoleResult::err(format!("Git diff task failed: {e}")),
    }
}

pub(crate) async fn get_git_status(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::get_git_status_report(&cwd)
    })
    .await;

    match res {
        Ok(Ok(report)) => ConsoleResult::json(json!({
            "ok": true,
            "status": report,
        })),
        Ok(Err(err)) => ConsoleResult::json(json!({
            "ok": false,
            "error": format!("{err}"),
        })),
        Err(e) => ConsoleResult::err(format!("Git status task failed: {e}")),
    }
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct GitCommitBody {
    #[serde(default)]
    pub(crate) message: Option<String>,
}

pub(crate) async fn post_git_commit(
    State(st): State<Arc<AppState>>,
    Json(body): Json<GitCommitBody>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let msg = body.message.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::create_git_commit(&cwd, msg.as_deref())
    })
    .await;

    match res {
        Ok(Ok(result)) => ConsoleResult::json(json!({
            "ok": true,
            "result": result,
        })),
        Ok(Err(err)) => ConsoleResult::err(format!("{err}")),
        Err(e) => ConsoleResult::err(format!("Git commit task failed: {e}")),
    }
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct GitDiscardBody {
    #[serde(default)]
    pub(crate) path: Option<String>,
}

pub(crate) async fn post_git_discard(
    State(st): State<Arc<AppState>>,
    Json(body): Json<GitDiscardBody>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let path = body.path.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::services::git_review::discard_working_tree_changes(&cwd, path.as_deref())
    })
    .await;

    match res {
        Ok(Ok(msg)) => ConsoleResult::json(json!({
            "ok": true,
            "message": msg,
        })),
        Ok(Err(err)) => ConsoleResult::err(format!("{err}")),
        Err(e) => ConsoleResult::err(format!("Git discard task failed: {e}")),
    }
}

pub(crate) async fn get_checkpoints(State(st): State<Arc<AppState>>) -> ConsoleResult {
    let session_id = st.engine.session_id_snapshot();
    let cps = crate::services::checkpoints::list(&session_id);
    ConsoleResult::json(json!({
        "ok": true,
        "checkpoints": cps,
    }))
}

#[derive(serde::Deserialize)]
pub(crate) struct SearchQuery {
    pub(crate) q: String,
    #[serde(default)]
    pub(crate) content: bool,
    #[serde(default)]
    pub(crate) limit: Option<usize>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchMatchItem {
    pub(crate) file: String,
    pub(crate) line: Option<usize>,
    pub(crate) text: Option<String>,
}

pub(crate) async fn get_search(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SearchQuery>,
) -> ConsoleResult {
    let cwd = st.cwd.clone();
    let query_lower = q.q.to_lowercase();
    let search_content = q.content;
    let max_limit = q.limit.unwrap_or(50).min(100);

    if query_lower.trim().is_empty() {
        return ConsoleResult::json(json!({
            "ok": true,
            "query": q.q,
            "matches": Vec::<SearchMatchItem>::new(),
        }));
    }

    let res = tokio::task::spawn_blocking(move || {
        let mut matches = Vec::new();
        for entry in walkdir::WalkDir::new(&cwd)
            .max_depth(8)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if e.file_type().is_dir() {
                    !matches!(
                        name.as_ref(),
                        ".git"
                            | "target"
                            | "node_modules"
                            | "dist"
                            | ".next"
                            | "build"
                            | "venv"
                            | ".venv"
                            | ".cache"
                    )
                } else {
                    true
                }
            })
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let rel = p.strip_prefix(&cwd).unwrap_or(p).to_string_lossy().to_string();

            if !search_content {
                if rel.to_lowercase().contains(&query_lower) {
                    matches.push(SearchMatchItem {
                        file: rel,
                        line: None,
                        text: None,
                    });
                    if matches.len() >= max_limit {
                        break;
                    }
                }
            } else {
                if let Ok(meta) = entry.metadata()
                    && meta.len() > 512 * 1024 {
                        continue;
                    }
                let Ok(content) = std::fs::read_to_string(p) else {
                    continue;
                };
                for (idx, line) in content.lines().enumerate() {
                    if line.to_lowercase().contains(&query_lower) {
                        matches.push(SearchMatchItem {
                            file: rel.clone(),
                            line: Some(idx + 1),
                            text: Some(line.trim().to_string()),
                        });
                        if matches.len() >= max_limit {
                            break;
                        }
                    }
                }
                if matches.len() >= max_limit {
                    break;
                }
            }
        }
        matches
    })
    .await;

    match res {
        Ok(m) => ConsoleResult::json(json!({
            "ok": true,
            "query": q.q,
            "matches": m,
        })),
        Err(e) => ConsoleResult::err(format!("Search task failed: {e}")),
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct PinMessageBody {
    pub(crate) id: String,
    pub(crate) pinned: bool,
}

pub(crate) async fn post_message_pin(
    State(st): State<Arc<AppState>>,
    Json(body): Json<PinMessageBody>,
) -> ConsoleResult {
    let updated = st.engine.set_message_pinned(&body.id, body.pinned);
    ConsoleResult::json(json!({
        "ok": updated,
        "id": body.id,
        "pinned": body.pinned
    }))
}

