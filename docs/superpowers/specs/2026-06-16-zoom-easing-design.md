# Zoom easing — design

**Date:** 2026-06-16
**Status:** drafted autonomously (user away, said "go next"; approved the
animations decomposition earlier). Spec for async review.
**Milestone:** the SECOND animations sub-project. Completes the viewport-level
"pan/zoom easing" pair (pan shipped in the animation-enabler sub-project). Rides
the same enabler (the `atlas-layout::anim` core + the render-driver loop).

## Goal

The zoom ladder / fit / reset (`Mod+z`, `Mod+scroll`, `zoom-fit`, `zoom-reset`)
currently SNAP the viewport between zoom levels. Ease the zoom transition
instead — gliding zoom (and the pan that moves with it) over the configured
duration/curve, then idle. Reuses the shipped `animations { enable duration-ms
curve }` config (one set of knobs for all viewport animations).

## Key design decision: ONE unified view glide (pan + zoom), not two

The pan-easing sub-project added a `PanAnim` glide on `Viewport`. A zoom
transition changes BOTH zoom and pan (zoom keeps the visible center fixed, then
the shell scrolls focus into view), so the two must glide **together**. Rather
than run two parallel anims with two clocks (risking desync + duplicated
lifecycle), **extend the existing glide to cover the whole view**: rename
`PanAnim` → `ViewAnim { from_pan, from_zoom, clock, easing }`. One clock drives
both, so pan and zoom are always perfectly synchronized. This is a small,
compiler-checked refactor of the just-shipped (well-tested) pan glide.

## Architecture

### 1. Pure core — `atlas-layout/src/anim.rs`
Add an f32 interpolator mirroring `lerp_point` (used for the zoom scalar):
```rust
/// Scalar interpolation: `from` at t=0, `to` at t=1.
pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}
```
Unit-tested (endpoints + midpoint). No other anim-core change.

### 2. Viewport — `atlas-layout/src/viewport.rs` (extend the glide to pan+zoom)
Rename `PanAnim` → `ViewAnim`, add `from_zoom`:
```rust
#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewAnim {
    from_pan: Point,
    from_zoom: f32,
    clock: AnimClock,
    easing: Easing,
}
// field: view_anim: Option<ViewAnim>   (was pan_anim)
```
Methods:
- `start_view_anim(&mut self, from_pan: Point, from_zoom: f32, now, duration, easing)` — sets `view_anim` (was `start_pan_anim`, now also captures the start zoom).
- `animated_pan(&self, now) -> Point` — **unchanged name + behavior** (the render already calls it): eased `lerp_point(from_pan, self.pan, …)` while gliding, else settled `self.pan`.
- `animated_zoom(&self, now) -> f32` — NEW: eased `lerp_f32(from_zoom, self.zoom, …)` while gliding, else settled `self.zoom`.
- `is_view_animating(&self, now) -> bool` (was `is_pan_animating`).
- `advance_view(&mut self, now)` (was `advance_pan`) — clears a finished glide.

`pan_point()` and `zoom()` stay the SETTLED accessors (logic / hit-test / IPC).
Only the render reads `animated_pan(now)` / `animated_zoom(now)`. `Viewport`
stays `Copy + PartialEq` (`f32` is both; the struct already holds `zoom: f32`).
Tests: rename the existing pan-glide tests to the new method names + add
`animated_zoom` tests (start=from_zoom, end=settled, eased mid).

