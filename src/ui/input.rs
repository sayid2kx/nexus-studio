//! Input area state machine & suggestions (port of `InputArea.tsx` +
//! `SuggestionsPopup.tsx`).
//!
//! Owns the input text (grapheme-indexed caret), submit history recall,
//! suggestion state (`/commands` + `@file` autocomplete) and the pure
//! `resolveInputSubmission` shortcut resolution (invariant #8).
//!
//! Suggestions wiring: the app calls [`InputState::refresh_suggestions`]
//! with the cwd after every text-mutating key (the equivalent of the TS
//! memoization point) and after any [`InputAction::AcceptSuggestion`].
//! `show_suggestions`, `selected_suggestion` and the (extra)
//! `suggestion_kind` / `at_query_info` / `user_navigated` fields then hold
//! exactly what `InputArea.tsx` computes per render.
//!
//! File suggestions map onto `types::Suggestion` as
//! `syntax = "@" + relative_path` so `accept_suggestion` / Enter resolution
//! can insert the `@`-ref verbatim (space-aware `@"…"` quoting included).

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::config::commands::find_matching_commands;
use crate::types::Suggestion;
use crate::ui::theme::{colors, symbols};
use crate::utils::file_attachments::{
    attachment_ref_spans, find_matching_files, resolve_file_path, FileSuggestion,
};

/// Placeholder shown when the input is empty (port verbatim).
pub const PLACEHOLDER: &str = "Type a message, /command, or @file...";
/// Max `@`-autocomplete candidates fetched per keystroke (InputArea.tsx: 5).
pub const FILE_SUGGESTION_MAX: usize = 5;
/// Keep command completion compact; arrow navigation scrolls the window.
const SUGGESTION_VISIBLE_MAX: usize = 6;

/// What the user's Enter press should do this time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    Submit(String),
    None,
    /// Tab pressed with a highlighted suggestion.
    AcceptSuggestion,
    /// Navigation consumed the key (up/down through history/suggestions).
    Navigate,
}

/// Active suggestion kind (port of `suggestionType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SuggestionKind {
    #[default]
    None,
    Command,
    File,
}

/// `@`-token context for file completions (port of `atQueryInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtQueryInfo {
    /// Byte offset of the leading `@` inside `current_value`.
    pub start_index: usize,
    /// Suffix from the `@` on, e.g. `@REA`.
    pub query: String,
}

/// Context values needed to finalize a submission when suggestions are open.
/// (Port of `ResolveSubmissionContext`; extra fields added for full parity.)
pub struct ResolveSubmissionContext<'a> {
    /// Filesystem candidates for `@…` values (suggestions selected by name).
    pub has_active_suggestions: bool,
    pub suggestions: &'a [Suggestion],
    pub selected_index: usize,
    /// Active popup kind (addition: TS `suggestionType`).
    pub suggestion_kind: SuggestionKind,
    /// Whether the last suggestion motion came from ↑/↓ (addition).
    pub user_navigated: bool,
    /// `@token` under the caret, if any (addition: TS `atQueryInfo`).
    pub at_query_info: Option<AtQueryInfo>,
    /// Value the popup was computed against (addition: TS `currentValue`).
    pub current_value: String,
    /// Workspace root for `resolveFilePath` existence checks (addition).
    pub cwd: PathBuf,
}

/// Owns the input text, caret, submit history and suggestion state.
/// Draft text survives inspector toggling (Activity-hidden semantics).
pub struct InputState {
    pub value: String,
    /// Grapheme index into `value` (display cursor).
    pub cursor: usize,
    history: Vec<String>,
    history_index: Option<usize>,
    pub suggestions: Vec<Suggestion>,
    pub selected_suggestion: usize,
    pub show_suggestions: bool,
    /// Whether the caller has disabled editing (waiting for a response).
    pub is_disabled: bool,
    /// Workspace root used for `@`-completions.
    pub cwd: PathBuf,

    // ── TS private refs, surfaced for the app loop ──
    /// `suggestionType` of the active popup.
    pub suggestion_kind: SuggestionKind,
    /// `atQueryInfo` when the popup shows files.
    pub at_query_info: Option<AtQueryInfo>,
    /// True once ↑/↓ moved through the popup (commands parity flag).
    pub user_navigated: bool,

    dismissed: bool,
    draft: String,
}

impl InputState {
    pub fn new() -> Self {
        let cwd = std::env::current_dir().unwrap_or_default();
        Self::with_cwd(&cwd)
    }

    pub fn with_cwd(cwd: &Path) -> Self {
        Self {
            value: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_index: None,
            suggestions: Vec::new(),
            selected_suggestion: 0,
            show_suggestions: false,
            is_disabled: false,
            cwd: cwd.to_path_buf(),
            suggestion_kind: SuggestionKind::None,
            at_query_info: None,
            user_navigated: false,
            dismissed: false,
            draft: String::new(),
        }
    }

    // ── Suggestion plumbing ─────────────────────────────────

    /// `hasSuggestions` (memo): non-empty candidates & not dismissed/disabled.
    pub fn has_suggestions(&self) -> bool {
        !self.suggestions.is_empty() && !self.dismissed && !self.is_disabled
    }

    fn sync_visibility(&mut self) {
        self.show_suggestions = self.has_suggestions();
    }

    /// Replace the suggestion list (caller-provided candidates).
    /// Resets the highlighted index; keeps dismissal as-is.
    pub fn set_suggestions(&mut self, suggestions: Vec<Suggestion>) {
        self.suggestions = suggestions;
        self.selected_suggestion = 0;
        self.sync_visibility();
    }

    /// Recompute the active suggestions exactly like the TS `useMemo`:
    /// `/…` without spaces → `find_matching_commands`, otherwise a trailing
    /// `@token` without whitespace → `find_matching_files` (top 5).
    /// Call this after every text-mutating key (the app's render tick).
    pub fn refresh_suggestions(&mut self, cwd: &Path) {
        self.suggestion_kind = SuggestionKind::None;
        self.at_query_info = None;
        self.selected_suggestion = 0;
        self.user_navigated = false;

        if self.is_disabled {
            self.suggestions.clear();
            self.sync_visibility();
            return;
        }

        // Slash commands (e.g. '/', '/r', '/goal', '/m').
        if self.value.starts_with('/') && !self.value.contains(' ') {
            let matches = safe_find_matching_commands(&self.value);
            if !matches.is_empty() {
                self.suggestion_kind = SuggestionKind::Command;
                self.at_query_info = None;
                self.suggestions = matches;
                self.sync_visibility();
                return;
            }
        }

        // Currently typing an @ file reference (only when no space after @).
        if let Some(start_index) = self.value.bytes().rposition(|b| b == b'@') {
            let after_at = &self.value[start_index..];
            if !after_at.chars().any(|c| c.is_whitespace()) {
                let files = safe_find_matching_files(after_at, cwd);
                if !files.is_empty() {
                    self.suggestion_kind = SuggestionKind::File;
                    self.at_query_info = Some(AtQueryInfo {
                        start_index,
                        query: after_at.to_string(),
                    });
                    let max = FILE_SUGGESTION_MAX;
                    self.suggestions =
                        files.into_iter().take(max).map(file_suggestion).collect();
                    self.sync_visibility();
                    return;
                }
            }
        }

        self.suggestions.clear();
        self.sync_visibility();
    }

