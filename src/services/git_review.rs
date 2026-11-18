//! Git inspection & code review prompt builder (port of `services/git-review.ts`).
//!
//! Security model (parity with TS):
//! - every git invocation runs WITHOUT a shell (`std::process::Command` with
//!   explicit argv), so user-supplied refs are never interpolated into a shell,
//! - user-supplied refs are first resolved via `rev-parse --verify …^{commit}`
//!   and only the resolved 40-hex SHA is ever used by later commands.

use crate::types::{GitReviewData, GitReviewTarget, ReviewTargetType};
use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;
use std::process::{Command, Stdio};

/// Determines the longest stat/log lines we will accept before truncating.
pub const MAX_STAT_CHARS: usize = 4_000;
pub const MAX_LOG_COMMITS: u32 = 50;
pub const MAX_UNTRACKED_FILE_BYTES: u64 = 8_192;

/// Cap passed down from the TS `execFileSync` `maxBuffer` (10MB).
const MAX_OUTPUT_BYTES: usize = 10 * 1024 * 1024;
/// Default review-diff cap (`truncateOutput` is shared by diff and stats).
const MAX_DIFF_CHARS: usize = 35_000;
/// Max untracked files whose content is sampled into the working-tree diff.
const MAX_UNTRACKED_SECTIONS: usize = 20;

/// Stable output settings for every git invocation: no pager, no ANSI color,
/// no quote-path escaping so paths render raw.
pub const GIT_CONFIG_ARGS: [&str; 6] = [
    "-c",
    "core.pager=cat",
    "-c",
    "color.ui=never",
    "-c",
    "core.quotePath=off",
];

static FULL_SHA_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[0-9a-fA-F]{40}$").unwrap());
/// A git ref as typed by a user: no leading dash, no whitespace, nothing
/// outside the safe punctuation set (`--help`, `-c …`, `--git-dir=…` all fail).
static REF_INPUT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[A-Za-z0-9._/~^{}][A-Za-z0-9._/~^{}-]*$").unwrap());

/// `Math.round(x / 1024)` on integer KB sizes.
const fn kb(bytes: usize) -> usize {
    (bytes + 512) / 1024
}

/// Read at most `cap + 1` bytes from `reader` — enough to know whether the
/// child exceeded the buffer. Never accumulates more than the cap itself.
fn read_capped(mut reader: impl std::io::Read, cap: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => return Ok((buf, false)),
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > cap {
                    return Ok((buf, true));
                }
            }
            Err(e) => return Err(e),
        }
    }
}

/// Runs `git [args]` WITHOUT a shell (Command with explicit argv).
/// Mirrors the TS `execFileSync` error mapping: nonzero exit → error carrying
/// the trimmed stderr (when present). Stdout/stderr are capped at read time —
/// a giant `git show`/`git diff` kills the child instead of buffering GBs.
pub fn run_git(args: &[&str], cwd: &Path) -> anyhow::Result<String> {
    let mut child = Command::new("git")
        .args(GIT_CONFIG_ARGS)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to spawn git: {e}"))?;

    let stdout = child.stdout.take().expect("stdout piped");
    let stderr = child.stderr.take().expect("stderr piped");
    let stdout_handle = std::thread::spawn(move || read_capped(stdout, MAX_OUTPUT_BYTES));
    let stderr_handle = std::thread::spawn(move || read_capped(stderr, MAX_OUTPUT_BYTES));
    let (out, stdout_truncated) = stdout_handle
        .join()
        .map_err(|_| anyhow::anyhow!("git stdout reader panicked"))??;
    let (err, stderr_truncated) = stderr_handle
        .join()
        .map_err(|_| anyhow::anyhow!("git stderr reader panicked"))??;
    if stdout_truncated || stderr_truncated {
        let _ = child.kill();
        let _ = child.wait();
        anyhow::bail!("stdout maxBuffer exceeded");
    }
    let status = child
        .wait()
        .map_err(|e| anyhow::anyhow!("failed to wait on git: {e}"))?;

    if status.success() {
        return Ok(String::from_utf8_lossy(&out).trim().to_string());
    }
    let stderr = String::from_utf8_lossy(&err).trim().to_string();
    if !stderr.is_empty() {
        anyhow::bail!("{stderr}");
    }
    anyhow::bail!("git exited with status {status}");
}

/// Validates a user-supplied git ref by resolving it to a concrete SHA.
/// Never returns the raw input — malicious strings fail verification here
/// instead of being echoed into later commands.
pub fn resolve_commit_ref(git_ref: &str, cwd: &Path) -> anyhow::Result<String> {
    let trimmed = git_ref.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Empty git ref.");
    }
    // Reject anything that could be mistaken for a flag before it reaches
    // the command line (`--help`, `-c …`): refs are hashes, names, tags,
    // or `~`/`^` suffix chains, never leading dashes.
    if !REF_INPUT_RE.is_match(trimmed) {
        anyhow::bail!("Invalid git ref: `{git_ref}`");
    }
    let resolved = run_git(
        &["rev-parse", "--verify", "--end-of-options", &format!("{trimmed}^{{commit}}")],
        cwd,
    )
    .map_err(|_| anyhow::anyhow!("Invalid git ref: `{git_ref}`"))?;
    if resolved.is_empty() || !FULL_SHA_RE.is_match(&resolved) {
        anyhow::bail!("Invalid git ref: `{git_ref}`");
    }
    Ok(resolved)
}

pub fn is_git_repository(cwd: &Path) -> bool {
    match run_git(&["rev-parse", "--is-inside-work-tree"], cwd) {
        Ok(res) => res == "true",
        Err(_) => false,
    }
}

pub fn get_current_branch(cwd: &Path) -> String {
    run_git(&["rev-parse", "--abbrev-ref", "HEAD"], cwd).unwrap_or_else(|_| "unknown".into())
}

/// Branch name straight from one `rev-parse --abbrev-ref HEAD` spawn:
/// `Some(name)` on success, `None` when git fails (not a repo, unborn
/// HEAD, …). The welcome header uses this single-spawn variant instead of
/// pair-spawning [`is_git_repository`] + [`get_current_branch`].
pub fn get_current_branch_raw(cwd: &Path) -> Option<String> {
    run_git(&["rev-parse", "--abbrev-ref", "HEAD"], cwd).ok()
}

