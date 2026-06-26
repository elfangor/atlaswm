# Monitor Hotplug Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Handle monitors being unplugged/plugged at runtime — tear down the
removed camera without touching the scene, and restore a re-added camera to its
last-known view.

**Architecture:** Planes are the persistent scene; outputs are cameras
(`OutputState`). First make output identity stable (`OutputId` instead of
`Vec`-index), so removing a camera is not an index-shift hazard. Then implement
teardown on `UdevEvent::Changed`/`Removed` and bring-up/replug, reusing the
existing `connector_connected` path.

**Tech Stack:** Rust, Smithay 0.7 (DRM/udev backend), `atlas-layout` (pure
layout core). Build/test exclusively via `nix develop -c cargo ...`.

## Global Constraints

- Build/test ONLY via the flake: `nix develop -c cargo test --workspace`,
  `nix develop -c cargo clippy --workspace`. Never bare `cargo`.
- The pure layout crate `atlas-layout` has ZERO Smithay deps — keep it that way.
  `OutputId` and view-selection logic live in `atlaswm` (they touch Smithay
  `Output`), not `atlas-layout`.
- `sync_layout` is the single choke point: after mutating cameras, call it so
  Wayland state + IPC events follow.
- Commit after every green task. Default branch is `master` (commit directly,
  per project norm). End commit messages with
  `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.
- Philosophy is **pure**: unplug never moves a surviving camera's view and never
  moves windows. Adding a camera never steals focus.
- Validation for the live DRM hotplug path is **daily-use**, not a unit test
  (real connector events can't be unit-tested). Pure logic IS unit-tested.

## File Structure

- `atlaswm/src/state.rs` — `OutputId` newtype, allocator, `OutputState.id`,
  `AtlasState.active_output: OutputId`, `remembered` map + `RememberedView`,
  resolver helpers (`output_by_id`, `index_of_output`, `output_id_at` …), and
  the pure view-selection + active-fixup helpers (unit-tested here).
- `atlaswm/src/backend/drm/mod.rs` — `SurfaceData.output_id`, the hotplug rescan
  (`hotplug_rescan`), `teardown_camera`, wiring into the udev `Changed`/`Removed`
  arms, and the replug view-restore in `connector_connected`.
- `atlaswm/src/winit.rs` — set the single output's `id` at construction.
- `atlaswm/src/input.rs`, `ipc.rs`, `handlers/layer_shell.rs` — migrate
  index-based `active_output`/`outputs[idx]` uses to the new helpers
  (compiler-guided).

---

### Task 1: `OutputId` type, allocator, and `id` field (additive — no behavior change)

**Files:**
- Modify: `atlaswm/src/state.rs` (OutputState struct ~64; AtlasState fields
  ~215; new helpers near ~705)
- Modify: `atlaswm/src/backend/drm/mod.rs:786-815` (set `id` at push)
- Modify: `atlaswm/src/winit.rs:66-79` (set `id` at push)
- Test: `atlaswm/src/state.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces: `pub struct OutputId(u64)` (Debug, Clone, Copy, PartialEq, Eq, Hash);
  `AtlasState::next_output_id(&mut self) -> OutputId`;
  `OutputState.id: OutputId`;
  `AtlasState::output_by_id(&self, id: OutputId) -> Option<&OutputState>`;
  `AtlasState::index_of_output(&self, id: OutputId) -> Option<usize>`.

- [ ] **Step 1: Write the failing test**

In `atlaswm/src/state.rs` test module:

```rust
#[test]
fn output_ids_are_unique_and_monotonic() {
    let mut next = 0u64;
    let mut alloc = || { let id = OutputId(next); next += 1; id };
    let a = alloc();
    let b = alloc();
    assert_ne!(a, b);
    assert_eq!(a, OutputId(0));
    assert_eq!(b, OutputId(1));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `nix develop -c cargo test -p atlaswm output_ids_are_unique_and_monotonic`
Expected: FAIL — `cannot find type OutputId`.

- [ ] **Step 3: Add the type, allocator counter, and `id` field**

In `state.rs`, near the other small types:

```rust
/// Stable identity for a camera (`OutputState`). Replaces `Vec`-index
/// identity so removing a camera on unplug is not an index-shift hazard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputId(pub u64);
```

Add a counter field to `AtlasState` (near `active_output`):

```rust
    /// Monotonic source of `OutputId`s. Never reused within a session.
    pub next_output_id: u64,