    /// Insert suggestion text at caret (`/mode` completion or `@path`),
    /// port of the Tab branches in `useInput`.
    pub fn accept_suggestion(&mut self) {
        let count = self.suggestions.len();
        if count == 0 {
            return;
        }
        let chosen = self.suggestions[self.selected_suggestion % count].clone();
        match self.suggestion_kind {
            SuggestionKind::Command => {
                // Commands replace the whole value (it *is* the query).
                let mut next = chosen.syntax;
                next.push(' ');
                self.set_value(next);
            }
            SuggestionKind::File => {
                if let Some(atq) = &self.at_query_info {
                    let before: String = self
                        .value
                        .chars()
                        .take(chars_len_before(self.value.as_bytes(), atq.start_index))
                        .collect();
                    let rel = rel_from_suggestion(&chosen);
                    let formatted = if rel.contains(' ') {
                        format!("@\"{rel}\" ")
                    } else {
                        format!("@{rel} ")
                    };
                    self.set_value(format!("{before}{formatted}"));
                }
            }
            SuggestionKind::None => {}
        }
        // Tab resets navigation state, then the value change reopens/refreshes.
        self.selected_suggestion = 0;
        self.user_navigated = false;
    }

    // ── Key handling ────────────────────────────────────────

    /// Handle one key event. Returns Submit when Enter fires a real submit
    /// (suggestion resolution first — invariant #8).
    pub fn handle_key(&mut self, key: KeyEvent) -> InputAction {
        if self.is_disabled {
            return InputAction::None;
        }

            let has = self.has_suggestions();
        let count = self.suggestions.len();
        let plain = is_plain(&key);
        let with_shift = plain;

        match key.code {
            // Escape dismisses current suggestions.
            KeyCode::Esc if has => {
                self.dismissed = true;
                self.user_navigated = false;
                self.sync_visibility();
                InputAction::Navigate
            }

            // Tab autocompletes the highlighted suggestion.
            KeyCode::Tab
                if !key.modifiers.contains(KeyModifiers::SHIFT) && has && count > 0 =>
            {
                self.accept_suggestion();
                InputAction::AcceptSuggestion
            }

            // Up arrow: navigate suggestions if active, else history.
            KeyCode::Up => {
                if has && count > 0 {
                    self.user_navigated = true;
                    self.selected_suggestion = if self.selected_suggestion > 0 {
                        self.selected_suggestion - 1
                    } else {
                        count - 1
                    };
                } else {
                    self.recall_history(1);
                }
                InputAction::Navigate
            }

            // Down arrow: navigate suggestions if active, else history.
            KeyCode::Down => {
                if has && count > 0 {
                    self.user_navigated = true;
                    self.selected_suggestion = if self.selected_suggestion < count - 1 {
                        self.selected_suggestion + 1
                    } else {
                        0
                    };
                } else {
                    self.recall_history(-1);
                }
                InputAction::Navigate
            }

            // Enter → resolve highlighted suggestion first, then submit.
            KeyCode::Enter if with_shift => {
                // Snapshot the popup values so the context never aliases
                // `self` while it commits.
                let owned_suggestions = self.suggestions.clone();
                let ctx = ResolveSubmissionContext {
                    has_active_suggestions: self.show_suggestions,
                    suggestions: &owned_suggestions,
                    selected_index: self.selected_suggestion,
                    suggestion_kind: if self.show_suggestions {
                        self.suggestion_kind
                    } else {
                        SuggestionKind::None
                    },
                    user_navigated: self.user_navigated,
                    at_query_info: self.at_query_info.clone(),
                    current_value: self.value.clone(),
                    cwd: self.cwd.clone(),
                };
                self.resolve_submission(&ctx)
            }

            KeyCode::Left => {
                if key.modifiers == KeyModifiers::CONTROL {
                    self.word_left();
                } else if plain {
                    self.left();
                }
                InputAction::None
            }
            KeyCode::Right => {
                if key.modifiers == KeyModifiers::CONTROL {
                    self.word_right();
                } else if plain {
                    self.right();
                }
                InputAction::None
            }
            KeyCode::Backspace => {
                if key.modifiers == KeyModifiers::CONTROL {
                    self.delete_word_before();
                } else if plain {
                    self.backspace();
                }
                InputAction::None
            }
            KeyCode::Delete if plain => {
                self.delete();
                InputAction::None
            }
            KeyCode::Home => {
                self.home();
                InputAction::None
            }
            KeyCode::End => {
                self.end();
                InputAction::None
            }

            // Readline classics (Ctrl only — plain letters fall through to
            // text insertion below):
            // Ctrl+A/E → line start/end, Ctrl+U/K → kill before/after caret,
            // Ctrl+W → delete word before (same as Ctrl+Backspace).
            KeyCode::Char('a') if key.modifiers == KeyModifiers::CONTROL => {
                self.home();
                InputAction::None
            }
            KeyCode::Char('e') if key.modifiers == KeyModifiers::CONTROL => {
                self.end();
                InputAction::None
            }
            KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => {
                self.kill_to_start();
                InputAction::None
            }
            KeyCode::Char('k') if key.modifiers == KeyModifiers::CONTROL => {
                self.kill_to_end();
                InputAction::None
            }
            KeyCode::Char('w') if key.modifiers == KeyModifiers::CONTROL => {
                self.delete_word_before();
                InputAction::None
            }

            // Alt+1..9 — detach the nth `@`-attachment from the draft
            // (chip UI; before the plain-text arm so it never types a digit).
            KeyCode::Char(c @ '1'..='9') if key.modifiers == KeyModifiers::ALT => {
                let n = c.to_digit(10).unwrap_or(1) as usize;
                if self.detach_attachment(n - 1) {
                    InputAction::Navigate
                } else {
                    InputAction::None
                }
            }

            // Plain printable text — multi-grapheme pastes should arrive via
            // `paste()` (bracketed paste), not keystrokes.
            KeyCode::Char(c) if plain => {
                self.insert(&c.to_string());
                InputAction::None
            }

            // Remaining unknown combos (Alt+…, Ctrl+D/Z/L — L is app-level)
            // are not part of the keymap → ignored, never echoed into text.
            _ => InputAction::None,
        }
    }

    // ── Submission resolution ───────────────────────────────

