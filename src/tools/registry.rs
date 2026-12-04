//! Extensible Tool Registry and dispatch engine.
//!
//! Replaces monolithic match ladders with a trait-based registry.
//! Provides pre-execution schema validation, risk-aware permission gating,
//! and automated post-edit verification feedback.

use std::collections::HashMap;
use std::sync::Arc;
use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tools::definitions::{get_tool_info, ToolDefinition};
use crate::tools::executor::{
    CodeLanguage, exec_ask_user, exec_calc_eval, exec_clinical_reference, exec_code_symbols,
    exec_complete_goal, exec_content_metrics, exec_data_visualize, exec_edit_file,
    exec_file_tree, exec_flashcard_builder, exec_glob, exec_grep, exec_list_directory,
    exec_manage_process, exec_pqc_crypto, exec_prompt_templates, exec_quiz_generator,
    exec_read_file, exec_run_code, exec_run_command, exec_search_files, exec_think_again,
    exec_todo_write, exec_web_fetch, exec_write_file, permission_service, resolve_path_in,
};
use crate::tools::traits::{Tool, ToolRisk, ToolSpec};
use crate::tools::verify::run_post_edit_verification;
use crate::types::{PermissionDecision, ToolCall, ToolContext, ToolResult};

pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
        }
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        let name = tool.spec().name;
        self.tools.insert(name, tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn all(&self) -> Vec<Arc<dyn Tool>> {
        self.tools.values().cloned().collect()
    }

    pub fn names(&self) -> Vec<String> {
        let mut list: Vec<String> = self.tools.keys().cloned().collect();
        list.sort();
        list
    }

    /// Build a registry populated with all core, control, and extended tools.
    pub fn default_registry() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(ReadFileTool));
        reg.register(Arc::new(WriteFileTool));
        reg.register(Arc::new(ListDirectoryTool));
        reg.register(Arc::new(RunCommandTool));
        reg.register(Arc::new(SearchFilesTool));
        reg.register(Arc::new(EditFileTool));
        reg.register(Arc::new(GrepTool));
        reg.register(Arc::new(GlobTool));
        reg.register(Arc::new(ThinkAgainTool));
        reg.register(Arc::new(AskUserTool));
        reg.register(Arc::new(TodoWriteTool));
        reg.register(Arc::new(WebFetchTool));
        reg.register(Arc::new(FileTreeTool));
        reg.register(Arc::new(CodeSymbolsTool));
        reg.register(Arc::new(CalcEvalTool));
        reg.register(Arc::new(ContentMetricsTool));
        reg.register(Arc::new(ClinicalReferenceTool));
        reg.register(Arc::new(QuizGeneratorTool));
        reg.register(Arc::new(FlashcardBuilderTool));
        reg.register(Arc::new(PromptTemplatesTool));
        reg.register(Arc::new(DataVisualizeTool));
        reg.register(Arc::new(ManageProcessTool));
        reg.register(Arc::new(CompleteGoalTool));
        reg.register(Arc::new(RunCodeTool));
        reg.register(Arc::new(PqcCryptoTool));
        reg
    }

    /// Primary execution dispatcher.
    ///
    /// Validates args against tool schema, enforces permission grants,
    /// runs the tool, and triggers post-edit verification for mutating operations.
    pub async fn execute(&self, call: &ToolCall, ctx: &ToolContext) -> ToolResult {
        let Some(tool) = self.get(&call.name) else {
            return ToolResult::err(format!("Unknown tool: {}", call.name), 0);
        };

        // 1. Argument validation before doing any I/O or prompting
        if let Err(validation_err) = tool.validate_args(&call.args) {
            return ToolResult::err(validation_err, 0);
        }

        let risk = tool.risk(&call.args);

        // 2. Permission gate
        let perms = permission_service();
        if let Some(req) = perms.find_permission_request(&call.name, &call.args)
            && !perms.has_grant(&req.tool, &req.target)
        {
            let decision = ctx.prompt.request(req.clone()).await;
            match decision {
                PermissionDecision::No => {
                    return ToolResult::err(
                        format!(
                            "Permission denied by the user for this {0}. Do NOT retry this operation and do NOT use other tools as a workaround. Continue responding conversationally; mention that the user declined.",
                            req.action
                        ),
                        0,
                    );
                }
                PermissionDecision::Always => {
                    perms.grant_always(&req.tool, &req.target);
                }
                PermissionDecision::Once => {}
            }
        }

        // 3. Execution
        let start = std::time::Instant::now();
        let mut result = tool.run(call.args.clone(), ctx).await;
        if result.duration_ms == 0 {
            result.duration_ms = start.elapsed().as_millis() as u64;
        }

        // 4. Automated Post-Edit Verification for mutating file edits
        if result.success && risk == ToolRisk::Write {
            if let Some(path_str) = call.args.get("path").and_then(Value::as_str) {
                let target_path = resolve_path_in(&ctx.cwd, path_str);
                if let Some(verif) = run_post_edit_verification(&ctx.cwd, &target_path).await {
                    let notice = if verif.passed {
                        format!(
                            "\n\n✓ [Automated Post-Edit Verification: `{}` passed]",
                            verif.command
                        )
                    } else {
                        format!(
                            "\n\n⚠️ [Automated Post-Edit Verification: `{}` failed]\n{}\nIf this stems from an in-progress multi-file change, finish applying your remaining edits first; otherwise inspect and resolve these diagnostics before completing your turn.",
                            verif.command,
                            verif.output.trim()
                        )
                    };
                    if let Some(ref mut out) = result.output {
                        out.push_str(&notice);
                    } else {
                        result.output = Some(notice);
                    }
                }
            }
        }

        result
    }
}

