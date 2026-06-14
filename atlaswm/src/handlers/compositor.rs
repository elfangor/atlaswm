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
        shm::{ShmHandler, ShmState},
    },
};

use super::xdg_shell;

impl CompositorHandler for AtlasState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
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
            if let Some((_, window)) = self.windows.iter().find(|(_, w)| {
                w.toplevel()
                    .map(|t| t.wl_surface() == &root)
                    .unwrap_or(false)
            }) {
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
