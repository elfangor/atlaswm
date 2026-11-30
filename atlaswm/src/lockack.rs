//! ext-session-lock ack gating: the pure "which outputs still owe a locked
//! frame" set. The protocol requires the `locked` event to be sent only once
//! a locked frame (blank or lock surface) has been PRESENTED on every output —
//! not merely once the compositor decided to lock. The surrounding machinery
//! (holding the `SessionLocker`, marking frames at queue/vblank time, output
//! teardown) lives in `handlers/session_lock.rs` and the backends; this is the
//! testable gate.

/// The set of output (connector) names that still need to present a frame
/// rendered while locked. Created at `lock()` time from the live outputs;
/// drained by presentation confirmations and output removals. Empty = safe
/// to acknowledge the lock.
#[derive(Debug)]
pub struct LockAck {
    pending: Vec<String>,
}

impl LockAck {
    /// Start tracking the given outputs. An empty session (headless — every
    /// monitor unplugged) is complete immediately: nothing can be visible.
    pub fn new(outputs: impl IntoIterator<Item = String>) -> Self {
        Self { pending: outputs.into_iter().collect() }
    }

    /// No output still owes a locked frame — the `locked` event may be sent.
    pub fn is_complete(&self) -> bool {
        self.pending.is_empty()
    }

    /// A frame rendered while locked reached the glass on `name` (vblank after
    /// a locked queue, or an empty locked render — content already on glass).
    /// Returns `is_complete` after the removal. Unknown / already-confirmed
    /// names are a no-op (a second vblank for the same output, or an output
    /// that appeared after lock and so was never owed).
    pub fn presented(&mut self, name: &str) -> bool {
        self.pending.retain(|n| n != name);
        self.is_complete()
    }

    /// `name` was unplugged while the ack was pending: it no longer exists,
    /// so it cannot owe a frame. Returns `is_complete` after the removal.
    pub fn output_removed(&mut self, name: &str) -> bool {
        self.presented(name)
    }

    /// An output appeared while the ack was pending (monitor hotplug): it now
    /// owes a locked frame too, so the ack must wait for it. Registered
    /// BEFORE any same-transaction removal, so a swap can't complete the ack
    /// in the gap between the old output's teardown and the new one's
    /// bring-up. Idempotent.
    pub fn output_added(&mut self, name: &str) {
        if !self.pending.iter().any(|n| n == name) {
            self.pending.push(name.to_string());
        }
    }
}

/// What to do with an incoming `ext_session_lock_manager_v1.lock` request
/// (SEC-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockDecision {
    /// The session is unlocked: start a fresh lock.
    Fresh,
    /// The session is locked but its locker died (e.g. swaylock crashed): let
    /// this client take over drawing the lock screen.
    Replace,
    /// A live locker already holds (or is acquiring) the lock: refuse.
    Reject,
}

/// Decide an incoming lock request from whether the session is `locked`,
/// whether the current lock instance is still alive, and whether the lock was
/// ever `confirmed` (the `locked` event sent). Same policy as sway/niri: one
/// locker at a time; a replacement only once the current one is gone.
pub fn decide_lock(locked: bool, current_locker_alive: bool, confirmed: bool) -> LockDecision {
    match (locked, current_locker_alive, confirmed) {
        (false, _, _) => LockDecision::Fresh,
        (true, true, _) => LockDecision::Reject,
        (true, false, true) => LockDecision::Replace,
        (true, false, false) => LockDecision::Fresh,
    }
}

