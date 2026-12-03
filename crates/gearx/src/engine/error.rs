//! Crash diagnostics: install a custom panic hook that dumps the
//! engine's last-known state to stderr, plus a process-wide
//! [`LastEngineState`] singleton systems can write into.
//!
//! The hook is **idempotent**: the second call is a no-op. The hook
//! always chains the previous panic hook so default behaviour
//! (backtrace, formatter) is preserved.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use parking_lot::Mutex;

/// Snapshot of engine state at the time of the last update.
#[derive(Default, Debug, Clone)]
pub struct LastEngineState {
    pub frame: u64,
    pub fps: f32,
    pub entity_count: u32,
    pub last_event: String,
}

impl LastEngineState {
    /// One-line human-readable snapshot, suitable for `eprintln!`.
    pub fn snapshot(&self) -> String {
        format!(
            "frame={} fps={:.1} entities={} last_event={}",
            self.frame, self.fps, self.entity_count, self.last_event
        )
    }
}

static LAST_STATE: OnceLock<Mutex<LastEngineState>> = OnceLock::new();

fn global() -> &'static Mutex<LastEngineState> {
    LAST_STATE.get_or_init(|| Mutex::new(LastEngineState::default()))
}

/// Lock the process-wide `LastEngineState` for reading / writing.
pub fn last_state() -> parking_lot::MutexGuard<'static, LastEngineState> {
    global().lock()
}

/// Install a custom panic hook that prints engine state on panic.
/// Idempotent: calling twice is a no-op.
pub fn install_panic_hook() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let state = global().lock();
        eprintln!("[engine-panic] {}", state.snapshot());
        eprintln!("[engine-panic] panic: {}", info);
        // Drop the lock before calling the chained hook so a
        // recursive panic inside the formatter doesn't try to
        // re-lock and deadlock.
        drop(state);
        prev(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_includes_all_fields() {
        let s = LastEngineState {
            frame: 42,
            fps: 60.0,
            entity_count: 7,
            last_event: "Tick".into(),
        };
        let snap = s.snapshot();
        assert!(snap.contains("frame=42"));
        assert!(snap.contains("fps=60.0"));
        assert!(snap.contains("entities=7"));
        assert!(snap.contains("Tick"));
    }

    #[test]
    fn last_state_singleton_is_shared() {
        {
            let mut s = last_state();
            s.frame = 99;
        }
        let s = last_state();
        assert_eq!(s.frame, 99);
    }

    #[test]
    fn install_panic_hook_is_idempotent() {
        install_panic_hook();
        install_panic_hook(); // second call should be a no-op
    }
}
