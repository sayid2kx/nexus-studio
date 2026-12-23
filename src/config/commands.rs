//! Slash command catalog (port of `config/commands.ts`).
//!
//! Central table of all slash commands plus prefix matching for the inline
//! suggestions popup and formatting for the `/commands` `OptionPicker` modal.

use once_cell::sync::Lazy;

use crate::types::{PickerOption, Suggestion};

#[derive(Debug, Clone)]
pub struct SlashCommandDef {
    pub id: &'static str,
    pub name: &'static str,
    pub syntax: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub detailed_help: Option<&'static str>,
    pub aliases: &'static [&'static str],
    pub show_in_picker: bool,
}

static CORE_SLASH_COMMANDS: [SlashCommandDef; 34] = [
    SlashCommandDef {
        id: "/new",
        name: "/new",
        syntax: "/new",
        icon: "✨",
        description: "Start a fresh conversation",
        detailed_help: None,
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/review",
        name: "/review",
        syntax: "/review",
        icon: "🔍",
        description: "Review git diffs, commits, branches, or staged changes",
        detailed_help: Some("/review [commit|last|branch|staged]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/goal",
        name: "/goal",
        syntax: "/goal",
        icon: "🎯",
        description: "Run autonomous multi-step goal engine to achieve complex tasks",
        detailed_help: Some("/goal <objective>"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/plan",
        name: "/plan",
        syntax: "/plan",
        icon: "🧭",
        description: "Plan mode: read-only codebase research → implementation plan → approve",
        detailed_help: Some("/plan <objective>"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/go",
        name: "/go",
        syntax: "/go",
        icon: "🚀",
        description: "Execute the approved plan task-by-task with a live todo checklist",
        detailed_help: Some("/go [focus]"),
        aliases: &["/implement"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/todo",
        name: "/todo",
        syntax: "/todo",
        icon: "📋",
        description: "Show the current todo checklist (clear resets it)",
        detailed_help: Some("/todo [clear]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/doctor",
        name: "/doctor",
        syntax: "/doctor",
        icon: "🩺",
        description: "Command readiness check: catalog + environment diagnostics",
        detailed_help: Some("/doctor"),
        aliases: &["/diag"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/redo",
        name: "/redo",
        syntax: "/redo",
        icon: "🔁",
        description: "Re-solve the last prompt from scratch with a corrected approach",
        detailed_help: Some("/redo [what was wrong]"),
        aliases: &["/retry"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/compact",
        name: "/compact",
        syntax: "/compact",
        icon: "🗜️",
        description: "Summarize the conversation to free context window space",
        detailed_help: None,
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/init",
        name: "/init",
        syntax: "/init",
        icon: "🌱",
        description: "Analyze the repo and generate NEXUS.md project memory",
        detailed_help: None,
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/memory",
        name: "/memory",
        syntax: "/memory",
        icon: "🧠",
        description: "Show the auto-loaded project memory file (NEXUS.md)",
        detailed_help: None,
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/undo",
        name: "/undo",
        syntax: "/undo",
        icon: "↩️",
        description: "Restore the most recent file edit checkpoint (undo file modification)",
        detailed_help: Some("/undo [list]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/sessions",
        name: "/sessions",
        syntax: "/sessions",
        icon: "💬",
        description: "Browse, resume, or start chat sessions stored in MongoDB",
        detailed_help: Some("/sessions [new|list|load|delete|clear]"),
        aliases: &["/session"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/commands",
        name: "/commands",
        syntax: "/commands",
        icon: "⚡",
        description: "Browse available slash commands",
        detailed_help: None,
        aliases: &["/"],
        show_in_picker: false,
    },
    SlashCommandDef {
        id: "/model",
        name: "/model",
        syntax: "/model",
        icon: "⚙️",
        description: "Choose Gemini model or switch with prompt (context preserved)",
        detailed_help: Some("/model [lite|hydrogen|helium] [prompt]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/mode",
        name: "/mode",
        syntax: "/mode",
        icon: "⚡",
        description: "Choose task mode or switch with prompt (context preserved)",
        detailed_help: Some("/mode [code|architect|debug|general|creative] [prompt]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/clear",
        name: "/clear",
        syntax: "/clear",
        icon: "🧹",
        description: "Start a clean conversation",
        detailed_help: None,
        aliases: &["/cls"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/help",
        name: "/help",
        syntax: "/help",
        icon: "❓",
        description: "Display available commands, modes, and tool guide",
        detailed_help: None,
        aliases: &["/h", "/?"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/quiz",
        name: "/quiz",
        syntax: "/quiz <topic>",
        icon: "🎓",
        description: "Interactive diagnostic quiz & flashcards with active recall",
        detailed_help: Some("/quiz <topic> (alias /study)"),
        aliases: &["/study"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/soap",
        name: "/soap",
        syntax: "/soap <case>",
        icon: "🩺",
        description: "Format clinical case facts into structured SOAP notes & differentials",
        detailed_help: Some("/soap <case> (alias /clinical)"),
        aliases: &["/clinical"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/script",
        name: "/script",
        syntax: "/script <topic>",
        icon: "🎬",
        description: "Scaffold high-retention multi-platform content scripts (Hook, Value, CTA)",
        detailed_help: Some("/script <topic> (alias /content)"),
        aliases: &["/content"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/export",
        name: "/export",
        syntax: "/export [md|html|json]",
        icon: "💾",
        description: "Export session transcript as Markdown, standalone HTML, or JSON",
        detailed_help: Some("/export [format: md, html, json]"),
        aliases: &["/download"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/stats",
        name: "/stats",
        syntax: "/stats",
        icon: "📊",
        description: "Show session analytics, token usage, tool metrics, and latency",
        detailed_help: Some("/stats"),
        aliases: &["/analytics"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/tree",
        name: "/tree",
        syntax: "/tree [path]",
        icon: "🌳",
        description: "Render workspace directory tree hierarchy",
        detailed_help: Some("/tree [path]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/calc",
        name: "/calc",
        syntax: "/calc <expression>",
        icon: "🔢",
        description: "Precision math, unit conversions, and clinical formulas (CrCl, BMI, BSA, MAP)",
        detailed_help: Some("/calc <expression or formula>"),
        aliases: &["/eval"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/templates",
        name: "/templates",
        syntax: "/templates [category]",
        icon: "📑",
        description: "Browse and load domain prompt templates for coding, content, medical, or education",
        detailed_help: Some("/templates [coding|content|medical|education]"),
        aliases: &["/template"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/commit",
        name: "/commit",
        syntax: "/commit [message]",
        icon: "📦",
        description: "Stage working changes and create a git commit with smart message",
        detailed_help: Some("/commit [optional commit message]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/diff",
        name: "/diff",
        syntax: "/diff [path]",
        icon: "📊",
        description: "Show uncommitted git changes (staged and unstaged) in workspace",
        detailed_help: Some("/diff [optional file or subdirectory path]"),
        aliases: &[],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/context",
        name: "/context",
        syntax: "/context",
        icon: "🔍",
        description: "Inspect active context window consumption, memory, and token headroom",
        detailed_help: Some("/context (alias /tokens)"),
        aliases: &["/tokens"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/permissions",
        name: "/permissions",
        syntax: "/permissions [on|off|status|clear]",
        icon: "🛡️",
        description: "Manage tool permissions and toggle auto-approval (YOLO mode)",
        detailed_help: Some("/permissions [on|off|status|clear] (alias /yolo, /auto)"),
        aliases: &["/yolo", "/auto"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/prompt",
        name: "/prompt",
        syntax: "/prompt [name]",
        icon: "🧩",
        description: "Run custom prompt template from .nexus/prompts/ or curated catalog",
        detailed_help: Some("/prompt [name] [arguments] (alias /skill)"),
        aliases: &["/skill"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/blast",
        name: "/blast",
        syntax: "/blast <file>",
        icon: "⚡",
        description: "Analyze AST blast radius and caller impact before editing a file",
        detailed_help: Some("/blast <file_path> (alias /impact)"),
        aliases: &["/impact"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/router",
        name: "/router",
        syntax: "/router [mode]",
        icon: "🧭",
        description: "Adaptive cognitive router: fast instant answers, deep reasoning, codex, or visual charts",
        detailed_help: Some("/router [auto|fast|deep|codex|chart] <query> (alias /route)"),
        aliases: &["/route"],
        show_in_picker: true,
    },
    SlashCommandDef {
        id: "/exit",
        name: "/exit",
        syntax: "/exit",
        icon: "🚪",
        description: "Close the browser tab; the server keeps running",
        detailed_help: None,
        aliases: &["/quit", "/q"],
        show_in_picker: true,
    },
];

/// Full command catalog combining core commands with slash commands derived
/// from `crate::render::registry::REGISTRY`.
pub static SLASH_COMMANDS: Lazy<Vec<SlashCommandDef>> = Lazy::new(|| {
    let mut cmds = CORE_SLASH_COMMANDS.to_vec();
    let exit_pos = cmds
        .iter()
        .position(|c| c.id == "/exit")
        .unwrap_or(cmds.len());
    let render_cmds: Vec<SlashCommandDef> = crate::render::registry::REGISTRY
        .iter()
        .filter_map(|k| k.slash)
        .map(|s| SlashCommandDef {
            id: s.id,
            name: s.name,
            syntax: s.syntax,
            icon: s.icon,
            description: s.description,
            detailed_help: s.detailed_help,
            aliases: s.aliases,
            show_in_picker: true,
        })
        .collect();
    cmds.splice(exit_pos..exit_pos, render_cmds);
    cmds
});

/// Case-insensitive, allocation-free `starts_with` (TS
/// `syntax.toLowerCase().startsWith(trimmed)` — both sides are ASCII here).
fn starts_with_ci(haystack: &str, prefix: &str) -> bool {
    let h = haystack.as_bytes();
    let p = prefix.as_bytes();
    h.len() >= p.len()
        && h[..p.len()]
            .iter()
            .zip(p)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Filter slash commands matching the user's `/…` query prefix.
/// Matches on syntax, command name, or defined aliases (TS
/// `find_matching_commands`). Hidden commands (`show_in_picker: false`, e.g.
/// `/commands` which IS the picker) are excluded so the inline suggestions
/// and the `/commands` modal stay in parity.
pub fn find_matching_commands(query: &str) -> Vec<Suggestion> {
    let trimmed = query.trim().to_ascii_lowercase();
    if !trimmed.starts_with('/') {
        return Vec::new();
    }

    let to_suggestion = |cmd: &SlashCommandDef| Suggestion {
        name: cmd.name.to_string(),
        syntax: cmd.syntax.to_string(),
        icon: cmd.icon.to_string(),
        description: cmd.description.to_string(),
    };

    // If just "/", return all visible commands in canonical order
    if trimmed == "/" {
        return SLASH_COMMANDS
            .iter()
            .filter(|cmd| cmd.show_in_picker)
            .map(to_suggestion)
            .collect();
    }

    SLASH_COMMANDS
        .iter()
        .filter(|cmd| {
            if !cmd.show_in_picker {
                return false;
            }
            starts_with_ci(cmd.syntax, &trimmed)
                || starts_with_ci(cmd.name, &trimmed)
                || cmd.aliases.iter().any(|a| starts_with_ci(a, &trimmed))
        })
        .map(to_suggestion)
        .collect()
}

/// Options formatted for the OptionPicker component (`/commands` modal).
/// TS emits `{ id, label: id, icon }` — no description/badge.
pub fn get_picker_commands() -> Vec<PickerOption> {
    SLASH_COMMANDS
        .iter()
        .filter(|cmd| cmd.show_in_picker)
        .map(|cmd| PickerOption {
            id: cmd.id.to_string(),
            label: cmd.id.to_string(),
            description: None,
            badge: None,
            icon: Some(cmd.icon.to_string()),
            is_current: false,
        })
        .collect()
}

/// SOTA addition (outside the TS-parity surface): the `/commands` modal with
/// every command self-explanatory — description text + `[syntax]` badge, so
/// the picker alone teaches what each command does and how to call it.
pub fn get_picker_commands_detailed() -> Vec<PickerOption> {
    SLASH_COMMANDS
        .iter()
        .filter(|cmd| cmd.show_in_picker)
        .map(|cmd| PickerOption {
            id: cmd.id.to_string(),
            label: cmd.id.to_string(),
            description: Some(cmd.description.to_string()),
            badge: Some(cmd.syntax.to_string()),
            icon: Some(cmd.icon.to_string()),
            is_current: false,
        })
        .collect()
}

/// What a command needs beyond the catalog itself (drives `/doctor` and the
/// `/help <command>` readiness line). Empty = always available.
pub fn command_requirement(id: &str) -> &'static str {
    match id {
        "/plan" | "/go" | "/goal" | "/init" | "/redo" | "/review" | "/quiz" | "/soap"
        | "/script" | "/chart" | "/diagram" => "GEMINI_API_KEY",
        "/sessions" => "MONGODB_URI",
        "/undo" | "/commit" | "/diff" => "git repository",
        _ => "",
    }
}

/// Resolve a single command from user text: exact id/name, alias, or a bare
/// word with the leading `/` optional (`/help plan` and `/help /go` both
/// work; aliases resolve too). Case-insensitive like the suggestion ladder.
pub fn find_command(query: &str) -> Option<&'static SlashCommandDef> {
    let q = query.trim().trim_start_matches('/').to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    SLASH_COMMANDS.iter().find(|cmd| {
        cmd.id.trim_start_matches('/') == q
            || cmd.name.trim_start_matches('/') == q
            || cmd.aliases.iter().any(|a| a.trim_start_matches('/') == q)
    })
}

// ─────────────────────────────────────────────
// Tests (port of `config/commands.test.ts`)
// ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Port of TS `should define all required slash commands …`.
    #[test]
    fn defines_all_required_slash_commands() {
        let ids: Vec<&str> = SLASH_COMMANDS.iter().map(|c| c.id).collect();
        for required in [
            "/new",
            "/review",
            "/goal",
            "/redo",
            "/sessions",
            "/commands",
            "/model",
            "/mode",
            "/clear",
            "/help",
            "/exit",
        ] {
            assert!(ids.contains(&required), "missing {required}");
        }
    }

    /// Port of TS `all command IDs and syntaxes must start with /`.
    #[test]
    fn all_ids_and_syntaxes_start_with_slash() {
        for cmd in SLASH_COMMANDS.iter() {
            assert!(cmd.id.starts_with('/'));
            assert!(cmd.syntax.starts_with('/'));
            assert!(!cmd.description.is_empty());
            assert!(!cmd.icon.is_empty());
        }
    }

    /// Port of TS `returns all visible commands when query is "/"`.
    #[test]
    fn slash_query_returns_all_visible_commands() {
        let all = find_matching_commands("/");
        let visible = SLASH_COMMANDS.iter().filter(|c| c.show_in_picker).count();
        assert_eq!(all.len(), visible);
        // Hidden commands (show_in_picker: false) excluded from suggestions
        assert!(!all.iter().any(|c| c.name == "/commands"));
        assert_eq!(all[0].name, "/new");
        assert_eq!(all[1].name, "/review");
    }

    /// Port of TS `matches /new when typing /n or /new`.
    #[test]
    fn matches_new_by_prefix() {
        let match_n = find_matching_commands("/n");
        assert!(match_n.iter().any(|c| c.name == "/new"));

        let match_new = find_matching_commands("/new");
        assert_eq!(match_new.len(), 1);
        assert_eq!(match_new[0].name, "/new");
    }

    /// Port of TS `matches /review when typing /r, /re, or /review`.
    #[test]
    fn matches_review_by_prefix() {
        let match_r = find_matching_commands("/r");
        assert!(match_r.iter().any(|c| c.name == "/review"));

        let match_rev = find_matching_commands("/rev");
        assert_eq!(match_rev.len(), 1);
        assert_eq!(match_rev[0].name, "/review");
    }

    /// Port of TS `matches /goal when typing /g, /go, or /goal`.
    #[test]
    fn matches_goal_by_prefix() {
        let match_g = find_matching_commands("/g");
        assert!(match_g.iter().any(|c| c.name == "/goal"));

        let match_goal = find_matching_commands("/goal");
        assert_eq!(match_goal.len(), 1);
        assert_eq!(match_goal[0].name, "/goal");
    }

    /// Port of TS `matches /sessions when typing /s or alias /session`.
    #[test]
    fn matches_sessions_by_prefix_and_alias() {
        let match_s = find_matching_commands("/s");
        assert!(match_s.iter().any(|c| c.name == "/sessions"));

        let match_alias = find_matching_commands("/session");
        assert!(match_alias.iter().any(|c| c.name == "/sessions"));
    }

    /// Port of TS `matches command aliases correctly`.
    #[test]
    fn matches_aliases() {
        let match_cls = find_matching_commands("/cls");
        assert!(match_cls.iter().any(|c| c.name == "/clear"));

        let match_quit = find_matching_commands("/quit");
        assert!(match_quit.iter().any(|c| c.name == "/exit"));

        let match_q = find_matching_commands("/q");
        assert!(match_q.iter().any(|c| c.name == "/exit"));
    }

    /// Port of TS `returns empty array when query does not start with / or no matches`.
    #[test]
    fn empty_for_non_matching_or_non_slash_queries() {
        assert!(find_matching_commands("hello").is_empty());
        assert!(find_matching_commands("/nonexistentcommand").is_empty());
    }

    /// Port of TS `getPickerCommands formats items for OptionPicker without
    /// /commands circular entry`.
    #[test]
    fn picker_commands_exclude_commands_entry() {
        let options = get_picker_commands();
        assert!(!options.is_empty());
        assert!(options.iter().any(|o| o.id == "/review"));
        assert!(options.iter().any(|o| o.id == "/goal"));
        assert!(!options.iter().any(|o| o.id == "/commands"));
    }

    /// Extra parity checks: suggestion shape matches the TS `CommandSuggestion`
    /// mapping, and picker options carry only `{ id, label = id, icon }`.
    #[test]
    fn suggestion_and_picker_shapes() {
        let s = &find_matching_commands("/model")[0];
        assert_eq!(
            (s.name.as_str(), s.syntax.as_str(), s.icon.as_str()),
            ("/model", "/model", "⚙️")
        );
        assert_eq!(
            s.description,
            "Choose Gemini model or switch with prompt (context preserved)"
        );

        let p = get_picker_commands()
            .into_iter()
            .find(|o| o.id == "/new")
            .unwrap();
        assert_eq!(p.label, "/new");
        assert_eq!(p.icon.as_deref(), Some("✨"));
        assert!(p.description.is_none());
        assert!(!p.is_current);
    }

    /// Case-insensitivity & whitespace trimming parity (TS `.trim().toLowerCase()`).
    #[test]
    fn query_normalization() {
        let padded = find_matching_commands("  /REV  ");
        assert!(!padded.is_empty());
        assert!(padded.iter().all(|c| c.name == "/review"));
        assert!(!find_matching_commands("/HELP").is_empty()); // alias-less prefix match
    }

    /// `/redo` (re-solve after a buggy answer) is registered, prefix-matches
    /// and exposes the `/retry` alias — no `/re`-collision with `/review`.
    #[test]
    fn redo_registered_with_alias() {
        let redo = find_matching_commands("/redo");
        assert_eq!(redo.len(), 1);
        assert_eq!(redo[0].name, "/redo");
        assert!(
            find_matching_commands("/retry")
                .iter()
                .any(|c| c.name == "/redo")
        );

        // Detailed help is wired so the picker can show usage syntax.
        let redo = SLASH_COMMANDS.iter().find(|c| c.id == "/redo").unwrap();
        assert_eq!(redo.detailed_help, Some("/redo [what was wrong]"));
    }

    /// `/plan` → `/go` → `/todo` planning harness: all three registered and
    /// prefix-matchable; `/go` additionally answers to `/implement`.
    /// (`/g` intentionally matches both `/goal` and `/go` — the slash ladder
    /// disambiguates the full command word.)
    #[test]
    fn plan_harness_commands_registered() {
        let plan = find_matching_commands("/plan");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].name, "/plan");
        assert_eq!(
            SLASH_COMMANDS
                .iter()
                .find(|c| c.id == "/plan")
                .unwrap()
                .detailed_help,
            Some("/plan <objective>")
        );

        let go = find_matching_commands("/go");
        assert!(go.iter().any(|c| c.name == "/go"));
        assert!(
            find_matching_commands("/implement")
                .iter()
                .any(|c| c.name == "/go")
        );
        assert_eq!(
            SLASH_COMMANDS
                .iter()
                .find(|c| c.id == "/go")
                .unwrap()
                .detailed_help,
            Some("/go [focus]")
        );

        let todo = find_matching_commands("/todo");
        assert_eq!(todo.len(), 1);
        assert_eq!(todo[0].name, "/todo");
        assert_eq!(
            SLASH_COMMANDS
                .iter()
                .find(|c| c.id == "/todo")
                .unwrap()
                .detailed_help,
            Some("/todo [clear]")
        );

        // /g prefix finds both goal and go (order: goal first).
        let g = find_matching_commands("/g");
        assert!(g.iter().any(|c| c.name == "/goal"));
        assert!(g.iter().any(|c| c.name == "/go"));
    }

    /// `/doctor` (command readiness diagnostics) is registered, prefix-
    /// matchable, exposes the `/diag` alias, and every other command
    /// requirement mapping stays honest.
    #[test]
    fn doctor_registered_with_alias_and_requirements() {
        let doctor = find_command("/doctor").expect("doctor resolves");
        assert_eq!(doctor.aliases, &["/diag"]);
        assert_eq!(doctor.detailed_help, Some("/doctor"));
        assert!(
            find_matching_commands("/diag")
                .iter()
                .any(|c| c.name == "/doctor")
        );

        // Requirement map used by /doctor and /help <command>.
        assert_eq!(command_requirement("/plan"), "GEMINI_API_KEY");
        assert_eq!(command_requirement("/sessions"), "MONGODB_URI");
        assert_eq!(command_requirement("/undo"), "git repository");
        assert_eq!(command_requirement("/clear"), "");
        assert_eq!(command_requirement("/doctor"), "");
    }

    /// The detailed `/commands` picker teaches each command in place:
    /// description + `[syntax]` badge on every row (TS-verbatim
    /// `get_picker_commands` stays bare — parity surface untouched).
    #[test]
    fn detailed_picker_carries_descriptions_and_syntax() {
        let bare = get_picker_commands();
        assert!(
            bare.iter()
                .all(|o| o.description.is_none() && o.badge.is_none())
        );

        let detailed = get_picker_commands_detailed();
        assert_eq!(detailed.len(), bare.len(), "same rows, richer payloads");
        let plan = detailed.iter().find(|o| o.id == "/plan").unwrap();
        assert_eq!(
            plan.description.as_deref(),
            Some("Plan mode: read-only codebase research → implementation plan → approve")
        );
        assert_eq!(plan.badge.as_deref(), Some("/plan"));
        assert_eq!(plan.icon.as_deref(), Some("🧭"));
    }

    /// `/help <command>` resolution: full id, bare word, or alias —
    /// case-insensitive, no match → None (the app renders a fallback).
    #[test]
    fn find_command_resolves_ids_words_and_aliases() {
        assert_eq!(find_command("/plan").unwrap().id, "/plan");
        assert_eq!(find_command("plan").unwrap().id, "/plan");
        assert_eq!(find_command("  PLAN ").unwrap().id, "/plan");
        assert_eq!(find_command("implement").unwrap().id, "/go");
        assert_eq!(find_command("/diag").unwrap().id, "/doctor");
        assert!(find_command("").is_none());
        assert!(find_command("/nonexistentcommand").is_none());
    }

    /// Wiring guarantee behind `/doctor`'s "all wired" claim: every catalog
    /// id resolves to a web dispatch action. This catches catalog entries
    /// which render in suggestions but have no browser-side handler.
    #[test]
    fn every_catalog_command_is_wired_in_the_dispatch_ladder() {
        for cmd in SLASH_COMMANDS.iter() {
            assert!(
                crate::web::slash::classify(cmd.id).is_some(),
                "command {} is cataloged but has no web dispatch action",
                cmd.id
            );
        }
    }

    #[test]
    fn registry_slash_commands_are_in_catalog() {
        for kind in crate::render::REGISTRY {
            if let Some(slash) = kind.slash {
                let found = find_command(slash.id).expect("registry slash command in catalog");
                assert_eq!(found.syntax, slash.syntax);
            }
        }
        assert!(find_command("/chart").is_some());
        assert!(find_command("/diagram").is_some());
    }

    #[test]
    fn every_dispatched_command_is_in_catalog() {
        for word in [
            "/new", "/clear", "/plan", "/go", "/model", "/mode", "/compact",
            "/todo", "/sessions", "/help", "/commands", "/doctor", "/memory",
            "/init", "/redo", "/goal", "/review", "/undo", "/quiz", "/soap",
            "/script", "/export", "/stats", "/tree", "/calc", "/templates",
            "/commit", "/diff", "/context", "/permissions", "/prompt",
            "/chart", "/diagram", "/blast", "/router", "/exit",
        ] {
            assert!(
                find_command(word).is_some(),
                "dispatched command {word} is missing from SLASH_COMMANDS catalog"
            );
        }
    }
}
