//! XWayland: embed an XWayland server so X11 apps (Discord, Steam, games,
//! Electron, legacy tools) map, tile, and take input like native windows.
//!
//! Phase 1: bring-up + basic window management. X11 windows become
//! `desktop::Window::new_x11_window(..)` and flow through the existing window
//! list / Space / render / layout — so render and `atlas-layout` need no
//! XWayland awareness (they're surface-kind-agnostic). An `X11Wm` + the
//! `XwmHandler` trait drive the X11 side; the few shell paths that assumed an
//! xdg toplevel were made surface-kind-aware (see `state::configure_window`,
//! `update_focus`, the close paths).
//!
//! ## Trait placement
//! `X11Wm::start_wm::<D>` inserts the X11 event source into a
//! `LoopHandle<'static, D>` and drives `XwmHandler`/`XWaylandShellHandler` on
//! `D` — our loop is over `AtlasState`, which impls both. The
//! xwayland-shell-v1 Wayland global is also dispatched through the `Display`
//! (`AtlasState`), and `delegate_dispatch2!`'s `Dispatch` bounds require
//! `AtlasState: XwmHandler + XWaylandShellHandler` too — the same type, so the
//! real logic lives in ONE place. `xwm_state` returns `AtlasState.xwm`.
//!
//! Phase 2 adds: fullscreen/unfullscreen requests (the shared shell
//! `set_fullscreen` path, now surface-kind-aware so the X client is told);
//! move/resize requests for FLOATING windows (pointer grabs built from the
//! current pointer, mirroring the xdg CSD path; tiled windows ignore them);
//! best-effort X-server stacking (`raise_window` on focus); and live X11
//! titles/class in `toplevel_meta` (so `query windows` reports them and rules
//! match). Maximize/minimize stay trait-default no-ops on purpose — a tiled
//! window already fills its slot, so that IS the correct "deny".
//!
//! Phase 3 wires clipboard + primary selection BOTH ways. X→Wayland: the
//! `XwmHandler` selection methods (`allow_selection_access` gated on an X
//! window holding keyboard focus, `new_selection`/`cleared_selection` mirror
//! the X selection onto the Wayland seat, `send_selection` reads the Wayland
//! selection back for an X paste). Wayland→X: `SelectionHandler` in
//! handlers/mod.rs forwards seat selection changes to `X11Wm::new_selection`
//! and pumps a Wayland-app paste of an X selection via `X11Wm::send_selection`.
//!
//! Override-redirect windows (menus/tooltips) are tracked in `x11_unmanaged`
//! and drawn + hit-tested in PLANE space by a dedicated path (issue #20), not
//! the `Space` — see `mapped_override_redirect_window`.

use std::os::unix::io::OwnedFd;

use smithay::{
    desktop::Window,
    utils::{Logical, Rectangle},
    wayland::{
        selection::{
            data_device::{
                clear_data_device_selection, current_data_device_selection_userdata,
                request_data_device_client_selection, set_data_device_selection,
            },
            primary_selection::{
                clear_primary_selection, current_primary_selection_userdata,
                request_primary_client_selection, set_primary_selection,
            },
            SelectionTarget,
        },
        xwayland_shell::{XWaylandShellHandler, XWaylandShellState},
    },
    xwayland::{
        xwm::{Reorder, ResizeEdge, XwmId},
        X11Surface, X11Wm, XWayland, XWaylandEvent,
    },
};

use atlas_layout::WindowId;

use crate::{state::InsertMode, AtlasState};

impl AtlasState {
    /// Resolve an X11 surface to its managed `WindowId` — by `wl_surface`
    /// first, then by matching the `X11Surface` itself (an unmapping window may
    /// have already dropped its wl_surface). Shared by the XWayland request
    /// handlers.
    fn x11_window_id(&self, surface: &X11Surface) -> Option<WindowId> {
        surface.wl_surface().and_then(|wl| self.id_for_surface(&wl)).or_else(|| {
            self.windows.iter().find(|(_, w)| w.x11_surface() == Some(surface)).map(|(id, _)| *id)
        })
    }
}

