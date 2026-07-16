# Explicit-sync release-fence timing — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans (this is a high-risk DRM/EGL change validated on a TTY; execute inline with checkpoints, NOT unattended). Steps use `- [ ]`.

**Goal:** Fix the intermittent Discord native-Wayland text-flicker by signalling the `linux-drm-syncobj` **release** fence when atlaswm has finished reading a buffer (render completion), not on the next commit (smithay's early release).

**Architecture:** (1) fork `elfangor/smithay@v0.7.0-atlas`: **just** stop the early `merge_into` release signal (one line). (2) atlaswm (**per-output**, revised from per-surface during implementation — smithay exposes no `WlSurface` from a rendered element, so per-surface enumeration is impossible): track the render out-fence (`SyncPoint`) **per output** (`last_render_fence`); capture the buffer a commit replaces via pre/post-commit hooks (a FIFO + `current` mirror, blocker-safe); signal that buffer's release gated on ALL outputs' current render fences — immediately if all reached / none recorded, else deferred and drained on vblank (tier B; tier A's kernel fence-import isn't available in drm-0.14.1 — see spec).

**Tech Stack:** Rust, smithay 0.7 fork (git patch + flake outputHash), `linux-drm-syncobj-v1`, DRM/EGL. Build via `nix develop`.

**Spec:** `docs/superpowers/specs/2026-07-16-explicit-sync-release-timing-design.md`.

**⚠️ Risk / invariants (read first):**
- **Lockout-adjacent DRM/EGL.** Validate on a **TTY via `scripts/test-drm.sh`, one change at a time, reading `session.log`** — never a blind rebuild+relogin. Keep `discord --ozone-platform=x11` as the in-loop escape hatch.
- **Never miss a release.** A buffer whose release never signals freezes the client. Every code path (rendered, superseded, off-screen, surface destroyed) must eventually signal. smithay's `destruction_hook` already signals on surface destroy — keep it.

## File structure
- **Fork** `src/wayland/drm_syncobj/mod.rs` — remove early signal in `merge_into`.
- **atlaswm** `Cargo.toml` / `flake.nix` — bump smithay rev + outputHash.
- **atlaswm** `src/state.rs` — `last_render_fence: HashMap<OutputId, SyncPoint>`, `surface_release: HashMap<WlSurface, SurfaceReleaseState>`, `deferred_releases: Vec<(DrmSyncPoint, Vec<SyncPoint>)>` (per-output revision — see spec).
- **atlaswm** `src/backend/drm/mod.rs` — `render_surface` records the presented frame's out-fence per output; `frame_finished` drains deferred releases on vblank; `teardown_camera` clears the fence on output removal.
- **atlaswm** `src/handlers/syncobj.rs` — pre/post-commit + destruction hooks (`register_syncobj_hooks`) capture the replaced buffer and signal its release at render-done; `compositor.rs` `new_surface` registers them.

---

### Task 1: Clone the smithay fork locally

**Files:** new clone outside the atlaswm repo.

- [ ] **Step 1: Clone + checkout the fork base**

```bash
git clone https://github.com/elfangor/smithay ~/src/repo/smithay-fork
cd ~/src/repo/smithay-fork
git checkout v0.7.0-atlas   # must be at 3f741a933 (the xwm commit)
git log --oneline -1        # expect: 3f741a93 xwm: ignore stale UnmapNotify ...
```

- [ ] **Step 2: Verify it builds as-is**

Run: `cd ~/src/repo/smithay-fork && cargo check` (a plain cargo check of the smithay crate; may need system deps — if it fails on deps, defer the build check to Task 4 via the atlaswm flake).
Expected: compiles (this is the known-good base).

---

### Task 2: Fork — stop the early release signal in `merge_into`

**Files:** Modify `~/src/repo/smithay-fork/src/wayland/drm_syncobj/mod.rs`.

- [ ] **Step 1: Remove the eager `release_point.signal()`**

Replace the `merge_into` body:

```rust
    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        if self.acquire_point.is_some() && self.release_point.is_some() {
            if let Some(release_point) = &into.release_point {
                if let Err(err) = release_point.signal() {
                    tracing::error!("Failed to signal syncobj release point: {}", err);
                }
            }
            into.acquire_point = self.acquire_point;
            into.release_point = self.release_point;
        }
    }
```

with:

```rust
    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        if self.acquire_point.is_some() && self.release_point.is_some() {
            // atlas fork: do NOT signal the previous buffer's release here.
            // Upstream signals `into.release_point` on THIS commit — before the
            // compositor has finished reading the previous buffer — so the client
            // reuses it mid-GL-read (nvidia explicit-sync tearing/flicker). The
            // compositor signals the release when its render that sampled the
            // buffer completes; see atlaswm's release tracker (import_sync_file +
            // the render out-fence). Superseded/destroyed buffers are signalled by
            // the compositor (immediately) / the destruction_hook respectively.
            into.acquire_point = self.acquire_point;
            into.release_point = self.release_point;
        }
    }
```

- [ ] **Step 2: Commit the fork change**

```bash
cd ~/src/repo/smithay-fork
git add src/wayland/drm_syncobj/mod.rs
git commit -m "drm_syncobj: don't signal release on commit (compositor signals on render-done)"
```

---

### Task 3: ~~Fork — add `DrmSyncPoint::import_sync_file`~~ — DROPPED (tier B)

**Not needed.** During implementation, tier A (kernel fence-import) was ruled out: `drm-0.14.1` / `drm-ffi-0.9.1` `fd_to_handle` hardcodes `handle: 0`, which the kernel rejects for `IMPORT_SYNC_FILE` (needs the target handle on input) → the safe API can't import a fence into the release point, and a raw ioctl is too fragile for this zone. Tier B (event-driven `signal()` gated on the render fence fd, done entirely in atlaswm) achieves the same result. So the **fork's only change is Task 2** (the `merge_into` one-liner) — already committed as `9493e1bb9`. `DrmSyncPoint::signal()` (existing) + `SyncPoint::export()` (existing, pollable fd) are all the atlaswm side needs.

---

### Task 4: Push the fork + repoint atlaswm

**Files:** Modify `atlaswm/Cargo.toml`, `atlaswm/flake.nix`.

- [x] **Step 1: User pushes the fork (needs GitHub auth)** — pushed, HEAD `c60d6e8e7`.

Ask the user to run (in `~/src/repo/smithay-fork`): `! git push origin v0.7.0-atlas`
Then capture the new HEAD sha: `git -C ~/src/repo/smithay-fork rev-parse HEAD`

- [x] **Step 2: Bump the rev in atlaswm Cargo.toml** — done (`c60d6e8e7`).

In `Cargo.toml`, change the `[patch.crates-io]` smithay `rev = "3f741a93..."` to the new fork HEAD sha.

- [x] **Step 3: Fix the flake outputHash** — `sha256-4pY16ZwntLevDZCrOUTPJgnROiiZsufI+YecwQvxzA4=`.

Run `nix develop -c cargo check` once; nix will fail with a hash mismatch and print the correct `sha256`. Paste that into `flake.nix`'s `cargoLock.outputHashes."smithay-0.7.0"`. Re-run `nix develop -c cargo check` — expect it to fetch the new fork and compile (with the not-yet-wired atlaswm side still using the old release model → that's fine at this point).

