use smithay::{
    backend::{allocator::dmabuf::Dmabuf, renderer::ImportDma},
    delegate_dmabuf,
    wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
};

use crate::AtlasState;

impl DmabufHandler for AtlasState {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self
            .dmabuf_state
            .as_mut()
            .expect("dmabuf global exists before any client binds it")
            .0
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        // Validate the client buffer against the active backend's renderer. A
        // failure (e.g. an unsupported modifier) makes the client fall back to
        // shm, so this is safe to attempt on either backend.
        let imported = match self.backend.as_mut() {
            Some(crate::backend::Backend::Winit(b)) => {
                b.renderer().import_dmabuf(&dmabuf, None).is_ok()
            }
            Some(crate::backend::Backend::Drm(b)) => {
                let node = b.primary_gpu;
                b.devices
                    .get_mut(&node)
                    .is_some_and(|d| d.renderer.import_dmabuf(&dmabuf, None).is_ok())
            }
            None => false,
        };
        if imported {
            let _ = notifier.successful::<AtlasState>();
        } else {
            notifier.failed();
        }
    }
}

delegate_dmabuf!(AtlasState);
