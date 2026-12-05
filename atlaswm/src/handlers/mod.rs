mod activation;
mod compositor;
mod dmabuf;
mod idle;
pub(crate) mod layer_shell;
pub mod pointer_constraints;
pub mod security_context;
pub mod session_lock;
mod shortcuts_inhibit;
pub(crate) mod syncobj;
mod tablet;
mod xdg_shell;
pub mod xwayland;

use crate::AtlasState;

//
// Wl Seat
//

use smithay::input::dnd::{DnDGrab, DndGrabHandler, GrabType, Source};
use smithay::input::pointer::Focus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::Serial;
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler,
};
use smithay::wayland::selection::primary_selection::{
    set_primary_focus, PrimarySelectionHandler, PrimarySelectionState,
};
use smithay::wayland::selection::wlr_data_control::{DataControlHandler, DataControlState};
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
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
        // the bytes into `fd`.
        if let Some(xwm) = self.xwm.as_mut() {
            if let Err(err) = xwm.send_selection(ty, mime_type, fd) {
                tracing::warn!("failed to send the X11 selection to a Wayland client: {err}");
            }
        }
    }
}

impl DataDeviceHandler for AtlasState {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device_state
    }
}

impl DndGrabHandler for AtlasState {}

impl WaylandDndGrabHandler for AtlasState {
    // smithay 0.7 started the DnD grab itself; on master the compositor must
    // (the trait default cancels the drag). No drag-icon rendering yet, same
    // as before — `_icon` is dropped.
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        _icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        type_: GrabType,
    ) {
        let dh = self.display_handle.clone();
        match type_ {
            GrabType::Pointer => {
                let pointer = seat.get_pointer().expect("seat has a pointer");
                let Some(start_data) = pointer.grab_start_data() else {
                    source.cancel();
                    return;
                };
                let grab = DnDGrab::new_pointer(&dh, start_data, source, seat);
                pointer.set_grab(self, grab, serial, Focus::Keep);
            }
            GrabType::Touch => {
                let Some(touch) = seat.get_touch() else {
                    source.cancel();
                    return;
                };
                let Some(start_data) = touch.grab_start_data() else {
                    source.cancel();
                    return;
                };
                let grab = DnDGrab::new_touch(&dh, start_data, source, seat);
                touch.set_grab(self, grab, serial);
            }
        }
    }
}

//
// Primary selection (middle-click paste)
//

impl PrimarySelectionHandler for AtlasState {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.primary_selection_state
    }
}

//
// wlr-data-control (clipboard managers / wl-clip-persist)
//

impl DataControlHandler for AtlasState {
    fn data_control_state(&mut self) -> &mut DataControlState {
        &mut self.data_control_state
    }
}

//
// Wl Output & Xdg Output
//

impl OutputHandler for AtlasState {}

// One blanket `Dispatch`/`GlobalDispatch` impl covering every smithay protocol
// (replaces the per-protocol `delegate_*!` macros, incl. the handler-free
// wp_viewporter + zwp_relative_pointer). Our hand-written protocols
// (screencopy, system bell) keep their own concrete `Dispatch` impls.
smithay::delegate_dispatch2!(AtlasState);
