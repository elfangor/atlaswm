# Commit-driven Render Scheduling Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Render only when on-screen pixels actually change — replace the DRM backend's ~60 Hz idle-poll `Timer` (#22) and winit's unconditional `request_redraw` (#23) with a `schedule_render()` mechanism driven by the events that change pixels.

**Architecture:** A single `AtlasState::schedule_render()` ("the screen may have changed; ensure a render happens"). DRM gets a per-crtc `RenderState { Idle, Queued, WaitingForVblank { pending } }` machine: `schedule_render` arms an immediate calloop timer when `Idle`, sets `pending` while a flip is in flight, and coalesces everything else; empty frames go `Idle` (deleting the poll). winit's `schedule_render` is just `request_redraw()` (winit coalesces redraw requests). `schedule_render()` is called from the handful of choke points that mutate the rendered element set: `sync_layout`, the `commit` handler, `process_input_event`, `handle_action`, `cursor_image`, and the screencopy `copy` handler.

**Tech Stack:** Rust, Smithay 0.7, calloop 0.14 (`Timer::immediate()`), winit + DRM backends. Build/check/test ONLY via `nix develop -c cargo <cmd>`. NEVER run `cargo fmt`. Commit directly to `master`. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Reference:** spec at `docs/superpowers/specs/2026-06-16-render-scheduling-design.md`.

---

## File Structure

- **Create** `atlaswm/src/backend/drm/render_state.rs` — the pure per-crtc `RenderState` state machine + its unit tests. One responsibility: the Idle/Queued/WaitingForVblank transition logic, with no I/O so it is fully testable. (Task 1)
- **Modify** `atlaswm/src/backend/drm/mod.rs` — declare + use the module, add `RenderState` to `SurfaceData`, add `pub(crate) fn schedule_render`, rewrite `render_surface`'s tail + `frame_finished`, remove the 16 ms poll + the startup `insert_idle`, and adjust the VT-resume handler. (Tasks 1 & 2)
- **Modify** `atlaswm/src/state.rs` — add `AtlasState::schedule_render(&mut self)` (the backend-dispatching entry point) and call it at the end of `sync_layout`. (Task 2)
- **Modify** `atlaswm/src/handlers/compositor.rs` — `schedule_render()` at the end of `commit`. (Task 2)
- **Modify** `atlaswm/src/input.rs` — `schedule_render()` at the end of `process_input_event` and `handle_action`. (Task 2)
- **Modify** `atlaswm/src/handlers/mod.rs` — `schedule_render()` in `cursor_image`. (Task 2)
- **Modify** `atlaswm/src/screencopy.rs` — `schedule_render()` after parking a capture (keeps a screen-share live on a static desktop). (Task 2)
- **Modify** `atlaswm/src/winit.rs` — drop the trailing unconditional `request_redraw()`, add an initial `schedule_render()` so the first frame paints. (Task 3)
- **Modify** `CLAUDE.md` — record the shipped milestone. (Task 4)

---

### Task 1: Pure `RenderState` state machine

**Files:**
- Create: `atlaswm/src/backend/drm/render_state.rs`
- Modify: `atlaswm/src/backend/drm/mod.rs` (add `mod render_state;`)
- Test: inline `#[cfg(test)] mod tests` in `render_state.rs`

This task lands the pure logic only — nothing wires it yet, so the items are unused in the (non-test) binary build and need a temporary `#![allow(dead_code)]` (removed in Task 2, where everything gets wired). The tests exercise every transition.

- [ ] **Step 1: Write the module with the state machine and its failing tests**

Create `atlaswm/src/backend/drm/render_state.rs`:

