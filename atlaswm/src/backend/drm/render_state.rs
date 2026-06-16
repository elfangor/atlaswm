//! Per-crtc render scheduling state for the DRM backend.
//!
//! Replaces the old ~60 Hz idle `Timer` poll (#22) with a commit-driven
//! machine: a render is *scheduled* by the events that change pixels
//! (`AtlasState::schedule_render`), runs once, then the surface goes idle
//! until the next schedule. `WaitingForVblank` tracks an in-flight page flip
//! so a schedule arriving mid-flight coalesces into a single re-render on the
//! next vblank — `render_frame` is never called while a flip is in flight.
//!
//! The transitions are pure (no I/O), so they are unit-tested here; the
//! `render_surface` / `frame_finished` / `schedule_render` call sites in
//! `mod.rs` only translate the returned booleans into calloop/DRM calls.

// Removed in Task 2 once the machine is wired into the render loop.
#![allow(dead_code)]

/// The render lifecycle of one crtc surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderState {
    /// Nothing scheduled, no flip in flight. The steady idle state.
    #[default]
    Idle,
    /// A render has been requested (an immediate timer is armed) but has not
    /// run yet. Coalesces repeated `schedule_render` calls.
    Queued,
    /// A frame was queued for scan-out; a vblank is pending. `pending` records
    /// whether a `schedule_render` arrived while the flip was in flight.
    WaitingForVblank { pending: bool },
}

impl RenderState {
    /// A render was requested. Returns `true` if the caller should arm an
    /// immediate timer to run `render_surface` — only on the `Idle -> Queued`
    /// edge. Repeated requests while `Queued` / `WaitingForVblank` coalesce
    /// (no second timer; a flip-in-flight just records `pending`).
    pub fn on_schedule(&mut self) -> bool {
        match *self {
            RenderState::Idle => {
                *self = RenderState::Queued;
                true
            }
            RenderState::Queued => false,
            RenderState::WaitingForVblank { .. } => {
                *self = RenderState::WaitingForVblank { pending: true };
                false
            }
        }
    }

    /// A render just completed. `presented` = a frame was queued for scan-out
    /// (had damage AND `queue_frame` succeeded). A presented frame waits for
    /// its vblank; an empty or failed one returns to `Idle` (no poll re-arm).
    pub fn on_present(&mut self, presented: bool) {
        *self = if presented {
            RenderState::WaitingForVblank { pending: false }
        } else {
            RenderState::Idle
        };
    }

    /// A vblank arrived (the queued frame was scanned out). Returns `true` if a
    /// render was requested while waiting and should run now; the surface moves
    /// to `Queued` for that imminent render. Otherwise it goes `Idle`.
    pub fn on_vblank(&mut self) -> bool {
        match *self {
            RenderState::WaitingForVblank { pending: true } => {
                *self = RenderState::Queued;
                true
            }
            _ => {
                *self = RenderState::Idle;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RenderState;

    #[test]
    fn default_is_idle() {
        assert_eq!(RenderState::default(), RenderState::Idle);
    }

    #[test]
    fn schedule_from_idle_arms_and_queues() {
        let mut s = RenderState::Idle;
        assert!(s.on_schedule(), "idle -> should arm a timer");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn schedule_while_queued_coalesces() {
        let mut s = RenderState::Queued;
        assert!(!s.on_schedule(), "already queued -> no second timer");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn schedule_while_waiting_sets_pending() {
        let mut s = RenderState::WaitingForVblank { pending: false };
        assert!(!s.on_schedule(), "flip in flight -> no timer");
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
    }

    #[test]
    fn schedule_while_waiting_pending_stays_pending() {
        let mut s = RenderState::WaitingForVblank { pending: true };
        assert!(!s.on_schedule());
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
    }

    #[test]
    fn present_nonempty_waits_for_vblank() {
        let mut s = RenderState::Queued;
        s.on_present(true);
        assert_eq!(s, RenderState::WaitingForVblank { pending: false });
    }

    #[test]
    fn present_empty_goes_idle() {
        let mut s = RenderState::Queued;
        s.on_present(false);
        assert_eq!(s, RenderState::Idle, "no damage -> idle, no poll re-arm");
    }

    #[test]
    fn vblank_with_pending_renders_again() {
        let mut s = RenderState::WaitingForVblank { pending: true };
        assert!(s.on_vblank(), "a schedule arrived mid-flight -> render again");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn vblank_without_pending_goes_idle() {
        let mut s = RenderState::WaitingForVblank { pending: false };
        assert!(!s.on_vblank());
        assert_eq!(s, RenderState::Idle);
    }

    #[test]
    fn full_cycle_idle_to_idle() {
        // schedule -> render(non-empty) -> vblank(no new work) -> idle
        let mut s = RenderState::Idle;
        assert!(s.on_schedule()); // Idle -> Queued (arm)
        s.on_present(true); // Queued -> WaitingForVblank{false}
        assert!(!s.on_vblank()); // -> Idle, no re-render
        assert_eq!(s, RenderState::Idle);
    }

    #[test]
    fn animation_cycle_repeats_on_pending() {
        // a client committing each frame keeps re-rendering at vblank cadence
        let mut s = RenderState::Idle;
        assert!(s.on_schedule()); // arm
        s.on_present(true); // WaitingForVblank{false}
        assert!(!s.on_schedule()); // commit mid-flight -> pending
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
        assert!(s.on_vblank()); // -> render again (Queued)
        s.on_present(true); // WaitingForVblank{false}
        assert!(!s.on_vblank()); // no further work -> Idle
        assert_eq!(s, RenderState::Idle);
    }
}
