pub mod agents;
pub mod background_process;
pub mod checkpoints;
pub mod custom_commands;
pub mod fingerprint;
pub mod git_review;
pub mod frontmatter;
pub mod goal_engine;
pub mod hooks;
pub mod mcp;
pub mod permission;
pub mod project_context;
pub mod session_store;
pub mod settings;
pub mod skills;
pub mod subagent;
pub mod todo;
pub mod web_fetch;
pub mod web_search;

/// Test-only helper shared by services that resolve `~` paths: mutates the
/// process-global `HOME` while holding a lock so concurrent tests (which
/// share one process) can never race each other's environment.
#[cfg(test)]
pub(crate) mod test_support {
    use parking_lot::Mutex;
    use std::path::Path;
    use std::sync::OnceLock;

    static HOME_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

    pub(crate) fn with_home<F: FnOnce()>(home: &Path, f: F) {
        let lock = HOME_LOCK.get_or_init(|| Mutex::new(()));
        let _guard = lock.lock();
        let prev = std::env::var("HOME").ok();
        // SAFETY: single-threaded by the lock above; `dirs` reads HOME per call.
        unsafe { std::env::set_var("HOME", home) };
        f();
        if let Some(p) = prev {
            unsafe { std::env::set_var("HOME", p) };
        } else {
            unsafe { std::env::remove_var("HOME") };
        }
    }
}
