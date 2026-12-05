use smithay::{
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output, PopupKind, Window,
    },
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::protocol::{wl_seat, wl_surface::WlSurface},
    },
    utils::Serial,
    wayland::{
        compositor::with_states,
        seat::WaylandFocus,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

use crate::AtlasState;

impl XdgShellHandler for AtlasState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        // Placement is deferred: park the window until its first
        // post-configure commit, where app-id/title exist and window rules
        // can run (see handle_commit below). Snapshot the spawn insert mode
        // NOW so a per-spawn chord stays bound to THIS window even if
        // another spawn races in before it maps.
        let mode = std::mem::take(&mut self.next_insert);
        // Capture the plane active NOW so the window lands where it was
        // spawned even if the user switches planes before it maps (#1).
        self.unmapped.push((window, mode, self.active));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        // Destroyed before it ever mapped: just drop it from the holding
        // pen. No id, layout slot, plane, tags, or `mapped` event were
        // assigned, so there is nothing else to undo.
        if let Some(idx) = self.unmapped.iter().position(|(w, _, _)| {
            w.toplevel().map(|t| t.wl_surface() == surface.wl_surface()).unwrap_or(false)
        }) {
            self.unmapped.remove(idx);
            return;
        }
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            // All the close cleanup (IPC, unmap, layout/plane/tag removal,
            // gather/summon pruning, sync) is shared with the X11 destroy
            // path — see AtlasState::remove_managed_window.
            self.remove_managed_window(id);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        use smithay::input::Seat;
        let Some(seat) = Seat::<AtlasState>::from_resource(&seat) else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        if !pointer.has_grab(serial) {
            return;
        }
        let Some(start_data) = pointer.grab_start_data() else {
            return;
        };
        let Some(id) = self
            .id_for_surface(surface.wl_surface())
            .filter(|id| self.active_layout().is_floating(*id))
        else {
            return; // tiled windows don't move by mouse in M2e
        };
        let Some(rect) = self.active_layout().float_rect(id) else {
            return;
        };
        if self.trace.is_enabled() {
            self.trace.log(&format!("grab move-float (client request) id={id:?}"));
        }
        let grab = crate::grabs::PlaneDragGrab {
            start_data,
            mode: crate::grabs::DragMode::MoveFloat {
                id,
                initial: atlas_layout::Point { x: rect.x, y: rect.y },
            },
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
    }

    fn fullscreen_request(
        &mut self,
        surface: ToplevelSurface,
        _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            self.set_fullscreen(Some(id));
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if self.id_for_surface(surface.wl_surface()).is_some_and(|id| self.fullscreen == Some(id)) {
            self.set_fullscreen(None);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        use smithay::input::Seat;
        let Some(seat) = Seat::<AtlasState>::from_resource(&seat) else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        if !pointer.has_grab(serial) {
            return;
        }
        let Some(start_data) = pointer.grab_start_data() else {
            return;
        };
        let Some(id) = self
            .id_for_surface(surface.wl_surface())
            .filter(|id| self.active_layout().is_floating(*id))
        else {
            return; // tiled windows ignore CSD resize in M3c
        };
        let Some(rect) = self.active_layout().float_rect(id) else {
            return;
        };
        use xdg_toplevel::ResizeEdge as E;
        let (edge_x, edge_y) = match edges {
            E::Left => (-1, 0),
            E::Right => (1, 0),
            E::Top => (0, -1),
            E::Bottom => (0, 1),
            E::TopLeft => (-1, -1),
            E::TopRight => (1, -1),
            E::BottomLeft => (-1, 1),
            E::BottomRight => (1, 1),
            // ResizeEdge::None and non_exhaustive future variants: a
            // (0, 0) grab resizes nothing but still swallows pointer
            // focus until release — a client sending resize(None) is
            // misbehaving, so ignore the request entirely.
            _ => return,
        };
        if self.trace.is_enabled() {
            self.trace.log(&format!(
                "grab resize-float (client request) id={id:?} edges=({edge_x},{edge_y})"
            ));
        }
        let grab = crate::grabs::PlaneDragGrab {
            start_data,
            mode: crate::grabs::DragMode::ResizeFloat { id, initial: rect, edge_x, edge_y },
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
    }

    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        use smithay::desktop::{
            layer_map_for_output, PopupKeyboardGrab, PopupPointerGrab, PopupUngrabStrategy,
            WindowSurfaceType,
        };
        use smithay::input::pointer::Focus;
        use smithay::input::Seat;
        use smithay::reexports::wayland_server::Resource;
        use smithay::wayland::shell::wlr_layer::Layer;

        // Never grant a grab while the session is locked: the locked key
        // filter forwards keys unfiltered, so a background client's popup
        // grab would siphon keyboard input away from the locker.
        if self.locked {
            surface.send_popup_done();
            return;
        }
        let Some(seat) = Seat::<AtlasState>::from_resource(&seat) else { return };
        let kind = PopupKind::Xdg(surface.clone());
        let root_surface = find_popup_root_surface(&kind).ok();
        // The layer of the layer surface the popup hangs off, if it does.
        let root_layer = root_surface.as_ref().and_then(|root| {
            self.outputs.iter().find_map(|os| {
                layer_map_for_output(&os.output)
                    .layer_for_surface(root, WindowSurfaceType::TOPLEVEL)
                    .map(|l| l.layer())
            })
        });
        // The grab's return-focus target: the popup's root, accepted only when
        // it is something we manage (a tracked window or a layer surface) —
        // both focus as plain Wayland surfaces here (an X11 client never
        // creates xdg popups, so the X11 variant can't be a popup root).
        let root = root_surface
            .filter(|root| self.id_for_surface(root).is_some() || root_layer.is_some())
            .map(crate::focus::KeyboardFocusTarget::Wayland);
        let Some(root) = root else {
            // Per xdg-shell, a grab the compositor does not grant dismisses
            // the popup rather than leaving it up ungrabbed.
            surface.send_popup_done();
            return;
        };
        // A grab takes the keyboard: only the client in use may start one
        // (SEC-09). Smithay records the serial without checking it.
        let client_of = |s: &WlSurface| s.client().map(|c| c.id());
        let keyboard_client = seat
            .get_keyboard()
            .and_then(|k| k.current_focus())
            .and_then(|f| f.wl_surface().and_then(|s| client_of(&s)));
        let pressed_client = seat
            .get_pointer()
            .filter(|p| p.has_grab(serial))
            .and_then(|p| p.grab_start_data())
            .and_then(|d| d.focus)
            .and_then(|(s, _)| client_of(&s));
        let from_top_layer = matches!(root_layer, Some(Layer::Top | Layer::Overlay));
        let allowed = client_of(surface.wl_surface()).is_some_and(|popup_client| {
            popup_grab_allowed(
                &popup_client,
                keyboard_client.as_ref(),
                pressed_client.as_ref(),
                from_top_layer,
            )
        });
        if !allowed {
            self.trace.log("popup grab denied: not the client in use");
            surface.send_popup_done();
            return;
        }
        match self.popups.grab_popup(root, kind, &seat, serial) {
            Ok(mut grab) => {
                // A foreign active grab (e.g. an interactive move/resize)
                // wins: dismiss the whole popup chain instead of stacking a
                // second grab on the seat. Same-client re-grabs (nested
                // menus) pass the previous_serial check and proceed.
                if let Some(keyboard) = seat.get_keyboard() {
                    if keyboard.is_grabbed()
                        && !(keyboard.has_grab(serial)
                            || keyboard.has_grab(grab.previous_serial().unwrap_or(serial)))
                    {
                        grab.ungrab(PopupUngrabStrategy::All);
                        return;
                    }
                    keyboard.set_focus(self, grab.current_grab(), serial);
                    keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
                }
                if let Some(pointer) = seat.get_pointer() {
                    if pointer.is_grabbed()
                        && !(pointer.has_grab(serial)
                            || pointer
                                .has_grab(grab.previous_serial().unwrap_or_else(|| grab.serial())))
                    {
                        grab.ungrab(PopupUngrabStrategy::All);
                        return;
                    }
                    // Focus::Keep — PopupPointerGrab handles enter/leave and
                    // dismisses the chain on a click outside it.
                    pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
                }
                // Retain the grab so `lock()` can dismiss the chain: an
                // active PopupKeyboardGrab ignores set_focus, so entering the
                // locked state must forcibly end it first (session_lock.rs).
                self.active_popup_grab = Some(grab);
                self.trace.log("popup grab granted");
            }
            Err(err) => {
                tracing::debug!("popup grab denied: {err}");
                surface.send_popup_done();
            }
        }
    }
}

/// Should be called on `WlSurface::commit`.
///
/// Looks toplevels up in the authoritative window list, NOT the Space: a
/// window hidden behind a tab is unmapped from the Space, and if its FIRST
/// commit arrives while hidden, missing it here would leave the client
/// waiting for its initial configure forever (permanently blank tab).
pub fn handle_commit(state: &mut AtlasState, surface: &WlSurface) {
    // A parked (unmapped) toplevel: send its initial configure on the first
    // (no-buffer) commit, then MAP it on the next commit — the buffer
    // commit, where app-id/title are set and window rules run. Keyed off
    // `unmapped` membership (not Space visibility), so a first commit that
    // arrives while the window would be hidden behind a tab still maps.
    if let Some(idx) = state
        .unmapped
        .iter()
        .position(|(w, _, _)| w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false))
    {
        let initial_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });
        if !initial_sent {
            state.unmapped[idx].0.toplevel().unwrap().send_configure();
            return;
        }
        let (window, mode, spawn_plane) = state.unmapped.remove(idx);
        let (title, app_id) = crate::ipc::toplevel_meta(&window);
        state.map_window(window, mode, spawn_plane, app_id.as_deref(), title.as_deref());
        return;
    }

    // Handle toplevel commits.
    if let Some((_, window)) = state
        .windows
        .iter()
        .find(|(_, w)| w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false))
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });

        if !initial_configure_sent {
            window.toplevel().unwrap().send_configure();
        }
    }

    // Commit-anchored repositioning for a live left/top-edge float
    // resize: motion only staged the new size, so once the client
    // commits real geometry, glue the anchored far edge back in place.
    // Only the ORIGIN comes from the committed size — overwriting the
    // layout rect's size with a stale committed size would configure
    // the client backwards mid-drag and lose the tail of the drag.
    // sync_layout stays the single choke point: we just update the
    // layout's truth here and let it do the mapping.
    if let Some(anchor) = state.pending_float_anchor {
        if state.id_for_surface(surface) == Some(anchor.id) {
            let committed = state.window_for(anchor.id).map(|w| w.geometry().size);
            if let (Some(committed), Some(mut rect)) =
                (committed, state.active_layout().float_rect(anchor.id))
            {
                let mut moved = false;
                if let Some(right) = anchor.right {
                    moved |= rect.x != right - committed.w;
                    rect.x = right - committed.w;
                }
                if let Some(bottom) = anchor.bottom {
                    moved |= rect.y != bottom - committed.h;
                    rect.y = bottom - committed.h;
                }
                if moved {
                    state.active_layout_mut().set_float_rect(anchor.id, rect);
                    state.sync_layout();
                }
            }
            // After the release, the anchor goes once the client has acked
            // our last configure: this commit was its final size.
            let waiting = state.window_for(anchor.id).is_some_and(crate::grabs::awaiting_ack);
            if !crate::grabs::keep_anchor(anchor.released, waiting) {
                state.pending_float_anchor = None;
            }
        }
    }

    // A float that resizes ITSELF — e.g. Firefox restoring its previous
    // session size on launch — changes its committed buffer size with no
    // configure from us and no resize drag, so nothing above adopts it. Pull
    // the new size into the layout's float rect (origin kept) so the
    // compositor-drawn border tracks it; otherwise the border stays at the old
    // size while the content renders at the new one. Only a size the client
    // chose counts (`client_chose_size`): a commit at the size it acked is it
    // catching up on our configures (a bottom-right drag, fast keyboard
    // resizes), and adopting that would configure it back to an older size.
    // Skipped while a left/top anchor repositions the window.
    if state.pending_float_anchor.is_none() {
        if let Some(id) = state.id_for_surface(surface) {
            if state.active_layout().is_floating(id) {
                if let (Some(window), Some(mut rect)) =
                    (state.window_for(id), state.active_layout().float_rect(id))
                {
                    let committed = window.geometry().size;
                    let acked = window.toplevel().map(|t| {
                        t.with_committed_state(|s| s.and_then(|s| s.size).map(|z| (z.w, z.h)))
                    });
                    if crate::grabs::client_chose_size(
                        (committed.w, committed.h),
                        (rect.w, rect.h),
                        acked,
                    ) {
                        rect.w = committed.w;
                        rect.h = committed.h;
                        state.active_layout_mut().set_float_rect(id, rect);
                        state.sync_layout();
                    }
                }
            }
        }
    }

    // Handle popup commits.
    state.popups.commit(surface);
    if let Some(popup) = state.popups.find_popup(surface) {
        match popup {
            PopupKind::Xdg(ref xdg) => {
                if !xdg.is_initial_configure_sent() {
                    // NOTE: This should never fail as the initial configure
                    // is always allowed.
                    xdg.send_configure().expect("initial configure failed");
                }
            }
            PopupKind::InputMethod(ref _input_method) => {}
        }
    }
}

