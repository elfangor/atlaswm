# Explicit-sync release-fence timing — design

**Status:** design, pending approval. **Type:** bugfix (smithay fork + atlaswm render path). **Risk:** high (DRM/EGL/present path — lockout-adjacent; TTY-validate one change at a time).

## Problem (root cause, confirmed)

Discord (Chromium, native Wayland, `linux-drm-syncobj-v1` explicit sync) shows an intermittent **flicker of text regions while typing**, on the DRM session, not under Hyprland. Diagnosis (systematic debugging, 2026-07-16):

- `--disable-gpu` (SHM buffers, no explicit sync) **eliminates** it → the flicker is in the dmabuf + explicit-sync path.
- Not Vulkan (disabling it didn't help), not a GPU-process crash, not the buffer-queue-teardown (all ruled out with log correlation).
- **Mechanism:** smithay's `DrmSyncobjCachedState::merge_into` (`src/wayland/drm_syncobj/mod.rs`) signals a buffer's **release fence on the *next commit*** (`release_point.signal()`), not when the compositor has finished reading it:

  ```rust
  fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
      if self.acquire_point.is_some() && self.release_point.is_some() {
          if let Some(release_point) = &into.release_point {
              release_point.signal();          // ← EARLY: fires on commit of the next buffer
          }
          into.acquire_point = self.acquire_point;
          into.release_point = self.release_point;
      }
  }
  ```

  So when Discord commits buffer N+1, smithay tells Discord "N is free" — but atlaswm's GL render may **still be sampling N's texture** to composite it. Under rapid typing (buffer-pool churn), Discord reuses N mid-read → corrupt composite → flicker. SHM uses `wl_buffer.release` (fires at the correct time) → no flicker; hence `--disable-gpu` fixes it.

## Upstream status (checked 2026-07-16)

- smithay **0.7.0 is the latest release**; upstream **master still has the identical early `release_point.signal()`** — **not fixed upstream**. Our fork (`elfangor/smithay` @ `v0.7.0-atlas`, = v0.7.0 + the one xwm commit) is up-to-date; no newer smithay to bump to.
- **Hyprland fixed exactly this**: PRs [hyprwm/Hyprland#9807 "render: properly release rendered buffers"](https://github.com/hyprwm/Hyprland/pull/9807) and [#9774](https://github.com/hyprwm/Hyprland/pull/9774). Their fix: keep every surface buffer used in a frame referenced, and after render completion **import the render's EGL sync fd into each buffer's release point** (kernel signals the release when the GPU finishes reading), rather than releasing on commit. This is our reference.

## Goals

- Signal the explicit-sync **release point when atlaswm has finished reading the buffer** (render completion), not on the next commit — eliminating the flicker.
- **Never regress the "release must still fire"** invariant: a buffer whose release never signals freezes the client. The new path must always eventually signal.
- Behaviour-preserving for correct clients; keep the acquire blocker (`handlers/syncobj.rs`) unchanged.
- **Upstreamable** to smithay (it's an upstream bug).

## Non-goals

- The acquire side (already handled by the `93b3f01` blocker — matches anvil).
- Implicit-sync / non-syncobj clients (unchanged; SHM release timing is already correct).

## Design

Two coupled parts.

### Part 1 — smithay fork: stop the early release

In `DrmSyncobjCachedState::merge_into`, **remove the `release_point.signal()` call** (keep moving the points into `into`). The release point stays available in the surface's cached state (`current().release_point`) for the compositor to signal at the right time.

Care: the current code only assigns `into.acquire_point/release_point` *inside* the `if acquire.is_some() && release.is_some()` block — preserve that structure; only drop the `signal()`.

### Part 2 — atlaswm: signal release at render-completion

After each frame's render, for every surface whose buffer was sampled this frame, signal that surface's `release_point` tied to the render finishing. smithay already exposes the render out-fence: `RenderOutputResult.sync: SyncPoint` (`renderer/damage/mod.rs:215`) / `Frame::finish() -> SyncPoint`.

**Chosen path: tier B (event-driven signal). Tier A (kernel fence-import) was ruled out during implementation (2026-07-16):**

- Why not A: importing the render fence *into* the release syncobj point needs `DRM_SYNCOBJ_FD_TO_HANDLE` with `IMPORT_SYNC_FILE` and the target handle on input. But `drm-0.14.1` / `drm-ffi-0.9.1` `fd_to_handle` hardcodes `handle: 0`, which the kernel rejects for the sync-file case (EINVAL). So the safe API can't do A; only a hand-rolled raw ioctl could — fragile, in the lockout zone. Not worth it.
- **Tier B** achieves the same result with existing APIs: wait on the render's out-fence, then `DrmSyncPoint::signal()` the release. `SyncPoint::export() -> Option<OwnedFd>` (`renderer/sync/mod.rs:104`, EGL native-fence, NVIDIA-supported) gives the render fence as a **pollable** fd; a calloop `Generic` source on it fires when the GPU render completes — the exact pattern the acquire blocker already uses (`DrmSyncPointSource`).

**Fork surface:** just (1) — drop the early `release_point.signal()` in `merge_into`. **No `import_sync_file` needed** → a one-line, easily-upstreamable fork patch.

**atlaswm side (tier B):** track per-surface the render `SyncPoint` of the last frame that sampled its buffer (`last_read_fence`). On buffer **replacement** (commit), take the OLD buffer's `current().release_point` and:
- last-read fence reached (`is_reached()`) / no fence recorded (never rendered — superseded/off-screen) → `release_point.signal()` immediately.
- else → one-shot calloop `Generic` source on `fence.export()` fd; on ready, `release_point.signal()`; drop the source. (Bounded, short-lived — often the render is already done at replacement so we signal immediately.)
- surface destroyed → smithay's `destruction_hook` already signals. **Every path signals** (anti-freeze).

Trade-off vs A: a small event-loop round-trip for still-in-flight releases (negligible) instead of a pure kernel signal.

**Buffer/surface tracking:** determine which surfaces' buffers were used in the frame from smithay's render output (`RenderElementStates` / the element list `output_elements` already builds). For each, read `current().release_point` from its `DrmSyncobjCachedState` and signal it. A surface with no release point (SHM / no syncobj) is skipped (its `wl_buffer.release` path is unchanged).

## Key smithay APIs (confirmed present)

- `RenderOutputResult.sync: SyncPoint` — the render's completion fence (damage tracker result).
- `Frame::finish() -> SyncPoint`.
- `SyncPoint::export() -> Option<OwnedFd>` — export the render fence to a native fence fd (EGL-backed; NVIDIA-supported). Confirmed.
- `DrmSyncPoint` (release point): `signal()` / `wait()` / `eventfd()` / `is_signaled()` / `export_sync_file()`. No fence-import (drm-0.14.1 limitation) — tier B uses `signal()` gated on the render fence via a calloop source instead.

## Risks

- **Lockout-adjacent:** touches the DRM/EGL render+present path. Validate on a **TTY via `scripts/test-drm.sh`, one change at a time, reading `session.log`** — never a blind rebuild+relogin.
- **Client freeze** if a release path is missed (release never fires). Mitigate: ensure every used syncobj buffer's release is signalled each frame; a belt-and-suspenders timeout/fallback signal on surface destroy is already in smithay's `destruction_hook`.
- **On-demand rendering interaction:** a static surface's buffer isn't re-read every frame; release must fire when it's *replaced and the replacing frame rendered*, not on unrelated renders. Tier (B) naturally handles this (signal old release at the replacing frame's present).
- **Multi-repo fork workflow** (see Logistics) + rebuild + DRM validation cost.

## Validation

1. `nix develop -c cargo test --workspace` + clippy (atlas-layout unaffected; shell compiles).
2. **TTY (`scripts/test-drm.sh`), one change at a time**, reading `session.log`: confirm (a) Discord native-Wayland typing no longer flickers, (b) no client freeze/stall (buffers still get released — Discord stays responsive, no "waiting for buffer" stalls), (c) no regression on other clients (Firefox, terminals), (d) no new EGL/DRM errors.
3. Keep `--ozone-platform=x11` as the fallback if a regression appears mid-iteration.

## Upstream

Submit Part 1 (+ the general fix) to smithay as an issue/PR — it's an upstream bug affecting every smithay compositor using `linux-drm-syncobj`. The fork carries it until it lands, then we drop the patch.

## Logistics

- Fork `elfangor/smithay` is **not cloned locally**. Clone it, branch off `v0.7.0-atlas` (on top of `3f741a93` xwm), make the Part-1 patch, commit.
- **Pushing the fork needs the user's GitHub auth** (`! git push` from the user, or user pushes). Then bump the `rev` in atlaswm `Cargo.toml` `[patch.crates-io]` and the `cargoLock.outputHashes."smithay-0.7.0"` in `flake.nix`.
- Part 2 (atlaswm render path) is a normal atlaswm change.