    /// Snapshot the popup state for `resolve_input_submission`.
    pub fn build_resolution_context(&self) -> ResolveSubmissionContext<'_> {
        let active = self.show_suggestions;
        ResolveSubmissionContext {
            has_active_suggestions: active,
            suggestions: &self.suggestions,
            selected_index: self.selected_suggestion,
            suggestion_kind: if active { self.suggestion_kind } else { SuggestionKind::None },
            user_navigated: self.user_navigated,
            at_query_info: self.at_query_info.clone(),
            current_value: self.value.clone(),
            cwd: self.cwd.clone(),
        }
    }

    /// Resolve + commit the current draft (port of `handleSubmit`:
    /// `resolveInputSubmission` → history push w/ dedupe → clear input).
    pub fn resolve_submission(&mut self, ctx: &ResolveSubmissionContext<'_>) -> InputAction {
        let resolved = resolve_input_submission(&ctx.current_value, ctx);
        if resolved.is_empty() {
            return InputAction::None;
        }
        self.commit_submission(resolved.clone());
        InputAction::Submit(resolved)
    }

    /// History push (last-duplicate suppression) + input reset.
    fn commit_submission(&mut self, resolved: String) {
        if self.history.last().map(|h| h.as_str()) != Some(resolved.as_str()) {
            self.history.push(resolved);
        }
        self.history_index = None;
        self.draft.clear();

        self.value.clear();
        self.cursor = 0;
        self.dismissed = false;
        self.selected_suggestion = 0;
        self.user_navigated = false;
        self.suggestion_kind = SuggestionKind::None;
        self.at_query_info = None;
        self.suggestions.clear();
        self.sync_visibility();
    }

    /// Append to the submit history the caller owns (InputArea only pushes).
    pub fn push_history_entry(&mut self, entry: String) {
        if self.history.last().map(|h| h.as_str()) != Some(entry.as_str()) {
            self.history.push(entry);
        }
    }

    /// Read-only view of the submit history (the host owns the array in TS;
    /// here it is backed by InputState for the same push/read wiring).
    pub fn history_ref(&self) -> &[String] {
        &self.history
    }

    /// True when the recall cursor is back inside the live draft.
    pub fn history_index_is_none(&self) -> bool {
        self.history_index.is_none()
    }

    // ── Editing primitives ──────────────────────────────────

    fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    fn right(&mut self) {
        let max = self.value.graphemes(true).count();
        self.cursor = (self.cursor + 1).min(max);
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.splice_graphemes(self.cursor - 1, self.cursor, "");
            self.cursor -= 1;
            self.on_text_changed();
        }
    }

    fn delete(&mut self) {
        if self.cursor < self.value.graphemes(true).count() {
            self.splice_graphemes(self.cursor, self.cursor + 1, "");
            self.on_text_changed();
        }
    }

    fn home(&mut self) {
        self.cursor = 0;
    }

    fn end(&mut self) {
        self.cursor = self.value.graphemes(true).count();
    }

    fn word_left(&mut self) {
        let gs: Vec<&str> = self.value.graphemes(true).collect();
        self.cursor = word_boundary_left(&gs, self.cursor.min(gs.len()));
    }

    fn word_right(&mut self) {
        let gs: Vec<&str> = self.value.graphemes(true).collect();
        self.cursor = word_boundary_right(&gs, self.cursor.min(gs.len()));
    }

    fn delete_word_before(&mut self) {
        let gs: Vec<&str> = self.value.graphemes(true).collect();
        let from = self.cursor.min(gs.len());
        let to = word_boundary_left(&gs, from);
        if to < from {
            self.splice_graphemes(to, from, "");
            self.cursor = to;
            self.on_text_changed();
        }
    }

    /// `Ctrl+U` — kill everything before the caret (readline `unix-line-discard`).
    fn kill_to_start(&mut self) {
        if self.cursor > 0 {
            self.splice_graphemes(0, self.cursor, "");
            self.cursor = 0;
            self.on_text_changed();
        }
    }

    /// `Ctrl+K` — kill everything from the caret to the end (readline `kill-line`).
    fn kill_to_end(&mut self) {
        let max = self.value.graphemes(true).count();
        if self.cursor < max {
            self.splice_graphemes(self.cursor, max, "");
            self.on_text_changed();
        }
    }

    fn insert(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let count = self.value.graphemes(true).count();
        let idx = self.cursor.min(count);
        let byte = cursor_byte_offset(&self.value, idx);
        self.value.insert_str(byte, s);
        self.cursor = idx + s.graphemes(true).count();
        self.on_text_changed();
    }

    fn splice_graphemes(&mut self, start: usize, end: usize, replacement: &str) {
        if end <= start && replacement.is_empty() {
            return;
        }
        let byte_start = cursor_byte_offset(&self.value, start);
        let byte_end = cursor_byte_offset(&self.value, end.max(start));
        let mut next = String::with_capacity(self.value.len() + replacement.len());
        next.push_str(&self.value[..byte_start]);
        next.push_str(replacement);
        next.push_str(&self.value[byte_end.min(self.value.len())..]);
        self.value = next;
    }

    // ── Internal state changes ──────────────────────────────

    /// A user edit landed: dismissals clear and the popup restarts at the
    /// top (port of `handleTextChange`).
    fn on_text_changed(&mut self) {
        self.dismissed = false;
        self.selected_suggestion = 0;
        self.user_navigated = false;
        self.sync_visibility();
    }

    /// Replace the value wholesale; caret moves to the end. History recall
    /// and Tab-accept use this — it does NOT reset navigation flags.
    fn set_value(&mut self, next: String) {
        self.cursor = next.graphemes(true).count();
        self.value = next;
        self.sync_visibility();
    }

    /// Bracketed-paste handler (Ink `usePaste`): `\r?\n` flatten to spaces,
    /// runs of 2+ spaces collapse, the text is appended and the popup reopens.
    pub fn paste(&mut self, text: &str) {
        if self.is_disabled {
            return;
        }
        let mut flat = String::with_capacity(text.len());
        // Pass 1: \r?\n → ' ' (a bare \r stays, matching the TS regex).
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' if chars.peek() == Some(&'\n') => {
                    chars.next();
                    flat.push(' ');
                }
                '\n' => flat.push(' '),
                other => flat.push(other),
            }
        }
        // Pass 2: ` {2,}` → ' ' (spaces collapse in place, incl. leading).
        let mut collapsed = String::with_capacity(flat.len());
        let mut prev_space = false;
        for c in flat.chars() {
            if c == ' ' {
                if !prev_space {
                    collapsed.push(' ');
                }
                prev_space = true;
            } else {
                collapsed.push(c);
                prev_space = false;
            }
        }
        self.value.push_str(&collapsed);
        self.cursor = self.value.graphemes(true).count();
        self.dismissed = false;
        self.selected_suggestion = 0;
        self.user_navigated = false;
        self.sync_visibility();
    }

    /// History recall (dir = +1 up/older, -1 down/newer) incl. draft muting.
    fn recall_history(&mut self, dir: i8) {
        let len = self.history.len();
        if len == 0 {
            return;
        }
        match dir {
            1 => match self.history_index {
                None => {
                    // Remember the in-progress draft before leaving the input.
                    self.draft = self.value.clone();
                    self.history_index = Some(len - 1);
                }
                Some(i) if i > 0 => self.history_index = Some(i - 1),
                _ => return,
            },
            -1 => match self.history_index {
                Some(i) if i + 1 < len => self.history_index = Some(i + 1),
                Some(_) => {
                    self.history_index = None;
                    let draft = std::mem::take(&mut self.draft);
                    self.set_value(draft);
                    return;
                }
                None => return,
            },
            _ => return,
        }
        if let Some(i) = self.history_index {
            let recalled = self.history[i].clone();
            self.set_value(recalled);
        }
    }

    // ── Attachment chips (draft @refs) ──────────────────────

    /// Byte spans of the `@`-attachment tokens in the current draft.
    /// Chips, `Alt+1..9` detachment and the final submission all derive
    /// from this — the draft text is the single source of truth (no
    /// duplicated attachment state to keep in sync).
    pub fn attachment_spans(&self) -> Vec<(usize, usize, String)> {
        attachment_ref_spans(&self.value)
    }

    /// Remove the nth (0-based) `@`-attachment token from the draft — the
    /// `Alt+1..9` detach action. The caret is a grapheme index, so the
    /// byte span maps back to graphemes: the caret stays on its visible
    /// character, clamped into the removed token's slot when it sat inside
    /// it. Returns whether a token was removed (out-of-range → false).
    pub fn detach_attachment(&mut self, index: usize) -> bool {
        let Some((byte_start, byte_end, _)) =
            attachment_ref_spans(&self.value).get(index).cloned()
        else {
            return false;
        };
        // Grapheme bookkeeping BEFORE splicing (offsets refer to the
        // current value).
        let gstart = self
            .value
            .grapheme_indices(true)
            .take_while(|(off, _)| *off < byte_start)
            .count();
        let removed = self.value[byte_start..byte_end].graphemes(true).count();

        let mut next = String::with_capacity(self.value.len() - (byte_end - byte_start));
        next.push_str(&self.value[..byte_start]);
        next.push_str(&self.value[byte_end..]);
        self.value = next;
        // Caret bookkeeping: before the token → untouched; inside it →
        // clamped to its start slot; after it → shifted back by its width.
        if self.cursor > gstart {
            self.cursor = self.cursor.saturating_sub(removed).max(gstart);
        }
        self.on_text_changed();
        true
    }

    // ── Rendering ───────────────────────────────────────────

    /// Rendered input rows (prompt `❯` + wrapped text + blue selection caret)
    /// shown in the dynamic zone, matching the TS `Box paddingX={2}` layout.
    pub fn render_lines(&self, width: usize) -> Vec<Line<'static>> {
        let prompt = format!("{} ", symbols::CHEVRON);
        let bold_prompt = Style::new().fg(colors::PRIMARY).bold();
        let cursor_style = Style::new()
            .fg(colors::TEXT)
            .bg(colors::PRIMARY)
            .add_modifier(Modifier::BOLD);
        let budget = width.saturating_sub(4).max(1);

        if self.is_disabled {
            return vec![Line::from(vec![
                Span::raw("  "),
                Span::styled("❯ ", fg(colors::TEXT_MUTED).bold()),
                Span::styled(
                    format!("waiting for response{}", symbols::ELLIPSIS),
                    Style::new().fg(colors::TEXT_MUTED).italic(),
                ),
            ])];
        }

        if self.value.is_empty() {
            // Placeholder with the first char under a fake cursor (port of
            // ink-text-input: `chalk.inverse(placeholder[0]) + grey(rest)`).
            let mut spans: Vec<Span<'static>> = vec![
                Span::raw("  "),
                Span::styled(prompt, bold_prompt),
            ];
            let mut it = PLACEHOLDER.chars();
            if let Some(first) = it.next() {
                spans.push(Span::styled(first.to_string(), cursor_style));
                spans.push(Span::styled(it.collect::<String>(), fg(colors::TEXT_MUTED)));
            }
            return vec![Line::from(spans)];
        }

        // Wrap the value at grapheme boundaries, carrying caret styling along.
        let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
        let mut row_width = 0usize;
        for (grapheme_index, (_, g)) in self.value.grapheme_indices(true).enumerate() {
            let w = g.width().max(1);
            if row_width > 0 && row_width + w > budget {
                rows.push(Vec::new());
                row_width = 0;
            }
            let style = if grapheme_index == self.cursor {
                cursor_style
            } else {
                fg(colors::TEXT)
            };
            rows.last_mut().unwrap().push(Span::styled(g.to_string(), style));
            row_width += w;
        }
        // Caret at the end of the text is an inverse space (ink-text-input).
        if self.cursor >= self.value.graphemes(true).count() {
            if row_width + 1 > budget {
                rows.push(Vec::new());
            }
            rows
                .last_mut()
                .unwrap()
                .push(Span::styled(" ", cursor_style));
        }

        let mut lines: Vec<Line<'static>> = Vec::with_capacity(rows.len());
        for (i, spans) in rows.into_iter().enumerate() {
            let mut row: Vec<Span<'static>> = Vec::with_capacity(spans.len() + 2);
            if i == 0 {
                row.push(Span::raw("  "));
                row.push(Span::styled(prompt.clone(), bold_prompt));
            } else {
                row.push(Span::raw("    "));
            }
            row.extend(spans);
            lines.push(Line::from(row));
        }
        lines
    }

    /// Attachment chip row shown above the input while the draft carries
    /// `@`-refs (up to 9 — the `Alt+1..9` detach range). Single row,
    /// chips separated by fine middots, each chip `📎n ref` so the detach
    /// key is visible; the trailing hint advertises the keys. Derived
    /// straight from [`Self::attachment_spans`] — no filesystem IO.
    pub fn attachment_chip_lines(&self, width: usize) -> Vec<Line<'static>> {
        let refs = self.attachment_spans();
        if refs.is_empty() {
            return Vec::new();
        }
        let chip_fg = fg(colors::PRIMARY_BRIGHT);
        let mut spans: Vec<Span<'static>> = vec![Span::raw("  ")];
        spans.push(Span::styled(symbols::PAPERCLIP, chip_fg));
        for (i, (_, _, display)) in refs.iter().take(9).enumerate() {
            // Long workspace paths stay one chip-row tall.
            let name = if display.chars().count() > 40 {
                let cut: String = display.chars().take(39).collect();
                format!("{cut}…")
            } else {
                display.clone()
            };
            spans.push(Span::styled(
                format!(" {}{}", i + 1, symbols::MIDDOT),
                fg(colors::TEXT_MUTED),
            ));
            spans.push(Span::styled(format!(" {name} "), chip_fg));
            if i + 1 < refs.len().min(9) {
                spans.push(Span::styled(symbols::MIDDOT, fg(colors::BORDER)));
            }
        }
        if refs.len() <= 9 && width.saturating_sub(2) > 24 {
            spans.push(Span::styled(
                format!(" {} Alt+1..{} detach", symbols::MIDDOT, refs.len()),
                fg(colors::TEXT_MUTED),
            ));
        }
        vec![Line::from(spans)]
    }

    /// Suggestion popup rows shown above the input when active
    /// (port of `SuggestionsPopup.tsx`).
    pub fn render_suggestions(&self, width: usize) -> Vec<Line<'static>> {
        if !self.show_suggestions || self.suggestions.is_empty() {
            return Vec::new();
        }
        let is_command = self.suggestion_kind == SuggestionKind::Command;
        let is_narrow = width < 62;
        let selected = self.selected_suggestion % self.suggestions.len();
        let visible_max = if width < 55 {
            4
        } else if width < 80 {
            5
        } else {
            SUGGESTION_VISIBLE_MAX
        }
        .min(self.suggestions.len());
        let start = selected
            .saturating_sub(visible_max / 2)
            .min(self.suggestions.len() - visible_max);
        let end = start + visible_max;

        let mut lines: Vec<Line<'static>> = Vec::new();

        // Header line.
        {
            let title = if is_command { "Commands (/)" } else { "Attach File (@)" };
            let mut spans: Vec<Span<'static>> = vec![
                Span::raw("  "),
                Span::styled(
                    format!("{} {title}", symbols::DIAMOND_SMALL),
                    fg(colors::PRIMARY).bold(),
                ),
            ];
            if !is_narrow {
                let hint = format!(
                    "[Enter] select {} [↑/↓] navigate {} [Esc] close",
                    symbols::MIDDOT, symbols::MIDDOT
                );
                let used_left = 2 + 2 + title.chars().count();
                let pad = width.saturating_sub(used_left + hint.width() + 1);
                spans.push(Span::raw(" ".repeat(pad.max(1))));
                spans.push(Span::styled(hint, fg(colors::TEXT_MUTED)));
            }
            lines.push(Line::from(spans));
        }

        // List rows (paddingLeft 1 relative to the popup frame).
        if start > 0 {
            lines.push(Line::from(vec![
                Span::raw("   "),
                Span::styled(format!("↑ {start} more above"), fg(colors::TEXT_MUTED)),
            ]));
        }
        for (idx, sug) in self
            .suggestions
            .iter()
            .enumerate()
            .skip(start)
            .take(visible_max)
        {
            let is_selected = idx == selected;
            let marker_style = if is_selected {
                fg(colors::PRIMARY_BRIGHT)
                    .bg(colors::SELECTION_BG)
                    .bold()
            } else {
                fg(colors::TEXT_MUTED)
            };
            let text_style = if is_selected {
                fg(colors::PRIMARY_BRIGHT)
                    .bg(colors::SELECTION_BG)
                    .bold()
            } else {
                fg(colors::TEXT)
            };
            let marker = if is_selected {
                format!("{} ", symbols::ARROW)
            } else {
                "  ".to_string()
            };

            let mut spans: Vec<Span<'static>> =
                vec![
                    Span::raw("   "),
                    Span::styled(marker, marker_style),
                ];
            if !sug.icon.is_empty() {
                let icon_style = if is_selected {
                    Style::new().bg(colors::SELECTION_BG)
                } else {
                    Style::new()
                };
                spans.push(Span::styled(format!("{} ", sug.icon), icon_style));
            }
            spans.push(Span::styled(sug.syntax.clone(), text_style));
            if is_selected {
                spans.push(Span::styled(" ", text_style));
            }
            // NOTE: per-command label text (right-aligned description) is
            // intentionally not rendered — the popup shows bare commands.
            lines.push(Line::from(spans));
        }
        if end < self.suggestions.len() {
            lines.push(Line::from(vec![
                Span::raw("   "),
                Span::styled(
                    format!("↓ {} more below", self.suggestions.len() - end),
                    fg(colors::TEXT_MUTED),
                ),
            ]));
        }

        lines
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

