//! ext-session-lock-v1: secure screen lock (swaylock / hyprlock / gtklock).
//!
//! While `state.locked` is true the render paths draw ONLY the lock surfaces
//! (or black for an output the locker hasn't covered yet) and input is routed
//! only to them (no compositor binds) — see `winit::lock_elements`, the render
//! call sites, and the `locked` guards in `input.rs`. Unlock restores normal
//! rendering and focus. VT-switch always works as a last-resort recovery.

use smithay::delegate_session_lock;
use smithay::input::pointer::MotionEvent;
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};

use crate::AtlasState;

impl SessionLockHandler for AtlasState {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        self.locked = true;
        // While locked, touch goes only to the lock surface without the
        // normal-view TouchUp bookkeeping; drop any in-flight touch so fingers
        // held across the lock don't strand a phantom latch on unlock.
        self.reset_touch_tracking();
        // Drop keyboard focus from windows immediately; the lock surface takes
        // it when it arrives. While locked, keys are forwarded (no binds), so a
        // null focus means keystrokes go nowhere until the locker is up.
        let keyboard = self.seat.get_keyboard().unwrap();
        let serial = SERIAL_COUNTER.next_serial();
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
            pointer.motion(self, None, &MotionEvent { location, serial, time: 0 });
            pointer.frame(self);
        }
        // `locked` already blanks the very next frame, so confirming now is
        // safe; the locker then draws its UI over the blank.
        confirmation.lock();
        self.trace.log("session locked");
    }

    fn unlock(&mut self) {
        self.locked = false;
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

delegate_session_lock!(AtlasState);
