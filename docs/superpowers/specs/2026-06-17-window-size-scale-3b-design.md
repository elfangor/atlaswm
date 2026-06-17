# Window movement — size scale (3b) — design

**Date:** 2026-06-17
**Status:** drafted (the user pre-approved 3b: "Also animate size"; built while the
user is away, feel-gated on their return).
**Milestone:** animations sub-project **3b** — the size half of the window-move
animation. Rides the shipped **3a** infra (`window_anims` position slides). 3a
animates POSITION via `space.map_element` (a Space-level remap); SIZE cannot be
done that way (the Space renders a window at its buffer size), so 3b scales the
window's **render elements** per-axis.

## Goal

When a tiled window's SIZE changes (resize ratio verbs, a column resize, reflow
that changes a window's slot size), the window's content **scales smoothly** from
its old size to the new size over the shared `animations` duration/curve, instead
of snapping. Composes with 3a: a window that moves AND resizes slides (3a) while
its content scales (3b) around its sliding top-left.

Disabled (`animations { enable #false }`) or 0-duration, or no size change ⇒
**byte-identical** to today (the safety argument).

## Safety property (the crux)

The active-output render currently draws all windows as ONE flat batch
(`space.render_elements_for_region`, render.rs ~188). Per-window scaling needs
per-window element groups. So:

- **When no window is size-animating** (`window_size_anims` empty) → the active
  path uses the existing flat batch **unchanged / byte-identical**. Zero risk to
  the common case.
- **When ≥1 window is size-animating** → the active path switches to a per-window
  render (mirroring the existing `output_elements_for_plane`, render.rs ~329),
  wrapping each size-animating window's elements in a per-axis rescale. This only
  runs during ~150 ms animation bursts; the worst failure mode is a transient
  visual glitch during a resize animation, self-correcting when it ends.

## Architecture

### 1. Pure core — `atlas-layout/src/anim.rs`
Add `SizeAnim`, a sibling of `PointAnim` (same `AnimClock` + `Easing`):

```rust
/// A glide of a size (w,h) from `from` to `to` over `clock`. Sibling of PointAnim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeAnim {
    from: (i32, i32),
    to: (i32, i32),
    clock: AnimClock,
    easing: Easing,
}
impl SizeAnim {
    pub fn new(from: (i32,i32), to: (i32,i32), now: Duration, duration: Duration, easing: Easing) -> Self { … }
    /// Eased size at `now` (settles to `to`). Uses lerp on each axis (round).
    pub fn current(&self, now: Duration) -> (i32, i32) { … }
    pub fn finished(&self, now: Duration) -> bool { self.clock.finished(now) }
}
```
Unit tests mirroring `point_anim_current_from_eased_to`: from at start, eased mid,
to at/after end; finished boundary; zero-duration instant. Clamp eased dims to ≥1
(never 0 — a 0-scale RescaleRenderElement is degenerate).