```rust
//! Per-crtc render scheduling state for the DRM backend.
//!
//! Replaces the old ~60 Hz idle `Timer` poll (#22) with a commit-driven
//! machine: a render is *scheduled* by the events that change pixels
//! (`AtlasState::schedule_render`), runs once, then the surface goes idle
//! until the next schedule. `WaitingForVblank` tracks an in-flight page flip
//! so a schedule arriving mid-flight coalesces into a single re-render on the
//! next vblank — `render_frame` is never called while a flip is in flight.
//!
//! The transitions are pure (no I/O), so they are unit-tested here; the
//! `render_surface` / `frame_finished` / `schedule_render` call sites in
//! `mod.rs` only translate the returned booleans into calloop/DRM calls.

// Removed in Task 2 once the machine is wired into the render loop.
#![allow(dead_code)]

/// The render lifecycle of one crtc surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderState {
    /// Nothing scheduled, no flip in flight. The steady idle state.
    #[default]
    Idle,
    /// A render has been requested (an immediate timer is armed) but has not
    /// run yet. Coalesces repeated `schedule_render` calls.
    Queued,
    /// A frame was queued for scan-out; a vblank is pending. `pending` records
    /// whether a `schedule_render` arrived while the flip was in flight.
    WaitingForVblank { pending: bool },
}

impl RenderState {
    /// A render was requested. Returns `true` if the caller should arm an
    /// immediate timer to run `render_surface` — only on the `Idle -> Queued`
    /// edge. Repeated requests while `Queued` / `WaitingForVblank` coalesce
    /// (no second timer; a flip-in-flight just records `pending`).
    pub fn on_schedule(&mut self) -> bool {
        match *self {
            RenderState::Idle => {
                *self = RenderState::Queued;
                true
            }
            RenderState::Queued => false,
            RenderState::WaitingForVblank { .. } => {
                *self = RenderState::WaitingForVblank { pending: true };
                false
            }
        }
    }

    /// A render just completed. `presented` = a frame was queued for scan-out
    /// (had damage AND `queue_frame` succeeded). A presented frame waits for
    /// its vblank; an empty or failed one returns to `Idle` (no poll re-arm).
    pub fn on_present(&mut self, presented: bool) {
        *self = if presented {
            RenderState::WaitingForVblank { pending: false }
        } else {
            RenderState::Idle
        };
    }

    /// A vblank arrived (the queued frame was scanned out). Returns `true` if a
    /// render was requested while waiting and should run now; the surface moves
    /// to `Queued` for that imminent render. Otherwise it goes `Idle`.
    pub fn on_vblank(&mut self) -> bool {
        match *self {
            RenderState::WaitingForVblank { pending: true } => {
                *self = RenderState::Queued;
                true
            }
            _ => {
                *self = RenderState::Idle;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RenderState;

    #[test]
    fn default_is_idle() {
        assert_eq!(RenderState::default(), RenderState::Idle);
    }

    #[test]
    fn schedule_from_idle_arms_and_queues() {
        let mut s = RenderState::Idle;
        assert!(s.on_schedule(), "idle -> should arm a timer");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn schedule_while_queued_coalesces() {
        let mut s = RenderState::Queued;
        assert!(!s.on_schedule(), "already queued -> no second timer");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn schedule_while_waiting_sets_pending() {
        let mut s = RenderState::WaitingForVblank { pending: false };
        assert!(!s.on_schedule(), "flip in flight -> no timer");
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
    }

    #[test]
    fn schedule_while_waiting_pending_stays_pending() {
        let mut s = RenderState::WaitingForVblank { pending: true };
        assert!(!s.on_schedule());
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
    }

    #[test]
    fn present_nonempty_waits_for_vblank() {
        let mut s = RenderState::Queued;
        s.on_present(true);
        assert_eq!(s, RenderState::WaitingForVblank { pending: false });
    }

    #[test]
    fn present_empty_goes_idle() {
        let mut s = RenderState::Queued;
        s.on_present(false);
        assert_eq!(s, RenderState::Idle, "no damage -> idle, no poll re-arm");
    }

    #[test]
    fn vblank_with_pending_renders_again() {
        let mut s = RenderState::WaitingForVblank { pending: true };
        assert!(s.on_vblank(), "a schedule arrived mid-flight -> render again");
        assert_eq!(s, RenderState::Queued);
    }

    #[test]
    fn vblank_without_pending_goes_idle() {
        let mut s = RenderState::WaitingForVblank { pending: false };
        assert!(!s.on_vblank());
        assert_eq!(s, RenderState::Idle);
    }

    #[test]
    fn full_cycle_idle_to_idle() {
        // schedule -> render(non-empty) -> vblank(no new work) -> idle
        let mut s = RenderState::Idle;
        assert!(s.on_schedule()); // Idle -> Queued (arm)
        s.on_present(true); // Queued -> WaitingForVblank{false}
        assert!(!s.on_vblank()); // -> Idle, no re-render
        assert_eq!(s, RenderState::Idle);
    }

    #[test]
    fn animation_cycle_repeats_on_pending() {
        // a client committing each frame keeps re-rendering at vblank cadence
        let mut s = RenderState::Idle;
        assert!(s.on_schedule()); // arm
        s.on_present(true); // WaitingForVblank{false}
        assert!(!s.on_schedule()); // commit mid-flight -> pending
        assert_eq!(s, RenderState::WaitingForVblank { pending: true });
        assert!(s.on_vblank()); // -> render again (Queued)
        s.on_present(true); // WaitingForVblank{false}
        assert!(!s.on_vblank()); // no further work -> Idle
        assert_eq!(s, RenderState::Idle);
    }
}
```

