//! Explicit sync (`linux-drm-syncobj-v1`). The global is created on the DRM
//! backend (see `backend::drm::create_drm_syncobj_global`) only when the device
//! supports syncobj eventfd; this just wires the handler + delegate so the
//! `wp_linux_drm_syncobj_manager_v1` global dispatches. Required on NVIDIA
//! alongside the linux-dmabuf global (see `AtlasState::syncobj_state`).

use smithay::delegate_drm_syncobj;
use smithay::wayland::drm_syncobj::{DrmSyncobjHandler, DrmSyncobjState};

use crate::AtlasState;

impl DrmSyncobjHandler for AtlasState {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.syncobj_state.as_mut()
    }
}

delegate_drm_syncobj!(AtlasState);
