# Explicit-sync release-fence timing — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans (this is a high-risk DRM/EGL change validated on a TTY; execute inline with checkpoints, NOT unattended). Steps use `- [ ]`.

**Goal:** Fix the intermittent Discord native-Wayland text-flicker by signalling the `linux-drm-syncobj` **release** fence when atlaswm has finished reading a buffer (render completion), not on the next commit (smithay's early release).

**Architecture:** (1) fork `elfangor/smithay@v0.7.0-atlas`: stop the early `merge_into` release signal + add `DrmSyncPoint::import_sync_file`. (2) atlaswm: track, per surface, the render out-fence of the last frame that sampled its buffer; on buffer replacement signal the old buffer's release point with that fence (or immediately if the buffer was never rendered — supersession). Tier A (import the render fence) per the spec.

**Tech Stack:** Rust, smithay 0.7 fork (git patch + flake outputHash), `linux-drm-syncobj-v1`, DRM/EGL. Build via `nix develop`.

**Spec:** `docs/superpowers/specs/2026-07-16-explicit-sync-release-timing-design.md`.

**⚠️ Risk / invariants (read first):**
- **Lockout-adjacent DRM/EGL.** Validate on a **TTY via `scripts/test-drm.sh`, one change at a time, reading `session.log`** — never a blind rebuild+relogin. Keep `discord --ozone-platform=x11` as the in-loop escape hatch.
- **Never miss a release.** A buffer whose release never signals freezes the client. Every code path (rendered, superseded, off-screen, surface destroyed) must eventually signal. smithay's `destruction_hook` already signals on surface destroy — keep it.

## File structure
- **Fork** `src/wayland/drm_syncobj/mod.rs` — remove early signal in `merge_into`.
- **Fork** `src/wayland/drm_syncobj/sync_point.rs` — add `DrmSyncPoint::import_sync_file`.
- **atlaswm** `Cargo.toml` / `flake.nix` — bump smithay rev + outputHash.
- **atlaswm** `src/state.rs` — `last_read_fence: HashMap<WlSurface, SyncPoint>` (or keyed by surface id).
- **atlaswm** `src/backend/drm/mod.rs` (`render_surface`) — after render, record the render fence for each composited surface.
- **atlaswm** `src/handlers/syncobj.rs` or `compositor.rs` — on commit (buffer replacement), signal the old release point via the tracked fence.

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

### Task 3: Fork — add `DrmSyncPoint::import_sync_file`

**Files:** Modify `~/src/repo/smithay-fork/src/wayland/drm_syncobj/sync_point.rs`.

- [ ] **Step 1: Add the import method (mirror of `export_sync_file`)**

Inside `impl DrmSyncPoint`, next to `export_sync_file` (which does timeline→temp-binary transfer → `syncobj_to_fd`), add the reverse:

```rust
    /// Import a native fence fd into this sync point: the timeline point signals
    /// when `fd`'s fence fires. Mirror of `export_sync_file` (fd → temp binary
    /// syncobj → transfer into this timeline point). Used by the compositor to
    /// tie a buffer's release to the render that read it.
    pub fn import_sync_file(&self, fd: std::os::unix::io::BorrowedFd<'_>) -> io::Result<()> {
        let ctx = self.timeline.0.dev_ctx.lock().unwrap();
        let device = ctx
            .device
            .upgrade()
            .ok_or::<io::Error>(io::ErrorKind::InvalidInput.into())?;
        let syncobj = device.create_syncobj(false)?;
        let res = (|| {
            device.syncobj_import_sync_file(syncobj, fd)?;
            device.syncobj_timeline_transfer(syncobj, ctx.syncobj, 0, self.point)
        })();
        let _ = device.destroy_syncobj(syncobj);
        res
    }
```

- [ ] **Step 2: Confirm the device method name**

The exact `device.syncobj_import_sync_file` name/signature comes from the `drm` crate's `control::Device` (same trait providing `syncobj_to_fd` / `syncobj_timeline_transfer` used by `export_sync_file`). If the name differs (e.g. `syncobj_fd_to_handle` + import), adjust to whatever `export_sync_file`'s counterpart is. Grep: `grep -rn "fn syncobj_import\|fn syncobj_fd_to_handle\|syncobj_export_sync_file" ~/.cargo/registry/src/*/drm-*/src`.

- [ ] **Step 3: Build the fork (isolate this change)**

Run: `cd ~/src/repo/smithay-fork && cargo build -p smithay 2>&1 | tail -20`
Expected: compiles. Fix any signature mismatch on `import_sync_file` here (this is the one genuinely-uncertain fork line).

- [ ] **Step 4: Commit**

```bash
cd ~/src/repo/smithay-fork
git add src/wayland/drm_syncobj/sync_point.rs
git commit -m "drm_syncobj: add DrmSyncPoint::import_sync_file (mirror of export_sync_file)"
```

---

### Task 4: Push the fork + repoint atlaswm

**Files:** Modify `atlaswm/Cargo.toml`, `atlaswm/flake.nix`.

- [ ] **Step 1: User pushes the fork (needs GitHub auth)**

Ask the user to run (in `~/src/repo/smithay-fork`): `! git push origin v0.7.0-atlas`
Then capture the new HEAD sha: `git -C ~/src/repo/smithay-fork rev-parse HEAD`

- [ ] **Step 2: Bump the rev in atlaswm Cargo.toml**

In `Cargo.toml`, change the `[patch.crates-io]` smithay `rev = "3f741a93..."` to the new fork HEAD sha.

- [ ] **Step 3: Fix the flake outputHash**

Run `nix develop -c cargo check` once; nix will fail with a hash mismatch and print the correct `sha256`. Paste that into `flake.nix`'s `cargoLock.outputHashes."smithay-0.7.0"`. Re-run `nix develop -c cargo check` — expect it to fetch the new fork and compile (with the not-yet-wired atlaswm side still using the old release model → that's fine at this point).