/// Spawn the XWayland server and insert its calloop source. On
/// `XWaylandEvent::Ready` it starts the `X11Wm` (stored on `AtlasState.xwm`)
/// and records `DISPLAY=:N` on `AtlasState.xdisplay` — so any child launched
/// later from a bind (via `input::spawn_terminal`/`spawn_command`) gets it via
/// `Command::env` and finds the X server. On `Error` it logs and leaves native
/// Wayland untouched. Backend-agnostic: works nested (winit) and in a real DRM
/// session.
///
/// Note: `spawn-at-startup` commands and the auto-terminal run before the event
/// loop, so they fire before `Ready` and never see `DISPLAY` — pre-existing
/// (the old `set_var` also hadn't run yet at that point), and fine in practice
/// since those are Wayland-native.
pub fn start_xwayland(
    loop_handle: &smithay::reexports::calloop::LoopHandle<'static, AtlasState>,
    state: &mut AtlasState,
) {
    let dh = state.display_handle.clone();
    // Pick the display ourselves: reserve its abstract socket name (SEC-15),
    // then let smithay lock the display and give XWayland only the
    // filesystem socket. A display whose name or lock is taken is skipped.
    let mut spawned = None;
    for number in 0..33 {
        let Ok(name) = reserve_abstract_x11_name(number) else { continue };
        match XWayland::spawn(
            &dh,
            Some(number),
            std::iter::empty::<(std::ffi::OsString, std::ffi::OsString)>(),
            std::iter::empty::<std::ffi::OsString>(),
            false,
            std::process::Stdio::null(),
            std::process::Stdio::null(),
            |_| {},
        ) {
            Ok(pair) => {
                state.x11_abstract_name = Some(name);
                spawned = Some(pair);
                break;
            }
            Err(e) => tracing::debug!(number, "XWayland can't use this display: {e}"),
        }
    }
    let Some((xwayland, client)) = spawned else {
        tracing::warn!("failed to spawn XWayland on any display (X11 apps disabled)");
        return;
    };
    // Stash the client now — start_wm needs it on the Ready event, which only
    // carries the socket.
    state.xwayland_client = Some(client);

    // Clone the loop handle so the Ready callback can start the X11Wm on it
    // (start_wm needs a LoopHandle<'static, AtlasState>). One clone moves into
    // the closure, one drives insert_source.
    let wm_handle = loop_handle.clone();
    let res = loop_handle.clone().insert_source(xwayland, move |event, _, data| match event {
        XWaylandEvent::Ready { x11_socket, display_number } => {
            tracing::info!("XWayland ready on :{display_number}");
            match X11Wm::start_wm(
                wm_handle.clone(),
                &data.display_handle.clone(),
                x11_socket,
                data.client_for_xwayland(),
            ) {
                Ok(wm) => {
                    data.xwm = Some(wm);
                    // Record DISPLAY so binds that spawn children reach the X
                    // server — handed over per-child via `Command::env`, NOT
                    // `std::env::set_var` (which is UB in a process with driver
                    // background threads reading the environment concurrently).
                    data.xdisplay = Some(format!(":{display_number}"));
                }
                Err(e) => tracing::warn!("failed to start the X11 WM: {e}"),
            }
        }
        XWaylandEvent::Error => {
            tracing::warn!("XWayland exited unexpectedly during startup (X11 apps disabled)");
        }
    });
    match res {
        Ok(_) => {}
        Err(e) => tracing::warn!("failed to insert the XWayland event source: {e}"),
    }
}

// ── XWaylandShellHandler ───────────────────────────────────────────────────
// The state lives on AtlasState; the global dispatches through the Display
// (AtlasState) and the X11Wm source runs over AtlasState — one impl.

impl XWaylandShellHandler for AtlasState {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell_state
    }
}

// ── XwmHandler ─────────────────────────────────────────────────────────────
// Real logic on AtlasState (so it can reuse map_window / sync_layout / the
// state helpers directly). The X11Wm event source runs over AtlasState, which
// also satisfies delegate_dispatch2!'s Dispatch bounds.