//
// Xdg Decoration
//

use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;

/// Tiled windows are bare rectangles: the compositor owns decoration
/// (border styling comes with M2 appearance work). We never grant
/// client-side decorations.
impl XdgDecorationHandler for AtlasState {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        AtlasState::configure_if_mapped(&toplevel);
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: DecorationMode) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        AtlasState::configure_if_mapped(&toplevel);
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        AtlasState::configure_if_mapped(&toplevel);
    }

    fn decoration_destroyed(&mut self, _toplevel: ToplevelSurface) {
        // The client dropped its decoration object: per protocol it is back to
        // CSD (smithay already reset the mode to `None`), and there is no
        // decoration object left to configure. Nothing to do.
    }
}

impl AtlasState {
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        // xdg popups parent to an xdg toplevel; match by the window's
        // wl_surface so an X11 window in the Space (whose toplevel() is None)
        // doesn't panic the lookup — it simply won't match.
        let Some(window) = self.space.elements().find(|w| w.wl_surface().as_deref() == Some(&root))
        else {
            // Not a toplevel: xdg popups can also parent to a LAYER surface
            // (a bar/panel menu, e.g. Quickshell or waybar popups). Without
            // this branch such popups were never unconstrained and could
            // open off-screen at the output edge.
            self.unconstrain_layer_popup(popup, &root);
            return;
        };

