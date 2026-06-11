use smithay::{
    delegate_xdg_activation,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::xdg_activation::{
        XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
    },
};

use crate::AtlasState;

/// Per the design spec, apps never steal focus. We advertise xdg-activation
/// so clients (kitty rings its bell through it) stop erroring, but requests
/// are treated as an attention hint only — the urgent mark gets visuals
/// with the appearance milestone.
impl XdgActivationHandler for AtlasState {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.xdg_activation_state
    }

    fn request_activation(
        &mut self,
        _token: XdgActivationToken,
        _token_data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        tracing::debug!(?surface, "activation requested; focus stealing is disabled");
    }
}

delegate_xdg_activation!(AtlasState);
