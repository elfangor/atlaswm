use smithay::{
    delegate_xdg_shell,
    desktop::{find_popup_root_surface, get_popup_toplevel_coords, PopupKind, Window},
    reexports::{
        wayland_server::protocol::{wl_seat, wl_surface::WlSurface},
        wayland_protocols::xdg::shell::server::xdg_toplevel,
    },
    utils::Serial,
    wayland::{
        compositor::with_states,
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
            w.toplevel()
                .map(|t| t.wl_surface() == surface.wl_surface())
                .unwrap_or(false)
        }) {
            self.unmapped.remove(idx);
            return;
        }
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            if self.trace.is_enabled() {
                self.trace.log(&format!("window {id:?} closed"));
            }
            if self.fullscreen == Some(id) {
                // fullscreen-off before closed: a bar's boolean clears
                // before the window vanishes.
                self.ipc
                    .emit(&atlas_ipc::Event::Window { id: id.raw(), change: "fullscreen-off".into() });
                self.fullscreen = None;
            }
            self.ipc.emit(&atlas_ipc::Event::Window { id: id.raw(), change: "closed".into() });
            if let Some(pos) = self.windows.iter().position(|(w, _)| *w == id) {
                let (_, window) = self.windows.remove(pos);
                self.space.unmap_elem(&window);
            }
            // Route the layout removal to the window's HOME plane — a
            // window can close while a different plane is active. Copy the
            // PlaneId out before borrowing self.planes mutably.
            if let Some(&plane) = self.window_plane.get(&id) {
                if let Some(p) = self.planes.iter_mut().find(|p| p.id == plane) {
                    p.layout.remove_window(id);
                }
            }
            self.window_plane.remove(&id);
            self.window_tags.remove(&id);
            // Prune the gather view too: a gathered window closing must
            // vanish from the view, not just its home plane (else the
            // transient layout would place a dead window).
            if let Some(g) = self.gather.as_mut() {
                g.layout.remove_window(id);
            }
            // Closing the LAST gathered window empties the view: auto-dismiss
            // rather than stranding the user on a blank gather with no exit.
            // The "closed" IPC event above is emitted first (close then
            // dismiss); the trailing sync_layout below is then idempotent.
            if self.gather.as_ref().is_some_and(|g| g.layout.placements().is_empty()) {
                self.gather_dismiss();
            }
            // Prune the summon overlay too: a summoned float closing must be
            // removed from the active plane (it was added there) and dropped
            // from summon.ids. The membership check runs BEFORE the mutable
            // active-plane borrow (disjoint). Closing the LAST summoned float
            // empties the overlay → auto-dismiss, mirroring gather.
            if self.summon.as_ref().is_some_and(|s| s.ids.contains(&id)) {
                self.active_plane_layout_mut().remove_window(id);
                if let Some(s) = self.summon.as_mut() {
                    s.ids.retain(|&i| i != id);
                }
                if self.summon.as_ref().is_some_and(|s| s.ids.is_empty()) {
                    self.summon_dismiss();
                }
            }
            self.sync_layout();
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
        if self
            .id_for_surface(surface.wl_surface())
            .is_some_and(|id| self.fullscreen == Some(id))
        {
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

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // TODO popup grabs (M2)
    }
}

delegate_xdg_shell!(AtlasState);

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
    if let Some(idx) = state.unmapped.iter().position(|(w, _, _)| {
        w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false)
    }) {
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
    if let Some((_, window)) = state.windows.iter().find(|(_, w)| {
        w.toplevel()
            .map(|t| t.wl_surface() == surface)
            .unwrap_or(false)
    }) {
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

use smithay::delegate_xdg_decoration;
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
}

delegate_xdg_decoration!(AtlasState);

impl AtlasState {
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().unwrap().wl_surface() == &root)
        else {
            return;
        };

        let output = self.space.outputs().next().unwrap();
        let output_geo = self.space.output_geometry(output).unwrap();
        let window_geo = self.space.element_geometry(window).unwrap();

        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}