        let window_geo = self.space.element_geometry(window).unwrap();
        // Constrain against the output the PARENT window sits on, not just the
        // first output — otherwise a popup for a window on the second monitor
        // gets clamped to the first monitor's rectangle (wrong placement /
        // clipping). Pick the output containing the parent's centre; fall back
        // to the first output if none does.
        let cx = window_geo.loc.x + window_geo.size.w / 2;
        let cy = window_geo.loc.y + window_geo.size.h / 2;
        let output = self
            .space
            .outputs()
            .find(|o| self.space.output_geometry(o).map(|g| g.contains((cx, cy))).unwrap_or(false))
            .or_else(|| self.space.outputs().next());
        let Some(output) = output else {
            return;
        };
        let output_geo = self.space.output_geometry(output).unwrap();

        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }

    /// Unconstrain a popup whose root surface is a layer-shell surface (bar,
    /// panel, …): clamp it to the output that layer surface is mapped on.
    fn unconstrain_layer_popup(&self, popup: &PopupSurface, root: &WlSurface) {
        for output in self.space.outputs() {
            let map = layer_map_for_output(output);
            let Some(layer) = map.layers().find(|l| *l.wl_surface() == *root) else {
                continue;
            };
            let Some(layer_geo) = map.layer_geometry(layer) else {
                return;
            };
            let Some(output_geo) = self.space.output_geometry(output) else {
                return;
            };
            // Output rect in the popup's coordinate space: output-local,
            // shifted by the layer surface position and any nested-popup
            // offset (mirrors the toplevel path above).
            let mut target = smithay::utils::Rectangle::new((0, 0).into(), output_geo.size);
            target.loc -= layer_geo.loc;
            target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
            popup.with_pending_state(|state| {
                state.geometry = state.positioner.get_unconstrained_geometry(target);
            });
            return;
        }
    }
}

