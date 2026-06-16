//! GPU-hang resilience for the DRM backend.
//!
//! Tracks whether rendering is succeeding. When the GPU wedges (e.g. an nvidia
//! Xid firmware fault → every `render_frame` fails), atlaswm would otherwise
//! hold a silently-broken, frozen session indefinitely. This pure tracker lets
//! `render_surface` notice a sustained render-failure streak and exit cleanly
//! to the login manager instead.
//!
//! Global (one per compositor), not per-surface: ANY successful present clears
//! the streak, so a single failing connector never triggers an exit — only a
//! GPU-wide wedge (no render succeeds anywhere for the whole window) does.
//!
//! Transitions are pure (time in, bool out), so they are unit-tested here; the
//! call site only turns the returned bool into a `shutdown()`.

use std::time::Duration;

/// Render-health tracker. `failing_since` holds the elapsed-time stamp of the
/// first failure in the current uninterrupted streak (`None` = healthy).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuHealth {
    failing_since: Option<Duration>,
}

impl GpuHealth {
    pub fn new() -> Self {
        Self { failing_since: None }
    }

    /// A render succeeded — the GPU is alive; clear any failure streak.
    pub fn record_success(&mut self) {
        self.failing_since = None;
    }

    /// Forget any failure streak (used on VT-resume, where a stray render on a
    /// paused device may have failed). Same effect as a success.
    pub fn reset(&mut self) {
        // Intentionally identical to record_success; the distinct name documents
        // the different call site (VT-resume vs a normal successful render).
        self.failing_since = None;
    }

    /// A render failed at `now` (elapsed since start). Returns `true` when the
    /// failure streak has lasted longer than `give_up_after` — the GPU looks
    /// unrecoverable and the caller should exit. The first failure of a streak
    /// starts the clock and returns `false`.
    pub fn record_failure(&mut self, now: Duration, give_up_after: Duration) -> bool {
        let since = *self.failing_since.get_or_insert(now);
        now.saturating_sub(since) > give_up_after
    }
}

#[cfg(test)]
mod tests {
    use super::GpuHealth;
    use std::time::Duration;

    const GIVE_UP: Duration = Duration::from_secs(5);
    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn default_is_healthy() {
        assert_eq!(GpuHealth::default(), GpuHealth::new());
        assert_eq!(GpuHealth::new().failing_since, None);
    }

    #[test]
    fn first_failure_starts_clock_and_does_not_give_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP), "first failure must not give up");
    }

    #[test]
    fn failure_within_window_does_not_give_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        assert!(!h.record_failure(s(104), GIVE_UP), "4s < 5s window");
    }

    #[test]
    fn failure_past_window_gives_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        assert!(h.record_failure(s(106), GIVE_UP), "6s > 5s window -> give up");
    }

    #[test]
    fn failure_exactly_at_boundary_does_not_give_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        assert!(!h.record_failure(s(105), GIVE_UP), "5s == window, not yet exceeded");
        assert!(h.record_failure(s(106), GIVE_UP), "6s > window -> give up");
    }

    #[test]
    fn success_resets_the_streak() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        h.record_success();
        // A new failure starts a fresh clock at 104, so 104..108 is only 4s.
        assert!(!h.record_failure(s(104), GIVE_UP));
        assert!(!h.record_failure(s(108), GIVE_UP), "streak restarted at 104");
        assert!(h.record_failure(s(110), GIVE_UP), "now 6s since 104 -> give up");
    }

    #[test]
    fn reset_clears_the_streak() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP));
        h.reset();
        assert!(!h.record_failure(s(110), GIVE_UP), "reset cleared -> clock restarts at 110");
    }

    #[test]
    fn an_empty_frame_success_keeps_it_healthy() {
        // record_success is what an empty (no-damage) frame calls.
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP));
        h.record_success();
        assert_eq!(h.failing_since, None);
    }
}
