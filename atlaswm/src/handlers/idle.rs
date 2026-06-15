//! ext-idle-notify-v1 + zwp_idle_inhibit: idle detection (for swayidle/hypridle)
//! and inhibition (a video/game suppresses the idle countdown).

use smithay::{
    delegate_idle_inhibit, delegate_idle_notify,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::idle_inhibit::IdleInhibitHandler,
    wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState},
};

use crate::state::AtlasState;

impl IdleNotifierHandler for AtlasState {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle_notifier
    }
}

delegate_idle_notify!(AtlasState);

impl IdleInhibitHandler for AtlasState {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors.insert(surface);
        self.idle_notifier
            .set_is_inhibited(!self.idle_inhibitors.is_empty());
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors.remove(&surface);
        self.idle_notifier
            .set_is_inhibited(!self.idle_inhibitors.is_empty());
    }
}

delegate_idle_inhibit!(AtlasState);