// ── Shared styles ────────────────────────────────────────────

fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

/// Convenience: true when no ctrl/alt flags are attached to the key.
pub fn is_plain(key: &KeyEvent) -> bool {
    key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT
}

#[allow(unused)]
fn _compat(_k: KeyCode) {}

// ── Panic-guarded sibling access (agents A/D may still be mid-port) ──

/// `find_matching_commands` with an unimplemented-port fallback of `[]`
/// so the TUI keeps running while the sibling module lands.
fn safe_find_matching_commands(query: &str) -> Vec<Suggestion> {
    std::panic::catch_unwind(AssertUnwindSafe(|| find_matching_commands(query)))
        .unwrap_or_default()
}

/// `find_matching_files` with the same unimplemented-port fallback.
fn safe_find_matching_files(query: &str, cwd: &Path) -> Vec<FileSuggestion> {
    std::panic::catch_unwind(AssertUnwindSafe(|| find_matching_files(query, cwd)))
        .unwrap_or_default()
}

/// Does the typed `@ref` already resolve to an existing file
/// (`resolveFilePath(typedRef, cwd).exists` in TS)? A missing sibling port
/// counts as "not an exact path".
fn resolved_path_exists(typed_ref: &str, cwd: &Path) -> bool {
    if typed_ref.is_empty() {
        return false;
    }
    std::panic::catch_unwind(AssertUnwindSafe(|| resolve_file_path(typed_ref, cwd)))
        .ok()
        .and_then(|r| r.ok())
        .map(|p| p.exists())
        .unwrap_or(false)
}

