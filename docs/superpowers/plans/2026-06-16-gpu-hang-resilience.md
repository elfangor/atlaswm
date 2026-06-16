# DRM GPU-hang Resilience Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When the GPU stops rendering (sustained `render_frame`/`queue_frame` failure, as after an nvidia Xid fault), exit the compositor cleanly to greetd instead of holding a silently-broken frozen session.

**Architecture:** A pure, unit-tested global `GpuHealth` failure-streak tracker. `render_surface` feeds it a per-frame success/failure signal; after >5 s of continuous failure with no successful present anywhere, it logs the cause and calls the existing `AtlasState::shutdown()` (the `Mod+Shift+E` clean-exit path). DRM-only; winit never touches it. Does NOT un-wedge the GPU (a reboot is still needed for an Xid 62) — recovery posture, not prevention.

**Tech Stack:** Rust, Smithay 0.7, the DRM backend. Build/check/test ONLY via `nix develop -c cargo <cmd>`. NEVER run `cargo fmt`. Commit directly to `master`. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Reference:** spec at `docs/superpowers/specs/2026-06-16-gpu-hang-resilience-design.md`.

---

## File Structure

- **Create** `atlaswm/src/backend/drm/gpu_health.rs` — the pure `GpuHealth` failure-streak tracker + its unit tests. One responsibility, no I/O. (Task 1)
- **Modify** `atlaswm/src/backend/drm/mod.rs` — declare/re-export the module, the `GPU_GIVE_UP` constant, the `render_ok` split in `render_surface` + the end-of-`render_surface` health check / clean exit, and the VT-resume `reset()`. (Tasks 1 & 2)
- **Modify** `atlaswm/src/state.rs` — the `gpu_health` field + its init. (Task 2)

---

### Task 1: Pure `GpuHealth` failure-streak tracker

**Files:**
- Create: `atlaswm/src/backend/drm/gpu_health.rs`
- Modify: `atlaswm/src/backend/drm/mod.rs` (add `mod gpu_health;`)
- Test: inline `#[cfg(test)] mod tests` in `gpu_health.rs`

