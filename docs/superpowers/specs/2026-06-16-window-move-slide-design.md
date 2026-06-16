# Window movement — position slide (3a) — design

**Date:** 2026-06-16
**Status:** drafted; **pending the user's review before implementation** (this is
the most invasive animation sub-project — review the approach first).
**Milestone:** animations sub-project 3a. The user chose "all position changes"
+ "also animate size"; that combined feature is large and splits cleanly, so it
is sequenced: **3a = position slide (this spec)**, **3b = size scale (next spec,
the buffer-scaling render path)**. 3a delivers the bulk of the visible win.

## Goal

When a tiled window's position changes — keyboard move (`Mod+Shift+hjkl`), swap,
eject, OR reflow (a window closes / a column resizes → neighbours repack) — the
window **slides** from where it was displayed to its new position over the shared
`animations` duration/curve, instead of jumping. Uniform: any tiled position
change that flows through `sync_layout` animates. Disabled / 0-duration =
byte-identical to today.

Size changes are NOT animated here (3b) — a window whose size also changes slides
to the new position and its size snaps (configured immediately, as today).

## Architecture

### 1. Pure core — `atlas-layout/src/anim.rs`
A self-contained point glide (the viewport's `ViewAnim` reads the settled value
off the `Viewport`; a window has no such holder, so the glide stores both ends):

```rust
/// A glide of a point from `from` to `to` over `clock`. Self-contained
/// (unlike ViewAnim, which reads the settled target off the Viewport).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointAnim {
    from: Point,
    to: Point,
    clock: AnimClock,
    easing: Easing,
}
impl PointAnim {
    pub fn new(from: Point, to: Point, now: Duration, duration: Duration, easing: Easing) -> Self { … }
    /// The eased point at `now` (settles to `to` once finished).
    pub fn current(&self, now: Duration) -> Point {
        if self.clock.finished(now) { self.to }
        else { lerp_point(self.from, self.to, self.clock.eased(now, self.easing)) }
    }
    pub fn target(&self) -> Point { self.to }
    pub fn finished(&self, now: Duration) -> bool { self.clock.finished(now) }
}
```
Pure, unit-tested (current = from at start, to at/after end, eased mid; finished).

### 2. State — `atlaswm/src/state.rs`
`window_anims: HashMap<WindowId, PointAnim>` on `AtlasState` (a window's in-flight
position slide). Empty by default.

### 3. Detection — in `sync_layout`'s placement loop
Today the loop does, per placed window: `configure_window(rect)` then
`space.map_element(window, (rect.x, rect.y))`. Extend it: capture the window's
**currently-displayed** position via `space.element_location(&window)` BEFORE the
remap; if animations are enabled, the window is **tiled** (not floating), it was
already mapped (`Some(old)`), and `old != target` → record
`window_anims.insert(id, PointAnim::new(old, target, now, duration, easing))`.
Then map at the settled target as today.

- `old` (the displayed position) is the last value the driver mapped — so a
  re-trigger mid-slide glides from the current eased position (smooth), exactly
  like the viewport's displayed-pan capture.
- **Floats excluded:** float drag (`Mod+drag`) moves a float directly during a
  pointer grab, NOT through `sync_layout`, so it already won't animate; and we
  skip floats in the detection so a float never slides (direct manipulation stays
  instant). Check `self.active_layout().is_floating(id)`.
- **Fullscreen excluded:** the fullscreen window already `continue`s out of the
  placement loop — untouched.
- **New windows:** `element_location` is `None` (not yet mapped) → no glide (they
  appear at the target; their open animation is the separate 3-open/close
  sub-project).
- **Borrow note (implementation):** the loop mutates `self.space` /
  `self.window_anims` while needing `self.active_layout().is_floating` and
  `self.config`. Capture the per-id floating flag + the duration/easing into
  locals BEFORE the mutating loop (e.g. fold an `is_floating` bool into the
  `placements` iteration, or precompute a `HashSet<WindowId>` of floats), so no
  `&self`/`&mut self` overlap. The compiler enforces this.

### 4. Render driver — both backends
Window slides need the eased position **applied to the Space before** the render
reads it (unlike viewport glides, which the render computes at read-time). So:

- **At render START** (before `output_elements` / the Space read): call
  `state.apply_window_anims(now)` — for each `(id, anim)` in `window_anims`, look
  up the window and `space.map_element(window, anim.current(now))`. (A finished
  anim maps at `to` = the settled target — correct.) This re-positions animating
  windows to their eased spot for this frame.