/// Map agent D's `FileSuggestion { name, path }` onto the popup row:
/// `Suggestion.syntax = "@path"` (path = relative workspace path).
fn file_suggestion(f: FileSuggestion) -> Suggestion {
    Suggestion {
        name: f.name,
        syntax: format!("@{}", f.path),
        icon: String::new(),
        description: String::new(),
    }
}

fn rel_from_suggestion(chosen: &Suggestion) -> String {
    chosen
        .syntax
        .strip_prefix('@')
        .unwrap_or(&chosen.syntax)
        .trim_matches('"')
        .to_string()
}

// ── Grapheme-index helpers ────────────────────────────────────

/// Byte offset of the `idx`-th grapheme (or `s.len()` past the end).
fn cursor_byte_offset(s: &str, idx: usize) -> usize {
    match s.grapheme_indices(true).nth(idx) {
        Some((off, _)) => off,
        None => s.len(),
    }
}

/// Character count before a byte offset (AtQueryInfo.start_index slicing).
fn chars_len_before(bytes: &[u8], byte: usize) -> usize {
    bytes[..byte.min(bytes.len())]
        .iter()
        .filter(|b| (**b & 0xC0) != 0x80)
        .count()
}

/// Word-jump helpers: skip whitespace, then exactly one word run.
fn is_ws_grapheme(g: &str) -> bool {
    g.chars().all(char::is_whitespace)
}

fn word_boundary_left(gs: &[&str], mut i: usize) -> usize {
    while i > 0 && is_ws_grapheme(gs[i - 1]) {
        i -= 1;
    }
    while i > 0 && !is_ws_grapheme(gs[i - 1]) {
        i -= 1;
    }
    i
}

fn word_boundary_right(gs: &[&str], mut i: usize) -> usize {
    while i < gs.len() && is_ws_grapheme(gs[i]) {
        i += 1;
    }
    while i < gs.len() && !is_ws_grapheme(gs[i]) {
        i += 1;
    }
    i
}

// ── Pure resolver (port of `resolveInputSubmission`) ─────────