pub static DEFAULT_REGISTRY: Lazy<ToolRegistry> = Lazy::new(ToolRegistry::default_registry);

// ─── Concrete Tool Implementations ──

fn spec_from_def(def: &ToolDefinition, risk: ToolRisk) -> ToolSpec {
    ToolSpec {
        name: def.declaration.name.clone(),
        description: def.declaration.description.clone(),
        parameters: def.declaration.parameters.clone().unwrap_or(Value::Null),
        risk,
        playbook: None,
    }
}

pub struct ReadFileTool;
#[async_trait::async_trait]
impl Tool for ReadFileTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("read_file").expect("read_file defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_read_file(&args, &ctx.cwd).await
    }
}

pub struct WriteFileTool;
#[async_trait::async_trait]
impl Tool for WriteFileTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("write_file").expect("write_file defined");
        spec_from_def(&def, ToolRisk::Write)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_write_file(&args, &ctx.cwd).await
    }
}

pub struct ListDirectoryTool;
#[async_trait::async_trait]
impl Tool for ListDirectoryTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("list_directory").expect("list_directory defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_list_directory(&args, &ctx.cwd).await
    }
}

pub struct RunCommandTool;
#[async_trait::async_trait]
impl Tool for RunCommandTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("run_command").expect("run_command defined");
        spec_from_def(&def, ToolRisk::Exec)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_run_command(&args, &ctx.cwd, ctx.cancel.clone()).await
    }
}

pub struct SearchFilesTool;
#[async_trait::async_trait]
impl Tool for SearchFilesTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("search_files").expect("search_files defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_search_files(&args, &ctx.cwd, ctx.cancel.clone()).await
    }
}

pub struct EditFileTool;
#[async_trait::async_trait]
impl Tool for EditFileTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("edit_file").expect("edit_file defined");
        spec_from_def(&def, ToolRisk::Write)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_edit_file(&args, &ctx.cwd).await
    }
}

pub struct GrepTool;
#[async_trait::async_trait]
impl Tool for GrepTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("grep").expect("grep defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_grep(&args, &ctx.cwd, ctx.cancel.clone()).await
    }
}

pub struct GlobTool;
#[async_trait::async_trait]
impl Tool for GlobTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("glob").expect("glob defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_glob(&args, &ctx.cwd).await
    }
}

pub struct ThinkAgainTool;
#[async_trait::async_trait]
impl Tool for ThinkAgainTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("think_again").expect("think_again defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, _args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_think_again()
    }
}

pub struct AskUserTool;
#[async_trait::async_trait]
impl Tool for AskUserTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("ask_user").expect("ask_user defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_ask_user(&args, &ctx.questions).await
    }
}

pub struct TodoWriteTool;
#[async_trait::async_trait]
impl Tool for TodoWriteTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("todo_write").expect("todo_write defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_todo_write(&args)
    }
}

pub struct WebFetchTool;
#[async_trait::async_trait]
impl Tool for WebFetchTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("web_fetch").expect("web_fetch defined");
        spec_from_def(&def, ToolRisk::Network)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_web_fetch(&args, ctx.cancel.clone()).await
    }
}

pub struct FileTreeTool;
#[async_trait::async_trait]
impl Tool for FileTreeTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("file_tree").expect("file_tree defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_file_tree(&args, &ctx.cwd).await
    }
}

pub struct CodeSymbolsTool;
#[async_trait::async_trait]
impl Tool for CodeSymbolsTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("code_symbols").expect("code_symbols defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_code_symbols(&args, &ctx.cwd).await
    }
}

pub struct CalcEvalTool;
#[async_trait::async_trait]
impl Tool for CalcEvalTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("calc_eval").expect("calc_eval defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_calc_eval(&args)
    }
}

pub struct ContentMetricsTool;
#[async_trait::async_trait]
impl Tool for ContentMetricsTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("content_metrics").expect("content_metrics defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_content_metrics(&args)
    }
}

pub struct ClinicalReferenceTool;
#[async_trait::async_trait]
impl Tool for ClinicalReferenceTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("clinical_reference").expect("clinical_reference defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_clinical_reference(&args)
    }
}

pub struct QuizGeneratorTool;
#[async_trait::async_trait]
impl Tool for QuizGeneratorTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("quiz_generator").expect("quiz_generator defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_quiz_generator(&args)
    }
}

