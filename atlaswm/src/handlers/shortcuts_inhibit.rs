//! zwp_keyboard_shortcuts_inhibit_manager_v1 (FUNC-33): a VM viewer or a
//! remote-desktop client can ask for every key, Mod+… included, while it has
//! keyboard focus.
//!
//! Policy: every request is granted. Escape hatches while an inhibitor is
//! active: the binds allowed on the lock screen (VT switch) still fire, and a
//! mouse click on another window moves keyboard focus away. The bypass itself
//! is in `input.rs` (`shortcuts_inhibited`).

use smithay::wayland::keyboard_shortcuts_inhibit::{
    KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor,
};

use smithay::reexports::wayland_server::Resource;

use crate::state::AtlasState;

impl KeyboardShortcutsInhibitHandler for AtlasState {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.keyboard_shortcuts_inhibit_state
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        // A sandboxed app never gets every key (SEC-11): smithay's global
        // takes no client filter, so refuse here; the inhibitor stays inactive.
        let sandboxed = inhibitor
            .wl_surface()
            .client()
            .is_some_and(|c| super::security_context::is_sandboxed(&c));
        if sandboxed {
            tracing::info!("keyboard shortcuts inhibit refused: sandboxed client");
            return;
        }
        tracing::info!("keyboard shortcuts inhibited by a client (granted)");
        inhibitor.activate();
    }
}