Nothing wires it yet (that's Task 2), so the items are unused in the non-test build and need a temporary module-level `#![allow(dead_code)]` (Task 2 removes it). This mirrors how `render_state.rs` was introduced.

- [ ] **Step 1: Create `atlaswm/src/backend/drm/gpu_health.rs` with this exact content:**

```rust
//! GPU-hang resilience for the DRM backend.
//!
//! Tracks whether rendering is succeeding. When the GPU wedges (e.g. an nvidia
//! Xid firmware fault → every `render_frame` fails), atlaswm would otherwise
//! hold a silently-broken, frozen session indefinitely. This pure tracker lets
//! `render_surface` notice a sustained render-failure streak and exit cleanly
//! to the login manager instead.
//!
//! Global (one per compositor), not per-surface: ANY successful present clears
//! the streak, so a single failing connector never triggers an exit — only a
//! GPU-wide wedge (no render succeeds anywhere for the whole window) does.
//!
//! Transitions are pure (time in, bool out), so they are unit-tested here; the
//! call site only turns the returned bool into a `shutdown()`.

// Removed in Task 2 once the tracker is wired into the render loop.
#![allow(dead_code)]

use std::time::Duration;

/// Render-health tracker. `failing_since` holds the elapsed-time stamp of the
/// first failure in the current uninterrupted streak (`None` = healthy).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuHealth {
    failing_since: Option<Duration>,
}

impl GpuHealth {
    pub fn new() -> Self {
        Self { failing_since: None }
    }

    /// A render succeeded — the GPU is alive; clear any failure streak.
    pub fn record_success(&mut self) {
        self.failing_since = None;
    }

    /// Forget any failure streak (used on VT-resume, where a stray render on a
    /// paused device may have failed). Same effect as a success.
    pub fn reset(&mut self) {
        self.failing_since = None;
    }

    /// A render failed at `now` (elapsed since start). Returns `true` when the
    /// failure streak has lasted longer than `give_up_after` — the GPU looks
    /// unrecoverable and the caller should exit. The first failure of a streak
    /// starts the clock and returns `false`.
    pub fn record_failure(&mut self, now: Duration, give_up_after: Duration) -> bool {
        let since = *self.failing_since.get_or_insert(now);
        now.saturating_sub(since) > give_up_after
    }
}

#[cfg(test)]
mod tests {
    use super::GpuHealth;
    use std::time::Duration;

    const GIVE_UP: Duration = Duration::from_secs(5);
    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn default_is_healthy() {
        assert_eq!(GpuHealth::default(), GpuHealth::new());
        assert_eq!(GpuHealth::new().failing_since, None);
    }

    #[test]
    fn first_failure_starts_clock_and_does_not_give_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP), "first failure must not give up");
    }

    #[test]
    fn failure_within_window_does_not_give_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        assert!(!h.record_failure(s(104), GIVE_UP), "4s < 5s window");
    }

    #[test]
    fn failure_past_window_gives_up() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        assert!(h.record_failure(s(106), GIVE_UP), "6s > 5s window -> give up");
    }

    #[test]
    fn success_resets_the_streak() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP)); // clock starts at 100
        h.record_success();
        // A new failure starts a fresh clock at 104, so 104..108 is only 4s.
        assert!(!h.record_failure(s(104), GIVE_UP));
        assert!(!h.record_failure(s(108), GIVE_UP), "streak restarted at 104");
        assert!(h.record_failure(s(110), GIVE_UP), "now 6s since 104 -> give up");
    }

    #[test]
    fn reset_clears_the_streak() {
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP));
        h.reset();
        assert!(!h.record_failure(s(110), GIVE_UP), "reset cleared -> clock restarts at 110");
    }

    #[test]
    fn an_empty_frame_success_keeps_it_healthy() {
        // record_success is what an empty (no-damage) frame calls.
        let mut h = GpuHealth::new();
        assert!(!h.record_failure(s(100), GIVE_UP));
        h.record_success();
        assert_eq!(h.failing_since, None);
    }
}
```

- [ ] **Step 2: Declare the module in `mod.rs`**

In `atlaswm/src/backend/drm/mod.rs`, find the existing `mod render_state;` line (near the top, just after `use std::path::Path;`). Add the new module declaration on the next line:

```rust
mod render_state;
mod gpu_health;
```

- [ ] **Step 3: Run the new tests**

Run: `nix develop -c cargo test -p atlaswm gpu_health`
Expected: the 7 `gpu_health::tests::*` tests PASS.

- [ ] **Step 4: Gate (all green)**

- `nix develop -c cargo build` → clean (the `#![allow(dead_code)]` suppresses the unused-item warnings for the not-yet-wired tracker).
- `nix develop -c cargo clippy --workspace --all-targets` → clean, no warnings.
- `nix develop -c cargo test --workspace` → all pass (prior count + 7 new). Note the counts.

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/backend/drm/gpu_health.rs atlaswm/src/backend/drm/mod.rs
git commit -m "$(cat <<'EOF'
feat: pure GpuHealth render-failure-streak tracker (DRM)

A global, unit-tested tracker: any successful present clears the streak;
record_failure returns true once failures persist past a window. Wired
into the render loop in the next commit (hence the temporary allow).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: Wire `GpuHealth` into the render loop + clean exit

**Files:**
- Modify: `atlaswm/src/backend/drm/gpu_health.rs` (drop the temporary allow)
- Modify: `atlaswm/src/backend/drm/mod.rs` (re-export, const, `render_ok` split, end-of-`render_surface` check, VT-resume reset)
- Modify: `atlaswm/src/state.rs` (field + init)

- [ ] **Step 1: Remove the temporary allow**

In `atlaswm/src/backend/drm/gpu_health.rs`, delete these two lines near the top:

```rust
// Removed in Task 2 once the tracker is wired into the render loop.
#![allow(dead_code)]
```

- [ ] **Step 2: Re-export `GpuHealth` and add the threshold constant**

In `atlaswm/src/backend/drm/mod.rs`, just below the `mod gpu_health;` line you added in Task 1, re-export the type so `state.rs` can name the field:

```rust
mod render_state;
mod gpu_health;
pub(crate) use gpu_health::GpuHealth;
```

Then add the threshold constant near the existing `const CLEAR_COLOR` (search for `const CLEAR_COLOR`), right after it:

```rust
/// How long rendering may fail continuously (no successful present anywhere)
/// before atlaswm concludes the GPU is unrecoverable and exits to greetd. Long
/// enough to ride out a transient (mode-set / hotplug / VT round-trip), short
/// enough that a real wedge ends the opaque freeze fast.
const GPU_GIVE_UP: std::time::Duration = std::time::Duration::from_secs(5);
```

- [ ] **Step 3: Add the `gpu_health` field to `AtlasState`**

In `atlaswm/src/state.rs`, find the `pub screencopy_pending: Vec<crate::screencopy::PendingScreencopy>,` field declaration (around line 315). Add the new field right after it:

```rust
    pub screencopy_pending: Vec<crate::screencopy::PendingScreencopy>,
    /// GPU-hang resilience tracker (DRM only; inert under winit). When rendering
    /// fails continuously the compositor exits cleanly to greetd.
    pub gpu_health: crate::backend::drm::GpuHealth,
```

Then find the field initializer `screencopy_pending: Vec::new(),` in `AtlasState::new` (around line 587). Add the init right after it:

```rust
            screencopy_pending: Vec::new(),
            gpu_health: crate::backend::drm::GpuHealth::new(),
```

- [ ] **Step 4: Split out `render_ok` in `render_surface`**

In `atlaswm/src/backend/drm/mod.rs`, find the `let presented = match surface.compositor.render_frame(` block in `render_surface` (it ends with `surface.render_state.on_present(presented);`). Replace the whole block:

```rust
    let presented = match surface.compositor.render_frame(
        &mut device.renderer,
        &elements,
        CLEAR_COLOR,
        FrameFlags::DEFAULT,
    ) {
        Ok(render_result) => {
            if !render_result.is_empty {
                // Non-empty: queue the frame for scan-out. The `DrmEvent::VBlank`
                // → `frame_finished` re-renders only if something was scheduled
                // mid-flight (the state machine), so there is no idle poll (#22).
                // A failed queue means no flip and no vblank, so treat it as
                // not-presented → `Idle` and let a later `schedule_render` retry.
                match surface.compositor.queue_frame(()) {
                    Ok(()) => true,
                    Err(err) => {
                        tracing::warn!(?node, ?crtc, "queue_frame failed: {err}");
                        false
                    }
                }
            } else {
                // Empty (no damage): nothing queued, no vblank will fire. Go
                // Idle; the next `schedule_render` re-arms a single render. This
                // deletes the old ~60 Hz idle Timer re-arm (#22).
                false
            }
        }
        Err(err) => {
            tracing::warn!(?node, ?crtc, "render_frame failed: {err}");
            false
        }
    };
    surface.render_state.on_present(presented);
```

with (note the tuple `(presented, render_ok)` — an empty frame is `presented=false` but a render SUCCESS):

```rust
    let (presented, render_ok) = match surface.compositor.render_frame(
        &mut device.renderer,
        &elements,
        CLEAR_COLOR,
        FrameFlags::DEFAULT,
    ) {
        Ok(render_result) => {
            if !render_result.is_empty {
                // Non-empty: queue the frame for scan-out. The `DrmEvent::VBlank`
                // → `frame_finished` re-renders only if something was scheduled
                // mid-flight (the state machine), so there is no idle poll (#22).
                // A failed queue means no flip and no vblank, so treat it as
                // not-presented → `Idle` and let a later `schedule_render` retry.
                match surface.compositor.queue_frame(()) {
                    Ok(()) => (true, true),
                    Err(err) => {
                        tracing::warn!(?node, ?crtc, "queue_frame failed: {err}");
                        (false, false)
                    }
                }
            } else {
                // Empty (no damage): nothing queued, no vblank will fire. Go
                // Idle; the next `schedule_render` re-arms a single render. This
                // deletes the old ~60 Hz idle Timer re-arm (#22). The GPU
                // rendered fine, so this is a SUCCESS for health purposes.
                (false, true)
            }
        }
        Err(err) => {
            tracing::warn!(?node, ?crtc, "render_frame failed: {err}");
            (false, false)
        }
    };
    surface.render_state.on_present(presented);
```

- [ ] **Step 5: Feed the health tracker + exit at the end of `render_surface`**

In `atlaswm/src/backend/drm/mod.rs`, find the END of `render_surface` — it currently finishes with:

```rust
    state.space.refresh();
    state.popups.cleanup();
    let _ = state.display_handle.flush_clients();
}
```

Replace that with (the `&mut backend` borrow for the renderer/surface has ended by here, so `state.gpu_health` and `state.shutdown()` are reachable; `render_ok` is the bool captured in Step 4):

```rust
    state.space.refresh();
    state.popups.cleanup();
    let _ = state.display_handle.flush_clients();

    // GPU-hang resilience: an errored render (or a failed queue) is a failure;
    // an empty or presented frame is a success. If rendering has failed
    // continuously past the window the GPU is wedged (e.g. an nvidia Xid fault)
    // — staying up just yields an opaque frozen session, so exit cleanly to
    // greetd (releases DRM master + logs the cause). This does NOT recover the
    // GPU; a reboot is still needed.
    if render_ok {
        state.gpu_health.record_success();
    } else if state
        .gpu_health
        .record_failure(state.start_time.elapsed(), GPU_GIVE_UP)
    {
        tracing::error!(
            "GPU appears unrecoverable: rendering has failed continuously for over {}s \
             — exiting to the login manager. Most likely an nvidia Xid GPU fault (check \
             `journalctl -k` for 'Xid'); the GPU needs a reboot.",
            GPU_GIVE_UP.as_secs()
        );
        state.shutdown();
    }
}
```

- [ ] **Step 6: Reset health on VT-resume**

In `atlaswm/src/backend/drm/mod.rs`, in the `SessionEvent::ActivateSession` arm of `init_drm`, find the tail:

```rust
                // The `&mut backend` borrow above has ended; reschedule every
                // surface (restarts the render loop after the VT switch).
                data.schedule_render();
```

Replace it with:

```rust
                // The `&mut backend` borrow above has ended; forget any
                // failure streak that accrued while the device was paused, then
                // reschedule every surface (restarts the render loop).
                data.gpu_health.reset();
                data.schedule_render();
```

- [ ] **Step 7: Gate (all green)**

- `nix develop -c cargo build` → clean, no warnings (the `allow(dead_code)` is gone and everything is wired; no "field never read" / unused).
- `nix develop -c cargo clippy --workspace --all-targets` → clean.
- `nix develop -c cargo test --workspace` → all pass (same count as after Task 1 — no new tests). Note the count.

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/backend/drm/ atlaswm/src/state.rs
git commit -m "$(cat <<'EOF'
feat: DRM GPU-hang resilience — clean exit on sustained render failure

render_surface feeds a global GpuHealth tracker (empty/presented frame =
success, render_frame/queue_frame error = failure). After >5s of
continuous failure with no successful present anywhere — a wedged GPU,
e.g. an nvidia Xid fault — log the cause and shutdown() cleanly to greetd
instead of holding an opaque frozen session. Resets on VT-resume. Does
not un-wedge the GPU (a reboot is still needed); recovery, not prevention.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Self-Review

**1. Spec coverage:** pure tracker + tests (Task 1); global semantics (doc + `record_success` clears) ✓; 5 s `GPU_GIVE_UP` const (T2 S2) ✓; `render_ok` split with the empty-frame-is-success rule (T2 S4, matches the spec table) ✓; end-of-`render_surface` check + `shutdown()` (T2 S5) ✓; VT-resume `reset()` (T2 S6) ✓; field + init (T2 S3) ✓; DRM-only/winit-inert (field only fed from `render_surface`) ✓. No spec item uncovered.

**2. Placeholder scan:** no TBD/TODO; every code step has complete code + exact anchors.

**3. Type consistency:** `GpuHealth::{new, record_success, record_failure(now, give_up_after) -> bool, reset}` are named identically in Task 1 and used the same way in Task 2; `GPU_GIVE_UP: std::time::Duration`; the field is `gpu_health` everywhere; `(presented, render_ok)` tuple consumed correctly (`presented` → `on_present` + frame-callback gate unchanged, `render_ok` → health).

## Acceptance (mostly automated; one hardware-gated, safe)

- Unit + build/clippy gates are in each task.
- **Hardware-gated, can't simulate:** that a real GPU hang triggers the exit. The logic is unit-tested; the live path only fires on >5 s of continuous real failure, and the worst case of a false trigger is a clean exit-to-greetd (recoverable), never a crash. The next time an Xid fault occurs, the expected outcome is: the session drops to greetd within ~5 s and `session.log` shows the "GPU appears unrecoverable" error (instead of a multi-minute opaque freeze).