- [ ] **Step 2: Declare the module**

In `atlaswm/src/backend/drm/mod.rs`, add the module declaration immediately after the file's `use std::path::Path;` line (line 26), so it sits with the other top-level items:

```rust
mod render_state;
```

- [ ] **Step 3: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlaswm render_state`
Expected: the 11 `render_state::tests::*` tests PASS.

- [ ] **Step 4: Gate — build, clippy, full test suite**

Run: `nix develop -c cargo build`
Expected: builds clean (the `#![allow(dead_code)]` suppresses the unused-item warnings for the not-yet-wired machine).

Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: clean (no warnings).

Run: `nix develop -c cargo test --workspace`
Expected: all pass (prior count + 11 new).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/backend/drm/render_state.rs atlaswm/src/backend/drm/mod.rs
git commit -m "$(cat <<'EOF'
feat: pure per-crtc RenderState machine for render scheduling

Idle/Queued/WaitingForVblank{pending} with on_schedule/on_present/
on_vblank transitions, fully unit-tested. Wired into the DRM render
loop in the next commit (hence the temporary allow(dead_code)).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: Wire `schedule_render` into the DRM render loop + all triggers

**Files:**
- Modify: `atlaswm/src/backend/drm/render_state.rs` (drop the temporary allow)
- Modify: `atlaswm/src/backend/drm/mod.rs` (`SurfaceData` field, `schedule_render`, `render_surface` tail, `frame_finished`, remove poll + `insert_idle`, VT-resume)
- Modify: `atlaswm/src/state.rs` (`AtlasState::schedule_render`, call in `sync_layout`)
- Modify: `atlaswm/src/handlers/compositor.rs` (`commit`)
- Modify: `atlaswm/src/input.rs` (`process_input_event`, `handle_action`)
- Modify: `atlaswm/src/handlers/mod.rs` (`cursor_image`)
- Modify: `atlaswm/src/screencopy.rs` (`copy` / `copy_with_damage`)

