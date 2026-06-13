//! DRM/KMS backend — atlaswm as a standalone session driving the GPU.
//! Modeled on Smithay 0.7's anvil `udev.rs`. STUB: Task 4 adds the real
//! libseat/udev/GBM/EGL/DrmCompositor bring-up.
use crate::CalloopData;
use smithay::reexports::calloop::EventLoop;

/// Entry point for the DRM session backend (selected from a TTY / with
/// `--session`). Stub until M5 Part B Task 4.
pub fn init_drm(
    _event_loop: &mut EventLoop<CalloopData>,
    _data: &mut CalloopData,
) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("DRM backend selected — not yet implemented (M5 Part B Task 4)");
    Err("DRM backend not yet implemented".into())
}
