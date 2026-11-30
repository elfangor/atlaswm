//! Explicit sync (`linux-drm-syncobj-v1`). The global is created on the DRM
//! backend (see `backend::drm::create_drm_syncobj_global`) only when the device
//! supports syncobj eventfd; this wires the handler + delegate so the
//! `wp_linux_drm_syncobj_manager_v1` global dispatches, PLUS the acquire-fence
//! blocker (the correctness piece deferred in Phase 1). Required on NVIDIA
//! alongside the linux-dmabuf global (see `AtlasState::syncobj_state`).

use smithay::backend::renderer::sync::Fence;
use smithay::backend::renderer::utils::{
    on_commit_buffer_handler, Buffer, RendererSurfaceStateUserData,
};
use smithay::reexports::wayland_server::{
    protocol::{wl_buffer::WlBuffer, wl_surface::WlSurface},
    DisplayHandle, Resource,
};
use smithay::wayland::compositor::{
    add_blocker, add_destruction_hook, add_pre_commit_hook, is_sync_subsurface, with_states,
    with_surface_tree_upward, CompositorHandler, TraversalAction,
};
use smithay::wayland::drm_syncobj::{DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState};

use crate::AtlasState;

impl DrmSyncobjHandler for AtlasState {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.syncobj_state.as_mut()
    }
}

/// Register the explicit-sync commit hooks on a new surface (called from
/// `CompositorHandler::new_surface`). A cheap no-op for the vast majority of
/// surfaces, which never carry `linux-drm-syncobj-v1` points:
/// - `acquire_pre_commit` — defer the commit until the client's render is done.
/// - `release_destroy` — forget the surface's explicit-buffer flag.
///
/// Release timing is NOT a hook: it needs the renderer `Buffer` swap, so it runs
/// in `CompositorHandler::commit` via [`commit_buffer`].
pub(crate) fn register_syncobj_hooks(surface: &WlSurface) {
    add_pre_commit_hook::<AtlasState, _>(surface, acquire_pre_commit);
    add_destruction_hook::<AtlasState, _>(surface, release_destroy);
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
    // When the fence signals the eventfd fires; we re-evaluate the client's
    // blocked commits (the source removes itself after firing).
    let inserted = state.loop_handle.insert_source(source, move |_, _, state| {
        let dh = state.display_handle.clone();
        state.client_compositor_state(&client).blocker_cleared(state, &dh);
        Ok(())
    });
    if inserted.is_ok() {
        add_blocker(surface, blocker);
    }
}

/// Destruction hook: forget the surface's explicit-buffer flag. Buffers already
/// parked in the release gate stay there until their renders finish.
fn release_destroy(state: &mut AtlasState, surface: &WlSurface) {
    state.explicit_buffer_surfaces.remove(surface);
}

/// `on_commit_buffer_handler` plus explicit-sync **release gating**; called from
/// `CompositorHandler::commit` (i.e. at APPLY time, after any acquire blocker).
///
/// smithay moves a commit's sync points into a renderer `Buffer` and signals the
/// release point (+ `wl_buffer.release`) when the last clone of that `Buffer` is
/// dropped — by default when the NEXT commit replaces it, while our GPU render
/// may still be sampling it (client reuses the buffer mid-read: the Discord
/// native-Wayland flicker). So keep a clone of the replaced `Buffer` and park it
/// in `release_gate` until every output's newest render fence is reached (an
/// output's renders are GPU-serialized, so its newest fence covers earlier
/// reads); dropping it then releases it at the right time.
///
/// Only EXPLICIT-sync buffers are gated: SHM and implicit-sync buffers keep
/// smithay's commit-time release (unchanged behaviour). On winit no render
/// fences are recorded, so this releases immediately there too.
pub(crate) fn commit_buffer(state: &mut AtlasState, surface: &WlSurface) {
    // smithay updates the renderer buffer of EVERY surface in the tree on a
    // non-sync commit (synchronized subsurfaces apply with their parent), and of
    // none on a sync-subsurface commit — so snapshot the same tree. Per surface:
    // the current renderer `Buffer` (which this commit may replace) and whether
    // the incoming buffer carries explicit-sync points (`merge_into` put them in
    // `current()`; smithay takes them into the new `Buffer` below).
    let mut before: Vec<(WlSurface, Option<Buffer>, bool)> = Vec::new();
    if !is_sync_subsurface(surface) {
        with_surface_tree_upward(
            surface,
            (),
            |_, _, _| TraversalAction::DoChildren(()),
            |surf, states, _| {
                let previous = states
                    .data_map
                    .get::<RendererSurfaceStateUserData>()
                    .and_then(|s| s.lock().unwrap().buffer().cloned());
                let mut cached = states.cached_state.get::<DrmSyncobjCachedState>();
                let current = cached.current();
                let incoming_explicit =
                    current.acquire_point.is_some() && current.release_point.is_some();
                before.push((surf.clone(), previous, incoming_explicit));
            },
            |_, _, _| true,
        );
    }
    on_commit_buffer_handler::<AtlasState>(surface);
    for (surf, previous, incoming_explicit) in before {
        let now: Option<WlBuffer> = with_states(&surf, |states| {
            states
                .data_map
                .get::<RendererSurfaceStateUserData>()
                .and_then(|s| s.lock().unwrap().buffer().map(|b| (**b).clone()))
        });
        gate_replaced_buffer(state, &surf, previous, incoming_explicit, now);
    }
}

/// One surface of [`commit_buffer`]: if its renderer buffer changed, park the
/// replaced explicit-sync `Buffer` until the render fences are reached.
fn gate_replaced_buffer(
    state: &mut AtlasState,
    surface: &WlSurface,
    previous: Option<Buffer>,
    incoming_explicit: bool,
    now: Option<WlBuffer>,
) {
    let changed = match (&previous, &now) {
        (Some(prev), Some(now)) => *prev != *now,
        (None, None) => false,
        _ => true,
    };
    if !changed {
        return; // no new buffer this commit (or the same one re-attached)
    }
    // The flag describes the surface's CURRENT buffer: read it for the one being
    // replaced, then record it for the one now current.
    let previous_explicit = state.explicit_buffer_surfaces.remove(surface);
    if now.is_some() && incoming_explicit {
        state.explicit_buffer_surfaces.insert(surface.clone());
        if !previous_explicit {
            // Once per surface (not per frame): lets a TTY run confirm the gate
            // engages (test-drm.sh logs atlaswm=debug).
            tracing::debug!(?surface, "explicit-sync buffer releases now gated on render fences");
        }
    }
    if let (Some(previous), true) = (previous, previous_explicit) {
        let fences = state.last_render_fence.values().cloned().collect();
        state.release_gate.hold_until(previous, fences);
    } // else: an SHM/implicit `previous` drops here → smithay releases it now
}

/// Release parked explicit-sync buffers whose gating render fences have all
/// reached. Called on every vblank (`frame_finished`) AND at the top of every
/// `render_surface`. A fence reaches on GPU completion, independent of any page
/// flip, so the two triggers cover the flip-less case too (a failed
/// `queue_frame` yields no vblank, but the commit that parked the buffer
/// scheduled a render). Every parked buffer is therefore eventually released
/// (anti-freeze) without a per-fence event source.
pub(crate) fn drain_deferred_releases(state: &mut AtlasState) {
    state.release_gate.drain();
}
