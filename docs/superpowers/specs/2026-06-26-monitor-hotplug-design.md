# Monitor hotplug (connector add/remove) — design

**Date:** 2026-06-26
**Status:** approved, pending implementation plan

## Summary

Handle a monitor being **unplugged or plugged in at runtime** on an
already-open GPU. Today the DRM backend only brings connectors up when a whole
*new device* is `Added`; `UdevEvent::Changed` and `UdevEvent::Removed` are
no-op stubs (`backend/drm/mod.rs:326,329` — "teardown is Task 5+"). Unplugging a
monitor on a laptop fires `UdevEvent::Changed` on the existing `card0`, so
atlaswm does nothing: the gone monitor's `Output` stays mapped, its
`OutputState` lingers, and `active_output` keeps pointing at the dead camera.

Observed daily-use failure (2026-06-26, Intel laptop): unplugging the external
monitor left every window invisible on the surviving panel — reachable only in
the all-planes overview — and new windows could not be spawned. Root cause is
exactly the missing teardown plus the dangling `active_output`: the survivor was
a *non-active* camera rendering its own (empty) attached plane, while the apps
sat on the dead active camera's plane that no live camera showed, and spawns
targeted the dead camera.

## Philosophy (the model this design commits to)

Applications live on a **plane** at a position; the plane pool is the
persistent **scene**. A monitor is a **camera**: an `OutputState` with its own
`viewport` (pan/zoom), an `attached` plane, and a `global_pos`. `active_output`
is just *which camera is focused* (where new windows spawn).

**Hotplug adds or removes a camera. It never touches the scene.** There are no
"orphaned windows" — windows never move on unplug. This is already largely
realized in the renderer: each DRM surface carries its output identity, the
active camera renders `state.active` via the Space, and a non-active camera
renders its own `attached` plane directly (`output_elements_for_plane`).

**Pure (not focus-follows):** when a camera is removed, surviving cameras keep
their exact view. If the *active* camera is the one removed, focus moves to a
surviving camera **without moving that camera's view** — the user navigates to
their work via plane-switch / overview. (Decided during brainstorming: pure
wins; "survivor swings to the focused window's plane" was rejected.)

## Decisions (agreed during brainstorming)

1. **Orphan policy:** none needed — the scene is never mutated on unplug. No
   window reassignment, no merging onto the survivor.
2. **Active-camera removal:** if `active_output` is the removed camera, move
   active to the **first surviving camera in creation order** (lowest
   `OutputId`), leaving that camera's view unchanged (pure).
3. **Output identity:** replace `Vec`-index identity with a **stable
   `OutputId`** (chosen over re-indexing-on-removal). `state.active_output` and
   each surface's `output_idx` become `OutputId`; removal stops being an
   index-shift hazard. Future-proof, at the cost of a wider refactor.
4. **Replug view:** restore the **last-known view**. On unplug, snapshot
   `remembered[connector_name] = (attached_plane, viewport)`; on reconnect,
   restore it. Fallback when there is no memory: per-output config `plane=N`,
   else the active plane + a fresh viewport.
5. **Adding a camera does not steal focus:** `active_output` is unchanged on
   bring-up/replug.
6. **Identity key:** connector name (e.g. `DP-7`), matching the existing
   per-output config keying (`outputs { "<name>" … }`). EDID/serial-based
   identity is more robust but **out of scope**.

## Architecture

Three parts, sequenced so each lands green before the next.

### Part A — Stable output identity (refactor, zero behavior change)

- Introduce `OutputId` (a small newtype over a monotonically-allocated `u64`,
  allocated by `AtlasState` as cameras are created).
- `OutputState` gains `id: OutputId`. `state.active_output: usize → OutputId`.
  The DRM surface's `output_idx: usize → output_id: OutputId`.
- Concentrate the change in the existing accessor seam rather than spreading to
  all call sites: `active_output_state()` / `active_output_state_mut()` resolve
  by id; add the shims actually needed (e.g. `output_by_id[_mut](id)`, and an
  `output_index(id)` only where a positional index is genuinely required, such
  as the winit single-output path and any `outputs[idx]` arithmetic).
- **Footprint:** ~41 `active_output`, ~17 `output_idx`, ~40 `outputs[...]`
  accesses across `state.rs`, `input.rs`, `ipc.rs`, `render`/`backend/drm`,
  `handlers/layer_shell.rs`, `config.rs`, `winit.rs`. Most reads already funnel
  through the accessor helpers, so the edit is concentrated there.
