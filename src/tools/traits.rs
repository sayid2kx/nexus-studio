//! Modular Tool trait and risk classification contract.

use crate::types::{ToolContext, ToolResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Risk level classification for safe permission gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolRisk {
    /// Safe read-only operations (read_file, search_files, grep, glob, list_directory, file_tree, code_symbols)
    Read,
    /// Mutating filesystem operations (write_file, edit_file)
    Write,
    /// Shell command execution (run_command)
    Exec,
    /// Remote network operations (web_fetch)
    Network,
}

impl ToolRisk {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Exec => "exec",
            Self::Network => "network",
        }
    }

    pub fn is_mutating(self) -> bool {
        matches!(self, Self::Write | Self::Exec)
    }
}

/// Specifications and playbook guidelines for an autonomous tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    pub risk: ToolRisk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playbook: Option<String>,
}

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    /// Declarative specification and schema for this tool.
    fn spec(&self) -> ToolSpec;

    /// Calculate dynamic risk for this specific invocation.
    fn risk(&self, _args: &Value) -> ToolRisk {
        self.spec().risk
    }

    /// Validate arguments before execution. Returns an actionable error message if invalid.
    fn validate_args(&self, _args: &Value) -> Result<(), String> {
        Ok(())
    }

    /// Run tool execution with context (workspace directory and permission gates).
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult;
}
