use crate::{state::ClientState, AtlasState};
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_shm,
    reexports::wayland_server::{
        protocol::{wl_buffer, wl_surface::WlSurface},
        Client,
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, is_sync_subsurface, CompositorClientState, CompositorHandler,
            CompositorState,
        },
        seat::WaylandFocus,
        shm::{ShmHandler, ShmState},
    },
};

use super::xdg_shell;

impl CompositorHandler for AtlasState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        // Wire the explicit-sync (linux-drm-syncobj-v1) acquire-fence blocker so
        // commits with an unsignalled fence are deferred, not sampled early
        // (nvidia tearing/blinking). No-op for surfaces that never use syncobj.
        super::syncobj::register_acquire_blocker(surface);
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        // The XWayland client carries smithay's `XWaylandClientData`, not our
        // `ClientState`, so check it first — otherwise the downcast+unwrap
        // panics the moment XWayland binds a global (e.g. wl_output) at
        // startup. Regular Wayland clients fall through to `ClientState`.
        if let Some(data) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &data.compositor_state;
        }
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            // Look in the authoritative window list, not the Space —
            // windows hidden behind tabs are unmapped but still commit.
            // Match by the window's wl_surface (covers Wayland AND X11), and
            // also the override-redirect list (X11 menus/tooltips commit too).
            let on_commit_window = self
                .windows
                .iter()
                .map(|(_, w)| w)
                .chain(self.x11_unmanaged.iter())
                .find(|w| w.wl_surface().as_deref() == Some(&root));
            if let Some(window) = on_commit_window {
                window.on_commit();
            }
        };

        // Layer surfaces (bars/panels) are handled separately — they live
        // in per-output layer maps, not the plane. A commit re-arranges and
        // sends the initial configure.
        if super::layer_shell::is_layer_surface(surface) {
            super::layer_shell::handle_layer_commit(self, surface);
        }

        xdg_shell::handle_commit(self, surface);

        // TEMP (debug trace): record the client-driven render trigger so we can
        // correlate a content commit with the "render ... empty=true" line it
        // produces (diagnosing the "open a window / type → only refreshes on
        // mouse move" latency). Only when `debug { trace }` is on; recomputes the
        // root + window lookup, so it is fully gated.
        if self.trace.is_enabled() && !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            let kind = if super::layer_shell::is_layer_surface(surface) {
                "layer".to_string()
            } else if let Some((id, _)) = self
                .windows
                .iter()
                .find(|(_, w)| w.wl_surface().as_deref() == Some(&root))
            {
                format!("window {}", id.raw())
            } else {
                "other".to_string()
            };
            self.trace.log(&format!("commit {kind} -> schedule_render"));
        }

        // A client committed — mark it so the DRM render paces a frame-callback
        // repaint if the resulting frame is empty (a callback-driven client like
        // Firefox/swaylock re-commits each cycle to request its next
        // `wl_surface.frame`; without this it starves on an idle desktop). See
        // `RenderState::on_present` / `client_committed_since_render`.
        self.client_committed_since_render = true;

        // A client attached/updated a buffer (window, layer, lock, popup) —
        // render once (commit-driven). Coalesced + flip-aware per output.
        self.schedule_render();
    }
}

impl BufferHandler for AtlasState {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for AtlasState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_compositor!(AtlasState);
delegate_shm!(AtlasState);