impl XwmHandlerImpl for AtlasState {
    fn xwm(&mut self) -> &mut X11Wm {
        self.xwm.as_mut().expect("xwm present once XWayland is Ready")
    }

    fn new_window(&mut self, _window: X11Surface) {
        // X11 windows are created here but not mapped yet — placement waits for
        // map_window_request (the X11 analogue of the xdg buffer commit).
    }

    fn new_override_redirect_window(&mut self, _window: X11Surface) {
        // Tracked on map (mapped_override_redirect_window); nothing to do yet.
    }

    fn map_window_request(&mut self, surface: X11Surface) {
        // Grant the map, then route through the existing managed-window path so
        // the window tiles exactly like a Wayland toplevel: WindowId minted,
        // window rules applied, pushed to `windows`, sync_layout. class/title
        // feed the rule matcher (app-id/title).
        if let Err(e) = surface.set_mapped(true) {
            tracing::warn!("X11 set_mapped(true) failed: {e}");
            return;
        }
        let class = surface.class();
        let title = surface.title();
        let window = Window::new_x11_window(surface);
        // map_window ends with sync_layout, which configures the window to its
        // slot geometry via state::configure_window (the X11 arm).
        self.map_window(window, InsertMode::Column, self.active, Some(&class), Some(&title));
    }

    fn mapped_override_redirect_window(&mut self, surface: X11Surface) {
        // Menus / tooltips / popups: never tiled, never toplevel-focusable.
        // Tracked in `x11_unmanaged` (NOT the Space) and drawn by a dedicated
        // screen-of-content render pass (`render::override_redirect_elements`,
        // prepended above normal windows below the overlay layer + cursor),
        // re-deriving the position from the X11 surface geometry each frame.
        //
        // Coordinate note: an OR window's `last_configure().loc` is in PLANE space
        // (XWayland is rootless / single flat screen, and atlaswm configures
        // managed X11 windows to plane-coordinate slots — so X positions the
        // menu relative to its parent in that same space). The OR pass applies
        // the plane pan+zoom transform, NOT a fixed screen-space one: a menu
        // tracks its parent through pan/zoom. Keeping OR windows out of the
        // `Space` (where they'd interleave with managed windows by stack order
        // and risk rendering under a later-raised window) guarantees they stay
        // above content. Issue #20.
        let window = Window::new_x11_window(surface);
        // Avoid duplicates if X re-maps the same OR window.
        if !self.x11_unmanaged.contains(&window) {
            self.x11_unmanaged.push(window);
        }
    }

    fn unmapped_window(&mut self, surface: X11Surface) {
        // An OR window (or a managed one being hidden): unmap from wherever it
        // lives. Managed windows route through the shared remove path.
        if let Some(pos) = self.x11_unmanaged.iter().position(|w| w.x11_surface() == Some(&surface))
        {
            let window = self.x11_unmanaged.remove(pos);
            self.space.unmap_elem(&window);
            return;
        }
        if let Some(wl) = surface.wl_surface() {
            if let Some(id) = self.id_for_surface(&wl) {
                self.remove_managed_window(id);
                return;
            }
        }
        // Fall back to matching by the X11Surface itself (an unmapped window
        // may have already dropped its wl_surface).
        if let Some(id) =
            self.windows.iter().find(|(_, w)| w.x11_surface() == Some(&surface)).map(|(id, _)| *id)
        {
            self.remove_managed_window(id);
        }
    }

