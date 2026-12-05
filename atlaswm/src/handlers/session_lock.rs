//! ext-session-lock-v1: secure screen lock (swaylock / hyprlock / gtklock).
//!
//! While `state.locked` is true the render paths draw ONLY the lock surfaces
//! (or black for an output the locker hasn't covered yet) and input is routed
//! only to them (no compositor binds except VT-switch) — see
//! `winit::lock_elements`, the render call sites, and the `locked` guards in
//! `input.rs` (`KeyAction::allowed_while_locked`). Unlock restores normal
//! rendering and focus. VT-switch always works as a last-resort recovery.

use smithay::backend::input::InputTime;
use smithay::input::pointer::MotionEvent;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::Resource as _;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};

use crate::lockack::LockDecision;
use crate::AtlasState;

/// A deferred lock acknowledgment: the `SessionLocker` confirmation held until
/// every output in `ack` has presented a frame rendered while locked. Dropping
/// it without acking sends `finished` (locking failed) — smithay's
/// `SessionLocker::drop`.
pub struct PendingLockAck {
    pub locker: SessionLocker,
    pub ack: crate::lockack::LockAck,
    /// How this lock was accepted: a `Fresh` lock whose client dies before the
    /// ack is cancelled; a `Replace` (session already confirmed locked) is not.
    pub decision: LockDecision,
}

/// A locked frame reached the glass on output `name`: drain it from the
/// pending ack and send `locked` once no output still owes one. Returns true
/// when the ack was sent this call (callers trace-log). Free function over the
/// FIELD (not `&mut AtlasState`) so the backend render paths can call it under
/// disjoint field borrows.
pub fn note_locked_frame(pending: &mut Option<PendingLockAck>, name: &str) -> bool {
    if locker_is_dead(pending) {
        return false;
    }
    if pending.as_mut().is_some_and(|p| p.ack.presented(name)) {
        if let Some(p) = pending.take() {
            p.locker.lock();
        }
        return true;
    }
    false
}

/// Output `name` was unplugged while a lock ack was pending: it can't owe a
/// frame any more. Same drain + ack-on-complete as [`note_locked_frame`].
pub fn note_lock_output_removed(pending: &mut Option<PendingLockAck>, name: &str) -> bool {
    if locker_is_dead(pending) {
        return false;
    }
    if pending.as_mut().is_some_and(|p| p.ack.output_removed(name)) {
        if let Some(p) = pending.take() {
            p.locker.lock();
        }
        return true;
    }
    false
}

/// The pending locker's `ext_session_lock_v1` resource is gone (the client
/// crashed or destroyed it before `locked` was sent — smithay calls no handler
/// for either). Never ack a dead resource; crucially, LEAVE the pending entry
/// in place so `AtlasState::maybe_cancel_dead_lock` (1 Hz tick) can cancel the
/// lock and restore the session — if the ack paths consumed it, `locked` would
/// stay true forever with no client able to send unlock_and_destroy.
pub fn locker_is_dead(pending: &Option<PendingLockAck>) -> bool {
    pending.as_ref().is_some_and(|p| !p.locker.ext_session_lock().is_alive())
}

