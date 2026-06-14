# M5 Phase 3 — multi-output

**Goal:** make the two monitors behave like one extended desktop instead of
two overlapping mirrors with a ghost cursor. Driven by real-hardware feedback
(2026-06-14): the cursor shows on both screens, and only one monitor responds
to pan/focus.

## Why it's broken today
- Every output is mapped at screen origin `(0,0)` (DRM `connector_connected`,
  winit), so there's no combined screen layout.
- `active_output` is hardwired to `0`; pan/zoom/focus only ever touch it.
- One global pointer (`last_pointer_screen`) is drawn on **every** output, so
  the cursor appears on both at the same coords.

Each `OutputState` already owns its own `viewport` — that part generalizes.
The missing piece is a **combined screen space** the outputs are laid out in,
a pointer that lives in it, and an active output that follows the pointer.

## Model
- **Shared plane, per-output viewport.** Every output shows the active plane,
  but each at its own pan/zoom — so the two monitors are two independent
  windows into the one infinite plane (an extended desktop over the plane).
  (Per-output *different* plane attachment stays a later refinement.)
- **Combined screen space.** Each `OutputState` gets a `global_pos:
  Point<i32, Logical>` — its origin in a left-to-right layout (output 0 at
  x=0, output 1 at x=width0, …). The union of output rects is the area the
  pointer roams.
- **Pointer lives in the global space, active output follows it.**
  `last_pointer_screen` is a global-space position. Relative motion (libinput)
  accumulates + clamps to the union. The output whose global rect contains the
  pointer becomes `active_output`; pan/zoom/focus/scroll then target the
  monitor your mouse is on.
- **Cursor on the containing output only.** Each output draws the cursor iff
  the global pointer is inside its global rect, at the local position
  `global - global_pos`.
- **Screen → plane.** local = `global − active.global_pos`; plane =
  `(local − content_offset)/zoom + pan` of the **active** output's viewport.

## Increments (each gated + committed; hardware-tested by the user)
1. **3a — combined pointer + per-screen cursor + active-follows-pointer.**
   `global_pos` on `OutputState`, assigned left-to-right at output creation.
   Relative motion roams the union and sets `active_output`. Cursor renders
   only on its output. **Fixes both reported pains.** winit (one output at
   `(0,0)`) is behavior-neutral. (This doc's scope here.)
2. **3b — per-output focus polish:** keyboard/window-move targeting follows
   the active output; `scroll_to_focus` on the active output only.
3. **3c — output arrangement + hotplug:** configurable layout
   (`output "DP-1" { position … }`), robust connect/disconnect, recompute
   layout + pointer clamp on change.
4. **3d — per-output plane attachment (optional):** attach a specific plane
   to a monitor (`attach-plane` verb), the spec's shared-plane model.

## Out of scope / deferred
- Per-output plane attachment (3d) — different plane per monitor.
- Configurable arrangement + hotplug (3c) — v1 lays outputs left-to-right in
  connector-enumeration order, equal top alignment.
- Per-output exclusive zones already work (per-output `usable`); layer
  surfaces still attach to one output via the layer map.

## Testing
- Pure-ish: the global↔local↔plane coordinate helpers can be unit-reasoned.
- Visual/interaction (cursor on the right screen, active follows pointer, pan
  the monitor under the mouse) is **hardware feel-test** — the user has the
  dual-monitor box now.