This is the atomic switch: DRM becomes commit-driven and the triggers fire. After this task, DRM renders once per scheduled change and idles (fixing #22); winit is unchanged in this task (still continuous — its `schedule_render` just adds harmless extra `request_redraw` calls; Task 3 converts it).

- [ ] **Step 1: Remove the temporary allow from the pure module**

In `atlaswm/src/backend/drm/render_state.rs`, delete these two lines (the comment + the inner attribute) near the top:

```rust
// Removed in Task 2 once the machine is wired into the render loop.
#![allow(dead_code)]
```

- [ ] **Step 2: Add the `RenderState` import + the `SurfaceData` field**

In `atlaswm/src/backend/drm/mod.rs`, add the import next to the existing `use crate::AtlasState;` (around line 68):

```rust
use crate::AtlasState;
use render_state::RenderState;
```

Then add the field to `SurfaceData` (currently lines 134–137). Replace:

```rust
pub struct SurfaceData {
    pub compositor: AtlasDrmCompositor,
    pub output_idx: usize,
}
```

with:

```rust
pub struct SurfaceData {
    pub compositor: AtlasDrmCompositor,
    pub output_idx: usize,
    /// Commit-driven render scheduling for this crtc (replaces the old idle
    /// poll). Starts `Idle`; the first frame is armed by the `sync_layout`
    /// in `connector_connected` (which calls `schedule_render`).
    pub render_state: RenderState,
}
```

And initialize it in the `SurfaceData` literal inside `connector_connected` (currently lines 665–671). Replace:

```rust
            device.surfaces.insert(
                crtc,
                SurfaceData {
                    compositor,
                    output_idx,
                },
            );
```

with:

```rust
            device.surfaces.insert(
                crtc,
                SurfaceData {
                    compositor,
                    output_idx,
                    render_state: RenderState::Idle,
                },
            );
```

- [ ] **Step 3: Add the DRM `schedule_render` free function**

In `atlaswm/src/backend/drm/mod.rs`, add this function (place it just above `fn frame_finished`, around line 688):

```rust
/// Ensure each crtc surface renders once for a pixel-changing event. For every
/// surface currently `Idle`, transition to `Queued` and arm an immediate
/// calloop timer that runs `render_surface`; a flip already in flight just
/// records `pending` (the next vblank re-renders). Repeated calls in one loop
/// iteration coalesce to a single render per surface (the `on_schedule` edge).
///
/// Called via `AtlasState::schedule_render` from the pixel-changing choke
/// points (sync_layout / commit / input / cursor image / screencopy).
pub(crate) fn schedule_render(state: &mut AtlasState) {
    // Collect the surfaces to arm under a short backend borrow, then arm their
    // timers with `state.loop_handle` after the borrow ends (both live under
    // `state`, so they cannot be borrowed mutably at once).
    let mut to_arm: Vec<(DrmNode, crtc::Handle)> = Vec::new();
    {
        let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() else {
            return;
        };
        for (node, device) in drm.devices.iter_mut() {
            for (crtc, surface) in device.surfaces.iter_mut() {
                if surface.render_state.on_schedule() {
                    to_arm.push((*node, *crtc));
                }
            }
        }
    }
    for (node, crtc) in to_arm {
        if let Err(err) = state.loop_handle.insert_source(
            Timer::immediate(),
            move |_, _, data: &mut AtlasState| {
                render_surface(data, node, crtc);
                TimeoutAction::Drop
            },
        ) {
            tracing::warn!(?node, ?crtc, "failed to arm render timer: {err}");
        }
    }
}
```

- [ ] **Step 4: Rewrite `render_surface`'s tail to drive the state machine and delete the poll**

In `atlaswm/src/backend/drm/mod.rs`, first delete the now-unused `loop_handle` extraction block in `render_surface` (currently lines 853–861):

```rust
    // Extract the loop handle before taking the mutable field-disjoint borrow
    // of backend/device/surface — both live under `state.backend` so a
    // simultaneous `&mut backend` and `&loop_handle` would alias.
    let loop_handle = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else {
            return;
        };
        backend.loop_handle.clone()
    };

```

Then replace the `frame_presented` match (currently lines 1021–1059) — the whole block from `let frame_presented = match surface` through the closing `};` — with:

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
    let frame_presented = presented;
```

(`frame_presented` is still read further down to gate the frame callbacks, so the alias keeps that code unchanged.)

- [ ] **Step 5: Rewrite `frame_finished` to use `on_vblank`**

In `atlaswm/src/backend/drm/mod.rs`, replace the whole `frame_finished` function (currently lines 691–707) with:

```rust
fn frame_finished(state: &mut crate::AtlasState, node: DrmNode, crtc: crtc::Handle) {
    let should_render = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() else {
            return;
        };
        let Some(device) = backend.devices.get_mut(&node) else {
            return;
        };
        let Some(surface) = device.surfaces.get_mut(&crtc) else {
            return;
        };
        if let Err(err) = surface.compositor.frame_submitted() {
            tracing::warn!(?node, ?crtc, "frame_submitted failed: {err}");
        }
        // Re-render only if a schedule arrived while this flip was in flight
        // (else go Idle — no unconditional render-on-vblank poll).
        surface.render_state.on_vblank()
    };
    if should_render {
        render_surface(state, node, crtc);
    }
}
```

- [ ] **Step 6: Remove the startup `insert_idle` and drop the now-unused `loop_handle` params**

The first frame is now armed by `connector_connected`'s `sync_layout()` (Step 9 adds `schedule_render` to `sync_layout`), so the dedicated `insert_idle` kick is both redundant and unsafe (it would double-render against the scheduled timer). Remove it and clean up the orphaned `loop_handle` plumbing.

In `connector_connected`, delete the trailing kick (currently lines 680–683):

```rust
    // Kick off the first frame, which starts the vblank cycle.
    loop_handle.insert_idle(move |data| {
        render_surface(data, node, crtc);
    });