---

### Task 5: atlaswm — record the render out-fence per composited surface

**Files:** Modify `atlaswm/src/state.rs` (new field), `atlaswm/src/backend/drm/mod.rs` (`render_surface`).

- [ ] **Step 1: Add the tracker field**

In `AtlasState`: `pub last_read_fence: std::collections::HashMap<WlSurface, smithay::backend::renderer::sync::SyncPoint>,` (init `HashMap::new()`). Keyed by the surface whose buffer was sampled; value = the render's out-fence.

- [ ] **Step 2: After `render_frame`, record the fence for each composited surface**

In `render_surface`, `render_frame` returns `RenderFrameResult` with `sync: Option<(SyncPoint, Option<Arc<OwnedFd>>)>`. After a successful render, for each surface composited in THIS frame's `elements`, store the render `SyncPoint` (the `.0`) into `last_read_fence`. Enumerate the surfaces from the element list atlaswm built (`output_elements` → the `WaylandSurfaceRenderElement`s wrap surfaces) — confirm the smithay API to get the `WlSurface` from the element (or track the surface set alongside the element list when building it). A surface with no syncobj release point is harmless to record (it just never gets imported into).

- [ ] **Step 3: Build**

Run: `nix develop -c cargo check` — expect compile. (No behaviour change yet; the map is populated but not consumed.)

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/backend/drm/mod.rs
git commit -m "$(printf 'perf(drm): track per-surface render out-fence for explicit-sync release\n\nCo-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>')"
```

---

### Task 6: atlaswm — signal the release on buffer replacement

**Files:** Modify `atlaswm/src/handlers/syncobj.rs` (or a commit hook in `compositor.rs`).

- [ ] **Step 1: On commit, signal the OLD buffer's release with the tracked fence**

Add a hook (pre-commit, alongside the existing acquire blocker, OR a post-commit) that fires when a surface commits a new buffer while it has a `DrmSyncobjCachedState` release point on the CURRENT (old) buffer. At that point:
- Read the OLD buffer's `current().release_point` BEFORE it's overwritten by the merge.
- If `last_read_fence` has a fence for this surface: export it to an fd (`fence.export()`) and `old_release_point.import_sync_file(fd)` — the old buffer's release fires when that render completes. Then drop the stale fence entry.
- Else (never rendered — superseded, or off-screen): `old_release_point.signal()` immediately (the compositor never read it, so it's free now). **This branch is the anti-freeze guardrail — it must always run when there's no fence.**
- If `fence.export()` returns `None` (fence already CPU-signalled / no native fence): `old_release_point.signal()` immediately (render already done).

- [ ] **Step 2: Build + full workspace test + clippy**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace`
Expected: PASS, clippy clean.

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/handlers/syncobj.rs
git commit -m "$(printf 'fix(syncobj): signal explicit-sync release on render-done, not commit\n\nCo-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>')"
```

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
- **Spec coverage:** fork stop-early-signal (Task 2) + import_sync_file (Task 3) + rev/hash bump (Task 4) + per-surface fence tracking (Task 5) + release-on-replacement with anti-freeze fallback (Task 6) + TTY validation (Task 7) + upstream (Task 8). ✓
- **Known soft spots (flagged, not hidden):** (a) exact `syncobj_import_sync_file` device method name — resolved in Task 3 Step 2/3; (b) getting the `WlSurface` set from the rendered element list — resolved in Task 5 Step 2 (enumerate from `output_elements` or track alongside). Both are existing-codebase integration points, not design gaps.
- **Anti-freeze invariant:** Task 6 Step 1 has explicit immediate-signal branches for the no-fence / superseded / already-done cases; smithay's `destruction_hook` covers surface destroy. Every path signals.