/// One entry of the recent-commit picker (`/review` → "Pick a commit…").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitSummary {
    /// Full 40-hex SHA (used as the review target — always verified again).
    pub hash: String,
    /// Abbreviated SHA for display.
    pub short: String,
    pub author: String,
    /// Short date (`--date=short`, e.g. `2026-10-27`).
    pub date: String,
    pub subject: String,
}

/// Recent commits for the interactive review picker (newest first).
/// `%x1f` (unit separator) delimits fields so subjects containing spaces,
/// pipes or colons parse losslessly.
pub fn recent_commits(cwd: &Path, limit: u32) -> anyhow::Result<Vec<CommitSummary>> {
    let limit_arg = format!("-{limit}");
    let log = run_git(
        &[
            "log",
            "--date=short",
            &limit_arg,
            "--format=%H%x1f%h%x1f%an%x1f%ad%x1f%s",
        ],
        cwd,
    )?;
    Ok(log
        .split('\n')
        .filter(|l| !l.is_empty())
        .filter_map(|line| {
            let mut f = line.splitn(5, '\x1f');
            Some(CommitSummary {
                hash: f.next()?.to_string(),
                short: f.next()?.to_string(),
                author: f.next()?.to_string(),
                date: f.next()?.to_string(),
                subject: f.next()?.to_string(),
            })
        })
        .collect())
}