    fn destroyed_window(&mut self, surface: X11Surface) {
        // Same teardown as unmap: drop from OR list or the managed shell.
        if let Some(pos) = self.x11_unmanaged.iter().position(|w| w.x11_surface() == Some(&surface))
        {
            let window = self.x11_unmanaged.remove(pos);
            self.space.unmap_elem(&window);
            return;
        }
        if let Some(id) =
            self.windows.iter().find(|(_, w)| w.x11_surface() == Some(&surface)).map(|(id, _)| *id)
        {
            self.remove_managed_window(id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn configure_request(
        &mut self,
        surface: X11Surface,
        _x: Option<i32>,
        _y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        _reorder: Option<Reorder>,
    ) {
        // A tiled X11 window doesn't get to size itself — reply with its slot
        // geometry (the layout's truth) so it stops asking. A float (or any
        // window not in a known slot) gets its requested size honoured.
        let id = self.x11_window_id(&surface);
        if let Some(id) = id {
            // Find the window's tiled slot. Prefer the active view (so a
            // gathered/summoned window is configured to where it's actually
            // shown), then fall back to its HOME plane's layout — otherwise a
            // tiled X11 window on a NON-active plane misses the lookup and gets
            // its client-requested geometry honoured, desyncing it from its
            // slot (worse now that non-active planes can be rendered per-output).
            // The slot as drawn (gap-inset when tiled), the same rect
            // sync_layout configures (BUG-63).
            let slot = self.drawn_slot(id);
            if let Some(rect) = slot {
                // Reply with the OUTPUT-LOCAL position (matching sync_layout) so
                // the client lands inside the X screen, not at plane coords.
                let (cx, cy) =
                    self.x11_screen_pos(id, atlas_layout::Point { x: rect.x, y: rect.y });
                let r = Rectangle::new((cx, cy).into(), (rect.w, rect.h).into());
                if let Err(e) = surface.configure(Some(r)) {
                    tracing::warn!("X11 configure (slot) failed: {e}");
                }
                return;
            }
        }
        // Not in the active layout (float / OR / unmapped): honour the request,
        // keeping the current geometry for any unspecified field.
        let mut geo = surface.last_configure();
        if let Some(w) = w {
            geo.size.w = w as i32;
        }
        if let Some(h) = h {
            geo.size.h = h as i32;
        }
        // OR windows can't be configured with an explicit rect (the X server
        // owns their geometry) — only managed windows get a configure.
        if !surface.is_override_redirect() {
            if let Err(e) = surface.configure(Some(geo)) {
                tracing::warn!("X11 configure (honour) failed: {e}");
            }
        }
    }

    fn configure_notify(
        &mut self,
        _surface: X11Surface,
        _geometry: Rectangle<i32, Logical>,
        _above: Option<u32>,
    ) {
        // An override-redirect window moved/resized itself. Nothing to do: it's
        // not in the `Space` (issue #20) — the OR render pass re-reads
        // `X11Surface::last_configure()` for the new position every frame, so the move
        // is picked up automatically. Managed windows are positioned by
        // sync_layout, not here.
    }

    fn fullscreen_request(&mut self, surface: X11Surface) {
        // Route through the shared shell fullscreen path (same as the xdg
        // request); set_fullscreen confirms the state to the X client and the
        // dedicated fullscreen render path sizes it to its output.
        if let Some(id) = self.x11_window_id(&surface) {
            self.set_fullscreen(Some(id));
        }
    }

    fn unfullscreen_request(&mut self, surface: X11Surface) {
        if self.x11_window_id(&surface).is_some_and(|id| self.fullscreen == Some(id)) {
            self.set_fullscreen(None);
        }
    }

    // maximize / minimize requests are intentionally NOT handled: in a tiling
    // model a managed window already fills its slot, so the trait-default no-op
    // (which never sets _NET_WM_STATE_MAXIMIZED/_HIDDEN) is the correct "deny".

    fn resize_request(&mut self, surface: X11Surface, button: u32, edges: ResizeEdge) {
        // Mirror the xdg CSD resize: only a FLOATING window resizes by client
        // request (tiled geometry is the layout's). No client serial here, so
        // build the grab from the current pointer (like the Mod+drag path).
        let Some(id) =
            self.x11_window_id(&surface).filter(|id| self.active_layout().is_floating(*id))
        else {
            return;
        };
        let Some(rect) = self.active_layout().float_rect(id) else {
            return;
        };
        let (edge_x, edge_y) = match edges {
            ResizeEdge::Left => (-1, 0),
            ResizeEdge::Right => (1, 0),
            ResizeEdge::Top => (0, -1),
            ResizeEdge::Bottom => (0, 1),
            ResizeEdge::TopLeft => (-1, -1),
            ResizeEdge::TopRight => (1, -1),
            ResizeEdge::BottomLeft => (-1, 1),
            ResizeEdge::BottomRight => (1, 1),
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let loc = pointer.current_location();
        if self.trace.is_enabled() {
            self.trace.log(&format!(
                "grab resize-float (x11 request) id={id:?} edges=({edge_x},{edge_y})"
            ));
        }
        let grab = crate::grabs::PlaneDragGrab {
            start_data: smithay::input::pointer::GrabStartData {
                focus: None,
                button,
                location: loc,
            },
            mode: crate::grabs::DragMode::ResizeFloat { id, initial: rect, edge_x, edge_y },
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
    }

    fn move_request(&mut self, surface: X11Surface, button: u32) {
        // Mirror the xdg CSD move: only a FLOATING window moves by client
        // request. Build the grab from the current pointer (no client serial).
        let Some(id) =
            self.x11_window_id(&surface).filter(|id| self.active_layout().is_floating(*id))
        else {
            return;
        };
        let Some(rect) = self.active_layout().float_rect(id) else {
            return;
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let loc = pointer.current_location();
        if self.trace.is_enabled() {
            self.trace.log(&format!("grab move-float (x11 request) id={id:?}"));
        }
        let grab = crate::grabs::PlaneDragGrab {
            start_data: smithay::input::pointer::GrabStartData {
                focus: None,
                button,
                location: loc,
            },
            mode: crate::grabs::DragMode::MoveFloat {
                id,
                initial: atlas_layout::Point { x: rect.x, y: rect.y },
            },
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
    }

    // ── Selection bridging (Phase 3) ──────────────────────────────────────
    // Bidirectional clipboard + primary between X11 and Wayland. The Wayland→X
    // half lives in `SelectionHandler` (handlers/mod.rs); these are the X→Wayland
    // half plus the read-back when an X client pastes a Wayland selection.

    fn allow_selection_access(&mut self, xwm: XwmId, _selection: SelectionTarget) -> bool {
        // Only an X client whose window currently holds keyboard focus may read
        // the Wayland selection (and only for this xwm) — a background X app
        // shouldn't be able to snoop the clipboard.
        use smithay::wayland::seat::WaylandFocus;
        let Some(keyboard) = self.seat.get_keyboard() else {
            return false;
        };
        let Some(surface) =
            keyboard.current_focus().and_then(|f| f.wl_surface().map(|c| c.into_owned()))
        else {
            return false;
        };
        self.id_for_surface(&surface)
            .and_then(|id| self.window_for(id))
            .and_then(|w| w.x11_surface())
            .and_then(|x| x.xwm_id())
            == Some(xwm)
    }

    fn send_selection(&mut self, selection: SelectionTarget, mime_type: String, fd: OwnedFd) {
        // An X client is pasting the WAYLAND-owned selection → write the
        // Wayland selection's bytes into the fd it provided. (The two request
        // helpers return distinct error types, so handle each arm separately.)
        match selection {
            SelectionTarget::Clipboard => {
                if let Err(err) = request_data_device_client_selection(&self.seat, mime_type, fd) {
                    tracing::warn!("failed to send the Wayland clipboard to X11: {err}");
                }
            }
            SelectionTarget::Primary => {
                if let Err(err) = request_primary_client_selection(&self.seat, mime_type, fd) {
                    tracing::warn!("failed to send the Wayland primary selection to X11: {err}");
                }
            }
        }
    }

    fn new_selection(&mut self, selection: SelectionTarget, mime_types: Vec<String>) {
        // An X client set a selection → expose it on the Wayland side (backed by
        // X). A Wayland paste comes back through `SelectionHandler::send_selection`.
        match selection {
            SelectionTarget::Clipboard => {
                set_data_device_selection(&self.display_handle, &self.seat, mime_types, ())
            }
            SelectionTarget::Primary => {
                set_primary_selection(&self.display_handle, &self.seat, mime_types, ())
            }
        }
    }

    fn cleared_selection(&mut self, selection: SelectionTarget) {
        // X dropped its selection → clear the Wayland side, but only if it still
        // holds the X-backed (compositor) selection — don't clobber a selection
        // a Wayland client has since taken.
        match selection {
            SelectionTarget::Clipboard => {
                if current_data_device_selection_userdata(&self.seat).is_some() {
                    clear_data_device_selection(&self.display_handle, &self.seat);
                }
            }
            SelectionTarget::Primary => {
                if current_primary_selection_userdata(&self.seat).is_some() {
                    clear_primary_selection(&self.display_handle, &self.seat);
                }
            }
        }
    }
}

/// A trimmed mirror of smithay's `XwmHandler` whose methods drop the `XwmId`
/// (we run a single XWayland instance) — implemented on `AtlasState` for the
/// real logic. The `XwmHandler for AtlasState` impl below (generated by
/// `impl_xwm_handler!`) forwards each `XwmId`-carrying method to it. This keeps
/// the window-management code clear of the protocol-id boilerplate.
pub trait XwmHandlerImpl {
    fn xwm(&mut self) -> &mut X11Wm;
    fn new_window(&mut self, window: X11Surface);
    fn new_override_redirect_window(&mut self, window: X11Surface);
    fn map_window_request(&mut self, window: X11Surface);
    fn mapped_override_redirect_window(&mut self, window: X11Surface);
    fn unmapped_window(&mut self, window: X11Surface);
    fn destroyed_window(&mut self, window: X11Surface);
    #[allow(clippy::too_many_arguments)]
    fn configure_request(
        &mut self,
        window: X11Surface,
        x: Option<i32>,
        y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        reorder: Option<Reorder>,
    );
    fn configure_notify(
        &mut self,
        window: X11Surface,
        geometry: Rectangle<i32, Logical>,
        above: Option<u32>,
    );
    fn fullscreen_request(&mut self, window: X11Surface);
    fn unfullscreen_request(&mut self, window: X11Surface);
    fn resize_request(&mut self, window: X11Surface, button: u32, edges: ResizeEdge);
    fn move_request(&mut self, window: X11Surface, button: u32);
    fn allow_selection_access(&mut self, xwm: XwmId, selection: SelectionTarget) -> bool;
    fn send_selection(&mut self, selection: SelectionTarget, mime_type: String, fd: OwnedFd);
    fn new_selection(&mut self, selection: SelectionTarget, mime_types: Vec<String>);
    fn cleared_selection(&mut self, selection: SelectionTarget);
}

use smithay::xwayland::XwmHandler;

/// The smithay-facing `XwmHandler` for `AtlasState`: each method drops the
/// `XwmId` (single XWayland instance) and forwards to the `XwmHandlerImpl`
/// logic. `configure_notify`'s `above: Option<X11Window>` is reduced to
/// `Option<u32>` (the protocol id) before forwarding — we don't act on
/// stacking yet (Phase 2).
macro_rules! impl_xwm_handler {
    ($ty:ty, $get:ident) => {
        impl XwmHandler for $ty {
            fn xwm_state(&mut self, _xwm: XwmId) -> &mut X11Wm {
                XwmHandlerImpl::xwm($get!(self))
            }
            fn new_window(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::new_window($get!(self), window)
            }
            fn new_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::new_override_redirect_window($get!(self), window)
            }
            fn map_window_request(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::map_window_request($get!(self), window)
            }
            fn mapped_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::mapped_override_redirect_window($get!(self), window)
            }
            fn unmapped_window(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::unmapped_window($get!(self), window)
            }
            fn destroyed_window(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::destroyed_window($get!(self), window)
            }
            #[allow(clippy::too_many_arguments)]
            fn configure_request(
                &mut self,
                _xwm: XwmId,
                window: X11Surface,
                x: Option<i32>,
                y: Option<i32>,
                w: Option<u32>,
                h: Option<u32>,
                reorder: Option<Reorder>,
            ) {
                XwmHandlerImpl::configure_request($get!(self), window, x, y, w, h, reorder)
            }
            fn configure_notify(
                &mut self,
                _xwm: XwmId,
                window: X11Surface,
                geometry: Rectangle<i32, Logical>,
                above: Option<smithay::xwayland::xwm::X11Window>,
            ) {
                XwmHandlerImpl::configure_notify($get!(self), window, geometry, above)
            }
            fn fullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::fullscreen_request($get!(self), window)
            }
            fn unfullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
                XwmHandlerImpl::unfullscreen_request($get!(self), window)
            }
            fn resize_request(
                &mut self,
                _xwm: XwmId,
                window: X11Surface,
                button: u32,
                edges: ResizeEdge,
            ) {
                XwmHandlerImpl::resize_request($get!(self), window, button, edges)
            }
            fn move_request(&mut self, _xwm: XwmId, window: X11Surface, button: u32) {
                XwmHandlerImpl::move_request($get!(self), window, button)
            }
            // Selection bridging (Phase 3): forward to the real logic on
            // AtlasState (the X→Wayland half; Wayland→X is in SelectionHandler).
            fn allow_selection_access(&mut self, xwm: XwmId, selection: SelectionTarget) -> bool {
                XwmHandlerImpl::allow_selection_access($get!(self), xwm, selection)
            }
            fn send_selection(
                &mut self,
                _xwm: XwmId,
                selection: SelectionTarget,
                mime_type: String,
                fd: OwnedFd,
            ) {
                XwmHandlerImpl::send_selection($get!(self), selection, mime_type, fd)
            }
            fn new_selection(
                &mut self,
                _xwm: XwmId,
                selection: SelectionTarget,
                mime_types: Vec<String>,
            ) {
                XwmHandlerImpl::new_selection($get!(self), selection, mime_types)
            }
            fn cleared_selection(&mut self, _xwm: XwmId, selection: SelectionTarget) {
                XwmHandlerImpl::cleared_selection($get!(self), selection)
            }
        }
    };
}

macro_rules! self_ {
    ($s:ident) => {
        $s
    };
}

impl_xwm_handler!(AtlasState, self_);

impl AtlasState {
    /// The XWayland `Client` (captured at spawn), needed by
    /// `X11Wm::start_wm` on the `Ready` event.
    fn client_for_xwayland(&self) -> smithay::reexports::wayland_server::Client {
        self.xwayland_client.clone().expect("XWayland client present once spawned")
    }
}

/// Bind the abstract socket name X clients try first for `display`
/// (`@/tmp/.X11-unix/XN`), without listening, and return the socket. Held for
/// the session (SEC-15): smithay closes its copies of XWayland's listening
/// sockets once XWayland starts, so when XWayland died the name was free, and
/// another local user could bind it and receive every X client started with
/// our `DISPLAY`. Nothing listens on the reserved name, so a connection gets
/// ECONNREFUSED and libxcb falls back to the filesystem socket, which
/// XWayland serves (and whose file, ours in the sticky `/tmp/.X11-unix`, no
/// other user can replace).
pub(crate) fn reserve_abstract_x11_name(display: u32) -> std::io::Result<std::os::fd::OwnedFd> {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    let fd = rustix::net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC,
        None,
    )?;
    let addr = SocketAddrUnix::new_abstract_name(format!("/tmp/.X11-unix/X{display}").as_bytes())?;
    rustix::net::bind(&fd, &addr)?;
    Ok(fd)
}

#[cfg(test)]
mod tests {
    use super::reserve_abstract_x11_name;
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixStream};

    // Display numbers far above any real X server's.
    #[test]
    fn a_reserved_x11_name_cannot_be_taken_and_refuses_connections() {
        let held = reserve_abstract_x11_name(907).expect("display 907 is free");
        assert!(reserve_abstract_x11_name(907).is_err(), "nobody else can bind the name");
        let addr = SocketAddr::from_abstract_name(b"/tmp/.X11-unix/X907").expect("addr");
        let err = UnixStream::connect_addr(&addr).expect_err("nothing listens on it");
        // libxcb falls back to the filesystem socket on ECONNREFUSED.
        assert_eq!(err.raw_os_error(), Some(libc::ECONNREFUSED));
        drop(held);
        assert!(reserve_abstract_x11_name(907).is_ok(), "released with the fd");
    }
}