/// Whether an `xdg_popup` grab may be granted (SEC-09). A grab moves the
/// keyboard to the popup and holds it there, so only the client the user is
/// interacting with may start one: the client with keyboard focus, or the one
/// whose surface the held button was pressed on (`pressed`: the pointer grab
/// with the request's serial). A popup of a Top or Overlay layer surface (a
/// bar's tray menu) may grab too: such menus can open after the button is
/// released, and a layer-shell client can already take the keyboard with
/// Exclusive interactivity.
pub(crate) fn popup_grab_allowed<C: PartialEq>(
    popup: &C,
    keyboard: Option<&C>,
    pressed: Option<&C>,
    from_top_layer: bool,
) -> bool {
    from_top_layer || keyboard == Some(popup) || pressed == Some(popup)
}

#[cfg(test)]
mod tests {
    use super::popup_grab_allowed;

    const POPUP: u32 = 1;
    const OTHER: u32 = 2;

    #[test]
    fn the_client_with_the_keyboard_may_grab() {
        assert!(popup_grab_allowed(&POPUP, Some(&POPUP), None, false));
    }

    #[test]
    fn the_client_whose_surface_the_held_button_pressed_may_grab() {
        assert!(popup_grab_allowed(&POPUP, Some(&OTHER), Some(&POPUP), false));
    }

    #[test]
    fn a_bar_on_the_top_or_overlay_layer_may_grab() {
        assert!(popup_grab_allowed(&POPUP, Some(&OTHER), None, true));
    }

    #[test]
    fn a_background_client_may_not_grab() {
        assert!(!popup_grab_allowed(&POPUP, Some(&OTHER), Some(&OTHER), false));
        assert!(!popup_grab_allowed(&POPUP, None, None, false));
    }
}