/// Local branch names for the interactive review picker (`/review` →
/// "Pick a branch…"). `--format` emits bare refnames — no `* HEAD` marker
/// rows to filter, detached or not.
pub fn list_branches(cwd: &Path) -> Vec<String> {
    run_git(&["branch", "--format=%(refname:short)"], cwd)
        .map(|out| {
            out.split('\n')
                .map(|b| b.trim().to_string())
                .filter(|b| !b.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// `String.slice(3)` on a porcelain status line (byte-safe: first 3 bytes are
/// the ASCII status columns).
fn slice3(line: &str) -> &str {
    line.get(3..).unwrap_or("")
}

/// JS-style integer division: `Math.round(len / 1024)` via integer rounding.
const fn round_kb(bytes: usize) -> usize {
    kb(bytes)
}

/// General text truncation used for diff AND stat summaries to avoid hitting
/// context limits while preserving the head of the output. Length is measured
/// (and cut) in chars (the TS source is UTF-16 — identical for ASCII).
fn truncate_output(text: &str, max_chars: usize) -> String {
    let len = text.chars().count();
    if len <= max_chars {
        return text.to_string();
    }
    let mut out = String::with_capacity(max_chars + 96);
    out.extend(text.chars().take(max_chars));
    out.push_str(&format!(
        "\n\n... [truncated: total {}KB. Showing first {}KB] ...",
        round_kb(len),
        round_kb(max_chars)
    ));
    out
}

fn truncate_diff(diff: &str) -> String {
    truncate_output(diff, MAX_DIFF_CHARS)
}

/// Gathers diffs/stats/logs for the target review scope.
pub fn gather_git_review_data(target: &GitReviewTarget, cwd: &Path) -> GitReviewData {
    if !is_git_repository(cwd) {
        return GitReviewData {
            is_repo: false,
            branch: String::new(),
            target_description: "Not a git repository".into(),
            files_changed: Vec::new(),
            stat_summary: String::new(),
            diff: String::new(),
            commit_message: None,
            commit_author: None,
            commit_date: None,
            has_changes: false,
            error: Some("Current directory is not a git repository.".into()),
        };
    }

    let branch = get_current_branch(cwd);

    let result = gather_by_type(target, cwd, &branch);
    match result {
        Ok(data) => data,
        Err(e) => GitReviewData {
            is_repo: true,
            branch,
            target_description: "Error gathering review data".into(),
            files_changed: Vec::new(),
            stat_summary: String::new(),
            diff: String::new(),
            commit_message: None,
            commit_author: None,
            commit_date: None,
            has_changes: false,
            error: Some(e.to_string()),
        },
    }
}

fn gather_by_type(
    target: &GitReviewTarget,
    cwd: &Path,
    branch: &str,
) -> anyhow::Result<GitReviewData> {
    match target.target_type {
        ReviewTargetType::WorkingTree => {
            // Uncommitted changes: both unstaged and staged (+ untracked files)
            let status = run_git(&["status", "--porcelain"], cwd)?;
            if status.is_empty() {
                // Working tree is clean → fall back to reviewing the last commit.
                return Ok(gather_git_review_data(
                    &GitReviewTarget {
                        target_type: ReviewTargetType::Commit,
                        commit_hash: Some("HEAD".into()),
                        ..Default::default()
                    },
                    cwd,
                ));
            }

            let status_lines: Vec<&str> = status
                .split('\n')
                .map(|l| l.trim_end())
                .filter(|l| !l.is_empty())
                .collect();
            let files_changed: Vec<String> = status_lines
                .iter()
                .map(|l| slice3(l).trim().to_string())
                .filter(|f| !f.is_empty())
                .collect();
            let untracked_paths: Vec<&str> = status_lines
                .iter()
                .filter(|l| l.starts_with("?? "))
                .map(|l| slice3(l).trim())
                .collect();

            let tracked_diff = run_git(&["diff", "HEAD"], cwd)?;
            let first_stat = run_git(&["diff", "HEAD", "--stat"], cwd)?;
            let stat_summary = if first_stat.is_empty() {
                run_git(&["status", "--short"], cwd)?
            } else {
                first_stat
            };

            // `git diff HEAD` cannot show untracked files — fetch their content
            // directly from disk (capped) so the model can review NEW files too.
            let mut untracked_sections = String::new();
            let mut untracked_count = 0usize;
            for rel_path in &untracked_paths {
                if untracked_count >= MAX_UNTRACKED_SECTIONS {
                    untracked_sections.push_str(&format!(
                        "\n... [{} more untracked files omitted]",
                        untracked_paths.len() - untracked_count
                    ));
                    break;
                }
                let abs_path = cwd.join(rel_path);
                let is_file = std::fs::metadata(&abs_path)
                    .map(|m| m.is_file())
                    .unwrap_or(false);
                if !is_file {
                    continue; // Unreadable/unlinked between status and read
                }
                let raw = match std::fs::read(&abs_path) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                let shown_cutoff = (raw.len() as u64).min(MAX_UNTRACKED_FILE_BYTES) as usize;
                let shown = String::from_utf8_lossy(&raw[..shown_cutoff]).to_string();
                untracked_sections.push_str(&format!("\n\n--- NEW FILE: {rel_path} ---\n{shown}"));
                if raw.len() as u64 > MAX_UNTRACKED_FILE_BYTES {
                    untracked_sections
                        .push_str(&format!("\n... [truncated: {}KB total]", kb(raw.len())));
                }
                untracked_count += 1;
            }

            Ok(GitReviewData {
                is_repo: true,
                branch: branch.to_string(),
                target_description: format!("Uncommitted changes ({} files)", files_changed.len()),
                files_changed,
                stat_summary,
                diff: format!(
                    "{}{}",
                    if tracked_diff.is_empty() {
                        "(No tracked changes staged or unstaged)".to_string()
                    } else {
                        tracked_diff
                    },
                    untracked_sections
                ),
                has_changes: true,
                ..Default::default()
            })
        }

        ReviewTargetType::Staged => {
            let stat_summary = run_git(&["diff", "--cached", "--stat"], cwd)?;
            let diff = run_git(&["diff", "--cached"], cwd)?;
            // `--name-only` avoids parsing --stat line decorations (renames,
            // trailing "N files changed" summaries)
            let files_changed_list = run_git(&["diff", "--cached", "--name-only"], cwd)?;
            let files_changed: Vec<String> = if files_changed_list.is_empty() {
                Vec::new()
            } else {
                files_changed_list
                    .split('\n')
                    .filter(|f| !f.is_empty())
                    .map(String::from)
                    .collect()
            };
            let has_changes = !diff.is_empty();

            Ok(GitReviewData {
                is_repo: true,
                branch: branch.to_string(),
                target_description: format!("Staged changes ({} files)", files_changed.len()),
                files_changed,
                stat_summary: if stat_summary.is_empty() {
                    "No staged changes".into()
                } else {
                    stat_summary
                },
                diff: if diff.is_empty() {
                    "No staged changes found. Use `git add` or run `/review` to review uncommitted changes.".to_string()
                } else {
                    diff
                },
                has_changes,
                ..Default::default()
            })
        }

        ReviewTargetType::Commit => {
            // SECURITY: the commit ref comes from user input (`/review commit <hash>`).
            // Verify it and use only the resolved SHA for every subsequent command.
            let resolved_hash =
                resolve_commit_ref(target.commit_hash.as_deref().unwrap_or("HEAD"), cwd)?;
            let commit_info = run_git(
                &[
                    "log",
                    "-1",
                    "--format=%H%n%an <%ae>%n%ad%n%s",
                    &resolved_hash,
                ],
                cwd,
            )?;
            let mut info_lines = commit_info.split('\n');
            let full_hash = info_lines.next().unwrap_or("").to_string();
            let author = info_lines.next().unwrap_or("");
            let date = info_lines.next().unwrap_or("");
            let subject = info_lines.next().unwrap_or("");
            let short_hash: String = {
                let src = if full_hash.is_empty() {
                    resolved_hash.as_str()
                } else {
                    full_hash.as_str()
                };
                src.chars().take(8).collect()
            };
            let stat_summary = run_git(&["show", "--stat", "--format=", &resolved_hash], cwd)?;
            let diff = run_git(&["show", "--format=", &resolved_hash], cwd)?;
            let files_changed_list = run_git(
                &[
                    "diff-tree",
                    "--no-commit-id",
                    "-r",
                    "--name-only",
                    "--root",
                    &resolved_hash,
                ],
                cwd,
            )?;
            let files_changed: Vec<String> = if files_changed_list.is_empty() {
                Vec::new()
            } else {
                files_changed_list
                    .split('\n')
                    .filter(|f| !f.is_empty())
                    .map(String::from)
                    .collect()
            };
            let has_changes = !diff.is_empty();

            Ok(GitReviewData {
                is_repo: true,
                branch: branch.to_string(),
                target_description: format!(
                    "Commit {}: \"{}\"",
                    short_hash,
                    if subject.is_empty() {
                        "No message"
                    } else {
                        subject
                    }
                ),
                files_changed,
                stat_summary,
                diff,
                commit_message: Some(subject.to_string()),
                commit_author: Some(author.to_string()),
                commit_date: Some(date.to_string()),
                has_changes,
                ..Default::default()
            })
        }

        ReviewTargetType::LastCommits => {
            let count = target.count.unwrap_or(2).clamp(1, 10) as usize;
            let count_arg = format!("-{count}");
            let log_stat = run_git(&["log", &count_arg, "--stat"], cwd)?;
            let diff = run_git(&["log", &count_arg, "-p"], cwd)?;
            let has_changes = !diff.is_empty();

            Ok(GitReviewData {
                is_repo: true,
                branch: branch.to_string(),
                target_description: format!("Last {count} commits on branch {branch}"),
                files_changed: Vec::new(),
                stat_summary: log_stat,
                diff,
                has_changes,
                ..Default::default()
            })
        }

        ReviewTargetType::Branch => {
            let target_branch = target.branch_name.as_deref().unwrap_or("main").to_string();
            // SECURITY: branch names are user input — validate as a commit and use
            // the resolved SHA (a branch tip SHA ranges over the same commits as
            // the branch ref for A...HEAD asymmetric diffs).
            let base_sha = resolve_commit_ref(&target_branch, cwd)?;
            let range = format!("{base_sha}...HEAD");
            let stat_summary = run_git(&["diff", "--stat", &range], cwd)?;
            let diff = run_git(&["diff", &range], cwd)?;
            let commits_between = run_git(
                &[
                    "log",
                    "--oneline",
                    "--max-count",
                    &MAX_LOG_COMMITS.to_string(),
                    &range,
                ],
                cwd,
            )?;
            let files_changed_list = run_git(&["diff", "--name-only", &range], cwd)?;
            let files_changed: Vec<String> = if files_changed_list.is_empty() {
                Vec::new()
            } else {
                files_changed_list
                    .split('\n')
                    .filter(|f| !f.is_empty())
                    .map(String::from)
                    .collect()
            };
            let has_changes = !diff.is_empty();

            Ok(GitReviewData {
                is_repo: true,
                branch: branch.to_string(),
                target_description: format!("Branch diff: {branch} vs {target_branch}"),
                files_changed,
                stat_summary: format!("{stat_summary}\n\nCommits:\n{commits_between}"),
                diff,
                has_changes,
                ..Default::default()
            })
        }
    }
}

/// Builds the full review prompt for the model (markdown, ported verbatim).
pub fn build_review_prompt(data: &GitReviewData) -> String {
    build_review_prompt_with_focus(data, None)
}

/// `build_review_prompt` plus a user-supplied focus hint (`/review <focus>`):
/// the model must prioritize the focus area in every review section while
/// still flagging anything critical outside it.
pub fn build_review_prompt_with_focus(data: &GitReviewData, focus: Option<&str>) -> String {
    if !data.has_changes {
        return format!(
            "The user requested a code review for {}, but no diff or changes were found.\n\
             Please provide a helpful message explaining that the working tree is clean and \
             offer suggestions (e.g. `/review commit <hash>`, `/review branch main`, or check \
             another branch).",
            data.target_description
        );
    }

    let clean_diff = truncate_diff(&data.diff);
    let clean_stat = truncate_output(&data.stat_summary, MAX_STAT_CHARS);
    let focus_section = focus
        .map(|f| format!("### 🎯 Review Focus\n{f}\n\n"))
        .unwrap_or_default();

    format!(
        "Please perform an expert, production-grade Code Review for the following changes.\n\n\
### 📋 Target: {target}\n\
- **Branch:** `{branch}`\n\
{author_line}\n\
{date_line}\n\
{message_line}\n\n\
{focus_section}\
### 📊 Changed Files & Statistics\n\
```\n\
{stat}\n\
```\n\n\
### 🔍 Diff\n\
```diff\n\
{diff}\n\
```\n\n\
---\n\n\
### Review Instructions\n\
{focus_directive}\
Please analyze these changes and structure your review with the following sections:\n\n\
1. **Executive Summary**: High-level synthesis of what these changes accomplish and their architectural intent.\n\
2. **Quality & Correctness**: Verify logic, edge cases, error handling, null/undefined safety, and typing.\n\
3. **Potential Bugs & Security**: Flag any critical issues, security vulnerabilities, unintended side-effects, or race conditions.\n\
4. **Performance & Clean Code**: Note any performance regressions, unneeded allocations, code smells, or style inconsistencies.\n\
5. **Concrete Recommendations**: Provide actionable fenced code snippets showing how to fix any issues identified.\n\
6. **Verdict**: One of [✅ Ready to merge], [⚠️ Needs minor improvements], or [❌ Needs revision before merging].",
        target = data.target_description,
        branch = data.branch,
        author_line = data
            .commit_author
            .as_ref()
            .map(|a| format!("- **Author:** {a}"))
            .unwrap_or_default(),
        date_line = data
            .commit_date
            .as_ref()
            .map(|d| format!("- **Date:** {d}"))
            .unwrap_or_default(),
        message_line = data
            .commit_message
            .as_ref()
            .map(|m| format!("- **Commit Message:** `{m}`"))
            .unwrap_or_default(),
        focus_section = focus_section,
        focus_directive = focus
            .map(|_| {
                "**The user named a specific focus for this review — treat it as the top priority.**\n\
                  Pay special attention to the Review Focus area in EVERY section below; still flag \
                  anything critical you notice outside it.\n"
            })
            .unwrap_or(""),
        stat = clean_stat,
        diff = clean_diff
    )
}

/// `/review [commit <ref>|last <n>|branch <name>|staged|changes]`
pub fn parse_review_args(arg_string: &str) -> GitReviewTarget {
    split_review_args(arg_string).0
}

/// A leading token that names a commit ref on its own (`HEAD~1`, `abc1234`,
/// full SHAs) — `/review abc1234 <focus text>` reviews that commit.
fn looks_like_commit_ref(token: &str) -> bool {
    let char_len = token.chars().count();
    let hex_like = (4..=40).contains(&char_len) && token.chars().all(|c| c.is_ascii_hexdigit());
    let lower = token.to_ascii_lowercase();
    hex_like || lower.starts_with("head") || token.contains('~') || token.contains('^')
}

/// Extended `/review` invocation parser: a recognized target spec is
/// consumed first, and EVERYTHING after it becomes the focus text — a
/// natural-language hint the model must prioritize (e.g.
/// `/review last 3 keep tests in mind`, `/review focus on the auth module`).
/// Returns `(target, focus)`; unrecognized leading words are the whole
/// focus (reviewing the default uncommitted changes).
pub fn split_review_args(arg_string: &str) -> (GitReviewTarget, Option<String>) {
    let trimmed = arg_string.trim();
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.is_empty() {
        return (GitReviewTarget::default(), None);
    }

    let sub = parts[0].to_ascii_lowercase();
    let (consumed, target) = match sub.as_str() {
        "staged" | "cached" => (
            1,
            GitReviewTarget {
                target_type: ReviewTargetType::Staged,
                ..Default::default()
            },
        ),
        "commit" | "c" => (
            parts.len().min(2),
            GitReviewTarget {
                target_type: ReviewTargetType::Commit,
                commit_hash: parts.get(1).map(|s| s.to_string()).or_else(|| Some("HEAD".into())),
                ..Default::default()
            },
        ),
        "last" | "commits" | "recent" => (
            parts.len().min(2),
            GitReviewTarget {
                target_type: ReviewTargetType::LastCommits,
                count: Some(js_parse_int(parts.get(1).copied().unwrap_or("2")).unwrap_or(2) as u32),
                ..Default::default()
            },
        ),
        "branch" | "b" => (
            parts.len().min(2),
            GitReviewTarget {
                target_type: ReviewTargetType::Branch,
                branch_name: parts.get(1).map(|s| s.to_string()).or_else(|| Some("main".into())),
                ..Default::default()
            },
        ),
        _ => {
            if looks_like_commit_ref(parts[0]) {
                (
                    1,
                    GitReviewTarget {
                        target_type: ReviewTargetType::Commit,
                        commit_hash: Some(parts[0].to_string()),
                        ..Default::default()
                    },
                )
            } else {
                // Free text → focus on the default (uncommitted) review.
                return (GitReviewTarget::default(), Some(trimmed.to_string()));
            }
        }
    };

    let focus = parts[consumed..].join(" ");
    (target, (!focus.is_empty()).then_some(focus))
}

/// `parseInt(s, 10)`: leading (optionally signed) integer digits only.
fn js_parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let end = digits
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map(|(i, _)| i)
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    let v: i64 = digits[..end].parse().ok()?;
    Some(if neg { -v } else { v })
}

/// Result of an automated or message-guided git commit.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitResult {
    pub commit_sha: String,
    pub branch: String,
    pub message: String,
    pub files_count: usize,
    pub stat_summary: String,
}

/// Working-tree diff details for the quick `/diff` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitWorkingDiff {
    pub is_repo: bool,
    pub branch: String,
    pub has_changes: bool,
    pub stat_summary: String,
    pub diff: String,
    pub files_changed: Vec<String>,
}

/// Working-tree diff inspector for `/diff [path]`.
pub fn get_working_tree_diff(cwd: &Path, subpath: Option<&str>) -> anyhow::Result<GitWorkingDiff> {
    if !is_git_repository(cwd) {
        anyhow::bail!("Not a git repository");
    }
    let branch = get_current_branch(cwd);
    let mut status_args = vec!["status", "--porcelain"];
    if let Some(p) = subpath {
        let p_trimmed = p.trim();
        if !p_trimmed.is_empty() {
            status_args.push("--");
            status_args.push(p_trimmed);
        }
    }
    let status_out = run_git(&status_args, cwd).unwrap_or_default();
    if status_out.trim().is_empty() {
        return Ok(GitWorkingDiff {
            is_repo: true,
            branch,
            has_changes: false,
            stat_summary: "Working tree clean".into(),
            diff: String::new(),
            files_changed: Vec::new(),
        });
    }

    let files_changed: Vec<String> = status_out
        .lines()
        .filter_map(|l| {
            let trimmed = l.trim();
            if trimmed.len() > 3 {
                Some(trimmed[3..].trim().to_string())
            } else {
                None
            }
        })
        .collect();

    let mut stat_args = vec!["diff", "HEAD", "--stat"];
    if let Some(p) = subpath {
        let p_trimmed = p.trim();
        if !p_trimmed.is_empty() {
            stat_args.push("--");
            stat_args.push(p_trimmed);
        }
    }
    let stat_summary = run_git(&stat_args, cwd).unwrap_or_else(|_| status_out.clone());

    let mut diff_args = vec!["diff", "HEAD"];
    if let Some(p) = subpath {
        let p_trimmed = p.trim();
        if !p_trimmed.is_empty() {
            diff_args.push("--");
            diff_args.push(p_trimmed);
        }
    }
    let mut diff = run_git(&diff_args, cwd).unwrap_or_default();
    if diff.is_empty() {
        diff = status_out.clone();
    }
    const MAX_DISPLAY_DIFF: usize = 20_000;
    if diff.len() > MAX_DISPLAY_DIFF {
        diff = format!(
            "{}\n\n... [Diff truncated — showing first {MAX_DISPLAY_DIFF} characters]",
            &diff[..MAX_DISPLAY_DIFF]
        );
    }

    Ok(GitWorkingDiff {
        is_repo: true,
        branch,
        has_changes: true,
        stat_summary,
        diff,
        files_changed,
    })
}

/// Heuristic conventional commit message generator based on changed files.
pub fn suggest_commit_message(files: &[String]) -> String {
    if files.is_empty() {
        return "chore: update repository files".into();
    }
    let all_docs = files.iter().all(|f| f.ends_with(".md") || f.starts_with("docs/"));
    if all_docs {
        return "docs: update documentation and project guides".into();
    }
    let all_tests = files.iter().all(|f| f.contains("test") || f.starts_with("tests/"));
    if all_tests {
        return "test: update test suites and assertions".into();
    }
    let all_web = files.iter().all(|f| f.starts_with("webui/") || f.ends_with(".tsx") || f.ends_with(".css"));
    if all_web {
        return "feat(web): update web interface components and styling".into();
    }
    let all_config = files.iter().all(|f| f == "Cargo.toml" || f == "Cargo.lock" || f == "package.json" || f == "bun.lock");
    if all_config {
        return "chore: update build dependencies and configuration".into();
    }
    if files.len() == 1 {
        let f = &files[0];
        let stem = Path::new(f).file_name().and_then(|n| n.to_str()).unwrap_or(f.as_str());
        return format!("feat: update {stem}");
    }
    let first = &files[0];
    let stem = Path::new(first).file_name().and_then(|n| n.to_str()).unwrap_or(first.as_str());
    format!("feat: update {stem} (+{} more files)", files.len() - 1)
}

/// Safe automated or user-specified commit creation (`/commit`).
pub fn create_git_commit(cwd: &Path, user_message: Option<&str>) -> anyhow::Result<GitCommitResult> {
    if !is_git_repository(cwd) {
        anyhow::bail!("Not a git repository");
    }
    let status = run_git(&["status", "--porcelain"], cwd)?;
    if status.trim().is_empty() {
        anyhow::bail!("Working tree clean, nothing to commit");
    }
    let files: Vec<String> = status
        .lines()
        .filter_map(|l| {
            let t = l.trim();
            if t.len() > 3 {
                Some(t[3..].trim().to_string())
            } else {
                None
            }
        })
        .collect();

    let commit_message = match user_message.map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => m.to_string(),
        None => suggest_commit_message(&files),
    };

    // Stage all changes: tracked modifications, additions, and deletions
    run_git(&["add", "-A"], cwd)?;

    // Commit with explicit message
    run_git(&["commit", "-m", &commit_message], cwd)?;

    let sha = run_git(&["rev-parse", "--short", "HEAD"], cwd).unwrap_or_else(|_| "HEAD".into());
    let branch = get_current_branch(cwd);
    let stat_summary = run_git(&["show", "--stat", "--oneline", "HEAD"], cwd).unwrap_or_default();

    Ok(GitCommitResult {
        commit_sha: sha,
        branch,
        message: commit_message,
        files_count: files.len(),
        stat_summary,
    })
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusEntry {
    pub path: String,
    pub status: String,
    pub staged: bool,
    pub additions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusReport {
    pub is_repo: bool,
    pub branch: String,
    pub has_changes: bool,
    pub files: Vec<GitStatusEntry>,
    pub stat_summary: String,
    pub total_additions: usize,
    pub total_deletions: usize,
}

/// Detailed structured git working-tree status report.
pub fn get_git_status_report(cwd: &Path) -> anyhow::Result<GitStatusReport> {
    if !is_git_repository(cwd) {
        anyhow::bail!("Not a git repository");
    }
    let branch = get_current_branch(cwd);
    let porcelain = run_git(&["status", "--porcelain"], cwd).unwrap_or_default();
    if porcelain.trim().is_empty() {
        return Ok(GitStatusReport {
            is_repo: true,
            branch,
            has_changes: false,
            files: Vec::new(),
            stat_summary: "Working tree clean".into(),
            total_additions: 0,
            total_deletions: 0,
        });
    }

    let numstat = run_git(&["diff", "HEAD", "--numstat"], cwd).unwrap_or_default();
    let mut num_map = std::collections::HashMap::new();
    let mut total_additions = 0usize;
    let mut total_deletions = 0usize;
    for line in numstat.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 3 {
            let adds = parts[0].parse::<usize>().unwrap_or(0);
            let dels = parts[1].parse::<usize>().unwrap_or(0);
            total_additions += adds;
            total_deletions += dels;
            num_map.insert(parts[2].trim().to_string(), (adds, dels));
        }
    }

    let mut files = Vec::new();
    for line in porcelain.lines() {
        if line.len() < 3 {
            continue;
        }
        let index_code = line.chars().next().unwrap_or(' ');
        let work_code = line.chars().nth(1).unwrap_or(' ');
        let path = line[3..].trim().to_string();
        let (adds, dels) = num_map.get(&path).cloned().unwrap_or((0, 0));
        let (status, staged) = match (index_code, work_code) {
            ('?', '?') => ("untracked", false),
            ('A', _) => ("added", true),
            ('M', ' ') => ("modified", true),
            (' ', 'M') | ('M', 'M') => ("modified", false),
            ('D', _) => ("deleted", true),
            (' ', 'D') => ("deleted", false),
            ('R', _) => ("renamed", true),
            _ => ("modified", false),
        };
        files.push(GitStatusEntry {
            path,
            status: status.to_string(),
            staged,
            additions: adds,
            deletions: dels,
        });
    }

    let stat_summary = run_git(&["diff", "HEAD", "--stat"], cwd).unwrap_or_default();

    Ok(GitStatusReport {
        is_repo: true,
        branch,
        has_changes: !files.is_empty(),
        files,
        stat_summary,
        total_additions,
        total_deletions,
    })
}

/// Discard uncommitted changes for a specific file or the entire repository.
pub fn discard_working_tree_changes(cwd: &Path, subpath: Option<&str>) -> anyhow::Result<String> {
    if !is_git_repository(cwd) {
        anyhow::bail!("Not a git repository");
    }
    match subpath.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => {
            let status = run_git(&["status", "--porcelain", "--", p], cwd).unwrap_or_default();
            if status.starts_with("??") {
                let _ = run_git(&["clean", "-fd", "--", p], cwd);
                let full = cwd.join(p);
                if full.exists() {
                    let _ = std::fs::remove_file(&full).or_else(|_| std::fs::remove_dir_all(&full));
                }
            } else {
                run_git(&["checkout", "HEAD", "--", p], cwd)?;
            }
            Ok(format!("Discarded changes in `{p}`"))
        }
        None => {
            run_git(&["checkout", "HEAD", "--", "."], cwd)?;
            run_git(&["clean", "-fd"], cwd)?;
            Ok("Discarded all uncommitted working tree changes".into())
        }
    }
}