```

Update the comment just above it (currently lines 675–676) to reflect that the first frame is scheduled, not directly kicked. Replace:

```rust
    // Map the active plane's windows into the space (so the first frame has
    // something to draw) and scroll the new output to focus.
    state.sync_layout();
    state.scroll_to_focus();
```

with:

```rust
    // Map the active plane's windows into the space (so the first frame has
    // something to draw) and scroll the new output to focus. `sync_layout`
    // ends in `schedule_render`, which arms this new surface's first frame.
    state.sync_layout();
    state.scroll_to_focus();
```

Now remove the `loop_handle` parameter from `connector_connected` (it has no remaining use). Change its signature (currently lines 546–552):

```rust
fn connector_connected(
    state: &mut crate::AtlasState,
    node: DrmNode,
    connector: connector::Info,
    crtc: crtc::Handle,
    loop_handle: &LoopHandle<'static, AtlasState>,
) -> Result<(), Box<dyn std::error::Error>> {
```

to:

```rust
fn connector_connected(
    state: &mut crate::AtlasState,
    node: DrmNode,
    connector: connector::Info,
    crtc: crtc::Handle,
) -> Result<(), Box<dyn std::error::Error>> {
```

And drop it from `scan_connectors` too. Change its signature (currently lines 462–466):

```rust
fn scan_connectors(
    state: &mut crate::AtlasState,
    node: DrmNode,
    loop_handle: &LoopHandle<'static, AtlasState>,
) {
```

to:

```rust
fn scan_connectors(state: &mut crate::AtlasState, node: DrmNode) {
```

and update its call to `connector_connected` (currently line 481):

```rust
        if let Err(err) = connector_connected(state, node, connector, crtc, loop_handle) {
```

to:

```rust
        if let Err(err) = connector_connected(state, node, connector, crtc) {
```

Finally, update the two `scan_connectors` call sites. In the udev `Added` handler (currently line 285):

```rust
                        Ok(()) => scan_connectors(data, node, &loop_handle),
```

to:

```rust
                        Ok(()) => scan_connectors(data, node),
```

and in `init_drm`'s primary-device bring-up (currently line 345):

```rust
                    Ok(()) => scan_connectors(data, node, &handle),
```

to:

```rust
                    Ok(()) => scan_connectors(data, node),
```

(Leave `device_added`'s `loop_handle` parameter untouched — it is still used for the DRM event source at line 430.)

- [ ] **Step 7: VT-resume — reset to `Idle` and reschedule instead of rendering directly**

In the `SessionEvent::ActivateSession` arm of `init_drm` (currently lines 199–231), the resume path resets each compositor and then directly calls `render_surface` for every surface. With the state machine, reset each surface to `Idle` and let `schedule_render` re-arm the loop. Replace the whole arm body (lines 205–230) — from the `tracing::info!` down to and including the `for (node, crtc) in to_render { render_surface(data, node, crtc); }` loop — with:

```rust
                tracing::info!("DRM session: activated (VT switch back)");
                if let Some(crate::backend::Backend::Drm(backend)) = data.backend.as_mut() {
                    if backend.libinput.resume().is_err() {
                        tracing::error!("failed to resume libinput after VT switch");
                    }
                    for (node, device) in backend.devices.iter_mut() {
                        if let Err(err) = device.drm.activate(false) {
                            tracing::warn!(?node, "drm activate failed after VT switch: {err}");
                        }
                        for (crtc, surface) in device.surfaces.iter_mut() {
                            if let Err(err) = surface.compositor.reset_state() {
                                tracing::warn!(
                                    ?node,
                                    ?crtc,
                                    "compositor reset_state failed after VT switch: {err}"
                                );
                            }
                            // Clean slate after the reset; `schedule_render`
                            // below re-arms a fresh render for every surface.
                            surface.render_state = RenderState::Idle;
                        }
                    }
                }
                // The `&mut backend` borrow above has ended; reschedule every
                // surface (restarts the render loop after the VT switch).
                data.schedule_render();
```

- [ ] **Step 8: Add `AtlasState::schedule_render`**

In `atlaswm/src/state.rs`, add this method to the `impl AtlasState` block (place it immediately before `pub fn sync_layout(&mut self)` at line 2023):

```rust
    /// "The screen may have changed; ensure a render happens." The single
    /// commit-driven render entry point. winit: request one redraw (winit
    /// coalesces). DRM: arm an immediate render of every crtc that is idle
    /// (coalesced + flip-aware via the per-crtc `RenderState`). No-op before a
    /// backend exists. Replaces the winit continuous redraw (#23) and the DRM
    /// idle poll (#22).
    pub fn schedule_render(&mut self) {
        if matches!(self.backend, Some(crate::backend::Backend::Winit(_))) {
            self.backend
                .as_mut()
                .unwrap()
                .winit_mut()
                .window()
                .request_redraw();
        } else if matches!(self.backend, Some(crate::backend::Backend::Drm(_))) {
            crate::backend::drm::schedule_render(self);
        }
    }
```

- [ ] **Step 9: Trigger — end of `sync_layout`**

In `atlaswm/src/state.rs`, at the very end of `sync_layout` (the focus-emit block currently ends at line 2163; the function closes at 2164), add `self.schedule_render();` as the last statement before the closing brace. Replace:

```rust
        // Every focus change funnels through here — diff against the last
        // emitted value so subscribers see one event per actual change.
        let focus_now = self.active_layout().focused();
        if self.ipc.last_focus != Some(focus_now) {
            self.ipc.last_focus = Some(focus_now);
            self.ipc.emit(&atlas_ipc::Event::Focus { id: focus_now.map(|w| w.raw()) });
        }
    }
```

with:

```rust
        // Every focus change funnels through here — diff against the last
        // emitted value so subscribers see one event per actual change.
        let focus_now = self.active_layout().focused();
        if self.ipc.last_focus != Some(focus_now) {
            self.ipc.last_focus = Some(focus_now);
            self.ipc.emit(&atlas_ipc::Event::Focus { id: focus_now.map(|w| w.raw()) });
        }

        // Layout / decoration / focus changed — render once (commit-driven).
        self.schedule_render();
    }
```

- [ ] **Step 10: Trigger — end of the `commit` handler**

In `atlaswm/src/handlers/compositor.rs`, the `commit` fn ends with `xdg_shell::handle_commit(self, surface);` (line 67). Add a `schedule_render` after it. Replace:

```rust
        xdg_shell::handle_commit(self, surface);
    }
}
```

with:

```rust
        xdg_shell::handle_commit(self, surface);

        // A client attached/updated a buffer (window, layer, lock, popup) —
        // render once (commit-driven). Coalesced + flip-aware per output.
        self.schedule_render();
    }
}
```

- [ ] **Step 11: Trigger — end of `process_input_event`**

In `atlaswm/src/input.rs`, `process_input_event` closes at line 918 (the `}` two lines before `pub(crate) fn handle_action` at line 920). Its body ends with the big `match event { ... }` whose final arms are `_ => {}` then the match's closing brace. Add a `schedule_render` after the match. Replace:

```rust
                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }

    pub(crate) fn handle_action(&mut self, action: KeyAction, source: ActionSource) {
```

with:

```rust
                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }

        // Any input may have moved the cursor (DRM sprite), panned/zoomed, or
        // had a layout effect — render once (commit-driven).
        self.schedule_render();
    }

    pub(crate) fn handle_action(&mut self, action: KeyAction, source: ActionSource) {
```

- [ ] **Step 12: Trigger — end of `handle_action`**

In `atlaswm/src/input.rs`, `handle_action`'s body is one big `match action { ... }` whose match closes at line 1261 and the function at line 1262. Add a `schedule_render` after the match. Replace:

```rust
            KeyAction::OverviewToggle => self.overview_toggle(),
            KeyAction::JumpToWindow => self.enter_labels(),
            KeyAction::UnlockPointer => self.unlock_pointer(),
        }
    }