/// Pure helper to resolve the submitted text when suggestions are visible
/// or selected. If the user selects a command from the suggestion list (e.g.
/// typing `/mo` and selecting `/mode`) and hits Enter, this resolves to the
/// selected command (`/mode`) rather than the raw prefix.
pub fn resolve_input_submission(raw_input: &str, ctx: &ResolveSubmissionContext<'_>) -> String {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if ctx.has_active_suggestions {
        if ctx.suggestion_kind == SuggestionKind::Command && !ctx.suggestions.is_empty() {
            let count = ctx.suggestions.len();
            let chosen = &ctx.suggestions[ctx.selected_index % count];

            // If user typed "/" (alias for /commands) and did not navigate
            // with arrows, return "/".
            if trimmed == "/" && !ctx.user_navigated {
                return "/".to_string();
            }

            // Exact match check: if the user typed an exact command
            // (e.g. "/new", "/review") or alias ("/", "/q") and DID NOT
            // navigate with arrow keys, respect the typed exact command.
            let is_exact_match = ctx
                .suggestions
                .iter()
                .any(|c| c.syntax.eq_ignore_ascii_case(trimmed) || c.name.eq_ignore_ascii_case(trimmed));

            // If the user explicitly navigated with arrows, OR the typed
            // command is NOT an exact match (e.g. "/mo"), use the highlight.
            if ctx.user_navigated || !is_exact_match {
                return chosen.syntax.clone();
            }
        } else if ctx.suggestion_kind == SuggestionKind::File
            && !ctx.suggestions.is_empty()
            && ctx.at_query_info.is_some()
        {
            let count = ctx.suggestions.len();
            let chosen = &ctx.suggestions[ctx.selected_index % count];
            let atq = ctx.at_query_info.as_ref().unwrap();
            // Exact-match exception: only respect the raw typed text when it
            // IS a complete, existing file path (e.g. the user typed
            // @README.md fully). A partial query like "@REA" resolves to the
            // highlighted option instead of submitting raw text (which would
            // surface "File not found").
            let use_chosen = ctx.user_navigated
                || count == 1
                || {
                    let typed_ref = atq.query.trim_start_matches('@');
                    !(!typed_ref.is_empty() && resolved_path_exists(typed_ref, &ctx.cwd))
                };
            if use_chosen {
                let end = atq.start_index.min(ctx.current_value.len());
                let before: String = ctx
                    .current_value
                    .chars()
                    .take(chars_len_before(ctx.current_value.as_bytes(), end))
                    .collect();
                let rel = rel_from_suggestion(chosen);
                let formatted_ref = if rel.contains(' ') {
                    format!("@\"{rel}\"")
                } else {
                    format!("@{rel}")
                };
                return format!("{before}{formatted_ref}");
            }
        }
    }

    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Test scaffolding ─────────────────────────────────────

    fn state() -> InputState {
        InputState::with_cwd(std::path::Path::new("/workspace"))
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn key_ctrl(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    fn typed(s: &InputState) -> &str {
        &s.value
    }

    fn suggestion(name: &str, syntax: &str) -> Suggestion {
        Suggestion {
            name: name.to_string(),
            syntax: syntax.to_string(),
            icon: String::new(),
            description: "desc".to_string(),
        }
    }

    fn sample_commands() -> Vec<Suggestion> {
        vec![
            suggestion("/model", "/model"),
            suggestion("/mode", "/mode"),
        ]
    }

    // ── resolveInputSubmission ports (InputArea.test.ts) ────

    fn cmd_ctx<'a>(
        raw: &'a str,
        suggestions: &'a [Suggestion],
        index: usize,
        navigated: bool,
    ) -> ResolveSubmissionContext<'a> {
        ResolveSubmissionContext {
            has_active_suggestions: true,
            suggestions,
            selected_index: index,
            suggestion_kind: SuggestionKind::Command,
            user_navigated: navigated,
            at_query_info: None,
            current_value: raw.to_string(),
            cwd: PathBuf::new(),
        }
    }

    /// TS: 'resolves /mo with arrow navigation to /mode when user highlighted index 1'
    #[test]
    fn mo_with_navigation_to_index_1_resolves_mode() {
        let cmds = sample_commands();
        let out = resolve_input_submission("/mo", &cmd_ctx("/mo", &cmds, 1, true));
        assert_eq!(out, "/mode");
    }

    /// TS: 'resolves /mo to /model when user highlighted index 0'
    #[test]
    fn mo_with_navigation_to_index_0_resolves_model() {
        let cmds = sample_commands();
        let out = resolve_input_submission("/mo", &cmd_ctx("/mo", &cmds, 0, true));
        assert_eq!(out, "/model");
    }

    /// TS: 'resolves incomplete command prefix without navigation to top
    /// suggestion rather than failing'
    #[test]
    fn incomplete_prefix_without_navigation_resolves_top_suggestion() {
        let cmds = sample_commands();
        let out = resolve_input_submission("/mo", &cmd_ctx("/mo", &cmds, 0, false));
        assert_eq!(out, "/model");
    }

    /// TS: 'preserves exact typed command when user did not navigate'
    #[test]
    fn exact_typed_command_is_preserved_without_navigation() {
        let cmds = sample_commands();
        let out = resolve_input_submission("/mode", &cmd_ctx("/mode", &cmds, 0, false));
        assert_eq!(out, "/mode");
    }

    /// TS: 'respects exact command alias like / without navigating'
    #[test]
    fn slash_alias_without_navigation_submits_slash() {
        let cmds = vec![suggestion("/new", "/new"), suggestion("/commands", "/commands")];
        let out = resolve_input_submission("/", &cmd_ctx("/", &cmds, 0, false));
        assert_eq!(out, "/");
    }

    /// TS: 'resolves / to navigated command when user pressed down arrow'
    #[test]
    fn slash_with_navigation_resolves_highlighted_command() {
        let cmds = vec![suggestion("/new", "/new"), suggestion("/review", "/review")];
        let out = resolve_input_submission("/", &cmd_ctx("/", &cmds, 1, true));
        assert_eq!(out, "/review");
    }

    /// TS: 'resolves file suggestions correctly on Enter'
    #[test]
    fn file_suggestion_resolution_on_enter() {
        let files = vec![Suggestion {
            name: "README.md".to_string(),
            syntax: "@README.md".to_string(),
            icon: String::new(),
            description: String::new(),
        }];
        let ctx = ResolveSubmissionContext {
            has_active_suggestions: true,
            suggestions: &files,
            selected_index: 0,
            suggestion_kind: SuggestionKind::File,
            user_navigated: true,
            at_query_info: Some(AtQueryInfo { start_index: 8, query: "@REA".to_string() }),
            current_value: "explain @REA".to_string(),
            cwd: PathBuf::new(),
        };
        assert_eq!(resolve_input_submission("explain @REA", &ctx), "explain @README.md");
    }

    /// TS: 'returns raw text unchanged when suggestions are not active'
    #[test]
    fn raw_text_unchanged_without_suggestions() {
        let raw = "How do I run tests in Bun?";
        let ctx = ResolveSubmissionContext {
            has_active_suggestions: false,
            suggestions: &[],
            selected_index: 0,
            suggestion_kind: SuggestionKind::None,
            user_navigated: false,
            at_query_info: None,
            current_value: raw.to_string(),
            cwd: PathBuf::new(),
        };
        assert_eq!(resolve_input_submission(raw, &ctx), raw);
    }

    #[test]
    fn file_refs_with_spaces_are_quoted() {
        let files = vec![Suggestion {
            name: "my notes.md".to_string(),
            syntax: "@my notes.md".to_string(),
            icon: String::new(),
            description: String::new(),
        }];
        let ctx = ResolveSubmissionContext {
            has_active_suggestions: true,
            suggestions: &files,
            selected_index: 0,
            suggestion_kind: SuggestionKind::File,
            user_navigated: true,
            at_query_info: Some(AtQueryInfo { start_index: 0, query: "@my".to_string() }),
            current_value: "@my".to_string(),
            cwd: PathBuf::new(),
        };
        assert_eq!(resolve_input_submission("@my", &ctx), "@\"my notes.md\"");
    }

    /// Enter with an open popup submits the highlighted option (invariant #8)
    /// through the full InputState flow.
    #[test]
    fn enter_with_open_suggestions_submits_highlighted_option() {
        let mut s = state();
        s.set_suggestions(sample_commands());
        s.suggestion_kind = SuggestionKind::Command;
        s.user_navigated = true;
        s.selected_suggestion = 1;
        s.value = "/mo".to_string();

        let action = s.handle_key(key(KeyCode::Enter));
        assert_eq!(action, InputAction::Submit("/mode".to_string()));
        assert_eq!(typed(&s), "");
        // History got the resolved command, not the raw prefix.
        assert_eq!(s.history_ref().first().map(String::as_str), Some("/mode"));
    }

    // ── Editing & caret (grapheme-indexed) ──────────────────

    #[test]
    fn insert_types_plain_characters_and_moves_cursor() {
        let mut s = state();
        s.handle_key(key(KeyCode::Char('h')));
        s.handle_key(key(KeyCode::Char('i')));
        assert_eq!(typed(&s), "hi");
        assert_eq!(s.cursor, 2);

        // Multi-codepoint emoji (one grapheme cluster) counts as one cell.
        s.value = "hi🇩🇪".into();
        s.cursor = s.value.graphemes(true).count();
        assert_eq!(s.cursor, 3);
        s.handle_key(key(KeyCode::Backspace));
        assert_eq!(typed(&s), "hi");
        assert_eq!(s.cursor, 2);
    }

    #[test]
    fn backspace_deletes_whole_graphemes() {
        let mut s = state();
        s.value = "héllo".into();
        s.cursor = 3; // after "lé" → before "l"
        s.handle_key(key(KeyCode::Backspace));
        assert_eq!(typed(&s), "hélo");
        assert_eq!(s.cursor, 2);

        // Backspace on an empty input is a no-op.
        s.value.clear();
        s.cursor = 0;
        s.handle_key(key(KeyCode::Backspace));
        assert_eq!(typed(&s), "");
    }

    #[test]
    fn left_right_home_end_clamp_grapheme_bounds() {
        let mut s = state();
        s.value = "ab😀c".into(); // 4 graphemes at 1-cell text edit
        let n = s.value.graphemes(true).count();
        assert_eq!(n, 4);
        s.handle_key(key(KeyCode::End));
        assert_eq!(s.cursor, 4);
        s.handle_key(key(KeyCode::Left));
        s.handle_key(key(KeyCode::Left));
        assert_eq!(s.cursor, 2);
        s.handle_key(key(KeyCode::Home));
        assert_eq!(s.cursor, 0);
        s.handle_key(key(KeyCode::Left));
        assert_eq!(s.cursor, 0);
        s.handle_key(key(KeyCode::Right));
        s.handle_key(key(KeyCode::Right));
        s.handle_key(key(KeyCode::Right));
        s.handle_key(key(KeyCode::Right));
        s.handle_key(key(KeyCode::Right));
        assert_eq!(s.cursor, 4);
    }

    #[test]
    fn ctrl_left_right_jump_words_and_ctrl_backspace_deletes_word() {
        let mut s = state();
        s.value = "hello brave world".into();
        s.cursor = s.value.graphemes(true).count();
        s.handle_key(key_ctrl(KeyCode::Left));
        assert_eq!(s.cursor, 12); // start of "world"
        s.handle_key(key_ctrl(KeyCode::Left));
        assert_eq!(s.cursor, 6); // start of "brave"
        s.handle_key(key(KeyCode::Down));
        let mut s2 = state();
        s2.value = "hello brave world".into();
        s2.cursor = s2.value.graphemes(true).count();
        s2.handle_key(key_ctrl(KeyCode::Backspace));
        assert_eq!(typed(&s2), "hello brave ");
        s2.handle_key(key_ctrl(KeyCode::Backspace));
        assert_eq!(typed(&s2), "hello ");
    }

    // ── History recall (draft muting + dedupe) ──────────────

    #[test]
    fn up_arrow_recalls_history_and_down_restores_draft() {
        let mut s = state();
        s.push_history_entry("first".into());
        s.push_history_entry("second".into());

        s.value = "draft text".into();
        s.cursor = 10;

        // Up: leaves the draft for the newest entry.
        s.handle_key(key(KeyCode::Up));
        assert_eq!(typed(&s), "second");
        // Up again walks older entries.
        s.handle_key(key(KeyCode::Up));
        assert_eq!(typed(&s), "first");
        // Down past the oldest goes back up the list…
        s.handle_key(key(KeyCode::Down));
        assert_eq!(typed(&s), "second");
        // …and the final Down restores the muted draft.
        s.handle_key(key(KeyCode::Down));
        assert_eq!(typed(&s), "draft text");
        assert!(s.history_index_is_none());
    }

    #[test]
    fn submit_dedupes_consecutive_history_entries() {
        let mut s = state();
        s.value = "run tests".into();
        s.cursor = 9;
        let action = s.handle_key(key(KeyCode::Enter));
        assert_eq!(action, InputAction::Submit("run tests".into()));

        // Same value again → history not duplicated.
        s.value = "run tests".into();
        s.cursor = 9;
        s.handle_key(key(KeyCode::Enter));
        assert_eq!(s.history_ref().len(), 1);

        s.value = "other".into();
        s.cursor = 5;
        s.handle_key(key(KeyCode::Enter));
        assert_eq!(s.history_ref().len(), 2);
    }

    #[test]
    fn empty_submission_is_ignored() {
        let mut s = state();
        let action = s.handle_key(key(KeyCode::Enter));
        assert_eq!(action, InputAction::None);
        assert!(s.history_ref().is_empty());
    }

    // ── Suggestion navigation, dismissal, acceptance ────────

    #[test]
    fn up_down_navigate_suggestions_with_wraparound() {
        let mut s = state();
        s.set_suggestions(sample_commands());
        s.suggestion_kind = SuggestionKind::Command;
        s.value = "/mo".into();
        assert!(s.show_suggestions);

        s.handle_key(key(KeyCode::Down));
        assert_eq!(s.selected_suggestion, 1);
        s.handle_key(key(KeyCode::Down));
        assert_eq!(s.selected_suggestion, 0); // wrap to top
        s.handle_key(key(KeyCode::Up));
        assert_eq!(s.selected_suggestion, 1); // wrap to face bottom
        assert!(s.user_navigated);
    }

    #[test]
    fn escape_dismisses_and_typing_reopens() {
        let mut s = state();
        s.set_suggestions(sample_commands());
        s.suggestion_kind = SuggestionKind::Command;

        s.handle_key(key(KeyCode::Esc));
        assert!(!s.show_suggestions);

        // Typing again dismisses the dismissal (handleTextChange parity).
        s.handle_key(key(KeyCode::Char('o')));
        assert!(s.show_suggestions);
    }

    #[test]
    fn tab_accepts_highlighted_command_with_trailing_space() {
        let mut s = state();
        s.set_suggestions(sample_commands());
        s.suggestion_kind = SuggestionKind::Command;
        s.value = "/mo".into();
        s.selected_suggestion = 1;

        let action = s.handle_key(key(KeyCode::Tab));
        assert_eq!(action, InputAction::AcceptSuggestion);
        assert_eq!(typed(&s), "/mode ");
        assert_eq!(s.cursor, "/mode ".graphemes(true).count());
        assert_eq!(s.selected_suggestion, 0);
        assert!(!s.user_navigated);
    }

    #[test]
    fn tab_accepts_file_ref_with_trailing_space() {
        let mut s = state();
        s.suggestion_kind = SuggestionKind::File;
        s.at_query_info = Some(AtQueryInfo { start_index: 8, query: "@REA".into() });
        s.set_suggestions(vec![Suggestion {
            name: "README.md".into(),
            syntax: "@README.md".into(),
            icon: String::new(),
            description: String::new(),
        }]);
        s.value = "explain @REA".into();

        s.handle_key(key(KeyCode::Tab));
        assert_eq!(typed(&s), "explain @README.md ");
    }

    // ── Paste (Ink usePaste parity) ─────────────────────────

    #[test]
    fn paste_flattens_newlines_and_collapses_spaces() {
        let mut s = state();
        s.value = "begin: ".into();
        s.paste("first\r\nsecond\n   third\rline");
        assert_eq!(typed(&s), "begin: first second third\rline");
        assert_eq!(s.cursor, s.value.graphemes(true).count());
    }

    // ── Disabled state ──────────────────────────────────────

    #[test]
    fn disabled_input_ignores_keys() {
        let mut s = state();
        s.is_disabled = true;
        assert_eq!(s.handle_key(key(KeyCode::Char('x'))), InputAction::None);
        assert_eq!(typed(&s), "");
        let action = s.handle_key(key(KeyCode::Enter));
        assert_eq!(action, InputAction::None);
        assert!(s.history_ref().is_empty());
    }

    // ── Rendering ───────────────────────────────────────────

    #[test]
    fn placeholder_renders_when_empty() {
        let s = state();
        let lines = s.render_lines(80);
        let text: String = lines[0].spans.iter().map(|x| x.content.as_ref()).collect();
        assert!(text.starts_with("  ❯ "));
        assert!(text.contains("Type a message, /command, or @file..."));
    }

    #[test]
    fn caret_renders_as_selection_block_and_rows_align() {
        let mut s = state();
        s.value = "hello world".into();
        s.cursor = 5;
        let lines = s.render_lines(80);
        let row0: String = lines[0].spans.iter().map(|x| x.content.as_ref()).collect();
        assert_eq!(row0, "  ❯ hello world");
        // Cupertino caret: a blue selection block under the grapheme —
        // text on the PRIMARY background + bold (legacy reverse-video gone).
        let has_block = lines[0].spans.iter().any(|x| {
            x.style.add_modifier.contains(Modifier::BOLD) && x.style.bg == Some(colors::PRIMARY)
        });
        assert!(has_block);
    }

    #[test]
    fn long_input_wraps_into_aligned_rows() {
        let mut s = state();
        s.value = "a".repeat(50);
        s.cursor = 50;
        let lines = s.render_lines(30); // budget 26
        assert!(lines.len() >= 2);
        let row0: String = lines[0].spans.iter().map(|x| x.content.as_ref()).collect();
        let row1: String = lines[1].spans.iter().map(|x| x.content.as_ref()).collect();
        assert!(row0.starts_with("  ❯ "));
        assert!(row1.starts_with("    "));
    }

    #[test]
    fn disabled_renders_waiting_message() {
        let mut s = state();
        s.is_disabled = true;
        let lines = s.render_lines(80);
        let text: String = lines[0].spans.iter().map(|x| x.content.as_ref()).collect();
        assert!(text.contains("waiting for response…"));
    }

    #[test]
    fn suggestions_popup_renders_header_and_highlight() {
        let mut s = state();
        s.set_suggestions(sample_commands());
        s.suggestion_kind = SuggestionKind::Command;
        assert!(s.show_suggestions);

        let lines = s.render_suggestions(80);
        assert!(!lines.is_empty());
        let header: String = lines[0].spans.iter().map(|x| x.content.as_ref()).collect();
        assert!(header.contains("◇ Commands (/)"));
        assert!(header.contains("[Enter] select"));
        let row0: String = lines[1].spans.iter().map(|x| x.content.as_ref()).collect();
        assert!(row0.contains("/model"));
        // Row 1 highlighted (selected index 0).
        assert!(lines[1]
            .spans
            .iter()
            .any(|sp| sp.style.fg == Some(colors::PRIMARY_BRIGHT)));
    }

    #[test]
    fn suggestions_popup_hidden_after_dismissal() {
        let mut s = state();
        s.set_suggestions(sample_commands());
        s.handle_key(key(KeyCode::Esc));
        assert!(s.render_suggestions(80).is_empty());
    }

    #[test]
    fn suggestions_popup_rows_omit_command_label_text() {
        // Each command row shows icon + syntax only — the per-command label
        // text (description/title) is intentionally not rendered.
        let mut s = state();
        s.set_suggestions(vec![
            suggestion("/model", "/model"),
            suggestion("/mode", "/mode"),
        ]);
        s.suggestion_kind = SuggestionKind::Command;
        let lines = s.render_suggestions(80);
        for line in lines.iter().skip(1) {
            let row: String = line.spans.iter().map(|x| x.content.as_ref()).collect();
            assert!(!row.contains("Choose"), "label text leaked: {row}");
            assert!(!row.contains("Switch task"), "label text leaked: {row}");
            assert!(row.trim().ends_with("/model") || row.trim().ends_with("/mode"));
        }
    }

    // ── Readline keys (Ctrl+A/E/U/K/W) ──────────────────────────────

    #[test]
    fn ctrl_a_and_e_move_caret() {
        let mut s = state();
        s.set_value("hello world".into());
        s.handle_key(key_ctrl(KeyCode::Char('a')));
        assert_eq!(s.cursor, 0);
        s.handle_key(key_ctrl(KeyCode::Char('e')));
        assert_eq!(s.cursor, s.value.graphemes(true).count());
        // Plain 'a' still types.
        s.handle_key(key(KeyCode::Char('a')));
        assert_eq!(s.value, "hello worlda");
    }

    #[test]
    fn ctrl_u_kills_to_start() {
        let mut s = state();
        s.set_value("keep this".into());
        s.cursor = 5; // after "keep "
        s.handle_key(key_ctrl(KeyCode::Char('u')));
        assert_eq!(s.value, "this");
        assert_eq!(s.cursor, 0);
    }

    #[test]
    fn ctrl_k_kills_to_end() {
        let mut s = state();
        s.set_value("kill from here".into());
        s.cursor = 10; // after "kill from "
        s.handle_key(key_ctrl(KeyCode::Char('k')));
        assert_eq!(s.value, "kill from ");
    }

    #[test]
    fn ctrl_w_deletes_word_before() {
        let mut s = state();
        s.set_value("one two three".into());
        s.handle_key(key_ctrl(KeyCode::Char('w')));
        assert_eq!(s.value, "one two ");
        s.handle_key(key_ctrl(KeyCode::Char('w')));
        assert_eq!(s.value, "one ");
        // Plain 'w' still types.
        s.handle_key(key(KeyCode::Char('w')));
        assert_eq!(s.value, "one w");
    }

    // ── Attachment detach (Alt+1..9) & chips ─────────────────

    fn key_alt(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::ALT)
    }

    #[test]
    fn alt_digit_detaches_the_nth_attachment_token() {
        let mut s = state();
        s.set_value("compare @a.md with @b.md and @c.md".into());
        assert_eq!(s.attachment_spans().len(), 3);

        // Alt+2 removes the SECOND token only.
        assert!(s.handle_key(key_alt(KeyCode::Char('2'))) != InputAction::None);
        assert_eq!(s.value, "compare @a.md with  and @c.md");
        assert_eq!(s.attachment_spans().len(), 2);

        // Chip numbering stays dense: Alt+2 now targets the former third.
        assert!(s.handle_key(key_alt(KeyCode::Char('2'))) != InputAction::None);
        assert_eq!(s.value, "compare @a.md with  and ");
        assert_eq!(s.attachment_spans().len(), 1);

        // Alt+3 with one chip left → nothing happens, value untouched.
        assert_eq!(s.handle_key(key_alt(KeyCode::Char('3'))), InputAction::None);
        assert_eq!(s.value, "compare @a.md with  and ");
    }

    #[test]
    fn detach_keeps_the_caret_on_the_same_visible_character() {
        let mut s = state();
        s.set_value("@one.md two @three.md four".into());
        // Caret inside the second token (after "@three"): grapheme 14.
        let mid = "@one.md two @three".graphemes(true).count();
        s.cursor = mid;

        assert!(s.detach_attachment(1));
        assert_eq!(s.value, "@one.md two  four");
        // Clamped into the removed token's slot, never past it.
        assert_eq!(s.cursor, "@one.md two ".graphemes(true).count());

        // Caret strictly BEFORE the token is untouched.
        s.set_value("@one.md x @three.md four".into());
        s.cursor = 0;
        assert!(s.detach_attachment(1));
        assert_eq!(s.value, "@one.md x  four");
        assert_eq!(s.cursor, 0);

        // Caret AFTER the removed token shifts back by its grapheme count.
        s.set_value("@one.md tail".into());
        s.cursor = "@one.md tail".graphemes(true).count(); // end
        assert!(s.detach_attachment(0));
        assert_eq!(s.value, " tail");
        assert_eq!(s.cursor, " tail".graphemes(true).count());

        // Out-of-range detach is a no-op.
        assert!(!s.detach_attachment(5));
        assert_eq!(s.value, " tail");
    }

    #[test]
    fn attachment_chips_render_with_detachable_hint() {
        let mut s = state();
        assert!(s.attachment_chip_lines(80).is_empty());

        s.set_value("@src/main.rs and @README.md".into());
        let lines = s.attachment_chip_lines(80);
        assert_eq!(lines.len(), 1);
        let flat: String = lines[0]
            .spans
            .iter()
            .map(|sp| sp.content.as_ref())
            .collect();
        assert!(flat.contains("📎"), "paperclip: {flat}");
        assert!(flat.contains("1· src/main.rs"), "numbered chip: {flat}");
        assert!(flat.contains("2· README.md"), "second chip: {flat}");
        assert!(flat.contains("Alt+1..2 detach"), "hint: {flat}");
    }
}

