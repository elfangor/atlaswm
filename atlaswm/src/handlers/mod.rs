mod activation;
mod compositor;
mod dmabuf;
mod layer_shell;
mod session_lock;
mod xdg_shell;
pub mod xwayland;

use crate::AtlasState;

//
// Wl Seat
//

use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Resource;
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
    ServerDndGrabHandler,
};
use smithay::wayland::selection::primary_selection::{
    set_primary_focus, PrimarySelectionHandler, PrimarySelectionState,
};
use smithay::wayland::selection::wlr_data_control::{DataControlHandler, DataControlState};
use smithay::wayland::selection::SelectionHandler;
use smithay::{
    delegate_data_control, delegate_data_device, delegate_output, delegate_primary_selection,
    delegate_relative_pointer, delegate_seat, delegate_viewporter,
};

impl SeatHandler for AtlasState {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<AtlasState> {
        &mut self.seat_state
    }

    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        image: smithay::input::pointer::CursorImageStatus,
    ) {
        self.cursor_status = image;
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|s| dh.get_client(s.id()).ok());
        set_data_device_focus(dh, seat, client.clone());
        // The primary selection (middle-click paste) follows keyboard focus
        // the same way the clipboard does.
        set_primary_focus(dh, seat, client);
    }
}

delegate_seat!(AtlasState);

//
// Wl Data Device
//

impl SelectionHandler for AtlasState {
    type SelectionUserData = ();
}

impl DataDeviceHandler for AtlasState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for AtlasState {}
impl ServerDndGrabHandler for AtlasState {}

delegate_data_device!(AtlasState);

//
// Primary selection (middle-click paste)
//

impl PrimarySelectionHandler for AtlasState {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_selection_state
    }
}

delegate_primary_selection!(AtlasState);

//
// wlr-data-control (clipboard managers / wl-clip-persist)
//

impl DataControlHandler for AtlasState {
    fn data_control_state(&self) -> &DataControlState {
        &self.data_control_state
    }
}

delegate_data_control!(AtlasState);

//
// wp_viewporter (client surface crop/scale; handler-free)
//

delegate_viewporter!(AtlasState);

//
// zwp_relative_pointer (raw mouse deltas; handler-free)
//

delegate_relative_pointer!(AtlasState);

//
// Wl Output & Xdg Output
//

impl OutputHandler for AtlasState {}
delegate_output!(AtlasState);
