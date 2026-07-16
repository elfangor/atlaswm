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

Two implementation tiers (pick during implementation by what smithay's `DrmSyncPoint` cleanly supports):

- **(A, preferred — Hyprland-style, efficient):** export the render `SyncPoint` to a fence fd and **import it into each used buffer's `DrmSyncPoint` release point** (`drmSyncobjImportSyncFile`/transfer), so the kernel signals release when the GPU render completes. No CPU stall. *Open question: confirm smithay's `DrmSyncPoint` / `DrmTimeline` expose an import-from-fd (or add a thin helper in the fork).*
- **(B, fallback — simple, correct, slightly conservative):** signal the release points at **present** (`frame_finished`/vblank) of the frame that replaced the buffer — by then the render that read the old buffer has completed and it is no longer scanned out. Or CPU-wait on the render `SyncPoint` at end-of-frame then `signal()`. Holds the buffer ~1 extra frame vs (A) but fixes the flicker. Ship (B) first if (A)'s fd-import is not cleanly available; optimise to (A) later.

**Buffer/surface tracking:** determine which surfaces' buffers were used in the frame from smithay's render output (`RenderElementStates` / the element list `output_elements` already builds). For each, read `current().release_point` from its `DrmSyncobjCachedState` and signal it. A surface with no release point (SHM / no syncobj) is skipped (its `wl_buffer.release` path is unchanged).

## Key smithay APIs (confirmed present)

- `RenderOutputResult.sync: SyncPoint` — the render's completion fence (damage tracker result).
- `Frame::finish() -> SyncPoint`.
- `DrmSyncPoint` (release point) with `signal()` / `eventfd()` / `is_signaled()` (drm_syncobj). Import-from-fd is the open item for tier (A).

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