- **Exit criterion:** full `cargo test --workspace` (currently 169) green and
  clippy clean, with no hotplug logic yet — behavior byte-identical.

### Part B — Teardown (`UdevEvent::Changed`, vanished connector)

On `UdevEvent::Changed { device_id }`:

1. Rescan the device's connectors (reuse `assign_crtcs`'s connected-detection)
   to get the currently-**connected** set.
2. Diff against the live cameras for that device. For each camera whose
   connector is no longer connected (**vanished**):
   - Snapshot `remembered[name] = (attached, viewport)` **before** removal.
   - Drop its `DrmCompositor` / `DrmSurface` (frees the crtc for reuse).
   - Destroy the `wl_output` global; `state.space.unmap_output(&output)`.
   - Remove its `OutputState` (by `OutputId`).
3. If the removed camera was `active_output`, set active to the first surviving
   camera in creation order (its view is left untouched).
4. `sync_layout()` so spawns/focus target a live, visible camera; then
   `schedule_render()` for the survivors.

`UdevEvent::Removed { device_id }` (whole GPU gone) tears down **all** cameras
on that device via the same per-camera path, then drops the device.

### Part C — Bring-up / replug (`UdevEvent::Changed`, new connector)

For each newly-**connected** connector with no live camera:

1. Bring it up via the existing `connector_connected` path (free crtc → `Output`
   + global + `DrmCompositor` + `OutputState`, mapped into the Space).
2. Choose its initial view:
   - `remembered[name]` present → restore `(attached, viewport)`.
   - else config `outputs { "<name>" plane=N }` → that plane, fresh viewport.
   - else the active plane, fresh viewport.
3. Leave `active_output` unchanged (no focus theft).

## Components & data flow

```
udev Changed/Removed
   └─ hotplug_rescan(device)                         (backend/drm)
        ├─ connected-set via assign_crtcs
        ├─ vanished → teardown_camera(OutputId)      (snapshot remembered, free crtc,
        │                                              destroy global, unmap, remove)
        ├─ new      → connector_connected + view-from(remembered|config|active)
        ├─ if active removed → active_output = some survivor
        └─ sync_layout + schedule_render
```

`remembered: HashMap<String, RememberedView>` lives on `AtlasState`
(`RememberedView { attached: PlaneId, viewport: Viewport }`).

## Error handling

- Bring-up of one connector failing (no free crtc, surface create error) logs
  and is skipped — it must not abort teardown of others or wedge the rescan
  (matches existing `scan_connectors` resilience).
- Teardown must never panic on a missing camera/surface (idempotent: a
  connector can report disconnect more than once).
- Removing the **last** camera leaves `state.outputs` empty: guard
  `active_output` resolution and rendering against an empty camera set (no
  panic; nothing to render until a camera returns).

## Testing

- **Pure, unit-tested:** `OutputId` allocation/uniqueness; the `remembered`
  snapshot-on-unplug / restore-on-replug selection logic (memory → config →
  active fallback); active-camera-removal picking a surviving id.
- **Refactor safety:** Part A is covered by keeping the whole existing suite
  green — that is its acceptance gate.
- **Daily-use validated** (no unit test for real DRM connector events): unplug
  external → survivor keeps its view, apps stay put (reachable via overview),
  new windows spawn on the survivor; replug → camera returns to its prior plane
  + viewport; undock-while-active → focus moves, survivor view unchanged.

## Non-goals

- Focus-follows behavior on unplug (explicitly rejected — pure model).
- Moving/merging windows between planes on hotplug.
- EDID/serial-based output identity (connector-name keyed for now).
- Per-output positioning / arrangement UI beyond what exists.

## Related work

- **Watchdog misfire (already fixed this session, separate change):** the GPU-
  hang watchdog (`gpu_health.rs`) counted render failures while the DRM session
  was paused (VT switched away), so sitting on a TTY >5s while anything drove
  renders tripped the "GPU unrecoverable" exit. `GpuHealth` now has a `paused`
  flag (`pause()` from `SessionEvent::PauseSession`, cleared by `reset()` on
  `ActivateSession`); paused render failures no longer accrue. Surfaced while
  investigating this hotplug bug (the user VT-switched to a TTY during the
  broken post-unplug state, which kept driving renders and tripped the exit).
- `atlaswm-open-bugs` memory: "maximize sizes to wrong output on multi-monitor"
  is the same family (stale output handling); not fixed here but adjacent.
