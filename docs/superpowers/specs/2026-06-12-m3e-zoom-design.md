# M3e — Zoom ladder + fit-plane overview: design

**Date:** 2026-06-12 · **Status:** approved by user (this session)

Implements core-spec §3's zoom block for the single existing viewport:
a fixed-step zoom ladder ending in **fit-plane**, which IS the
per-plane overview. Global overview (past fit-plane, all planes) is
M4's, out of scope here.

User decision (2026-06-12): fit-plane is a plain zoom level —
**stay-zoomed** interaction (click focuses, drags work, you zoom back
yourself). A click-to-dive picker can become an option later.

## 1. Model (atlas-layout)

- `Layout.zoom: f32`, 1.0 = 100%. Pure viewport transform: tiled
  geometry, client sizes, and all plane coordinates are untouched.
- **Visible plane rect** = `viewport_size / zoom` at the viewport
  top-left. Everything that reasons about "what's on screen" uses it:
  `scroll_to_focus`, fit math. Pan steps are config-px of SCREEN, so
  a pan step covers `step / zoom` plane px — zoomed out, you pan more
  plane per press (natural).
- **Zoom changes keep the visible center fixed** (the spec's
  "center + zoom" viewport): `top_left' = center - visible'/2`.
  *Note added post-acceptance (2026-06-13):* `zoom_set` then scrolls
  minimally (`scroll_to_focus`) to keep the focused window visible —
  user report: a center-preserving zoom-in back to 100% could leave
  the focus off-screen. When the focus is already visible the scroll
  is a no-op, so center preservation still holds; `zoom_fit` is
  untouched (it centers the bbox — everything is visible by
  construction and fit must not depend on focus).
- Ops (pure, unit-tested):
  - `zoom_ladder(forward)` — cycle `steps[0] → steps[1] → … → fit →
    steps[0]`; backward reverses. `steps` come from config (default
    `[1.0, 0.5]`), fit is always the implicit last rung. When the
    current zoom sits between rungs (a computed fit factor counts as
    the fit rung; anything else can only come from a future
    continuous gesture), step from the NEAREST rung — same
    nearest-then-step rule as the column width presets.
  - `zoom_fit()` — bounding box of every placed window plus floats,
    plus a fixed margin (32 plane px each side); zoom = the factor
    that fits the bbox in the output, **clamped to ≤ 1.0** (fit never
    zooms in); viewport centered on the bbox. Empty plane → no-op.
    Returns/holds the computed factor so the ladder knows it's "at
    fit".
  - `zoom_set(f)` / `zoom_reset()` (= `zoom_set(1.0)`).
- `Layout::zoom()` getter for the shell.

## 2. Rendering (atlaswm/src/winit.rs)

Replace `space::render_output` with: collect the space's render
elements (windows/popups) and the tab-strip solid elements, wrap every
element in smithay's `RescaleRenderElement` around the output origin
at the zoom factor, render through the existing `OutputDamageTracker`.
At zoom 1.0 this is the identity (no visual or damage change). Clients
keep rendering at native scale — the compositor downscales; no
wl_output scale change, no client re-rendering, no protocol traffic.

## 3. Input (atlaswm/src/input.rs)

The single pointer-coordinate transform becomes
`plane = viewport + raw / zoom` (PointerMotionAbsolute). Everything
downstream — click-to-focus, float move/resize grabs, seam drags,
CSD requests — already works in plane coordinates, so the zoomed view
(including fit-plane overview) is fully interactive with no further
changes. Grab deltas are plane-space automatically.

## 4. Verbs, binds, config, IPC

- Actions: `zoom-out` (ladder forward: toward fit), `zoom-in` (ladder
  backward: toward 100%), `zoom-fit` (jump to fit), `zoom-reset`
  (jump to 100%). Bindable and IPC-invocable (one-Action-enum rule).
- Default binds: `Mod+z` = zoom-out, `Mod+Shift+z` = zoom-in.
- **Mod+scroll** steps the ladder (wheel up = zoom-in, down =
  zoom-out), handled in the PointerAxis branch when the resolved Mod
  is held (the scroll is then NOT forwarded to the client).
- Config: `zoom-steps` node listing factors, default `zoom-steps 1.0
  0.5` — validated: strictly descending, each in (0, 1], at least
  one entry; errors keep last-good config as usual.
- `query viewport` gains a `"zoom"` field (e.g. `{"x":0,"y":0,
  "w":1904,"h":1029,"zoom":0.5}`). No zoom events in IPC v1 (bars can
  query; the events list already excludes viewport changes).
- Action trace logs zoom verbs with the resulting factor
  (`-> zoom 0.5` / `-> zoom fit 0.31`).

## 5. Interactions and edge cases

- **Fullscreen**: zoom applies to everything uniformly — a fullscreen
  window zoomed out shows the plane around it. Consistent; no special
  case.
- Spawning/closing/moving windows while zoomed: plane coords
  throughout; `scroll_to_focus` uses the visible rect so focus stays
  reachable. Fit does NOT auto-recompute when windows change — it's a
  snapshot taken when you step onto the fit rung (re-trigger zoom-fit
  to re-fit).
- The viewport/center math must keep `row height defaults` and
  `default_column_width` based on the UNSCALED `viewport_size` (plane
  logical units at 100%), unchanged from today.
- Damage: zoom changes mark the whole output damaged (one full
  redraw per step — fine for discrete steps).
- Winit window resize while zoomed: visible rect recomputed from the
  new size, zoom factor kept.

## 6. Testing

- atlas-layout: ladder cycling (both directions, custom steps),
  center-preserving zoom math, fit bbox + margin + clamp + empty
  no-op, visible-rect-aware scroll_to_focus while zoomed, pan
  step scaling.
- Compositor: config parsing/validation tests for `zoom-steps`;
  pointer-transform correctness is manual (acceptance: click the
  right window while zoomed out).
- Acceptance checklist: ladder via keyboard + Mod+scroll, fit with
  scattered windows incl. a float, interact-while-zoomed (focus,
  move, seam drag), `query viewport` zoom field, trace lines.

## Out of scope

- Global overview / multi-plane (M4); pinch gestures (M5);
  zoom/pan animation easing (M6); per-window labels in overview
  (documentation milestone note); click-to-dive picker (future
  option).
