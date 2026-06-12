# M3c — Resize: design

**Date:** 2026-06-12 · **Status:** approved by user (this session)

Collects three deferrals into one milestone, as queued on the roadmap:
weights/ratios for column cells and split children (was M2d-2), fine
column width beyond the Alt+s presets, and float resize (keyboard +
mouse). Born inside the `Mod+r` resize submap that M3b's submap
machinery was built for.

## 1. Verbs and targeting: innermost-first

One resolution rule shared by keyboard and mouse. A resize along an
axis applies to the nearest enclosing thing that can flex on that axis,
walking outward from the focused window:

- **grow/shrink X** — nearest ancestor **h-split**: shift the window's
  share within it. No h-split anywhere up the path: change **column
  width** by ±step (push-X per the core spec: the column widens, later
  columns in the row slide over; the plane absorbs growth, nothing
  shrinks to make room).
- **grow/shrink Y** — nearest ancestor **v-split**: shift share. Else,
  if the column has more than one cell: the cell's **weight within the
  column** (height is shared inside the column, per the core spec).
  Else (single cell, no v-split): fall through to **row height**.
- **grow/shrink row** — explicit verb, always the focused window's
  whole row: height changes ripple along Y (rows below slide).
- **Floats** — the same X/Y verbs step the float's rect (keyboard
  path); row verbs are no-ops on floats.

User decision (2026-06-12): innermost-first chosen over
"column/row always" and "outermost-first with Shift reaching inside".
Mental model: "resize the thing immediately around me."

## 2. Layout-crate model

- **Weights replace equal shares** in the two places shares exist:
  cells within a column, and children within a `Node::Split`. Geometry
  derives as `weight / total × extent`. A minimum share clamp keeps any
  child from collapsing (no zero-height cells). Tabs are unaffected
  (one visible child fills the cell).
- **Columns keep absolute px width; rows keep absolute px height.**
  Fine resize is ±`step-px`; the existing preset cycle (Alt+s) stays
  and already snaps to the nearest preset from any width.
- New public API (names indicative):
  - `resize_focused(axis, delta_px)` — innermost-first keyboard verb;
    share adjustments convert `delta_px` to a weight delta against the
    parent's pixel extent.
  - `resize_row(delta_px)`.
  - Seam support (§3): `seam_grab(window, plane_point) -> SeamGrab`
    returning per-axis seam handles, and `drag_seam(handle, delta_px)`.
  - Float keyboard steps reuse the existing `set_float_rect`/float
    plumbing internally; floats clamp to a minimum size.
- Minimums (constants, config later if wanted): column width and row
  height ≥ 100 px; split/cell share ≥ 5%; float ≥ 50×50 px.

## 3. Mouse: `Mod+RightClick`-drag

The natural sibling of the existing `Mod+drag` float move.

- **Tiled window → seam drag.** At button-down the layout resolves the
  two seams nearest the pointer: pointer in the left/right half of the
  window picks the vertical seam at the window's left/right edge;
  top/bottom half picks the horizontal seam (corner-style resize).
  Each seam resolves innermost-first **at that edge**: a split seam
  moves weights between the two adjacent children; a column edge
  resizes the column to the seam's left (push-X); a row edge resizes
  the row above (ripple-Y). Motion drags both axes continuously.
  Sheet-boundary edges (no seam beyond) resolve to the column/row
  itself — dragging the right edge of the last column still resizes it.
- **Float → corner resize** from the nearest quadrant; port of
  smallvil's `resize_grab.rs` at the smithay v0.7.0 tag (a new
  `ResizeGrab` in `grabs.rs` beside `MoveFloatingGrab`).
- **Client resize requests** (CSD edge drags, `xdg_toplevel.resize`)
  are honored for floats, mapped onto the same resize grab. Tiled
  windows ignore client resize requests in M3c.
- The hit-testing lives in the layout crate so the same seam machinery
  can serve touch targets in M5.

User decision (2026-06-12): full mouse story (floats + tiled seams)
over floats-only and keyboard-only.

## 4. Config and submap

- Default config: `"Mod+r" "submap:resize"` (user decision: keep the
  natural default; nested-under-Hyprland testers override it in their
  own config — config + live reload exist since M3a).
- Default `resize` submap (bare keys, M3b shape):
  - `h` / `l` — shrink / grow X
  - `j` / `k` — shrink / grow Y
  - `Shift+j` / `Shift+k` — shrink / grow row height
  - `s` — cycle width presets (also stays on `Mod+s` at top level)
  - `Escape` / `Return` — exit
- New config section: `resize { step-px=50 step-share=0.05 }`
  (keyboard step in px for columns/rows/floats, share step for
  weight-based targets). Validated like the rest of the config
  (reject ≤ 0).
- New `Action` variants dispatched by binds and (later) IPC, per the
  one-Action-enum architectural rule.

## 5. Testing

- TDD in `atlas-layout`: weight distribution and clamps, innermost-
  first targeting and both fall-throughs, push-X/ripple-Y ordering
  preserved under resize sequences, seam resolution at edges and sheet
  boundaries, float minimums.
- Compositor: manual nested acceptance checklist in the plan (azerty
  bindings, Mod+RMB on tiled seams / float corners / CSD resize).

## Out of scope

- Tiled CSD resize requests (ignored in M3c)
- Touch seam targets, generous hit areas (M5)
- Resize animations (M6)
- Configurable minimums (constants for now)
