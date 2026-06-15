# Seam / quadrant highlight — design

**Date:** 2026-06-15
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Interaction-feedback UX — the **pointer-driven** part (the
keyboard resize-target highlight shipped as
`2026-06-15-resize-target-highlight-design.md`; the bar half ships as
`contrib/waybar/atlas-submap`).

## Goal

Show which seam (tiled) or edge/corner (float) a `Mod+RightClick` resize drag
will move — **before** you click (predictive hover while Mod is held) and **while**
dragging — so you don't grab the wrong seam (notably: a corner drag also grabs
the whole-row height seam). The highlight is the seam **line(s)** drawn at the
exact boundary, in the same colour/width as the keyboard resize-target highlight.

Scope: tiled seams **and** float edge/quadrant.

## Background

- `Layout::seam_grab(id, at) -> Option<SeamGrab>` resolves the two seams a drag
  at plane-point `at` inside tiled window `id` controls: `SeamGrab { x:
  Option<SeamTarget>, y: Option<SeamTarget> }`. `SeamTarget` variants
  (`ColumnWidth`, `RowHeight`, `CellBoundary`, `SplitBoundary`) each carry window
  **anchors** captured at grab time, so a seam can be re-located against the
  current layout (and skipped if it drifted) — exactly what `drag_seam` does.
- The pointer location IS plane coordinates (`pointer.current_location()` —
  windows are mapped into the Space at plane rects, the output sits at the
  viewport offset, and the zoom transform is already applied), so no transform is
  needed to hit-test or place plane-space overlays.
- The float quadrant is resolved inline in `input.rs` at button-down: `edge_x =
  if loc.x < rect.x + rect.w/2 { -1 } else { 1 }` (same for `edge_y`).
- The shell already renders plane-space solids above windows on the active output
  via the `tab_strips` pipeline; the resize-target highlight concats extra rects
  into that slice. The seam highlight reuses the same path and the same
  `appearance { resize-highlight  resize-highlight-width }` config.

## Architecture decision: render-time hover + a drag stash

**Hover (pre-drag) is computed at render time, gated on `mod_held()`** — mirroring
`active_highlight_strips`. Each frame, if Mod is held and the pointer is over a
managed window, resolve the seam/edge live and draw it. No per-motion state and
no scattered clears: releasing Mod simply stops the render next frame (the
continuous render loop).

**During a drag, a stashed identity is used, not live re-resolution.** The seams
are fixed at button-down; re-resolving `seam_grab` at the live pointer would make
the highlight jump to a neighbouring seam as the pointer crosses a midpoint while
the real drag keeps its original seams. So when a seam / float-resize grab starts,
`AtlasState.drag_resize` is stashed and cleared on release. The line **geometry**
is still recomputed from the current layout each frame, so the highlight tracks
the moving seam as the drag resizes.

```rust
// atlaswm shell
pub enum DragResizeViz {
    Seam(atlas_layout::SeamGrab),
    Float { id: WindowId, edge_x: i32, edge_y: i32 },
}
// AtlasState.drag_resize: Option<DragResizeViz>
```

## Pure core (atlas-layout, unit-tested)

```rust
impl Layout {
    /// Plane-space line segments for the seams a drag controls, for the seam
    /// highlight. Mirrors `drag_seam`'s anchor-validated target resolution; a
    /// seam whose anchors no longer match the current layout is skipped.
    pub fn seam_lines(&self, grab: &SeamGrab) -> Vec<(Point, Point)>;
}

/// The float edge(s) a Mod+RightClick resize at `at` grabs: -1 left/top,
/// +1 right/bottom, per axis (the quadrant under the pointer).
pub fn float_resize_edges(rect: Rect, at: Point) -> (i32, i32);

/// Plane-space line segments along a float's grabbed edge(s) (an L for a corner).
pub fn float_edge_segments(rect: Rect, edge_x: i32, edge_y: i32) -> Vec<(Point, Point)>;
```

`seam_lines` per variant (each from the current layout geometry / placements):

- `ColumnWidth { r, c, sign }` — a **vertical** segment at the column boundary
  (right edge of column c for `sign +1`; left edge of column 0 for `sign -1`),
  spanning the column's full height (= the row height — union of that column's
  windows' y-extent).
- `RowHeight { r, sign }` — a **horizontal** segment at the row boundary (bottom
  of row r for `+1`, top of row 0 for `-1`), spanning the row's full width (union
  of that row's windows' x-extent).
