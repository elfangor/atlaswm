//! `xdg-system-bell-v1`: advertise the global so clients (e.g. kitty) ring
//! the *compositor's* bell instead of playing their own. Smithay 0.7 has no
//! helper for this staging protocol, so the global + dispatch are wired by
//! hand here.
//!
//! Policy: no sound. Simply advertising the global is what makes clients defer
//! their bell to us, which stops kitty's audible double-bell under atlaswm.
//! The ringing window (when known and not focused) is marked urgent (FUNC-04:
//! `border-urgent`, IPC `urgent-on`, `focus-urgent`). The one decision point
//! is `request()` below.

use smithay::reexports::wayland_server::{
    protocol::wl_surface::WlSurface, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New,
};

use smithay::reexports::wayland_protocols::xdg::system_bell::v1::server::xdg_system_bell_v1::{
    self, XdgSystemBellV1,
};

use crate::AtlasState;

/// Create and advertise the `xdg_system_bell_v1` global. The returned global
/// lives in the display for the session; no per-session state is needed (the
/// protocol carries none), so there is nothing to store.
pub fn init(dh: &DisplayHandle) {
    dh.create_global::<AtlasState, XdgSystemBellV1, ()>(1, ());
}

impl GlobalDispatch<XdgSystemBellV1, ()> for AtlasState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<XdgSystemBellV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<XdgSystemBellV1, ()> for AtlasState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &XdgSystemBellV1,
        request: xdg_system_bell_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_system_bell_v1::Request::Ring { surface } => {
                // Swallowed (the win is that the client didn't play its own),
                // and the ringing window is marked urgent unless focused
                // (FUNC-04).
                state.trace.log("system-bell ring");
                let id = surface.as_ref().and_then(|s: &WlSurface| state.id_for_surface(s));
                if let Some(id) = id {
                    state.mark_urgent(id);
                }
            }
            // `destroy` is a destructor; the object is cleaned up by the
            // protocol layer, nothing for us to do.
            xdg_system_bell_v1::Request::Destroy => {}
            _ => {}
        }
    }
}