- **At render END** (where `advance_animations` + the re-`schedule_render` already
  live): `advance_animations(now)` also drops finished window anims; `is_animating(now)`
  also returns true while any window anim is unfinished → the existing driver loop
  keeps rendering for the slide's duration, then idles.

Concretely, extend the two existing shell helpers + add one:
```rust
pub fn is_animating(&self, now) -> bool {
    self.outputs.iter().any(|o| o.viewport.is_view_animating(now))
        || self.window_anims.values().any(|a| !a.finished(now))
}
pub fn advance_animations(&mut self, now) {
    for o in self.outputs.iter_mut() { o.viewport.advance_view(now); }
    self.window_anims.retain(|_, a| !a.finished(now)); // drop finished slides
}
/// Map each animating window to its eased position for this frame (call at the
/// top of the render, before the Space is read).
pub fn apply_window_anims(&mut self, now) {
    // collect (window, pos) first (element lookup borrows self.windows; map_element
    // borrows self.space) then map — avoid borrow overlap.
    let moves: Vec<(Window, Point)> = self.window_anims.iter()
        .filter_map(|(id, a)| self.window_for(*id).cloned().map(|w| (w, a.current(now))))
        .collect();
    for (w, p) in moves { self.space.map_element(w, (p.x, p.y), false); }
}
```
Call `apply_window_anims(now)` at the start of the winit `Redraw` arm and the DRM
`render_surface` (both already compute `now`), before reading the Space.

### 5. Lifecycle / cleanup
- **Close:** `remove_managed_window(id)` (the shared Wayland+X11 close path,
  already removes `window_plane`/`window_tags`) also does `self.window_anims.remove(&id)`.
- **Hidden tabs / unmapped:** the placement loop's "hidden tabs have no placement
  → `unmap_elem`" pass should also drop any `window_anims` entry for an unmapped
  id (an unmapped window must not be re-mapped by `apply_window_anims`). Add the
  `window_anims.remove(id)` alongside the `unmap_elem`.
- A window whose slide finishes is dropped by `advance_animations`'s `retain`.

## Edge cases

- **Hit-testing during a slide:** because `apply_window_anims` re-maps the Space,
  `surface_under` (which reads the Space) uses the eased position — so clicking
  tracks the visibly-sliding window. This is the chosen behavior (consistent with
  what's displayed), and a ~150 ms slide makes any mismatch moot.
- **Reflow on close:** when a window closes, `remove_managed_window` → `sync_layout`
  recomputes placements; neighbours' positions change → they each get a slide.
  (The closing window itself is gone — its slide-out is the 3-open/close
  sub-project, not here.)
- **Re-trigger mid-slide:** `old = element_location` = the eased position →
  `PointAnim::new(eased, new_target, …)` continues smoothly.
- **Mode/overview/gather/summon switches:** these re-`sync_layout`; windows whose
  on-screen position changes will slide. If that's visually busy for a full
  plane/mode switch, a follow-up can suppress slides on mode changes — out of
  scope for v1 (note it).
- **Disabled / 0-duration:** no `window_anims` insert (or instant `AnimClock`) →
  `apply_window_anims` maps at target, `is_animating` false → no extra
  scheduling. Byte-identical.

## Testing

- **Pure unit (`PointAnim`):** `current` = from at start, eased mid, `to` at/after
  end; `finished` boundary.
- **Build / clippy / workspace green.**
- **Display-gated (the user's eyes):** move/swap/eject a window → it slides; close
  a window → neighbours slide to repack; a float dragged does NOT animate; the
  fullscreen window unaffected; `duration-ms`/`curve`/`enable` tune it (shared);
  fast repeated moves stay smooth; after slides finish the desktop idles.

## Non-goals (3a)

- Window SIZE animation (→ 3b: per-axis `RescaleRenderElement` buffer scaling).
- Float slide / drag animation (direct manipulation stays instant).
- Open/close (map/unmap) animation (separate sub-project; needs a closing-window
  "ghost").
- Suppressing slides on full mode/plane switches (possible follow-up).

## Dependency note

Reuses the shipped `anim` core + the render-driver loop + the `animations {}`
config. Disabled path byte-identical, so it cannot regress a non-animated session.
3b (size) builds directly on `window_anims` (it adds an eased size alongside the
eased position, rendered via a per-axis rescale outside the Space path).
