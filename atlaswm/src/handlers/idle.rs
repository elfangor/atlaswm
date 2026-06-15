//! ext-idle-notify-v1 + zwp_idle_inhibit: idle detection (for swayidle/hypridle)
//! and inhibition (a video/game suppresses the idle countdown).

use smithay::{
    delegate_idle_notify,
    wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState},
};

use crate::state::AtlasState;

impl IdleNotifierHandler for AtlasState {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle_notifier
    }
}

delegate_idle_notify!(AtlasState);