- `CellBoundary { a, b, .. }` — a **horizontal** segment at the shared edge of the
  cell pair (`a` above, `b` below: `y = a_rect.bottom`), spanning the column width
  (`a_rect.x .. a_rect.x + a_rect.w`).
- `SplitBoundary { a, b, horizontal, .. }` — the shared edge of the split-child
  pair: vertical (`x = a_rect.right`) for a horizontal split, horizontal (`y =
  a_rect.bottom`) for a vertical split, spanning the pair's overlapping extent.

`float_resize_edges` is the exact midpoint test currently inline in `input.rs`,
extracted so the grab and the hover share one implementation (the grab is
refactored to call it). `float_edge_segments` returns the segment along each
grabbed edge: `edge_x == +1` → right edge, `-1` → left; `edge_y == +1` → bottom,
`-1` → top — one segment per nonzero axis (a corner yields two).

## Shell

**Lifecycle:** in `input.rs`, where `DragMode::Seam(seams)` is built, also set
`self.drag_resize = Some(DragResizeViz::Seam(seams))`; where `DragMode::ResizeFloat
{ id, edge_x, edge_y, .. }` is built, set `Some(DragResizeViz::Float { id, edge_x,
edge_y })`. A `MoveFloat` (Mod+left) sets nothing. `PlaneDragGrab` clears
`data.drag_resize = None` when the grab ends (button release).

**Render assembly:** `active_seam_strips(&self) -> Vec<(Point, SolidColorBuffer)>`:

1. If `self.drag_resize` is `Some(v)` → segments: `Seam(g)` → `seam_lines(&g)`;
   `Float { id, edge_x, edge_y }` → `float_edge_segments(float_rect(id), …)`.
2. Else if `mod_held()` and not `overview`/`locked`/`fullscreen.is_some()`:
   `pointer.current_location()` → `at`; `space.element_under(loc)` → window → id;
   if floating → `float_edge_segments(rect, float_resize_edges(rect, at))`; else
   → `seam_lines(&seam_grab(id, at)?)`. Pointer over nothing managed → empty.
3. Thicken each `(Point, Point)` segment into a `SolidColorBuffer` rect using
   `config.resize_highlight` colour and `config.resize_highlight_width` (centred
   on the line); return them.

Concat `active_seam_strips()` into the strips slice at **both** `output_elements`
call sites (winit + DRM active-output `None =>` arm), exactly as the resize-target
highlight does — plane-space, above windows, active output only (the DRM divergent
arm is untouched).

## Config

None new. Reuses `appearance { resize-highlight  resize-highlight-width }` (the
seam highlight is the same resize-feedback family). `resize-highlight-width 0`
turns both the keyboard and seam highlights off.

## IPC

None.

## Edge cases

- Pointer over empty space, a layer surface, or an unmanaged window → no
  highlight.
- Overview / lock / a fullscreen window present → no highlight (consistent with
  the keyboard highlight; drags are suppressed there too).
- `Mod+left` move-float drag → no resize viz (move isn't a resize).
- A seam whose anchors drifted (a window closed mid-drag) → that segment is
  skipped by `seam_lines` (mirrors `drag_seam` bailing).
- `resize-highlight-width 0` → empty (off).
- During a drag, the highlight tracks the moving seam (geometry recomputed each
  frame from the stashed identity).

## Testing

- **atlas-layout (pure):** `seam_lines` per `SeamTarget` (a column seam is
  vertical at the boundary spanning the row height; a row seam is horizontal
  spanning the row width; a cell seam is horizontal at the pair's edge; a split
  seam matches the split orientation); the corner case (both x and y) yields two
  segments. `float_resize_edges` per quadrant (the four corners + edge-centred
  points). `float_edge_segments` per edge/corner (one segment per nonzero axis).
- **No new shell unit test** — the hover/drag wiring + render are display-gated,
  validated in daily use (consistent with the project's pattern).

## Non-goals / future

- Highlighting on hover *without* Mod held (would be noisy; Mod is the deliberate
  "I'm about to resize" gesture).
- A distinct seam colour (reuses the resize-highlight colour for one coherent
  resize-feedback look; a separate key can be added later if wanted).
- Snapping / numeric size readout during the drag (text overlay) — a later add on
  top of the text-rendering capability.