```

with:

```rust
            KeyAction::OverviewToggle => self.overview_toggle(),
            KeyAction::JumpToWindow => self.enter_labels(),
            KeyAction::UnlockPointer => self.unlock_pointer(),
        }

        // Covers IPC-dispatched actions (and is a harmless, coalesced second
        // schedule for key-dispatched ones) — incl. viewport pans/zooms that
        // change pixels without `sync_layout`.
        self.schedule_render();
    }
```

- [ ] **Step 13: Trigger — `cursor_image` SeatHandler**

In `atlaswm/src/handlers/mod.rs`, the `cursor_image` method (lines 45–51) sets `self.cursor_status = image;`. Add a `schedule_render` after it. Replace:

```rust
    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        image: smithay::input::pointer::CursorImageStatus,
    ) {
        self.cursor_status = image;
    }
```

with:

```rust
    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        image: smithay::input::pointer::CursorImageStatus,
    ) {
        self.cursor_status = image;
        // A client set a new cursor image — redraw the sprite (DRM draws it).
        self.schedule_render();
    }
```

- [ ] **Step 14: Trigger — screencopy `copy` (keeps a screen-share live)**

In `atlaswm/src/screencopy.rs`, the `Copy | CopyWithDamage` arm parks a `PendingScreencopy` (the `push` ends at line 288). With polling gone, a static desktop would never render → the capture would freeze; scheduling a render here drives one frame per requested copy. Replace:

```rust
                state.screencopy_pending.push(PendingScreencopy {
                    frame: resource.clone(),
                    output: out,
                    buffer,
                    kind,
                    overlay_cursor: data.overlay_cursor,
                    region,
                });
            }