### 2. State — `atlaswm/src/state.rs`
- Field `window_size_anims: HashMap<WindowId, SizeAnim>` (sibling of `window_anims`).
- **Capture** in `sync_layout`'s slide-detection block (the same `anim` gate +
  `!floating` + `!fullscreen` exclusions as 3a, ~2181): alongside the position
  capture, read the window's **old size** via `self.space.element_geometry(&window)`
  (the currently-displayed size) BEFORE the remap, and the **target size** from the
  placement `rect` (`rect.w, rect.h`). If `old_size != target_size`, record
  `window_size_anims.insert(id, SizeAnim::new(old_size, target_size, now, dur, easing))`.
  (Capture old size in the SAME pre-remap window as 3a's `element_location`.)
- **Scales for render**: `pub fn window_size_scales(&self, now) -> HashMap<WindowId,(f64,f64)>`
  — for each unfinished size-anim, `eased = anim.current(now)`, `target =
  space.element_geometry(window).size` (the window's settled slot = its current
  geometry after the remap), `scale = (eased.0/target.0, eased.1/target.1)` as
  f64 per axis. (Target is the post-resize size; the buffer fills it, so
  scale<1 shrinks it to look like the eased smaller size, easing to 1.0.)
- `is_animating(now)` also `|| window_size_anims.values().any(|a| !a.finished(now))`.
- `advance_animations(now)` also `window_size_anims.retain(|_, a| !a.finished(now))`.
- **Cleanup**: drop the `window_size_anims` entry everywhere `window_anims` is
  dropped — `remove_managed_window`, the hidden-tab unmap pass, the fullscreen-skip.

NOTE: do NOT remap the Space for size (3a already maps the window at the eased
POSITION; size is render-only). Pointer hit-testing keeps using the settled
slot geometry — acceptable (a ~150 ms scale, like 3a's position note).

### 3. Render — `atlaswm/src/render.rs`
- New `AtlasRenderElement` variant for a size-scaled window:
  `ScaledWindow(RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>)`.
  (The `render_elements!` macro derives a `From` per inner type; `RescaleRenderElement<WaylandSurfaceRenderElement>`
  is a distinct type from the existing `Window(WaylandSurfaceRenderElement)`, so
  no `From` conflict.)
- `output_elements` gains a param `size_scales: &HashMap<WindowId,(f64,f64)>`.
  - **Empty → unchanged flat batch** (byte-identical: the existing
    `space.render_elements_for_region` path).
  - **Non-empty → per-window path**: iterate `space.elements()` in z-order; for
    each window get `loc = space.element_location(window)` (the eased position
    3a set) as physical content coords and `elems = window.render_elements(renderer, loc_physical, Scale::from(1.0), 1.0)`.
    If the window id is in `size_scales`, wrap each elem in
    `RescaleRenderElement::from_element(elem, origin=loc_physical, (sx, sy))` →
    `AtlasRenderElement::ScaledWindow`; else `AtlasRenderElement::Window(elem)`.
    Then the existing outer zoom `RescaleRenderElement` (origin `(0,0)`, `zoom`) +
    `content_relocate` wrap each, exactly as the flat path does. Layer surfaces,
    tab strips, override-redirect, cursor: UNCHANGED (size-scale is windows only).
- `output_elements_for_plane` (the divergent per-output path, already per-window):
  also accept + apply `size_scales` the same way (a window can size-animate on a
  non-active plane it's homed to). Lower priority but include for consistency.
- Both callers pass the scales: `state.window_size_scales(now)`.
  - winit `Redraw` (winit.rs ~238) and DRM `render_surface` (drm/mod.rs ~1051 /
    ~1064) compute `now` already (3a) — pass `&state.window_size_scales(now)`.

### 4. Lifecycle / disabled path
- `window_size_scales(now)` empty ⇒ `output_elements` flat path ⇒ byte-identical.
- `is_animating` already re-schedules renders while any size-anim is unfinished
  (drives + stops the loop); `advance_animations` drops finished ones.

## Edge cases
- **Position + size together** (move AND resize): 3a maps the eased position; the
  size-scale origin = that eased position (`space.element_location`), so they
  compose (scales around the sliding top-left).
- **Buffer-timing transient**: the client re-renders to the target size after a
  configure round-trip; for the first frame(s) the buffer may still be the old
  size while we apply `eased/target` scale → a brief minor mismatch that settles.
  Accepted (the spec's buffer-scaling model). ~150 ms makes it moot.
- **Floats / fullscreen**: excluded (same as 3a).
- **0/degenerate size**: clamp eased dims ≥1; skip scale if target dim is 0.

## Testing
- Pure unit (`SizeAnim`): from at start, eased mid, to at/after end; finished;
  zero-duration instant; eased dims clamped ≥1.
- Build / clippy / workspace green (the per-window active path must compile with
  the new `AtlasRenderElement::ScaledWindow` variant).
- **Display/feel-gated (user, on return):** resize a window (ratio verb / column
  resize) → it scales smoothly; close a window → neighbours that change slot size
  scale (+ slide from 3a); move+resize composes; `enable #false`/`duration-ms 0`
  ⇒ instant; fast repeated resizes stay smooth; common case (no resize) unchanged.

## Non-goals (3b)
- Open/close (map/unmap) animation — separate sub-project (needs a closing ghost).
- Float resize animation (direct manipulation stays instant).
- Capturing the OLD buffer for a true cross-fade (niri-style) — the buffer-scaling
  approximation is the chosen, simpler model.

## Dependency note
Reuses the shipped `anim` core + `window_anims` infra + the `animations {}` config
+ the render-driver loop. The byte-identical-when-empty active path is the safety
guarantee — a non-animated session cannot regress.
