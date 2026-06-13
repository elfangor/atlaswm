# M4d-2 — Overview drag (move windows between planes): design

**Date:** 2026-06-13 · **Status:** proposed (user delegated). Completes the
global overview: core-spec §3 "drag windows between planes" in overview.
Builds on M4d-1's overview render/grid + M4a's by-id `adopt_window` move.

**Test note:** M4d-2 sits on M4d-1's render (compile-verified only). Its
*logic* (grid hit-test, by-id move) is unit-testable and independent of the
render's pixel correctness; test overview (M4d-1) + drag (M4d-2) together.

## 1. Press → record, release → decide

M4d-1 jumped on **press**. To let a press become a drag, the jump moves to
**release**, with a click-vs-drag decision:

- `AtlasState.overview_drag: Option<OverviewDrag>` where
  `OverviewDrag { window: Option<WindowId>, from_plane: PlaneId, coord:
  Point, start_screen: Point }` — the overview hit captured at press
  (`window`/`from_plane`/`coord` from `overview_hit`; `start_screen` the
  raw screen press position).
- **Press** in overview (a pointer-down on a cell): record `overview_drag`,
  do NOT act. (If the press is outside every cell, record nothing.)
- **Release** in overview, with `overview_drag = Some(d)`:
  - `moved = |release_screen − d.start_screen| > DRAG_THRESHOLD` (e.g.
    10 px).
  - **Drag-move:** if `d.window` is `Some(win)` AND the release hits a cell
    whose plane `≠ d.from_plane` AND `moved` → **move `win` from
    `d.from_plane` to the release plane** (by id), stay in overview (the
    next render shows it in the target cell).
  - **Click-jump:** else if `!moved` → jump (M4d-1 behavior): `switch_plane(d.from_plane)`,
    focus `d.window` (the window at `d.coord`), leave overview.
  - **Cancel:** else (moved within the same cell, or released off all
    cells) → no-op, stay in overview.
  - Clear `overview_drag`.
- **Motion** in overview passes `under = None` to `pointer.motion` (no
  client gets pointer focus while the overview is up) — overview is a
  compositor view, not a surface.

## 2. By-id move

`AtlasState.move_window_to_plane(id, from: PlaneId, to: PlaneId)` — the
non-following sibling of M4a's `move_focused_to_plane`:

- `remove_window(id)` from `from`'s layout (source focus falls to a
  neighbor, handled by `remove_window`).
- `adopt_window(id)` on `to`'s layout (keeps the id — disjoint id-bases keep
  it globally unique; it becomes a new column there, focused on that
  plane).
- `window_plane[id] = to`.
- `sync_layout()`. Does NOT change `self.active` (you're in overview,
  viewing the grid — the move is visible in the cells, you don't follow).
- Trace `overview move <id> <from>→<to>`. No new IPC event in v1 — a bar
  re-derives the new plane from `query windows` (the `plane` field); the
  move is an interactive overview action, not bar-critical. (Noted as a
  possible later `window` "plane-changed" event.)

## 3. Drag feedback (minimal)

Shipping a drag with no feedback repeats the recurring UX gap, so v1 adds
the smallest useful cue: while `overview_drag` is active AND `moved`, the
overview render **brightens the cell border under the cursor** (the
prospective drop target) — reusing M4d-1's per-cell frame, drawn with the
accent color for the hovered cell instead of (or in addition to) the
active-plane frame. No dragged-window "ghost" that follows the cursor
(that's a bigger render piece — M6 eye-candy). So: you press a window,
drag, the target cell lights up, release → the window lands there.

## 4. Edge cases

- **Drag to the SAME plane's cell**: no plane change → cancel (no-op). (A
  press+release in the same cell with no move is a click → jump.)
- **Drag to an empty plane's cell**: valid — the window moves there
  (`adopt_window` on an empty layout makes it the first column).
- **Drag the only window off its plane**: source plane becomes empty (stays
  in the pool; overview shows an empty cell). Fine.
- **Close a window mid-drag** (the dragged window's client exits): the
  `overview_drag.window` id may go stale; on release, `move_window_to_plane`
  / focus tolerate an unknown id (remove/adopt/set_focus are no-ops on a
  gone id — confirm). Guard: if the dragged id is no longer in
  `self.windows` at release, cancel.
- **Plane verbs / scratchpads**: unreachable while in overview (input
  suppressed by M4d-1) — no interaction.
- The window's id is unchanged by the move, so `self.windows` /
  `window_tags` stay valid (tags ride along, as in M4a).

## 5. Testing

- atlaswm: `move_window_to_plane` is compositor-side (pool mutation) — the
  pure parts (`overview_hit` already tested in M4d-1; the click-vs-drag
  threshold logic can be a small pure helper `drag_outcome(start, end,
  from_plane, hit) -> enum {Move(to), Jump, Cancel}` tested on points). Add
  that helper + test.
- The drag input wiring + render highlight are manual (acceptance).
- Acceptance: in overview, drag a window from one cell to another plane's
  cell → it moves there (and is gone from the source); the target cell
  highlights during the drag; a plain click still jumps; dragging within a
  cell or off-grid does nothing; `query windows` shows the moved window's
  `plane` changed and `id` unchanged; a tag on the moved window rides along.

## Out of scope (later)

- Dragged-window **ghost** that follows the cursor (M6 eye-candy / the
  visual-feedback layer).
- Drag to **reorder planes** (move a whole cell).
- A dedicated IPC `window` "plane-changed" event (re-query suffices).
- Touch drag in overview (M5).
