# M4d-1 — Global overview (render + click-to-jump): design

**Date:** 2026-06-13 · **Status:** proposed (user delegated; OPEN items
flagged). **HIGH-RISK render task** — multi-plane scaled rendering is novel
and its visual correctness can only be confirmed by running nested; the
plan isolates it and the acceptance run is the real gate.

Core-spec §3 global overview: a separate mode (not a zoom step within one
plane) showing **all planes as live mini-canvases in a grid**; click to
jump; drag windows between planes. **M4d-1 = render + click-to-jump +
toggle.** Drag-between-planes → **M4d-2**.

## 1. Mode + entry/exit

- `AtlasState.overview: bool`. When true, the render path draws the grid
  and input is interpreted as overview navigation; the layout/planes are
  untouched (overview is a pure view, like gather/summon are borrows).
- **Entry:** `overview-toggle` action (bindable + IPC), AND — the spec's
  "continue zoom-out past fit-plane" — when the active plane is already at
  the **fit rung** and `zoom-out` (`ZoomLadder(true)`) fires again, enter
  overview instead of wrapping to 100%. So the natural ladder becomes
  `100% → 50% → fit → overview`.
- **Exit:** `overview-toggle` again; OR `zoom-in` (`ZoomLadder(false)`)
  while in overview → back to the active plane at fit; OR clicking a
  plane/window (jump, §3); OR Escape (added to the input Escape hatch
  alongside submap-exit). Exiting overview does NOT change zoom of the
  underlying plane unless a jump happened.
- **Scratchpad interaction:** entering overview dismisses any gather/summon
  (`dismiss_scratchpads`) — overview is a top-level view of the real
  planes.
- Default bind: **OPEN** — reuse the zoom ladder (Mod+z past fit) so no new
  key is needed; a commented `overview-toggle` example in DEFAULT_CONFIG.
  (Avoids another azerty-fragile default.)

## 2. Render (winit.rs) — the hard part

Today the Redraw arm renders ONE `active_layout()` via
`render_elements_for_region` + `RescaleRenderElement`. Overview renders
EVERY plane, each scaled into a grid cell. Because `Window: AsRenderElements`,
a plane's windows render directly from their surfaces — independent of the
Space mapping — so non-active planes (unmapped by `sync_layout`) still draw.

**Grid (pure helper `overview_grid`, shared with input):** for `n` planes,
`cols = ceil(sqrt(n))`, `rows = ceil(n/cols)`; `cell = output / (cols,rows)`
with a fixed inner margin/gap. For plane index `i`: cell at `(i%cols,
i/cols)`. Each cell shows the plane's **content bbox** (bounding box of its
placements + margin; a default centered box if empty), scaled to fit:
`scale_i = min(cell_inner.w/bbox.w, cell_inner.h/bbox.h)` clamped `≤ 1`;
content centered in the cell → `cell_content_origin`. The helper returns
`Vec<OverviewCell { plane_id, cell_rect, bbox, scale, content_origin }>`.

**Per-plane element transform:** for each `(id, plane_rect)` in plane `i`'s
placements, render the window's elements at `loc = plane_rect.loc -
bbox.loc` (logical; output scale 1 so logical == physical), then wrap each
in `RescaleRenderElement::from_element(elem, origin, scale_i)` with
`origin = content_origin / (1 - scale_i)` — the rescale fixed-point that
maps a window at `loc` to `content_origin + loc·scale_i`. All of a plane's
windows share that origin+scale, so they scale together into the cell.
(Derivation: `RescaleRenderElement` gives `new = O + (loc−O)·s`; solving
`new = content_origin + loc·s` for `O` independent of `loc` yields `O =
content_origin/(1−s)`.) Windows never exceed the bbox (it bounds them), so
scaled content stays within the cell — no crop needed for v1.

**Cell chrome:** a `SolidColorRenderElement` border per cell (thin frame),
brighter/accent for the **active** plane, drawn at cell coords (wrapped in
an identity `RescaleRenderElement` for a uniform element type, as the M3e
path already does for strips). Background clear stays.

**Live frames:** while in overview, send frame callbacks to **every**
window in `self.windows` (not just the Space's active set) so all clients
keep drawing — that's what makes the mini-canvases live. (Today
`send_frame` runs over `space.elements()` = active only.)

**Element type:** reuse the M3e `AtlasRenderElement` enum (Window + Solid),
all wrapped in `RescaleRenderElement`. The overview path builds the element
Vec directly; at `overview == false` the existing single-plane path is
unchanged.

## 3. Input — click-to-jump (inverse transform)

In overview, a pointer press maps screen → which cell → which plane →
which window, using the SAME `overview_grid`:

- Find the cell containing the press; its `plane_id`.
- Inverse-transform: `loc = (screen − content_origin) / scale_i`;
  `plane_coord = bbox.loc + loc`.
- The plane's placement whose rect contains `plane_coord` → the target
  window (if any).
- **Action:** `switch_plane(plane_id)`; if a window was hit, `set_focus`
  it; set `overview = false`; sync. Clicking empty cell area → jump to the
  plane (no focus change beyond the plane's own). Clicking outside all
  cells → no-op (stay in overview).
- While in overview, normal tiling input (focus/move/resize/spawn) is
  **suppressed** (overview is navigation-only in M4d-1; drag-to-move is
  M4d-2). Keyboard: Escape and the zoom-in/overview-toggle exits work;
  other binds are ignored while `overview` (cheap guard at the top of
  `handle_action`, except the exit verbs).

## 4. IPC

- Snapshot gains `overview: bool` AFTER `summon`. `query overview` → bool.
- Event `{"event":"overview","change":"enter"|"exit"}`.
- `active_plane` stays the underlying plane. Trace: `overview enter (n
  planes)` / `overview exit`.

## 5. Testing

- atlaswm: `overview_grid(n, output)` pure helper — cols/rows, cell rects
  tile the output, scales ≤ 1, content centered; and the inverse
  (`overview_hit(grid, screen) -> Option<(PlaneId, Point)>`) round-trips a
  point in a cell back to a plane coord. Verb parsing.
- atlas-ipc: round-trips for the `overview` snapshot field + event.
- **Manual (the real gate):** toggle overview → all planes visible as a
  grid of live mini-canvases; the active plane is highlighted; windows
  render scaled and keep updating (run `watch date` somewhere); click a
  window → jump to its plane focused, overview exits; click an empty plane
  → jump there; zoom-out past fit enters overview, zoom-in exits;
  `atlasctl query overview` + subscribe events.

## Out of scope (M4d-2 / later)

- **Drag windows between planes** in overview (move-by-id across planes —
  M4d-2; needs the by-id move the M4a `adopt_window` already enables).
- Per-window/per-plane **labels** (app-id/title/plane name) — needs text
  rendering (a later eye-candy/docs pass).
- The **touch** pinch-past-fit gesture (M5).
- Overview **animation** (slide/zoom easing — M6).
- Reordering planes by dragging cells; plane thumbnails for empty planes.