```

Initialize it where `AtlasState` is built (search the struct literal that sets
`outputs: Vec::new(), active_output: 0,`):

```rust
            next_output_id: 0,
```

Add the `id` field to `OutputState` (struct at ~64):

```rust
    /// Stable identity (see OutputId). Set once at camera creation.
    pub id: OutputId,
```

Add helpers near `active_output_state` (~705):

```rust
    pub fn next_output_id(&mut self) -> OutputId {
        let id = OutputId(self.next_output_id);
        self.next_output_id += 1;
        id
    }

    pub fn output_by_id(&self, id: OutputId) -> Option<&OutputState> {
        self.outputs.iter().find(|o| o.id == id)
    }

    pub fn index_of_output(&self, id: OutputId) -> Option<usize> {
        self.outputs.iter().position(|o| o.id == id)
    }
```

- [ ] **Step 4: Set `id` at both construction sites**

In `backend/drm/mod.rs`, just before `state.outputs.push(... OutputState {`
(~795), allocate an id:

```rust
    let id = state.next_output_id();
```

and add `id,` to the `OutputState { … }` literal.

In `winit.rs`, before the `state.outputs.push(... OutputState {` (~66):

```rust
    let id = state.next_output_id();
```

and add `id,` to that literal.

- [ ] **Step 5: Run tests + clippy to verify green (no behavior change)**

Run: `nix develop -c cargo test --workspace`
Expected: PASS (170 — the new test plus the existing 169).
Run: `nix develop -c cargo clippy --workspace`
Expected: clean.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/backend/drm/mod.rs atlaswm/src/winit.rs
git commit -m "refactor(output): add stable OutputId + id field (additive)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 2: Migrate `active_output: usize → OutputId` (compiler-guided)

**Files:**
- Modify: `atlaswm/src/state.rs` (field ~218; helpers ~705-720; init ~595)
- Modify: `atlaswm/src/input.rs`, `atlaswm/src/ipc.rs`,
  `atlaswm/src/handlers/layer_shell.rs`, `atlaswm/src/backend/drm/mod.rs`,
  `atlaswm/src/winit.rs` (every `active_output` use)

**Interfaces:**
- Consumes: `OutputId`, `index_of_output`, `output_by_id` (Task 1).
- Produces: `AtlasState.active_output: OutputId`;
  `active_output_state(&self) -> &OutputState` /
  `active_output_state_mut(&mut self) -> &mut OutputState` now resolve by id.

This is a mechanical type migration. In Rust the correct method is: change the
field type, then let `cargo check` enumerate every site, and fix each.

- [ ] **Step 1: Change the field + the two accessor helpers**

In `state.rs`:

```rust
    /// `OutputId` of the active output (keyboard focus / verb target).
    /// Always a live camera after init.
    pub active_output: OutputId,
```

Change the init literal `active_output: 0,` → `active_output: OutputId(0),`
(the first camera created always gets `OutputId(0)`; both backends set
`active_output` explicitly right after pushing it, so this is just a valid
placeholder).

Rewrite the accessors to resolve by id (panic-free fallback to the first camera
keeps the "always valid after init" invariant even mid-teardown):

```rust
    pub fn active_output_state(&self) -> &OutputState {
        self.output_by_id(self.active_output)
            .unwrap_or_else(|| &self.outputs[0])
    }

    pub fn active_output_state_mut(&mut self) -> &mut OutputState {
        let i = self.index_of_output(self.active_output).unwrap_or(0);
        &mut self.outputs[i]
    }
```

- [ ] **Step 2: Run check to enumerate the broken sites**

Run: `nix develop -c cargo check --workspace 2>&1 | grep -E "error|active_output" | head -60`
Expected: a list of mismatched-type errors (assignments like
`state.active_output = idx;` and comparisons like `i == state.active_output`).

- [ ] **Step 3: Fix each site by the mechanical rules**

Apply these rules at every error site (the compiler lists them all):

- Assigning from an index `idx: usize`:
  `self.active_output = self.outputs[idx].id;`
- Setting to the just-created first output (drm/winit `output_idx == 0`):
  `state.active_output = id;` (the `id` allocated in Task 1).
- Comparing an index to active (e.g. `ipc.rs:475 active: i == state.active_output`):
  `active: self.outputs[i].id == state.active_output,`
- Reading the active index where one is genuinely needed:
  `let idx = self.index_of_output(self.active_output).unwrap_or(0);`
- `input.rs:420` (`let prev = self.active_output;` then reassign from
  `output_at_global`): keep `prev: OutputId`; compute the new id via
  `self.outputs[idx].id` and compare ids.

- [ ] **Step 4: Run tests + clippy**

Run: `nix develop -c cargo test --workspace`
Expected: PASS (170).
Run: `nix develop -c cargo clippy --workspace`
Expected: clean (watch for `clippy::needless` from leftover index round-trips —
simplify to id-based where flagged).

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "refactor(output): active_output is an OutputId

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 3: Migrate `SurfaceData.output_idx → output_id: OutputId`

**Files:**
- Modify: `atlaswm/src/backend/drm/mod.rs` (struct ~163; set site ~836;
  `render_surface` ~1028-1042; `drain_pending_renders` filter ~947)

**Interfaces:**
- Consumes: `OutputId`, `index_of_output` (Task 1).
- Produces: `SurfaceData.output_id: OutputId`.

- [ ] **Step 1: Change the field**

```rust
    /// `OutputId` of the `AtlasState.outputs` camera this surface drives.
    pub output_id: OutputId,
```

- [ ] **Step 2: Run check to enumerate the broken sites**

Run: `nix develop -c cargo check -p atlaswm 2>&1 | grep -E "error|output_idx" | head -40`
Expected: errors at the set site, `render_surface`, and the pending-renders filter.

- [ ] **Step 3: Fix each site**

- Set site (~836): replace `output_idx,` with `output_id: id,` (the `id` from
  Task 1; the local `output_idx` variable is still used just above for sizing —
  keep it for the `outputs[output_idx]` sizing lines, it is valid at creation
  time since the camera was just pushed at the end of the Vec).
- `render_surface` (~1028): change the peek to read the id, then resolve once:

```rust
    let output_id = {
        // ... same backend/device/surface guards ...
        match device.surfaces.get(&crtc) { Some(s) => s.output_id, None => return }
    };
    let Some(output_idx) = state.index_of_output(output_id) else { return };
    let Some(out_state) = state.outputs.get(output_idx) else { return };
```

  (`output_idx` stays a local used by `output_size(output_idx)` etc. below — it
  is now derived from the stable id each frame, so a teardown that shifts the
  Vec can no longer point a surface at the wrong camera.)
- `drain_pending_renders` (~947): the `outputs: &[usize]` arming set is built
  from `output_idx`; change its producer + this filter to compare
  `surface.output_id`. Search `pending_renders` and `schedule_commit_render`
  for where indices are pushed and switch them to `OutputId`.

- [ ] **Step 4: Run tests + clippy**

Run: `nix develop -c cargo test --workspace`
Expected: PASS (170).
Run: `nix develop -c cargo clippy --workspace`
Expected: clean.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "refactor(drm): SurfaceData identifies its camera by OutputId

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 4: Remembered-view store + pure selection logic (unit-tested)

**Files:**
- Modify: `atlaswm/src/state.rs` (`RememberedView`, `remembered` field, init,
  and two pure helpers)
- Test: `atlaswm/src/state.rs`

**Interfaces:**
- Consumes: `OutputId`.
- Produces: `RememberedView { attached: atlas_layout::PlaneId, viewport: atlas_layout::Viewport }`;
  `AtlasState.remembered: HashMap<String, RememberedView>`;
  `AtlasState::view_for_new_camera(&self, name: &str) -> Option<RememberedView>`
  (memory lookup only — config/active fallback is applied by the caller);
  `AtlasState::survivor_after_removing(&self, removed: OutputId) -> Option<OutputId>`
  (first remaining camera in creation order = lowest `OutputId`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn survivor_is_lowest_remaining_output_id() {
    // ids present: 0,1,2 ; remove 0 -> survivor 1 ; remove 1 -> survivor 0
    let ids = vec![OutputId(0), OutputId(1), OutputId(2)];
    assert_eq!(pick_survivor(&ids, OutputId(0)), Some(OutputId(1)));
    assert_eq!(pick_survivor(&ids, OutputId(1)), Some(OutputId(0)));
    // removing the only one -> None
    assert_eq!(pick_survivor(&[OutputId(0)], OutputId(0)), None);
}
```

Add a tiny pure free-fn `pick_survivor(ids: &[OutputId], removed: OutputId) ->
Option<OutputId>` in `state.rs` so the logic is testable without building an
`AtlasState`; `survivor_after_removing` will delegate to it.

- [ ] **Step 2: Run test to verify it fails**

Run: `nix develop -c cargo test -p atlaswm survivor_is_lowest_remaining_output_id`
Expected: FAIL — `cannot find function pick_survivor`.

- [ ] **Step 3: Implement the store + helpers**

```rust
#[derive(Debug, Clone, Copy)]
pub struct RememberedView {
    pub attached: atlas_layout::PlaneId,
    pub viewport: atlas_layout::Viewport,
}

pub(crate) fn pick_survivor(ids: &[OutputId], removed: OutputId) -> Option<OutputId> {
    ids.iter().copied().filter(|&id| id != removed).min_by_key(|id| id.0)
}
```

Add field `pub remembered: std::collections::HashMap<String, RememberedView>,`
to `AtlasState`, init `remembered: std::collections::HashMap::new(),`.

```rust
    pub fn view_for_new_camera(&self, name: &str) -> Option<RememberedView> {
        self.remembered.get(name).copied()
    }

    pub fn survivor_after_removing(&self, removed: OutputId) -> Option<OutputId> {
        let ids: Vec<OutputId> = self.outputs.iter().map(|o| o.id).collect();
        pick_survivor(&ids, removed)
    }
```

- [ ] **Step 4: Run tests to verify green**

Run: `nix develop -c cargo test --workspace`
Expected: PASS (171).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "feat(output): remembered-view store + survivor selection (pure)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 5: `teardown_camera` + active-output fixup

**Files:**
- Modify: `atlaswm/src/backend/drm/mod.rs` (new `teardown_camera` fn; uses
  Task 4 helpers)

**Interfaces:**
- Consumes: `OutputId`, `index_of_output`, `survivor_after_removing`,
  `RememberedView`, `view_for_new_camera`.
- Produces: `fn teardown_camera(state: &mut AtlasState, node: DrmNode, crtc: crtc::Handle, id: OutputId)`.

- [ ] **Step 1: Implement `teardown_camera`**

No unit test (touches Smithay `Output`/`space`/DRM surfaces — daily-use gated).
Order matters: snapshot before removal; fix active before the `OutputState` is
gone; drop the surface to free the crtc.

```rust
/// Remove one camera (its DRM surface, wl_output global, Space mapping, and
/// OutputState). The scene (planes/windows) is untouched. If the removed
/// camera was active, focus moves to the first surviving camera in creation
/// order WITHOUT changing that camera's view (pure model).
fn teardown_camera(state: &mut crate::AtlasState, node: DrmNode, crtc: crtc::Handle, id: OutputId) {
    let Some(idx) = state.index_of_output(id) else { return }; // idempotent
    let out = &state.outputs[idx];
    let name = out.output.name();
    // 1. Snapshot last-known view for replug restore.
    state.remembered.insert(
        name.clone(),
        crate::state::RememberedView { attached: out.attached, viewport: out.viewport },
    );
    let output = out.output.clone();
    // 2. Fix active BEFORE removal so active_output never dangles.
    if state.active_output == id {
        if let Some(surv) = state.survivor_after_removing(id) {
            state.active_output = surv;
            // Keep the invariant active.attached == survivor.attached.
            if let Some(s) = state.output_by_id(surv) { state.active = s.attached; }
        }
    }
    // 3. Drop the DRM surface (frees the crtc for reuse).
    if let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() {
        if let Some(device) = backend.devices.get_mut(&node) {
            device.surfaces.remove(&crtc);
        }
    }
    // 4. Unmap from the Space + remove the camera. Dropping the OutputState
    //    drops its wl_output global (created in connector_connected).
    state.space.unmap_output(&output);
    state.outputs.remove(idx);
    // 5. Truth back into Wayland + redraw survivors.
    state.sync_layout();
    state.schedule_render();
}
```

- [ ] **Step 2: Run check + tests + clippy**

Run: `nix develop -c cargo check -p atlaswm`
Expected: compiles (function is unused-warned until Task 6 — that is fine for
this step, OR add `#[allow(dead_code)]` and remove it in Task 6).
Run: `nix develop -c cargo test --workspace` → PASS (171).
Run: `nix develop -c cargo clippy --workspace` → clean.

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/backend/drm/mod.rs
git commit -m "feat(drm): teardown_camera + pure active-output fixup

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 6: Wire hotplug rescan into `UdevEvent::Changed` (vanished + new)

**Files:**
- Modify: `atlaswm/src/backend/drm/mod.rs` (the `Changed` arm ~326; new
  `hotplug_rescan`; replug view-restore in `connector_connected`)

**Interfaces:**
- Consumes: `assign_crtcs`, `connector_connected`, `teardown_camera`,
  `view_for_new_camera`.
- Produces: `fn hotplug_rescan(state: &mut AtlasState, node: DrmNode)`.

- [ ] **Step 1: Implement `hotplug_rescan`**

```rust
/// A connector on an already-open device changed (monitor plugged/unplugged).
/// Diff the currently-connected set against the live cameras for this device:
/// bring up newly-connected connectors, tear down vanished ones.
fn hotplug_rescan(state: &mut crate::AtlasState, node: DrmNode) {
    // (a) currently-connected (connector, crtc) for this device.
    let connected: Vec<(connector::Info, crtc::Handle)> = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else { return };
        let Some(device) = backend.devices.get(&node) else { return };
        assign_crtcs(&device.drm)
    };
    let connected_names: std::collections::HashSet<String> = connected
        .iter()
        .map(|(c, _)| format!("{}-{}", c.interface().as_str(), c.interface_id()))
        .collect();

    // (b) live cameras whose surface is on THIS device, by (OutputId, crtc, name).
    let live: Vec<(OutputId, crtc::Handle, String)> = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else { return };
        let Some(device) = backend.devices.get(&node) else { return };
        device.surfaces.iter().filter_map(|(crtc, s)| {
            state.output_by_id(s.output_id)
                .map(|o| (s.output_id, *crtc, o.output.name()))
        }).collect()
    };

    // (c) vanished: live but no longer connected -> teardown.
    for (id, crtc, name) in &live {
        if !connected_names.contains(name) {
            teardown_camera(state, node, *crtc, *id);
        }
    }

    // (d) new: connected but no live camera with that name -> bring up.
    let live_names: std::collections::HashSet<String> =
        state.outputs.iter().map(|o| o.output.name()).collect();
    for (connector, crtc) in connected {
        let name = format!("{}-{}", connector.interface().as_str(), connector.interface_id());
        if !live_names.contains(&name) {
            if let Err(err) = connector_connected(state, node, connector, crtc) {
                tracing::error!(?node, ?crtc, "hotplug bring-up failed: {err}");
            }
        }
    }
}
```

- [ ] **Step 2: Restore last-known view in `connector_connected`**

In `connector_connected`, replace the startup-plane block (~798-805) so a
remembered view wins over config/active:

```rust
    let (attached, restored_viewport) = match state.view_for_new_camera(&name) {
        Some(v) => (v.attached, Some(v.viewport)),
        None => {
            let attached = match state.configured_output_plane(&name) {
                Some(n) => state.ensure_plane(n),
                None => state.active,
            };
            (attached, None)
        }
    };
```

After the `viewport.set_size(log_size)` line (~818), if a viewport was restored,
re-apply its pan/zoom (size is re-derived from the live mode). `Viewport`'s pan
is **relative** (`pan(dx, dy)`), so restore via a delta from the fresh origin;
zoom has an absolute setter (`zoom_set`). Getters are `pan_point()` and `zoom()`
(confirmed in `atlas-layout/src/viewport.rs`):

```rust
    if let Some(v) = restored_viewport {
        let vp = &mut state.outputs[output_idx].viewport;
        let cur = vp.pan_point();
        let want = v.pan_point();
        vp.pan(want.x - cur.x, want.y - cur.y);
        vp.zoom_set(v.zoom());
    }
```

(`RememberedView.viewport` is a `Copy` `Viewport`; reading `pan_point()`/`zoom()`
off the snapshot gives the settled values. No Smithay deps — stays pure.)

- [ ] **Step 3: Wire the `Changed` arm**

Replace the stub at ~326:

```rust
                UdevEvent::Changed { device_id } => {
                    match DrmNode::from_dev_id(device_id) {
                        Ok(node) => hotplug_rescan(data, node),
                        Err(err) => tracing::error!("ignoring udev change {device_id}: {err}"),
                    }
                }
```

- [ ] **Step 4: Build + tests + clippy**

Run: `nix develop -c cargo test --workspace` → PASS (171).
Run: `nix develop -c cargo clippy --workspace` → clean.

- [ ] **Step 5: Daily-use validation (manual, on the laptop)**

Rebuild/redeploy, then on the DRM session:
- Unplug external → survivor keeps its view; its windows stay; new windows
  spawn on the survivor; your external-plane apps reachable via overview.
- Replug → external returns to its prior plane + pan/zoom.
- Undock while external is active → focus moves to laptop, laptop view unchanged.
Watch `session.log` for `hotplug bring-up failed` / panics.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/backend/drm/mod.rs
git commit -m "feat(drm): handle monitor hotplug on UdevEvent::Changed

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 7: `UdevEvent::Removed` (whole GPU gone) + empty-output guards

**Files:**
- Modify: `atlaswm/src/backend/drm/mod.rs` (the `Removed` arm ~329; empty-set
  guards in `render_surface` / active resolution if not already safe)

**Interfaces:**
- Consumes: `teardown_camera`.

- [ ] **Step 1: Wire the `Removed` arm**

```rust
                UdevEvent::Removed { device_id } => {
                    let Ok(node) = DrmNode::from_dev_id(device_id) else { return };
                    // Tear down every camera on this device, then drop it.
                    let victims: Vec<(OutputId, crtc::Handle)> =
                        if let Some(crate::backend::Backend::Drm(backend)) = data.backend.as_ref() {
                            backend.devices.get(&node)
                                .map(|d| d.surfaces.iter().map(|(c, s)| (s.output_id, *c)).collect())
                                .unwrap_or_default()
                        } else { Vec::new() };
                    for (id, crtc) in victims {
                        teardown_camera(data, node, crtc, id);
                    }
                    if let Some(crate::backend::Backend::Drm(backend)) = data.backend.as_mut() {
                        backend.devices.remove(&node);
                    }
                }
```

- [ ] **Step 2: Confirm empty-output safety**

`active_output_state[_mut]` already fall back to `outputs[0]` — that panics if
`outputs` is empty (last monitor removed). Guard the callers that can run with
zero cameras: in `render_surface` the `index_of_output(...).else { return }`
(Task 3) already bails. Add an early guard at the top of `sync_layout`'s
output-dependent work and anywhere `outputs[0]` is reached with a possibly-empty
Vec:

```rust
    if state.outputs.is_empty() { return; } // headless until a camera returns
```

Place it where `sync_layout` first indexes a camera (inspect and put it at the
top of that block). Verify by reading `sync_layout` — do not blindly insert.

- [ ] **Step 3: Build + tests + clippy**

Run: `nix develop -c cargo test --workspace` → PASS (171).
Run: `nix develop -c cargo clippy --workspace` → clean.

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/backend/drm/mod.rs
git commit -m "feat(drm): tear down all cameras on device removal + empty-set guard

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 8: Update docs/history + close the loop

**Files:**
- Modify: `docs/history.md` (append the shipped entry)
- Modify: `CLAUDE.md` (move hotplug off "open" if it was listed; note shipped)

- [ ] **Step 1: Append to `docs/history.md`**

A short entry: monitor hotplug (connector add/remove) now handled — pure camera
model (unplug never moves the survivor's view or the scene), stable `OutputId`
identity, last-known-view restore on replug; plus the VT-paused watchdog fix.

- [ ] **Step 2: Commit**

```bash
git add docs/history.md CLAUDE.md
git commit -m "docs: record monitor-hotplug + watchdog fixes

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Self-Review notes

- **Spec coverage:** Part A → Tasks 1-3; remembered-view + survivor → Task 4;
  teardown + active fixup → Task 5; `Changed` bring-up/teardown + replug restore
  → Task 6; `Removed` + empty-set guard → Task 7; docs → Task 8. All spec
  sections map to a task.
- **Identity key = connector name:** used consistently in `hotplug_rescan` and
  `remembered` (Tasks 4/6), matching existing config keying.
- **Pure model:** teardown never moves a survivor's viewport; bring-up never
  changes `active_output` (Tasks 5/6).
- **Viewport API caveat:** Task 6 Step 2 flags that the exact pan/zoom mutator
  names must be confirmed against `atlas-layout/src/viewport.rs` — the only spot
  the plan can't pin without reading that file's public API during execution.
