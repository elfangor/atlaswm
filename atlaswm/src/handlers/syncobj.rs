//! Explicit sync (`linux-drm-syncobj-v1`). The global is created on the DRM
//! backend (see `backend::drm::create_drm_syncobj_global`) only when the device
//! supports syncobj eventfd; this wires the handler + delegate so the
//! `wp_linux_drm_syncobj_manager_v1` global dispatches, PLUS the acquire-fence
//! blocker (the correctness piece deferred in Phase 1). Required on NVIDIA
//! alongside the linux-dmabuf global (see `AtlasState::syncobj_state`).

use smithay::backend::renderer::sync::Fence;
use smithay::delegate_drm_syncobj;
use smithay::reexports::wayland_server::{protocol::wl_surface::WlSurface, DisplayHandle, Resource};
use smithay::wayland::compositor::{
    add_blocker, add_pre_commit_hook, with_states, CompositorHandler,
};
use smithay::wayland::drm_syncobj::{DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState};

use crate::AtlasState;

impl DrmSyncobjHandler for AtlasState {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.syncobj_state.as_mut()
    }
}

delegate_drm_syncobj!(AtlasState);

/// Register the explicit-sync acquire-fence pre-commit hook on a new surface
/// (called from `CompositorHandler::new_surface`). A cheap no-op for the vast
/// majority of surfaces, which never carry a `linux-drm-syncobj-v1` acquire
/// point.
pub(crate) fn register_acquire_blocker(surface: &WlSurface) {
    add_pre_commit_hook::<AtlasState, _>(surface, acquire_pre_commit);
}

/// Pre-commit hook: if this commit carries an explicit-sync **acquire point**
/// whose fence is not yet signalled, defer applying the commit until the
/// client's GPU work finishes — by adding a `Blocker` driven by an eventfd on
/// the sync point. Without this, atlaswm samples the buffer mid-render (the
/// nvidia tearing/blinking). smithay's syncobj impl only *caches* the points and
/// assumes they're signalled at commit time (its module docs: "Use
/// DrmSyncPointBlocker") — wiring the blocker is the compositor's job.
fn acquire_pre_commit(state: &mut AtlasState, _dh: &DisplayHandle, surface: &WlSurface) {
    // Build a blocker only when there's an UNSIGNALLED acquire fence. The common
    // case (no syncobj, or fence already signalled) returns None and the commit
    // applies immediately — no eventfd, no event source.
    let blocker_source = with_states(surface, |states| {
        let mut cached = states.cached_state.get::<DrmSyncobjCachedState>();
        let acquire = cached.pending().acquire_point.as_ref()?;
        if acquire.is_signaled() {
            return None;
        }
        acquire.generate_blocker().ok()
    });
    let Some((blocker, source)) = blocker_source else {
        return;
    };
    let Some(client) = surface.client() else {
        return;
    };
    // TEMP diag (pairs with the per-render trace in backend/drm/mod.rs): an
    // unsignalled acquire fence DEFERS this whole commit — so `commit()` (and
    // thus map_window / schedule_render) won't run until the eventfd below
    // fires `blocker_cleared`. If a new window is stuck-until-mouse, expect a
    // `syncobj block <id>` with NO matching `syncobj cleared <id>` until the
    // pointer moves. Remove with the render trace once the bug is found.
    let sid = format!("{:?}", surface.id());
    if state.trace.is_enabled() {
        state.trace.log(&format!("syncobj block {sid}"));
    }
    // When the fence signals the eventfd fires; we re-evaluate the client's
    // blocked commits (the source removes itself after firing).
    let inserted = state.loop_handle.insert_source(source, move |_, _, state| {
        if state.trace.is_enabled() {
            state.trace.log(&format!("syncobj cleared {sid}"));
        }
        let dh = state.display_handle.clone();
        state
            .client_compositor_state(&client)
            .blocker_cleared(state, &dh);
        Ok(())
    });
    if inserted.is_ok() {
        add_blocker(surface, blocker);
    }
}
