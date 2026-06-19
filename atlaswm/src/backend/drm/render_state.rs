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


/// What `render_surface` must do after a completed render (the caller turns
/// this into calloop/DRM calls; the state mutation already happened).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostPresent {
    /// A damaged frame was queued for scan-out — await its vblank (unchanged
    /// behaviour).
    AwaitVblank,
    /// An empty (no-damage) frame, but a client committed since the last render
    /// — it is driving its render loop off `wl_surface.frame` callbacks (which
    /// we now send on every successful composite). Arm a **refresh-interval**
    /// timer to repaint so the client keeps getting callbacks at ≤ vblank rate
    /// (never `Timer::immediate` — that is the busy loop that sank 6d9520c).
    PaceRepaint,
    /// An empty frame and no client committed since the last render — nothing is
    /// driving frames, go fully idle (preserves the #22 zero-idle-wakeup win).
    Idle,
}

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
    /// (had damage AND `queue_frame` succeeded). `frames_driven` = something is
    /// actively driving frames this cycle — a client committed (owed a paced
    /// `wl_surface.frame`) OR an animation is running (its tail may emit empty
    /// frames). A presented frame waits for its vblank; an empty frame either
    /// paces a refresh-interval repaint (something is driving) or goes fully
    /// `Idle` (nothing is). Returns the action the caller must take.
    pub fn on_present(&mut self, presented: bool, frames_driven: bool) -> PostPresent {
        if presented {
            *self = RenderState::WaitingForVblank { pending: false };
            PostPresent::AwaitVblank
        } else if frames_driven {
            // A paced timer will run `render_surface` again; treat as `Queued`
            // so an interim `schedule_render` coalesces into it (no double-arm).
            *self = RenderState::Queued;
            PostPresent::PaceRepaint
        } else {
            *self = RenderState::Idle;
            PostPresent::Idle
        }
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
    use super::{PostPresent, RenderState};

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
        // `client_committed` is irrelevant for a presented (damaged) frame.
        assert_eq!(s.on_present(true, false), PostPresent::AwaitVblank);
        assert_eq!(s, RenderState::WaitingForVblank { pending: false });
        let mut s = RenderState::Queued;
        assert_eq!(s.on_present(true, true), PostPresent::AwaitVblank);
        assert_eq!(s, RenderState::WaitingForVblank { pending: false });
    }

    #[test]
    fn present_empty_no_client_goes_idle() {
        let mut s = RenderState::Queued;
        assert_eq!(
            s.on_present(false, false),
            PostPresent::Idle,
            "no damage, nothing driving -> idle, no re-arm (preserves #22)"
        );
        assert_eq!(s, RenderState::Idle);
    }

    #[test]
    fn present_empty_with_client_paces_repaint() {
        let mut s = RenderState::Queued;
        assert_eq!(
            s.on_present(false, true),
            PostPresent::PaceRepaint,
            "no damage but a client committed -> pace a refresh-interval repaint"
        );
        // Treated as Queued so an interim schedule_render coalesces (no double-arm).
        assert_eq!(s, RenderState::Queued);
        assert!(!s.on_schedule(), "paced repaint pending -> no second timer");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn paced_repaint_loop_stops_when_client_idles() {
        // Firefox/swaylock pacing: empty+committed repeats; when the client stops
        // committing, the next empty render idles (no busy loop, no stuck poll).
        let mut s = RenderState::Queued;
        assert_eq!(s.on_present(false, true), PostPresent::PaceRepaint); // tick
        assert_eq!(s.on_present(false, true), PostPresent::PaceRepaint); // tick
        assert_eq!(s.on_present(false, false), PostPresent::Idle); // client idled
        assert_eq!(s, RenderState::Idle);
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
        s.on_present(true, false); // Queued -> WaitingForVblank{false}
        assert!(!s.on_vblank()); // -> Idle, no re-render
        assert_eq!(s, RenderState::Idle);
    }

    #[test]
    fn animation_cycle_repeats_on_pending() {
        // a client committing each frame keeps re-rendering at vblank cadence
        let mut s = RenderState::Idle;
        assert!(s.on_schedule()); // arm
        s.on_present(true, false); // WaitingForVblank{false}
        assert!(!s.on_schedule()); // commit mid-flight -> pending
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
        assert!(s.on_vblank()); // -> render again (Queued)
        s.on_present(true, false); // WaitingForVblank{false}
        assert!(!s.on_vblank()); // no further work -> Idle
        assert_eq!(s, RenderState::Idle);
    }
}