pub struct FlashcardBuilderTool;
#[async_trait::async_trait]
impl Tool for FlashcardBuilderTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("flashcard_builder").expect("flashcard_builder defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_flashcard_builder(&args)
    }
}

pub struct PromptTemplatesTool;
#[async_trait::async_trait]
impl Tool for PromptTemplatesTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("prompt_templates").expect("prompt_templates defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_prompt_templates(&args)
    }
}

pub struct DataVisualizeTool;
#[async_trait::async_trait]
impl Tool for DataVisualizeTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("data_visualize").expect("data_visualize defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_data_visualize(&args)
    }
}

pub struct ManageProcessTool;
#[async_trait::async_trait]
impl Tool for ManageProcessTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("manage_process").expect("manage_process defined");
        spec_from_def(&def, ToolRisk::Exec)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_manage_process(&args, &ctx.cwd).await
    }
}

pub struct CompleteGoalTool;
#[async_trait::async_trait]
impl Tool for CompleteGoalTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("complete_goal").expect("complete_goal defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_complete_goal(&args, &ctx.cwd).await
    }
}

pub struct RunCodeTool;
#[async_trait::async_trait]
impl Tool for RunCodeTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("run_code").expect("run_code defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    fn validate_args(&self, args: &Value) -> Result<(), String> {
        match args.get("language") {
            None | Some(Value::Null) => {}
            Some(Value::String(lang)) => {
                CodeLanguage::parse(lang)?;
            }
            Some(_) => {
                return Err("run_code requires a string `language` ('python').".to_string());
            }
        }
        match args.get("code").and_then(Value::as_str) {
            Some(c) if !c.trim().is_empty() => Ok(()),
            _ => Err("run_code requires a non-empty string `code` argument.".to_string()),
        }
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        exec_run_code(&args, ctx.cancel.clone()).await
    }
}

pub struct PqcCryptoTool;
#[async_trait::async_trait]
impl Tool for PqcCryptoTool {
    fn spec(&self) -> ToolSpec {
        let def = get_tool_info("pqc_crypto").expect("pqc_crypto defined");
        spec_from_def(&def, ToolRisk::Read)
    }
    fn validate_args(&self, args: &Value) -> Result<(), String> {
        match args.get("action").and_then(Value::as_str) {
            Some(a)
                if matches!(
                    a.trim().to_ascii_lowercase().as_str(),
                    "status" | "hash" | "keygen" | "encrypt" | "decrypt" | "sign" | "verify"
                ) =>
            {
                Ok(())
            }
            _ => Err(
                "pqc_crypto requires `action` ('status'|'hash'|'keygen'|'encrypt'|'decrypt'|'sign'|'verify')."
                    .to_string(),
            ),
        }
    }
    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        exec_pqc_crypto(&args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{PermissionDecision, PermissionGate, PermissionRequest};
    use serde_json::json;
    use std::path::PathBuf;

    struct TestGate;
    #[async_trait::async_trait]
    impl PermissionGate for TestGate {
        async fn request(&self, _req: PermissionRequest) -> PermissionDecision {
            PermissionDecision::Once
        }
    }

    #[tokio::test]
    async fn default_registry_contains_all_tools() {
        let reg = ToolRegistry::default_registry();
        assert!(reg.get("read_file").is_some());
        assert!(reg.get("write_file").is_some());
        assert!(reg.get("manage_process").is_some());
        assert!(reg.get("complete_goal").is_some());
        assert!(reg.get("web_fetch").is_some());
        assert!(reg.get("data_visualize").is_some());
        assert!(reg.get("run_code").is_some());
        assert!(reg.get("pqc_crypto").is_some());
        assert_eq!(reg.all().len(), 25);
    }

    #[tokio::test]
    async fn schema_validation_catches_missing_required_args() {
        let reg = ToolRegistry::default_registry();
        let ctx = ToolContext {
            cwd: PathBuf::from("."),
            prompt: Arc::new(TestGate),
            questions: None,
            cancel: None,
        };

        // write_file requires "content"
        let call = ToolCall {
            name: "write_file".into(),
            args: json!({ "path": "some_file.txt" }),
        };
        let res = reg.execute(&call, &ctx).await;
        assert!(!res.success);
        assert!(res.error.unwrap().contains("requires a string `content`"));
    }

    #[tokio::test]
    async fn unknown_tool_gives_actionable_error() {
        let reg = ToolRegistry::default_registry();
        let ctx = ToolContext {
            cwd: PathBuf::from("."),
            prompt: Arc::new(TestGate),
            questions: None,
            cancel: None,
        };

        let call = ToolCall {
            name: "quantum_teleport".into(),
            args: json!({}),
        };
        let res = reg.execute(&call, &ctx).await;
        assert!(!res.success);
        let err = res.error.unwrap();
        assert_eq!(err, "Unknown tool: quantum_teleport");
    }
}