impl SessionLockHandler for AtlasState {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // SEC-07: one locker at a time. A second `lock` while the current locker
        // is alive is refused (dropping `confirmation` sends `finished`) — else
        // it would be acked and its `unlock_and_destroy` would be legal, or it
        // could `lock` + exit to trip the dead-locker cancel. A crashed locker
        // may be replaced. "Confirmed" = `locked` was sent: locked with no ack
        // pending, or the pending one is itself a replacement.
        let alive = self.current_lock.as_ref().is_some_and(|l| l.is_alive());
        let confirmed = self.locked
            && self.pending_lock_ack.as_ref().is_none_or(|p| p.decision == LockDecision::Replace);
        let decision = crate::lockack::decide_lock(self.locked, alive, confirmed);
        match decision {
            LockDecision::Reject => {
                tracing::warn!("refusing a session lock: the current locker is still alive");
                self.trace.log("session lock refused (a live locker holds it)");
                return;
            }
            LockDecision::Replace => {
                tracing::warn!("session locker died; a new locker takes over (still locked)");
                self.trace.log("session locker replaced");
            }
            LockDecision::Fresh => {}
        }
        self.current_lock = Some(confirmation.ext_session_lock().clone());
        // Any surfaces left are a dead previous locker's (empty on a fresh lock).
        self.lock_surfaces.clear();
        self.locked = true;
        // The keyboard goes back to the focused window on unlock, not to a
        // bar clicked before the lock.
        self.layer_focus = None;
        let serial = SERIAL_COUNTER.next_serial();
        // FIRST: forcibly end every client grab, BEFORE any focus change.
        // smithay's PopupKeyboardGrab silently IGNORES set_focus while its
        // grab is active — so with a context menu open at lock time, the
        // focus clearing below (and the later focus to the lock surface)
        // would be swallowed and keys typed at the "lock screen" would keep
        // flowing to the pre-lock popup client. Dismiss the popup chain
        // server-side (popup_done, same path as click-outside), then unset
        // the seat-level keyboard/pointer/touch grabs explicitly — nothing
        // else flushes an ended grab until the next input event, which must
        // not be the user's password. Also cancels a mid-drag move/resize.
        //
        // Live regression test (not unit-testable — needs a real seat):
        // open a GTK/Firefox context menu, trigger the lock with it open,
        // confirm the menu is dismissed and typing reaches only the locker.
        if let Some(mut grab) = self.active_popup_grab.take() {
            grab.ungrab(smithay::desktop::PopupUngrabStrategy::All);
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.is_grabbed() {
            keyboard.unset_grab(self);
        }
        if let Some(pointer) = self.seat.get_pointer() {
            if pointer.is_grabbed() {
                pointer.unset_grab(self, serial, InputTime::from_millis(0));
            }
        }
        if let Some(touch) = self.seat.get_touch() {
            if touch.is_grabbed() {
                touch.unset_grab(self);
            }
        }
        // While locked, touch goes only to the lock surface without the
        // normal-view TouchUp bookkeeping; drop any in-flight touch so fingers
        // held across the lock don't strand a phantom latch on unlock.
        self.reset_touch_tracking();
        // Drop keyboard focus from windows immediately; the lock surface takes
        // it when it arrives. While locked, keys are forwarded (no binds), so a
        // null focus means keystrokes go nowhere until the locker is up.
        keyboard.set_focus(self, None, serial);
        // Drop POINTER focus too — keyboard alone isn't enough. ext-session-lock
        // requires input to reach only lock surfaces; the locked button path
        // forwards to whatever surface holds pointer focus, and that's still the
        // previously-focused window until the pointer next moves. A click made
        // before any motion would leak there. Clearing focus (a leave with no
        // new target) sends a pre-motion click nowhere; the next motion
        // retargets to the lock surface.
        if let Some(pointer) = self.seat.get_pointer() {
            let location = pointer.current_location();
            pointer.motion(
                self,
                None,
                &MotionEvent { location, serial, time: InputTime::from_millis(0) },
            );
            pointer.frame(self);
        }
        // Drop any CLIENT-provided cursor surface — the DRM path composites
        // `cursor_status` topmost without consulting `locked`, so a stale
        // (arbitrarily large) client cursor would draw over the lock screen
        // and be acknowledged as part of the "locked" frame. Reset to the
        // trusted named cursor; only the locker can set a new one afterwards
        // (set_cursor needs pointer focus, which only lock surfaces get).
        self.cursor_status = smithay::input::pointer::CursorImageStatus::default_named();
        // Protocol barrier: the `locked` event may only be sent once a locked
        // frame (blank or lock surface) has been PRESENTED on every output —
        // `locked = true` alone only affects the NEXT render, and rendering is
        // on-demand, so on an idle desktop the old content would stay on glass
        // while the session claimed to be locked. Hold the confirmation, kick
        // renders everywhere, and ack from the presentation paths (DRM vblank /
        // winit submit / output teardown). Headless (every monitor unplugged):
        // nothing can be visible, ack immediately.
        let ack = crate::lockack::LockAck::new(self.outputs.iter().map(|o| o.output.name()));
        if ack.is_complete() {
            confirmation.lock();
            self.trace.log("session locked (no outputs)");
        } else {
            self.pending_lock_ack = Some(PendingLockAck { locker: confirmation, ack, decision });
            self.schedule_render();
            self.trace.log("session locking (awaiting locked frames on every output)");
        }
    }

    fn unlock(&mut self) {
        self.locked = false;
        // smithay only calls this for the instance it confirmed locked; the other
        // caller is `maybe_cancel_dead_lock` (a fresh lock whose client died
        // before the ack) — dropping that pending entry sends `finished`.
        self.current_lock = None;
        self.pending_lock_ack = None;
        self.lock_surfaces.clear();
        // Restart the auto-lock idle clock so the countdown begins fresh after
        // an unlock, rather than a stale elapsed() re-firing immediately.
        self.last_activity = std::time::Instant::now();
        self.autolock_fired = false;
        self.trace.log("session unlocked");
        // Restore window focus + normal rendering.
        self.sync_layout();
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        // SEC-07: only the current lock instance may draw the lock screen and
        // take the keyboard. smithay lets every in-flight `ext_session_lock_v1`
        // create lock surfaces (`duplicate_output` is per instance), so a refused
        // or stale locker's surface must be ignored — never swapped in over the
        // real locker's, where it would receive the typed password.
        if self.current_lock.as_ref() != Some(surface.ext_session_lock()) {
            tracing::warn!("ignoring a lock surface from a non-current session lock");
            return;
        }
        // Size the lock surface to the output's LOGICAL size (scale- and
        // transform-aware), then configure it. The raw physical mode would be
        // `scale`× too large on a HiDPI output and mis-oriented on a 90/270
        // panel; `output_size` applies the transform and divides by the scale
        // exactly as the rest of the layout does. (BUG-08.)
        let resolved = Output::from_resource(&output);
        let name = resolved.as_ref().map(|o| o.name());
        let logical = name
            .as_ref()
            .and_then(|n| self.outputs.iter().position(|os| os.output.name() == *n))
            .map(|idx| self.output_size(idx));
        if let Some(size) = logical {
            surface.with_pending_state(|s| {
                s.size = Some((size.w as u32, size.h as u32).into());
            });
            surface.send_configure();
        }
        // Give it keyboard focus so the user can type their password.
        let keyboard = self.seat.get_keyboard().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
        keyboard.set_focus(self, Some(surface.wl_surface().clone().into()), serial);
        if let Some(name) = name {
            // Replace any prior surface for this output (re-lock / re-create).
            self.lock_surfaces.retain(|(n, _)| n != &name);
            self.lock_surfaces.push((name, surface));
        }
    }
}