// ─────────────────────────────────────────────
// Tests (port of git-review.test.ts). Repo-dependent tests build disposable
// fixture repos under /tmp/opencode via the same git CLI the service uses.
// ─────────────────────────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as ChildCommand;
    use std::sync::atomic::{AtomicU32, Ordering};

    static FIXTURE_SEQ: AtomicU32 = AtomicU32::new(0);

    fn unique_fixture_dir(name: &str) -> std::path::PathBuf {
        let seq = FIXTURE_SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("nexus-gr-{name}-{seq}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// git init + one commit, mirroring the TS `setupFixture`.
    fn setup_fixture(name: &str) -> std::path::PathBuf {
        let dir = unique_fixture_dir(name);
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "fixture@nexus.local"],
            vec!["config", "user.name", "Fixture"],
            vec!["config", "commit.gpgsign", "false"],
        ] {
            let st = ChildCommand::new("git")
                .args(&args)
                .current_dir(&dir)
                .output()
                .expect("git available");
            assert!(st.status.success(), "git {:?} failed", args);
        }
        std::fs::write(dir.join("initial.txt"), "one\ntwo\n").unwrap();
        for args in [
            vec!["add", "."],
            vec!["commit", "-q", "-m", "initial commit"],
        ] {
            let st = ChildCommand::new("git")
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(st.status.success());
        }
        dir
    }

    // ── Pure arg parsing ─────────────────────────

    fn eq(
        a: GitReviewTarget,
        ty: ReviewTargetType,
        hash: Option<&str>,
        count: Option<u32>,
        branch: Option<&str>,
    ) -> bool {
        a.target_type == ty
            && a.commit_hash.as_deref() == hash
            && a.count == count
            && a.branch_name.as_deref() == branch
    }

    #[test]
    fn correctly_parses_review_arguments() {
        assert!(eq(
            parse_review_args(""),
            ReviewTargetType::WorkingTree,
            None,
            None,
            None
        ));
        assert!(eq(
            parse_review_args("staged"),
            ReviewTargetType::Staged,
            None,
            None,
            None
        ));
        assert!(eq(
            parse_review_args("commit abc1234"),
            ReviewTargetType::Commit,
            Some("abc1234"),
            None,
            None
        ));
        assert!(eq(
            parse_review_args("last 5"),
            ReviewTargetType::LastCommits,
            None,
            Some(5),
            None
        ));
        assert!(eq(
            parse_review_args("branch develop"),
            ReviewTargetType::Branch,
            None,
            None,
            Some("develop")
        ));
        assert!(eq(
            parse_review_args("HEAD~1"),
            ReviewTargetType::Commit,
            Some("HEAD~1"),
            None,
            None
        ));
    }

    #[test]
    fn last_with_junk_count_falls_back_to_two() {
        assert_eq!(parse_review_args("last junk").count, Some(2));
        assert_eq!(parse_review_args("last 5abc").count, Some(5));
    }

    // ── Focus-aware invocation parsing ───────────────

    #[test]
    fn split_review_args_keeps_target_and_extracts_focus() {
        let (t, focus) = split_review_args("last 3 keep tests in mind");
        assert!(matches!(t.target_type, ReviewTargetType::LastCommits));
        assert_eq!(t.count, Some(3));
        assert_eq!(focus.as_deref(), Some("keep tests in mind"));

        let (t, focus) = split_review_args("commit abc1234 check the auth module");
        assert!(matches!(t.target_type, ReviewTargetType::Commit));
        assert_eq!(t.commit_hash.as_deref(), Some("abc1234"));
        assert_eq!(focus.as_deref(), Some("check the auth module"));

        let (t, focus) = split_review_args("branch develop compare error handling");
        assert!(matches!(t.target_type, ReviewTargetType::Branch));
        assert_eq!(t.branch_name.as_deref(), Some("develop"));
        assert_eq!(focus.as_deref(), Some("compare error handling"));

        // Bare keyword → no focus.
        assert!(split_review_args("staged").1.is_none());
        assert!(split_review_args("").1.is_none());
        assert!(split_review_args("").0.target_type == ReviewTargetType::WorkingTree);
    }

    #[test]
    fn split_review_args_treats_free_text_as_focus_on_default_target() {
        let (t, focus) = split_review_args("focus on the auth module");
        assert!(matches!(t.target_type, ReviewTargetType::WorkingTree));
        assert_eq!(focus.as_deref(), Some("focus on the auth module"));

        // A leading ref with a trailing focus still parses as the commit.
        let (t, focus) = split_review_args("HEAD~1 careful with the migration");
        assert!(matches!(t.target_type, ReviewTargetType::Commit));
        assert_eq!(t.commit_hash.as_deref(), Some("HEAD~1"));
        assert_eq!(focus.as_deref(), Some("careful with the migration"));
    }

    #[test]
    fn review_prompt_embeds_focus_section_and_directive() {
        let prompt =
            build_review_prompt_with_focus(&sample_data(), Some("check the race in save()"));
        assert!(prompt.contains("### 🎯 Review Focus\ncheck the race in save()"));
        assert!(prompt.contains("top priority"));
        assert!(prompt.contains("still flag anything critical"));
        // Language-neutral snippet instruction.
        assert!(prompt.contains("actionable fenced code snippets"));
        assert!(!prompt.contains("```typescript"));

        // No focus → section absent, directive absent, sections intact.
        let plain = build_review_prompt(&sample_data());
        assert!(!plain.contains("Review Focus"));
        assert!(plain.contains("Executive Summary"));
        assert!(plain.contains("Verdict"));
    }

    // ── Prompt builder (pure) ─────────────────────────

    fn sample_data() -> GitReviewData {
        GitReviewData {
            is_repo: true,
            branch: "main".into(),
            target_description: "Commit abcdef12: \"fix thing\"".into(),
            files_changed: vec!["a.rs".into()],
            stat_summary: " a.rs | 2 ++".into(),
            diff: "@@ -1,2 +1,2 @@\n-a\n+b".into(),
            commit_message: Some("fix thing".into()),
            commit_author: Some("Dev <d@x>".into()),
            commit_date: Some("Mon Oct 20 10:00:00 2026 +0000".into()),
            has_changes: true,
            error: None,
        }
    }

    #[test]
    fn builds_structured_prompt_with_all_sections() {
        let prompt = build_review_prompt(&sample_data());
        assert!(prompt.contains("Executive Summary"));
        assert!(prompt.contains("Quality & Correctness"));
        assert!(prompt.contains("Potential Bugs & Security"));
        assert!(prompt.contains("Concrete Recommendations"));
        assert!(prompt.contains("Verdict"));
        assert!(prompt.contains("- **Author:** Dev <d@x>"));
        assert!(prompt.contains("- **Date:** Mon Oct 20"));
    }

    #[test]
    fn no_changes_prompt_suggests_alternatives() {
        let mut d = sample_data();
        d.has_changes = false;
        let prompt = build_review_prompt(&d);
        assert!(prompt.contains("/review commit <hash>"));
        assert!(prompt.contains("no diff or changes were found"));
    }

    #[test]
    fn truncates_oversized_stat_summaries() {
        let mut d = sample_data();
        d.stat_summary = "y".repeat(10_000);
        let prompt = build_review_prompt(&d);
        assert!(prompt.len() < 50_000);
        assert!(prompt.contains("[truncated"));
    }

    // ── Repository-backed tests (disposable fixture repos) ──

    #[test]
    fn detects_git_repository_in_fixture() {
        let dir = setup_fixture("detect");
        assert!(is_git_repository(&dir));
        assert!(!is_git_repository(Path::new(
            "/tmp/opencode/nexus-no-repo-probe-x"
        )));
    }

    #[test]
    fn never_executes_shell_metacharacters_from_user_commit_refs() {
        let dir = setup_fixture("inject");
        let pwn_file = std::env::temp_dir().join("opencode/nexus-pwn-probe");
        let _ = std::fs::remove_file(&pwn_file);

        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::Commit,
                commit_hash: Some("x;touch /opencode/nexus-pwn-probe".into()),
                ..Default::default()
            },
            &dir,
        );

        assert!(data.error.is_some());
        assert!(!data.has_changes);
        assert!(!pwn_file.exists());
    }

    #[test]
    fn valid_commit_ref_resolves_to_review_data() {
        let dir = setup_fixture("validref");
        let sha = run_git(&["rev-parse", "HEAD"], &dir).unwrap();
        let short: String = sha.chars().take(8).collect();
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::Commit,
                commit_hash: Some(short),
                ..Default::default()
            },
            &dir,
        );
        assert!(data.error.is_none());
        assert_eq!(data.commit_message.as_deref(), Some("initial commit"));
        assert!(data.files_changed.iter().any(|f| f == "initial.txt"));
        assert!(data.has_changes);
        assert!(data.target_description.starts_with("Commit "));
    }

    #[test]
    fn nonexistent_branch_returns_error_not_throw() {
        let dir = setup_fixture("badbranch");
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::Branch,
                branch_name: Some("no-such-branch-xyz".into()),
                ..Default::default()
            },
            &dir,
        );
        assert!(data.error.is_some());
        assert!(!data.has_changes);
        assert_eq!(data.target_description, "Error gathering review data");
    }

    #[test]
    fn untracked_files_appear_as_new_file_sections() {
        let dir = setup_fixture("untracked");
        std::fs::write(dir.join("brand-new.txt"), "fresh untracked content").unwrap();
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::WorkingTree,
                ..Default::default()
            },
            &dir,
        );
        assert!(data.has_changes);
        assert!(data.diff.contains("--- NEW FILE: brand-new.txt ---"));
        assert!(data.diff.contains("fresh untracked content"));
        assert!(data.files_changed.iter().any(|f| f == "brand-new.txt"));
    }

    #[test]
    fn working_tree_on_clean_repo_falls_back_to_head_commit() {
        let dir = setup_fixture("cleanwt");
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::WorkingTree,
                ..Default::default()
            },
            &dir,
        );
        assert!(data.is_repo);
        assert!(data.has_changes);
        assert!(data.diff.contains("one") || data.diff.contains("initial"));
    }

    #[test]
    fn not_a_git_repo_returns_structured_error() {
        let empty = unique_fixture_dir("emptydir");
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::WorkingTree,
                ..Default::default()
            },
            &empty,
        );
        assert!(!data.is_repo);
        assert_eq!(data.target_description, "Not a git repository");
        assert_eq!(
            data.error.as_deref(),
            Some("Current directory is not a git repository.")
        );
    }

    #[test]
    fn empty_ref_fails_validation() {
        let dir = setup_fixture("emptyref");
        let err = resolve_commit_ref("   ", &dir).unwrap_err();
        assert_eq!(err.to_string(), "Empty git ref.");
        let err = resolve_commit_ref("bogus-ref-xyz", &dir).unwrap_err();
        assert!(err.to_string().contains("Invalid git ref"));
    }

    #[test]
    fn staged_no_changes_reports_none() {
        let dir = setup_fixture("stagedclean");
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::Staged,
                ..Default::default()
            },
            &dir,
        );
        assert_eq!(data.stat_summary, "No staged changes");
        assert!(data.diff.contains("No staged changes found. Use `git add`"));
        assert!(!data.has_changes);
    }

    #[test]
    fn last_commits_reports_branch_scope() {
        let dir = setup_fixture("lastcommits");
        let data = gather_git_review_data(
            &GitReviewTarget {
                target_type: ReviewTargetType::LastCommits,
                count: Some(2),
                ..Default::default()
            },
            &dir,
        );
        assert!(data.is_repo);
        assert_eq!(
            data.target_description,
            format!("Last 2 commits on branch {}", data.branch)
        );
        assert!(data.stat_summary.contains("initial commit"));
    }

    // ── Interactive picker helpers (recent commits / branches) ──

    #[test]
    fn recent_commits_lists_newest_first_with_parsed_fields() {
        let dir = setup_fixture("pickcommits");
        std::fs::write(dir.join("b.txt"), "two\n").unwrap();
        for args in [
            vec!["add", "."],
            vec!["commit", "-q", "-m", "second: with spaces & :colons"],
        ] {
            let st = ChildCommand::new("git")
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(st.status.success());
        }
        let commits = recent_commits(&dir, 10).unwrap();
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].subject, "second: with spaces & :colons");
        assert_eq!(commits[1].subject, "initial commit");
        assert_eq!(commits[0].hash.len(), 40);
        assert!(!commits[0].short.is_empty());
        assert!(!commits[0].author.is_empty());
        // Short date shape (--date=short).
        assert!(
            commits[0]
                .date
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        );
    }

    #[test]
    fn list_branches_lists_local_branches() {
        let dir = setup_fixture("pickbranches");
        let branches = list_branches(&dir);
        assert!(branches.contains(&"master".to_string()) || branches.contains(&"main".to_string()));
    }

    #[test]
    fn working_tree_diff_and_commit_flow() {
        let dir = setup_fixture("commitflow");
        // Fresh fixture has no uncommitted changes
        let diff_clean = get_working_tree_diff(&dir, None).unwrap();
        assert!(!diff_clean.has_changes);
        assert_eq!(diff_clean.stat_summary, "Working tree clean");

        // Write a new file
        std::fs::write(dir.join("feature.rs"), "pub fn test_feature() {}\n").unwrap();
        let diff_dirty = get_working_tree_diff(&dir, None).unwrap();
        assert!(diff_dirty.has_changes);
        assert!(diff_dirty.files_changed.iter().any(|f| f.contains("feature.rs")));

        // Commit with explicit message
        let commit_res = create_git_commit(&dir, Some("feat(test): add test feature")).unwrap();
        assert_eq!(commit_res.message, "feat(test): add test feature");
        assert_eq!(commit_res.files_count, 1);
        assert!(!commit_res.commit_sha.is_empty());

        // Working tree clean after commit
        let diff_after = get_working_tree_diff(&dir, None).unwrap();
        assert!(!diff_after.has_changes);
    }

    #[test]
    fn suggest_commit_message_heuristics() {
        assert_eq!(
            suggest_commit_message(&["README.md".into(), "docs/ARCH.md".into()]),
            "docs: update documentation and project guides"
        );
        assert_eq!(
            suggest_commit_message(&["src/test.rs".into()]),
            "test: update test suites and assertions"
        );
        assert_eq!(
            suggest_commit_message(&["Cargo.toml".into()]),
            "chore: update build dependencies and configuration"
        );
        assert_eq!(
            suggest_commit_message(&["src/main.rs".into()]),
            "feat: update main.rs"
        );
    }

    #[test]
    fn git_status_report_and_discard_flow() {
        let dir = setup_fixture("status_flow");
        let initial_status = get_git_status_report(&dir).unwrap();
        assert!(initial_status.is_repo);
        assert!(!initial_status.has_changes);

        // Modify a file
        std::fs::write(dir.join("sample.txt"), "modified content here\n").unwrap();
        let changed_status = get_git_status_report(&dir).unwrap();
        assert!(changed_status.has_changes);
        assert_eq!(changed_status.files.len(), 1);
        assert_eq!(changed_status.files[0].path, "sample.txt");

        // Discard changes
        let discard_res = discard_working_tree_changes(&dir, Some("sample.txt")).unwrap();
        assert!(discard_res.contains("Discarded"));
        let clean_status = get_git_status_report(&dir).unwrap();
        assert!(!clean_status.has_changes);
    }
}