impl LockDecision {
    /// The accepted locker died before `locked` was sent: should the lock be
    /// cancelled (session restored)? Only for a `Fresh` lock — nothing was
    /// locked yet. A `Replace` keeps the already-locked session locked (else a
    /// client could `lock` + exit to unlock it); `Reject` never gets that far.
    pub fn cancel_if_locker_dies_before_ack(self) -> bool {
        self == LockDecision::Fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocked_session_takes_a_fresh_lock() {
        assert_eq!(decide_lock(false, false, false), LockDecision::Fresh);
    }

    #[test]
    fn second_lock_is_rejected_while_the_locker_is_alive() {
        // SEC-07 path B: a second client's `lock` must not be accepted (and
        // later acked) while the real locker is up, or that client can unlock.
        assert_eq!(decide_lock(true, true, true), LockDecision::Reject);
        // Also while the first lock is still being acquired (not yet acked).
        assert_eq!(decide_lock(true, true, false), LockDecision::Reject);
    }

    #[test]
    fn dead_locker_can_be_replaced() {
        assert_eq!(decide_lock(true, false, true), LockDecision::Replace);
    }

    #[test]
    fn newcomer_after_an_unconfirmed_lock_died_stays_cancellable() {
        // The first locker died BEFORE `locked` was sent: nothing is locked from
        // the protocol's view, so a newcomer is a fresh lock — if it dies too,
        // the session must be restored, not left black with no way to unlock.
        assert_eq!(decide_lock(true, false, false), LockDecision::Fresh);
    }

    #[test]
    fn fresh_lock_whose_locker_dies_before_ack_is_cancelled() {
        // Nothing was ever locked from the protocol's view: restore the session
        // rather than leave a black screen nobody can unlock.
        assert!(LockDecision::Fresh.cancel_if_locker_dies_before_ack());
    }

    #[test]
    fn replacement_dying_before_ack_keeps_the_session_locked() {
        // The session was ALREADY locked by an authenticated-unlock locker: a
        // newcomer that sends `lock` and exits must not unlock it.
        assert!(!LockDecision::Replace.cancel_if_locker_dies_before_ack());
    }

    #[test]
    fn no_outputs_is_complete_immediately() {
        let ack = LockAck::new(Vec::<String>::new());
        assert!(ack.is_complete());
    }

    #[test]
    fn single_output_completes_on_present() {
        let mut ack = LockAck::new(["DP-1".to_string()]);
        assert!(!ack.is_complete());
        assert!(ack.presented("DP-1"));
        assert!(ack.is_complete());
    }

    #[test]
    fn waits_for_every_output() {
        let mut ack = LockAck::new(["DP-1".to_string(), "DP-3".to_string()]);
        assert!(!ack.presented("DP-1"));
        assert!(!ack.is_complete());
        assert!(ack.presented("DP-3"));
    }

    #[test]
    fn unknown_output_is_a_noop() {
        let mut ack = LockAck::new(["DP-1".to_string()]);
        assert!(!ack.presented("HDMI-A-1"));
        assert!(!ack.is_complete());
    }

    #[test]
    fn repeated_present_is_idempotent() {
        let mut ack = LockAck::new(["DP-1".to_string(), "DP-3".to_string()]);
        assert!(!ack.presented("DP-1"));
        assert!(!ack.presented("DP-1"));
        assert!(!ack.is_complete());
        assert!(ack.presented("DP-3"));
    }

    #[test]
    fn removal_of_last_pending_output_completes() {
        let mut ack = LockAck::new(["DP-1".to_string(), "DP-3".to_string()]);
        assert!(!ack.presented("DP-1"));
        assert!(ack.output_removed("DP-3"));
        assert!(ack.is_complete());
    }

    #[test]
    fn removal_with_others_pending_does_not_complete() {
        let mut ack = LockAck::new(["DP-1".to_string(), "DP-3".to_string()]);
        assert!(!ack.output_removed("DP-1"));
        assert!(ack.presented("DP-3"));
    }

    #[test]
    fn added_output_owes_a_frame() {
        // Monitor swap while pending: the incoming output is registered
        // before the outgoing one's removal, so the removal must NOT
        // complete the ack — the newcomer still owes its locked frame.
        let mut ack = LockAck::new(["DP-1".to_string()]);
        ack.output_added("HDMI-A-1");
        assert!(!ack.output_removed("DP-1"));
        assert!(ack.presented("HDMI-A-1"));
    }

    #[test]
    fn output_added_is_idempotent() {
        let mut ack = LockAck::new(["DP-1".to_string()]);
        ack.output_added("HDMI-A-1");
        ack.output_added("HDMI-A-1");
        assert!(!ack.presented("DP-1"));
        assert!(ack.presented("HDMI-A-1"));
    }

    #[test]
    fn re_adding_a_pending_output_does_not_duplicate() {
        let mut ack = LockAck::new(["DP-1".to_string()]);
        ack.output_added("DP-1");
        assert!(ack.presented("DP-1"));
    }
}