### 3. Shell — `atlaswm/src/state.rs`
Split the non-animating settle out of `scroll_to_focus` so the zoom verbs can
reuse it without starting a second glide:
- `settle_pan_to_focus(&mut self)` — the focus-rect lookup + `viewport_mut().scroll_to(rect)` (NO animation). (Extracted from today's `scroll_to_focus`.)
- `scroll_to_focus(&mut self)` — capture `old_pan = animated_pan(now)`, `old_zoom = animated_zoom(now)`; `settle_pan_to_focus()`; then if `animations_enable` AND the settled pan moved → `start_view_anim(old_pan, old_zoom, now, duration, easing)`. Zoom is unchanged here, so `animated_zoom` is constant — pure focus-travel pan glide, identical to today's behavior. All ~17 existing `scroll_to_focus` callers are unaffected.
- `is_animating` / `advance_animations` — call `is_view_animating` / `advance_view` (rename only).

### 4. Zoom verbs — `atlaswm/src/input.rs` `handle_action`
Each zoom arm captures the displayed view BEFORE the op, applies the op, settles
focus (where it already did), then starts ONE combined glide:
- **`ZoomLadder(forward)`**: capture `old_pan`/`old_zoom`; `zoom_ladder(...)`; if it landed on a step (today's `scroll_to_focus` condition) → `settle_pan_to_focus()` (was `scroll_to_focus()`); if `animations_enable` AND not entering overview → `start_view_anim(old_pan, old_zoom, …)`. (Entering the overview from past-fit takes the overview path — no glide.)
- **`ZoomFit`**: capture `old_pan`/`old_zoom`; `zoom_fit(...)` (centers on bbox, no focus-settle — unchanged); if enabled → `start_view_anim(old_pan, old_zoom, …)`. (Fit's pan AND zoom both glide to the fit target.)
- **`ZoomReset`**: capture `old_pan`/`old_zoom`; `zoom_reset()`; `settle_pan_to_focus()` (was `scroll_to_focus()`); if enabled → `start_view_anim(old_pan, old_zoom, …)`.

### 5. Render — `atlaswm/src/winit.rs` + `backend/drm/mod.rs`
Change the zoom read from `zoom()` to `animated_zoom(now)` (the `now` is already
computed for `animated_pan` in both render paths from the pan-easing sub-project):
- winit: `let zoom = state.viewport().animated_zoom(now) as f64;`
- DRM: `let zoom = out_state.viewport.animated_zoom(now) as f64;`
The render-driver loop (`advance_animations` + re-`schedule_render` while
`is_animating`) is unchanged — it already covers the (now pan+zoom) glide.

## Edge cases

- **Overview entry/exit** (zoom past fit → overview; `Mod+Shift+z`/Escape exit):
  entering overview does NOT start a glide (overview has its own render path).
  An in-flight glide when overview opens finishes by wall-clock and clears
  (harmless — overview ignores `animated_*`).
- **Mid-glide re-trigger** (zoom again while gliding): `old_pan`/`old_zoom` are
  the DISPLAYED (eased) values, so the new glide continues smoothly — same
  property as the pan sub-project's interrupt handling.
- **Disabled / 0-duration**: no `start_view_anim` call (or instant `AnimClock`)
  → `animated_pan == pan_point` AND `animated_zoom == zoom` → `is_animating`
  false → no extra scheduling. **Byte-identical to today.**
- **`at_fit` flag**: set by `zoom_fit` on the settled viewport immediately (the
  ladder logic reads settled `at_fit`/`zoom`, not the animated value) — so
  ladder stepping during/after a glide behaves exactly as today.

## Testing

- **Pure unit:** `lerp_f32` (endpoints + mid); `animated_zoom` (from_zoom at
  start, settled at/after end, eased mid; equals `zoom()` when no glide);
  renamed pan-glide tests still pass; a combined glide animates pan AND zoom
  from one `start_view_anim`.
- **Build / clippy / workspace + drift tests green.**
- **Display-gated (the user's eyes):** `Mod+z` / `Mod+scroll` glides the zoom
  (not snaps); fit + reset glide; the pan rides the zoom smoothly (focus stays
  framed); `duration-ms`/`curve`/`enable` tune it (shared with pan); a fast
  re-trigger is smooth; overview entry is unaffected; after a glide ends the
  desktop idles.

## Non-goals

- Animations other than viewport pan+zoom (window open/close, move/reflow are
  later sub-projects).
- Animating the overview transition itself (separate, larger).
- A per-animation duration/curve (one shared `animations` config for all
  viewport animations — revisit only if the user wants per-kind tuning).

## Dependency note

Same as the pan sub-project: rides render scheduling (idle-drop still pending
its kill-Claude verification). Disabled path is byte-identical, so it cannot
regress a non-animated session.
