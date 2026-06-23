# Window open animation ("pop in") — design

**Date:** 2026-06-23
**Status:** approved, pending implementation plan

## Summary

Animate a newly-mapped application window *appearing*: it **fades + scales in**
("pop in") — opacity `0→1` and scale `0.9→1.0` around its centre — over the
configured animation duration. This is the next animation sub-project after the
viewport pan/zoom easing and the window move (3a) + size (3b) animations; it
rides the same animation enabler.

**Scope is open only.** Close animations are explicitly *out of scope* (see
Non-goals) — a window's `wl_surface`/buffer is destroyed on close, so animating
it out requires snapshotting its last frame into a GPU texture, a meaningfully
larger lifecycle change left for a dedicated future sub-project.

## Decisions (agreed during brainstorming)

1. **Transitions:** open only. No close animation.
2. **Effect:** fade + scale ("pop in"). `scale = lerp(0.9, 1.0, p)`,
   `alpha = p`, where `p` is the eased progress `0..1`.
3. **Window scope:** all application windows — tiled **and** floating
   (dialogs, `Mod+drag` floats); a window that opens fullscreen scales from the
   screen centre. **Excludes** layer-shell surfaces (waybar, wallpaper, the
   wofi launcher) — they appear instantly.
4. **Config:** reuse the existing `animations { enable  duration-ms  curve }`
   block (the same knobs as every other animation). Start-scale is a hardcoded
   constant `START_SCALE = 0.9` (no new config surface). `enable #false` or
   `duration-ms 0` ⇒ instant, **byte-identical** to today.

## Architecture

The design mirrors the shipped window-move (3a `PointAnim` / `window_anims`)
and window-size (3b `SizeAnim` / `window_size_anims`) sub-projects.

### Core (`atlas-layout`) — `OpenAnim`

A small, pure, time-based type built on the existing `anim` core (`AnimClock`,
`Easing`, `lerp_f32`):

```
pub struct OpenAnim { clock: AnimClock, easing: Easing }

impl OpenAnim {
    const START_SCALE: f32 = 0.9;
    pub fn new(now, duration, easing) -> Self
    pub fn progress(&self, now) -> f32          // eased 0..1
    pub fn scale(&self, now) -> f32             // lerp(START_SCALE, 1.0, progress)
    pub fn alpha(&self, now) -> f32             // progress (clamped 0..1)
    pub fn finished(&self, now) -> bool
}
```

Stateless/time-based like the other anims — every frame computes from the
absolute `now`. Unit-tested in `atlas-layout` (progress→scale/alpha mapping,
clamping, finished). No layout geometry changes — `OpenAnim` is presentation
only.

### Shell state

`AtlasState.window_open_anims: HashMap<WindowId, OpenAnim>` — a sibling of
`window_anims` and `window_size_anims`.

### Start (the trigger)

In **`AtlasState::map_window`** — the single choke point that both the Wayland
map-on-commit path and the X11 `map_window_request` path route through to place
a new window. After the window is placed, if animations are enabled
(`config.animations.enable && duration_ms > 0`), insert an `OpenAnim { now,
duration, curve }` keyed by the new window's id, then `schedule_render`.

- Layer-shell surfaces never pass through `map_window`, so they are excluded for
  free (no special-casing).
- Tiled and floating windows both flow through `map_window` → both animate.
- A fullscreen-on-map window animates too (scaled around the centre of its
  output by the render path).

### Render (the per-window path)

Extend the **existing per-window render path** that the 3b size-scale added to
`output_elements` (and `output_elements_for_plane`). That path is already
byte-identical to the flat Space batch when no window is size-animating, and
switches to a per-window element list during a transient anim.

For a window with an active `OpenAnim`:
- render its surface with **`alpha = open.alpha(now)`** (the `render_elements`
  alpha argument), and
- wrap it in a **`RescaleRenderElement` scaled by `open.scale(now)` around the
  window's centre** (the same fixed-point rescale used for zoom/overview/size).

Composition with a concurrent size-anim (rare — a window resized in its first
~150 ms): multiply the scales, take the open alpha. The per-window path computes
one combined `(scale, alpha)` per window.

**Safety property:** when no window is open- *or* size-animating, `output_elements`
takes the original flat Space batch — byte-identical to before. With animations
disabled, no `OpenAnim` is ever inserted, so the path is byte-identical always.

Active-output render path only: a non-active divergent output (Phase 3d) renders
its plane raw, with no open animation — consistent with the move/size/zoom anims.

### Drive + stop (the loop)

- `AtlasState::is_animating(now)` gains a check for any unfinished
  `window_open_anims` → the existing self-sustaining, vblank-paced render loop
  (render → `advance_animations` → if still animating, `schedule_render`) keeps
  driving frames for the pop's duration, then idles.
- `AtlasState::advance_animations(now)` drops finished open anims.

### Cleanup

Drop a window's `OpenAnim` on:
- finish (`advance_animations`),
- close (`remove_managed_window`),
- hidden-tab unmap,

exactly as `window_anims` / `window_size_anims` are cleaned up.

## Config

No new config. Reuses `animations { enable  duration-ms  curve }`:
- `enable #false` ⇒ `map_window` inserts no clock ⇒ instant, byte-identical.
- `duration-ms 0` ⇒ instant (the `AnimClock` is immediately finished).
- `curve` ⇒ the `Easing` used for the pop (default ease-out-cubic).

## Non-goals (out of scope)

- **Close / unmap animations** — needs a texture snapshot of the window's last
  frame before its buffer is destroyed; a dedicated future sub-project.
- **Move/swap/eject reflow** — neighbours sliding to fill a closed window's gap;
  a separate roadmap item (the cheap "close" alternative).
- **Per-window or per-app open-effect config** (window rules choosing an effect)
  — not now.
- **Layer-shell surface animations** (wofi/bars popping) — deliberately excluded.
- **Divergent (non-active) output** open animations.
- A configurable start-scale — hardcoded `0.9`.

## Testing

- **`atlas-layout` unit tests** for `OpenAnim`: progress→scale (0.9→1.0)/alpha
  (0→1) mapping, clamping at the ends, `finished`, and the `duration 0` /
  instant case.
- **Display-gated** (the render): the user confirms a new window pops in (fade +
  subtle grow); tiled, floating, and fullscreen-on-open all pop; bars / wallpaper
  / the wofi launcher do **not**; `enable #false` and `duration-ms 0` are instant;
  `curve` / `duration-ms` tune it; and a fast burst of opens stays smooth.

## Safety / behaviour-neutrality argument

With animations disabled (or `duration-ms 0`), no `OpenAnim` is ever inserted in
`map_window`, so `is_animating`, `advance_animations`, and the per-window render
path all see an empty `window_open_anims` and behave exactly as today — the
flat Space batch, byte-identical. The feature only ever *adds* transient
per-window rendering during a pop, on the active output, for application windows.
