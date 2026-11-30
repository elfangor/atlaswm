//! Explicit sync (`linux-drm-syncobj-v1`). The global is created on the DRM
//! backend (see `backend::drm::create_drm_syncobj_global`) only when the device
//! supports syncobj eventfd; this wires the handler + delegate so the
//! `wp_linux_drm_syncobj_manager_v1` global dispatches, PLUS the acquire-fence
//! blocker (the correctness piece deferred in Phase 1). Required on NVIDIA
//! alongside the linux-dmabuf global (see `AtlasState::syncobj_state`).

use smithay::backend::renderer::sync::{Fence, SyncPoint};
use smithay::reexports::wayland_server::{
    protocol::wl_surface::WlSurface, DisplayHandle, Resource,
};
use smithay::wayland::compositor::{
    add_blocker, add_destruction_hook, add_post_commit_hook, add_pre_commit_hook, with_states,
    CompositorHandler,
};
use smithay::wayland::drm_syncobj::{
    DrmSyncPoint, DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState,
};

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
/// - `release_pre_commit` / `release_post_commit` — capture the buffer being
///   replaced and signal its release when *our* render of it finishes. KNOWN
///   GAP (2026-11): smithay still signals the release EARLY — `InnerBuffer::drop`
///   fires when the next commit replaces the renderer `Buffer` — so this
///   currently re-signals an already-released point. Fix: hold a `Buffer` clone
///   until the render fence is reached (see `state.rs`).
/// - `release_destroy` — anti-freeze cleanup of any un-applied releases.
pub(crate) fn register_syncobj_hooks(surface: &WlSurface) {
    add_pre_commit_hook::<AtlasState, _>(surface, acquire_pre_commit);
    add_pre_commit_hook::<AtlasState, _>(surface, release_pre_commit);
    add_post_commit_hook::<AtlasState, _>(surface, release_post_commit);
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

/// Pre-commit hook: enqueue the release point carried by THIS commit so
/// `release_post_commit` can, at apply time, signal the release of the buffer
/// this commit replaces. One FIFO entry per commit on a tracked surface:
/// `Some(release)` when the commit brings a fresh syncobj buffer (mirroring the
/// smithay `merge_into`'s fire condition — acquire AND release present), else
/// `None` (a placeholder that keeps the FIFO aligned 1:1 with apply order).
/// Reading `pending()` here — before the commit is cached — is independent of
/// the acquire blocker, so the alignment holds even when applies are deferred.
fn release_pre_commit(state: &mut AtlasState, _dh: &DisplayHandle, surface: &WlSurface) {
    let new_release = with_states(surface, |states| {
        let mut cached = states.cached_state.get::<DrmSyncobjCachedState>();
        let pending = cached.pending();
        if pending.acquire_point.is_some() && pending.release_point.is_some() {
            pending.release_point.clone()
        } else {
            None
        }
    });
    match new_release {
        Some(release) => state
            .surface_release
            .entry(surface.clone())
            .or_default()
            .incoming
            .push_back(Some(release)),
        // No replacement this commit: enqueue an alignment placeholder only if
        // we already track this surface (never create an entry for a
        // non-syncobj surface).
        None => {
            if let Some(entry) = state.surface_release.get_mut(surface) {
                entry.incoming.push_back(None);
            }
        }
    }
}

/// Post-commit hook — runs at APPLY time, after smithay's `merge_into` has
/// swapped this commit's release point into `current()`. Pop this commit's FIFO
/// entry; if it carried a fresh buffer, the buffer it replaced (the
/// previously-current release point) can be released once our render of it
/// finishes.
fn release_post_commit(state: &mut AtlasState, _dh: &DisplayHandle, surface: &WlSurface) {
    let replaced = {
        let Some(entry) = state.surface_release.get_mut(surface) else {
            return;
        };
        match entry.incoming.pop_front() {
            Some(Some(new_release)) => entry.current.replace(new_release),
            // `Some(None)` — commit didn't replace the buffer; `None` — empty
            // FIFO (shouldn't happen while tracked). Neither replaces a buffer.
            _ => None,
        }
    };
    if let Some(release) = replaced {
        signal_release_when_read(state, release);
    }
}

/// Destruction hook: drop the surface's tracking and signal any releases whose
/// replacing commit never applied (anti-freeze). The currently-applied buffer's
/// release is signalled by smithay's own `destruction_hook`.
fn release_destroy(state: &mut AtlasState, surface: &WlSurface) {
    if let Some(entry) = state.surface_release.remove(surface) {
        for release in entry.incoming.into_iter().flatten() {
            if let Err(err) = release.signal() {
                tracing::error!("failed to signal syncobj release on destroy: {err}");
            }
        }
    }
}

/// Signal `release` once every render that may have sampled the replaced buffer
/// has finished. The buffer was current until this apply, so any output's
/// in-flight render could have sampled it — gate on ALL outputs' most-recent
/// render fences (each output's renders are vblank-serialized, so its newest
/// fence completing implies its earlier reads are done). All reached / none
/// recorded → signal now; otherwise defer to `drain_deferred_releases`.
fn signal_release_when_read(state: &mut AtlasState, release: DrmSyncPoint) {
    let pending: Vec<SyncPoint> =
        state.last_render_fence.values().filter(|fence| !fence.is_reached()).cloned().collect();
    if pending.is_empty() {
        if let Err(err) = release.signal() {
            tracing::error!("failed to signal syncobj release: {err}");
        }
    } else {
        state.deferred_releases.push((release, pending));
    }
}

/// Signal deferred releases whose gating render fences have all reached. Called
/// on every vblank (`frame_finished`) AND at the top of every `render_surface`.
/// A fence reaches on GPU completion, independent of any page flip, so the two
/// triggers cover the flip-less case too (a failed `queue_frame` yields no
/// vblank, but the commit that created the release scheduled a render). Every
/// deferred release is therefore eventually signalled (anti-freeze) without a
/// per-fence event source.
pub(crate) fn drain_deferred_releases(state: &mut AtlasState) {
    state.deferred_releases.retain(|(release, fences)| {
        if fences.iter().all(SyncPoint::is_reached) {
            if let Err(err) = release.signal() {
                tracing::error!("failed to signal deferred syncobj release: {err}");
            }
            false
        } else {
            true
        }
    });
}