---

### Task 5: atlaswm — record the render out-fence per output ✅ DONE

> **Revised to per-output** (see Architecture / spec): `WaylandSurfaceRenderElement` exposes no `WlSurface`, so a frame's sampled surfaces can't be enumerated. Keyed by output instead — correct (an output's renders are vblank-serialized) and needs no element→surface mapping.

**Files:** `atlaswm/src/state.rs`, `atlaswm/src/backend/drm/mod.rs`.

- [x] **State fields** — `last_render_fence: HashMap<OutputId, SyncPoint>`, `surface_release: HashMap<WlSurface, SurfaceReleaseState>`, `deferred_releases: Vec<(DrmSyncPoint, Vec<SyncPoint>)>` + the `SurfaceReleaseState { incoming, current }` struct.
- [x] **Record the fence** — in `render_surface`, take `PrimaryPlaneElement::Swapchain(e).sync` after `render_frame` and `last_render_fence.insert(output_id, fence)` for **every successful render**. (First cut gated this on `presented`; corrected after the 2026-07-16 TTY run — a failed `queue_frame` (VT-switch pause) still means the GPU sampled the buffers, so skipping the fence would signal their release mid-read. The fence reaches on GPU completion, independent of the flip; the drain therefore runs on vblank **and** at the top of `render_surface` so a flip-less frame can't strand a release.)
- [x] **Teardown** — `teardown_camera` clears the output's fence (a torn-down GPU's fence never signals; a lingering entry would gate releases forever).
- [x] Builds.

---

### Task 6: atlaswm — signal the release on buffer replacement ✅ DONE

**Files:** `atlaswm/src/handlers/syncobj.rs`, `compositor.rs` (`new_surface` → `register_syncobj_hooks`), `handlers/mod.rs`.

- [x] **Capture the replaced buffer (blocker-safe).** `release_pre_commit` enqueues the release `pending()` carries this commit (`Some` when acquire+release present — mirroring `merge_into`'s fire condition — else `None` placeholder) into a per-surface FIFO. `release_post_commit` (apply time, after `merge_into`) pops it and, via the `current` mirror, yields the buffer just superseded. FIFO + placeholders keep it aligned 1:1 with apply order even when the acquire blocker defers several commits.
- [x] **Signal gated on render-done.** `signal_release_when_read` collects all outputs' un-reached render fences; none → `signal()` now (anti-freeze); else push to `deferred_releases`. `drain_deferred_releases` (called from `frame_finished` on every vblank) signals each once its specific captured fences all reach.
- [x] **Anti-freeze.** No-fence/all-reached → immediate; deferred → drained at the fence's own vblank; `release_destroy` signals un-applied queued releases; smithay's `destruction_hook` covers the current buffer.
- [x] **Verified:** `cargo check` + `cargo clippy --workspace` clean + `cargo test --workspace` (422) green.

---

### Task 7: TTY validation (the DRM protocol — user-driven, one change at a time)

- [ ] **Step 1: Iterate on a TTY via `scripts/test-drm.sh`, reading `session.log`**

NOT a blind relogin. Per session:
- Confirm no new EGL/DRM errors in `session.log` at startup (no `import_sync_file` errors, no syncobj errors).
- Launch Discord native-Wayland (default, GPU on). **Type in a busy channel** — confirm the text flicker is **gone**.
- Confirm **no client stall/freeze**: Discord stays responsive, no "waiting for buffer" hangs, no growing latency (the anti-freeze branch works).
- Confirm no regression on other GPU clients (Firefox native-Wayland, terminals).
- If anything regresses mid-iteration: revert to `discord --ozone-platform=x11` and re-examine.

- [ ] **Step 2: Record the outcome**

On success: `docs/history.md` entry + flip the memory to validated. On a stall/regression: capture `session.log`, revert, re-analyze (systematic-debugging).

---

### Task 8: Upstream to smithay

- [ ] **Step 1: Write up the issue/PR**

File a smithay issue (+ PR if feasible): `DrmSyncobjCachedState::merge_into` signals the release point on the next commit, before the compositor finishes reading the previous buffer → tearing on explicit-sync clients under buffer churn (nvidia). Reference Hyprland #9807/#9774. Propose: don't signal on commit; provide `DrmSyncPoint::import_sync_file` so compositors tie release to render completion. Once upstream lands it, drop the fork patch.

---

## Self-review
- **Spec coverage:** fork stop-early-signal (Task 2, done) + rev/hash bump (Task 4, done) + per-**output** fence tracking (Task 5, done) + capture-and-signal-on-replacement with anti-freeze fallback (Task 6, done) + TTY validation (Task 7, pending — user) + upstream (Task 8, pending). Task 3 dropped (tier B needs no fork method). ✓
- **Resolved soft spot:** the original "get the `WlSurface` set from the rendered element list" was found **impossible** (`WaylandSurfaceRenderElement` exposes no surface) — hence the per-output pivot, which sidesteps it entirely. Correct because an output's renders are vblank-serialized, so gating a replaced buffer on all outputs' newest fences covers every read of it.
- **Anti-freeze invariant:** immediate-signal for the no-fence / all-reached cases; deferred releases drain at their fence's own vblank (`frame_finished`); `release_destroy` signals un-applied queued releases; smithay's `destruction_hook` covers the current buffer; `teardown_camera` clears a dead output's fence. Every path signals.
- **Not unit-tested:** the logic lives in the Smithay-coupled shell (DRM commit/render path), not the pure `atlas-layout` crate — acceptance is Task 7 (daily-use TTY validation), per the project's testing strategy.