```

with:

```rust
                state.screencopy_pending.push(PendingScreencopy {
                    frame: resource.clone(),
                    output: out,
                    buffer,
                    kind,
                    overlay_cursor: data.overlay_cursor,
                    region,
                });
                // Drive a render so the parked capture is serviced even on a
                // static desktop (keeps a screen-share live now that the idle
                // poll is gone). The client's next `copy` drives the next frame.
                state.schedule_render();
            }
```

- [ ] **Step 15: Gate — build, clippy, full test suite**

Run: `nix develop -c cargo build`
Expected: builds clean. In particular, no "unused variable `loop_handle`" / "field never read" / dead-code warnings (the machine is now fully wired and the orphaned params are gone).

Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: clean.

Run: `nix develop -c cargo test --workspace`
Expected: all pass (same count as Task 1 — no new tests, behaviour preserved at the unit level).

- [ ] **Step 16: Commit**

```bash
git add atlaswm/src/backend/drm/ atlaswm/src/state.rs atlaswm/src/handlers/ atlaswm/src/input.rs atlaswm/src/screencopy.rs
git commit -m "$(cat <<'EOF'
feat: commit-driven render scheduling on the DRM backend (#22)

Replace the ~60Hz idle Timer poll with a per-crtc RenderState machine:
schedule_render arms an immediate timer when Idle, records pending while
a flip is in flight, and empty frames go Idle (no re-arm). Add
AtlasState::schedule_render (winit: request_redraw; DRM: per-crtc arm)
called from the pixel-changing choke points — sync_layout, commit,
process_input_event, handle_action, cursor_image, and screencopy copy
(the last keeps a screen-share live on a static desktop). VT-resume now
resets to Idle and reschedules. Removes the startup insert_idle kick and
the orphaned loop_handle plumbing on connector_connected/scan_connectors.

winit is unchanged here (its schedule_render adds harmless extra
request_redraw calls; converted next).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 3: Convert winit to commit-driven redraw (#23)

**Files:**
- Modify: `atlaswm/src/winit.rs`

The trigger call sites already exist (Task 2). Now stop the winit `WinitEvent::Redraw` handler from self-perpetuating, and add one initial `schedule_render()` so the first (clear-color) frame paints before any client commits.

- [ ] **Step 1: Drop the unconditional trailing `request_redraw`**

In `atlaswm/src/winit.rs`, at the end of the `WinitEvent::Redraw` arm (currently lines 522–531), remove the self-perpetuating redraw. Replace:

```rust
                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // Ask for redraw to schedule new frame.
                state
                    .backend
                    .as_mut()
                    .unwrap()
                    .winit_mut()
                    .window()
                    .request_redraw();
            }
            WinitEvent::CloseRequested => {
```

with:

```rust
                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // No unconditional re-request: rendering is commit-driven now
                // (#23). The next frame comes from `schedule_render` (→
                // request_redraw), driven by a client commit, input, layout
                // change, etc. WinitEvent::Redraw still fires on host-driven
                // resize/expose and renders then.
            }
            WinitEvent::CloseRequested => {
```

- [ ] **Step 2: Add an initial `schedule_render` so the first frame paints**

In `atlaswm/src/winit.rs`, at the very end of `init_winit`, the function inserts the winit event source and returns `Ok(())` (currently lines 537–539):

```rust
        };
    })?;

    Ok(())
}
```

Replace with:

```rust
        };
    })?;

    // Paint the first frame (clear color) before any client commits — without
    // the old self-perpetuating redraw loop, nothing else would until the
    // first scheduled render.
    state.schedule_render();

    Ok(())
}
```

- [ ] **Step 3: Gate — build, clippy, full test suite**

Run: `nix develop -c cargo build`
Expected: builds clean.

Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: clean.

Run: `nix develop -c cargo test --workspace`
Expected: all pass (unchanged count).

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/winit.rs
git commit -m "$(cat <<'EOF'
feat: commit-driven redraw on the winit backend (#23)

Drop the unconditional request_redraw at the end of WinitEvent::Redraw;
rendering is now driven by schedule_render (the shared trigger sites).
Add a single initial schedule_render in init_winit so the first frame
paints. WinitEvent::Redraw still renders on host resize/expose.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 4: Documentation

**Files:**
- Modify: `CLAUDE.md`

- [ ] **Step 1: Record the milestone in CLAUDE.md**

Add a new entry near the top of the "Next step" section of `CLAUDE.md` (alongside the other shipped-feature notes), worded in the established style:

```markdown
**Render scheduling (#22 + #23) SHIPPED (2026-06-16), session-test-pending** —
render only when on-screen pixels change. A single `AtlasState::schedule_render`
("the screen may have changed; ensure a render happens") replaces BOTH the DRM
backend's ~60 Hz idle-poll Timer (#22) and winit's unconditional per-frame
`request_redraw` (#23). DRM gets a pure per-crtc `RenderState{Idle, Queued,
WaitingForVblank{pending}}` machine (`backend/drm/render_state.rs`, 11 unit
tests): `schedule_render` arms an immediate calloop timer when `Idle`, records
`pending` while a flip is in flight (never a `render_frame` mid-flip), and empty
frames go `Idle` (the poll is deleted); a vblank re-renders only if a schedule
arrived mid-flight. winit's `schedule_render` is just `request_redraw` (winit
coalesces), with one initial schedule so the first frame paints. The correctness
crux is the TRIGGER AUDIT — pixels change iff a client commits (`commit`), the
layout/decoration changes (`sync_layout`), input has an effect
(`process_input_event` / `handle_action` / `cursor_image`), or a capture is
requested (screencopy `copy` — which now keeps a screen-share live on a static
desktop). VT-resume resets each surface to `Idle` and reschedules. The startup
`insert_idle` kick + the orphaned `loop_handle` plumbing on
`connector_connected`/`scan_connectors` are gone. Out of scope: damage-region /
`age`-0 partial repaint, and per-output precision (v1 schedules all outputs).
This is also the foundation a future animation milestone needs (a real frame
clock). Built subagent-driven; the pure state machine is unit-tested, but
"everything still updates AND idle wakeups drop" is **display/session-gated** —
the user verifies in-session (type/move/resize/close, cursor follows, planes/
overview/fullscreen, jump-to-window labels, an animated locker, a live
screen-share on a static desktop, config live-reload), and that an idle session
no longer wakes ~60×/s per monitor (`powertop`). Spec/plan:
`…/2026-06-16-render-scheduling*`.
```

- [ ] **Step 2: Commit**

```bash
git add CLAUDE.md
git commit -m "$(cat <<'EOF'
docs: record commit-driven render scheduling (#22 + #23)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Acceptance (session-gated — the user runs this)

Unit + build/clippy gates are in each task. The real proof is on the user's hardware after a rebuild + relogin:

1. **Everything that should update still does:** type in a terminal (content updates); move / resize / swap / close windows; move the cursor (DRM sprite follows); switch planes / cross monitors; toggle overview / gather / summon; fullscreen a video; jump-to-window labels appear; an animated locker (swaylock with a clock) keeps ticking; a screen-share (`wf-recorder` / OBS PipeWire / Meet) stays live on a **static** desktop; config live-reload repaints.
2. **Idle drops:** with the session idle (no input, no animating client), `powertop` / wakeup counters show it no longer wakes ~60×/s per monitor.
3. **No regressions:** VT-switch away and back restores rendering; multi-monitor (each output renders independently); the spawned terminal appears at startup.

If anything fails to update, the cause is a missing `schedule_render` trigger (under-rendering) — the spec's trigger audit is the checklist to extend.
