//! Shortcut-tips toast (port of `ShortcutToast.tsx`).
//!
//! Transient toast rendered in the *dynamic* region only: visibility, fade
//! cue and layout derive from `(elapsed, duration, width)` so they are
//! unit-testable without a terminal renderer (port of `resolveToastDisplay`).

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::ui::theme::{colors, symbols};

/// Auto-vanish window (~6s); remounts after /new (the caller resets the timer).
pub const DEFAULT_DURATION_MS: u64 = 6000;
/// Shared animation tick (port of `TICK_MS`).
pub const TICK_MS: u64 = 100;

pub struct ToastDisplay {
    /// `false` once the toast's lifetime has elapsed — render nothing.
    pub visible: bool,
    /// Halfway elapsed: the "about to vanish" dimming cue kicks in.
    pub fading: bool,
}

/// Pure decision logic (port of `resolveToastDisplay`).
/// `width` is accepted for layout parity but does not affect visibility.
pub fn resolve_toast_display(elapsed_ms: u64, duration_ms: u64, width: usize) -> ToastDisplay {
    let _ = width;
    let visible = duration_ms > 0 && elapsed_ms < duration_ms;
    // elapsedMs / durationMs >= 0.5 (elapsed*2 >= duration avoids f64 paths)
    let fading = visible && elapsed_ms * 2 >= duration_ms;
    ToastDisplay { visible, fading }
}

pub struct ShortcutToast {
    shown_at: std::time::Instant,
    duration_ms: u64,
}

impl ShortcutToast {
    pub fn new() -> Self {
        Self { shown_at: std::time::Instant::now(), duration_ms: DEFAULT_DURATION_MS }
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    /// Reset the window after `/new` (toast remounts and shows again).
    pub fn reset(&mut self) {
        self.shown_at = std::time::Instant::now();
    }

    pub fn resolve_display(&self, now: std::time::Instant) -> ToastDisplay {
        let elapsed = now.saturating_duration_since(self.shown_at);
        // `Instant` resolution is ns → u64 ms is safe here.
        let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        resolve_toast_display(elapsed_ms, self.duration_ms, 0)
    }

    /// Toast rows for the dynamic zone (paddingLeft 2 + tip segments).
    /// Wall-clock is only read here so the documented stub signature holds;
    /// prefer `render_lines_at` from the throttled event loop.
    pub fn render_lines(&self, width: usize) -> Vec<Line<'static>> {
        self.render_lines_at(std::time::Instant::now(), width)
    }

    /// Pure `(now, width) -> rows` variant for the app's throttled renders.
    pub fn render_lines_at(
        &self,
        now: std::time::Instant,
        width: usize,
    ) -> Vec<Line<'static>> {
        let display = self.resolve_display(now);
        if !display.visible {
            return Vec::new();
        }
        let dim = |s: Style| {
            if display.fading {
                s.add_modifier(Modifier::DIM)
            } else {
                s
            }
        };
        let muted = dim(Style::new().fg(colors::TEXT_MUTED));
        let dimtext = dim(Style::new().fg(colors::TEXT_DIM));

        let mut spans: Vec<Span<'static>> = Vec::with_capacity(7);
        // paddingLeft={2}
        spans.push(Span::raw("  "));
        spans.push(Span::styled(
            format!("{} Tips{}", symbols::SPARKLE, symbols::ELLIPSIS),
            muted,
        ));
        spans.push(Span::styled(" [Ctrl+L] clear", dimtext));
        // Ultra-narrow (<55): drop the [/] commands tip.
        if width >= 55 {
            spans.push(Span::styled(
                format!(" {} [/] commands", symbols::BULLET_SM),
                muted,
            ));
        }
        // [Ctrl+O] output only on wide terminals.
        if width >= 110 {
            spans.push(Span::styled(
                format!(" {} [Ctrl+O] output", symbols::BULLET_SM),
                muted,
            ));
        }

        vec![Line::from(spans)]
    }
}

impl Default for ShortcutToast {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Port of `ShortcutToast.test.ts`.
    #[test]
    fn is_visible_and_not_fading_immediately_after_mount() {
        let d = resolve_toast_display(0, 6000, 120);
        assert!(d.visible);
        assert!(!d.fading);
    }

    #[test]
    fn stays_visible_for_the_whole_duration_then_vanishes() {
        assert!(resolve_toast_display(5999, 6000, 120).visible);
        // Exactly at duration expiry the toast is gone (vanishes over time)
        assert!(!resolve_toast_display(6000, 6000, 120).visible);
        assert!(!resolve_toast_display(60_100, 6000, 120).visible);
    }

    #[test]
    fn starts_fading_halfway_through_its_lifetime() {
        assert!(resolve_toast_display(3000, 6000, 120).fading);
        assert!(!resolve_toast_display(2999, 6000, 120).fading);
        // A vanished toast is never "fading" — it is simply gone
        assert!(!resolve_toast_display(9999, 6000, 120).fading);
    }

    #[test]
    fn never_reports_fading_on_a_zero_or_negative_duration() {
        let d = resolve_toast_display(0, 0, 80);
        assert!(!d.visible);
        assert!(!d.fading);
    }

    #[test]
    fn short_lifetimes_still_respect_the_half_life_fade_cue() {
        assert!(resolve_toast_display(250, 500, 120).fading);
        assert!(!resolve_toast_display(249, 500, 120).fading);
    }

    #[test]
    fn instance_uses_default_duration_and_supplies_display() {
        let toast = ShortcutToast::new();
        assert_eq!(toast.duration_ms(), 6000);
        let d = toast.resolve_display(std::time::Instant::now());
        assert!(d.visible);
        assert!(!d.fading);
    }

    #[test]
    fn render_collapses_segments_on_narrow_widths() {
        let toast = ShortcutToast::new();
        let wide = toast.render_lines(120);
        let text: String = wide[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("✦ Tips…"));
        assert!(text.contains("[Ctrl+L] clear"));
        assert!(text.contains("[/] commands"));
        assert!(text.contains("[Ctrl+O] output"));

        let narrow = toast.render_lines(54);
        let text: String = narrow[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(!text.contains("[/] commands"));
        assert!(!text.contains("[Ctrl+O] output"));

        let mid = toast.render_lines(109);
        let text: String = mid[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("[/] commands"));
        assert!(!text.contains("[Ctrl+O] output"));
        let very_wide = toast.render_lines(110);
        let text: String = very_wide[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("[Ctrl+O] output"));
    }

    #[test]
    fn render_nothing_once_expired() {
        let toast = ShortcutToast::new();
        let later = std::time::Instant::now() + std::time::Duration::from_millis(6000);
        assert!(toast.render_lines_at(later, 120).is_empty());
    }
}
