mod activation;
mod compositor;
mod dmabuf;
mod idle;
mod layer_shell;
pub mod pointer_constraints;
pub mod session_lock;
pub(crate) mod syncobj;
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
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
use smithay::{
    delegate_data_control, delegate_data_device, delegate_output, delegate_primary_selection,
    delegate_relative_pointer, delegate_seat, delegate_viewporter,
};
use std::os::unix::io::OwnedFd;

impl SeatHandler for AtlasState {
    type KeyboardFocus = crate::focus::KeyboardFocusTarget;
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
        // A client set a new cursor image — redraw the sprite (DRM draws it).
        self.schedule_render();
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&Self::KeyboardFocus>) {
        use smithay::wayland::seat::WaylandFocus;
        let dh = &self.display_handle;
        // The selection follows the focused surface's client; an X11 focus
        // target resolves to its backing wl_surface (None until XWayland binds
        // one, which is fine — no client, no selection focus).
        let client = focused.and_then(|f| f.wl_surface()).and_then(|s| dh.get_client(s.id()).ok());
        set_data_device_focus(dh, seat, client.clone());
        // The primary selection (middle-click paste) follows keyboard focus
        // the same way the clipboard does.
        set_primary_focus(dh, seat, client);
    }

    fn led_state_changed(
        &mut self,
        _seat: &Seat<Self>,
        led_state: smithay::input::keyboard::LedState,
    ) {
        // A real (DRM) session owns the physical keyboard, so push the LED state
        // (Num/Caps/Scroll Lock) to every tracked keyboard device. winit no-ops
        // — the host compositor owns the LEDs when nested.
        if let Some(crate::backend::Backend::Drm(drm)) = self.backend.as_mut() {
            let leds = crate::backend::drm::led_flags(led_state);
            for kbd in &mut drm.keyboards {
                kbd.led_update(leds);
            }
        }
    }
}

delegate_seat!(AtlasState);

//
// Wl Data Device
//

impl SelectionHandler for AtlasState {
    type SelectionUserData = ();

    fn new_selection(
        &mut self,
        ty: SelectionTarget,
        source: Option<SelectionSource>,
        _seat: Seat<Self>,
    ) {
        // A Wayland (or data-control) client took the selection → tell Xwayland
        // so X clients can paste it. An X paste then routes back through
        // `XwmHandler::send_selection`. `None` mime types clears the X side.
        if let Some(xwm) = self.xwm.as_mut() {
            if let Err(err) = xwm.new_selection(ty, source.map(|s| s.mime_types())) {
                tracing::warn!("failed to set the Xwayland selection: {err}");
            }
        }
    }

    fn send_selection(
        &mut self,
        ty: SelectionTarget,
        mime_type: String,
        fd: OwnedFd,
        _seat: Seat<Self>,
        _user_data: &(),
    ) {
        // A Wayland client is pasting an X-owned selection → have Xwayland pump
        // the bytes into `fd`. Needs the loop handle for the async transfer.
        let handle = self.loop_handle.clone();
        if let Some(xwm) = self.xwm.as_mut() {
            if let Err(err) = xwm.send_selection(ty, mime_type, fd, handle) {
                tracing::warn!("failed to send the X11 selection to a Wayland client: {err}");
            }
        }
    }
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
