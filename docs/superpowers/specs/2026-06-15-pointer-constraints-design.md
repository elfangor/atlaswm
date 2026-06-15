# Pointer constraints (pointer-lock + confine) — design

**Date:** 2026-06-15
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Gaming — pointer-constraints (mouse-look). The first sub-project
of the gaming/screen-share cluster; pairs with the already-shipped
`relative-pointer` (delta source) and XWayland (most games are X11).

## Goal

Advertise `zwp_pointer_constraints_v1` so games / 3D apps can **lock** the pointer
in place (mouse-look — the absolute cursor stays put while raw deltas drive the
camera) or **confine** it to a region. Make it safe: a pointer-lock must never
trap the mouse — any keyboard focus change frees it, plus an explicit
`unlock-pointer` bind.

**This is built blind and verified with a real game** — the motion path is the
delicate part. The common (unconstrained) case stays byte-for-byte unchanged.

## Background

- Smithay 0.7 provides `wayland::pointer_constraints`:
  `PointerConstraintsState::new::<D>(&DisplayHandle)` (the global),
  `PointerConstraintsHandler: SeatHandler` (`new_constraint`,
  `cursor_position_hint`), `with_pointer_constraint(surface, pointer, |Option<
  PointerConstraintRef>| …)` to read / `activate()` / `deactivate()`, and
  `PointerConstraint::{Locked(LockedPointer), Confined(ConfinedPointer)}` with
  `is_active()`, `region() -> Option<&RegionAttributes>`, and (Locked)
  `cursor_position_hint()`. A `delegate_pointer_constraints!` macro exists.
- `relative-pointer` is already wired: `pointer_moved(global, time, relative:
  Option<RelDelta>)` delivers the raw device delta via `pointer.relative_motion`
  after the absolute motion. The DRM/libinput path passes `Some(delta)`; winit
  passes `None`.
- `pointer_moved` (input.rs) accumulates the absolute position into
  `last_pointer_screen`, transforms screen→plane, computes the surface `under`
  the pointer, and calls `pointer.motion` then `relative_motion`.

## Architecture

### Advertise + handle
`AtlasState.pointer_constraints: PointerConstraintsState`, created in
`AtlasState::new` (after the seat exists). `delegate_pointer_constraints!
(AtlasState)`. A `PointerConstraintsHandler` impl:
- `new_constraint(surface, pointer)` — trace only (the constraint is activated
  lazily on motion, the standard policy).
- `cursor_position_hint(surface, pointer, location)` — no-op beyond what Smithay
  stores; the hint is read on deactivate (warp).

### Activation (in `pointer_moved`)
After computing the surface `under` the pointer, if it is the **keyboard-focused**
surface and carries a constraint that is not yet active — and the pointer (in
surface-local coords) is within the constraint's region (or it has no region) —
call `constraint.activate()` and record `AtlasState.constrained_pointer_surface =
Some(surface)`. (A game requests the lock when focused; it activates once the
pointer is over it.)

### Constrained motion (in `pointer_moved`)
Resolve the active constraint on the focused surface via
`with_pointer_constraint` BEFORE moving:
- **Locked + active:** do NOT move the absolute pointer — leave
  `last_pointer_screen` unchanged, skip `pointer.motion`, but still call
  `pointer.relative_motion(under, delta)` (when `relative` is `Some`) and
  `pointer.frame`, then return. The cursor stays pinned; the game gets mouse-look.
- **Confined + active:** clamp the computed absolute position to the region∩
  surface, then proceed with the normal `pointer.motion` (clamped) + relative.
  A pure `clamp_to_region(pos, surface_rect, region) -> Point` helper does the
  geometry (unit-tested).
- **No constraint / inactive:** unchanged — `with_pointer_constraint` returns
  `None`, the path falls through to today's behavior (the byte-for-byte case).

### Escape hatch
- **Focus change frees it:** in `update_focus` (called from `sync_layout`), if
  `constrained_pointer_surface` is set and that surface is no longer the
  keyboard-focused surface, `with_pointer_constraint(surface, pointer, |c|
  c.deactivate())` and clear `constrained_pointer_surface`. The keyboard is never
  constrained, so any focus keybind (`Mod+h/j/k/l`, plane switch, …) releases the
  mouse.
- **`unlock-pointer` bind:** `KeyAction::UnlockPointer` / `"unlock-pointer"`
  verb force-deactivates the active constraint on `constrained_pointer_surface`
  and clears it. No default bind (commented DEFAULT_CONFIG/config-reference
  example).

### On deactivate
Best-effort: set `last_pointer_screen` to the lock's `cursor_position_hint()`
(mapped to global coords) if present, so the cursor reappears where the game drew
it rather than jumping. Hide the compositor cursor (DRM cursor path) while a lock
is active — games render their own; restored on deactivate. (Winit lets the host
draw the cursor; nested gaming is rare — left as-is there.)

## State

```rust
// AtlasState
pub pointer_constraints: PointerConstraintsState,
/// The surface whose pointer constraint is currently active, for the
/// focus-change / unlock-bind deactivation hooks. None = no active constraint.
pub constrained_pointer_surface: Option<WlSurface>,
```

## Config / IPC

- **No config knob** — advertising the global is harmless (only games bind it),
  and the escape hatch makes it safe. (A disable knob can be added later if
  wanted.)
- **No IPC** in this spec. A "pointer locked" indicator event (so a bar can show
  🔒 and remind you focus-change frees it) is a natural follow-up under the
  interaction-feedback theme; for now a trace line on activate/deactivate
  (`pointer lock activate <surface>` / `… deactivate`).

## Edge cases

- Lock requested but the surface isn't focused / pointer isn't over it → not
  activated (stays dormant until the conditions hold).
- A oneshot-lifetime constraint that deactivates is consumed by Smithay; a
  persistent one can re-activate when focus + hover return.
- Locked while the lock screen is up / in overview → constrained motion is gated
  behind the existing `locked`/`overview` branches in `pointer_moved`, which run
  first; a lock can't fight the lock screen.
- The constrained surface is destroyed → `constrained_pointer_surface` is cleared
  on the next focus change / window close (it is only read through
  `with_pointer_constraint`, which is keyed on the live surface).
- Confine with no region = the whole surface (clamp to the surface rect).

## Testing

- **Pure unit test:** `clamp_to_region(pos, surface_rect, region)` — a point
  outside is clamped to the nearest in-region point; inside passes through; no
  region = clamp to the surface rect.
- **No new integration test** — the lock/relative-motion path needs a real seat +
  client; it is **game-gated**, verified by the user (e.g. a native Wayland game,
  or an X11 game via XWayland which also speaks these protocols). Build + clippy +
  the existing suite stay green.

## Non-goals / future

- Idle-inhibit, direct scanout, tearing-control, screen sharing — the other
  gaming/screen-share sub-projects (separate specs).
- A "pointer locked" IPC indicator / bar glyph (follow-up).
- A config disable knob.
- Per-device / per-app lock policy.
