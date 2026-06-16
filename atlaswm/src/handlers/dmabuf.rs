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
        let Some(backend) = self.backend.as_mut() else {
            notifier.failed();
            return;
        };
        if backend.winit_mut().renderer().import_dmabuf(&dmabuf, None).is_ok() {
            let _ = notifier.successful::<AtlasState>();
        } else {
            notifier.failed();
        }
    }
}

delegate_dmabuf!(AtlasState);
