# Offset rows (B-lite) + row focus jumps — design

**Date:** 2026-06-22
**Status:** drafted (brainstormed with the user 2026-06-22; design approved).
**Milestone:** layout grammar — free horizontal placement of a *row* within a
cluster, so a window pushed into a new row keeps its horizontal position (and can
be slid under any column), instead of always snapping to the cluster's left edge.

## Problem

The plane's tiled model is **rows of columns**: `Layout.rows: Vec<Row>`, each
`Row` a left-to-right strip of `Column`s, each column a vertical stack of cells.
With five windows `A B C D E` (one row, five columns), pressing **move-down** on
`D` (`Mod+Shift+j`) ejects it into a new row — but the new row is empty, so the
code that *means* to preserve horizontal position (`column_at_x` on an empty row)
returns index 0 and `D` lands at x=0, **under A**. There is no way to drop it
under C or E. The same left-edge bias applies to move-up creating a top row.

(Confirmed in code: `move_vertical` captures `src_x` before detaching, but on a
newly-created empty row `column_at_x` is always 0; moving into an *existing*
populated row inserts `D` as a new **column** at the x-matching position — it
never stacks, and the common single-row case always hits the x=0 path.)

## Goal

A window pushed into a **new** edge row drops **straight down/up** — the new row
carries a horizontal offset equal to the window's current left edge — and can then
be **slid left/right to sit under any column** of the adjacent row (snap-aligned),
and **moved back up to re-merge** into the row above at the matching column.

Plus a small companion: **jump focus to the first / last column of the current
row** (Home/End for a wide row).

**Safety property:** the new `Row.x_offset` defaults to `0`; an all-`0` layout is
**byte-identical** to today. The 146 `atlas-layout` tests are the regression
guard. No existing single-row / contiguous-row behaviour changes.

## Non-goals (explicitly out of scope)

- **B-full / arbitrary 2D free placement** of tiled windows (every window at its
  own (x,y)). That rewrites the packed-grid core ~50 ops rely on and largely
  duplicates *groups*. Not now.
- **Multiple independently-offset windows in one visual band.** A row stays
  **contiguous after its offset** — one offset per row. Two windows side-by-side
  in an offset row pack from the offset; you cannot independently place them.
- A **move-to-row-start/end** placement verb. The row-jump verbs are **focus
  only** (user's call). A move variant can be a later add.
- Config toggle. The behaviour is default-on (see §6).

## Architecture

### 1. Data model — `Row.x_offset`

```rust
pub(crate) struct Row {
    pub(crate) height: i32,
    pub(crate) x_offset: i32, // NEW: plane px added to the row's left edge. Default 0.
    pub(crate) columns: Vec<Column>,
}
```

Every `Row { .. }` constructor site sets `x_offset: 0` except the two new-edge-row
creators in `move_vertical` (§3). `Default`-ish: a row with `x_offset: 0` lays out
exactly as before.

### 2. Geometry threading

- **Forward** — `place_grid` (`layout.rs:572`): a row's columns start at
  `origin.x + row.x_offset` instead of `origin.x`. One line. Rows still stack down
  from `origin.y`; only the per-row horizontal start moves.
- **Inverse** — the running x that maps an absolute plane-x to a column index must
  start at the offset, at every site that walks a row's columns:
  - `column_at_x` (`layout.rs:1448`): initialise `cx = row.x_offset` (was `0`).
  - `column_center_x` (`layout.rs:1440`): add `row.x_offset` to the accumulated x.
  - the float→tile drop-point lookup (`layout.rs:181`, maps a dropped float's
    `cx` to its insert column): seed its `x` with `row.x_offset`.
  That is the **complete** inverse set: `placements()` / `rect_of` /
  `content_bbox` all route through the single `place_grid` (no parallel geometry
  path), and `move_vertical`'s `src_x` math + the cross-cell focus entry
  (`layout.rs:788/804`) already go through `column_center_x` / `column_at_x`.
- **Downstream is free:** `placements()`, `plane_bbox`, the overview grid,
  `settle_to_content`, and pointer hit-testing all consume **absolute** placement
  rects produced by `place_grid`, so they inherit offsets with no change.

### 3. Placement grammar (the move verbs — all in `atlas-layout`)

**(a) Straight-down / straight-up on a new edge row.** In `move_vertical`, the two
branches that *create* a row (`at_bottom` → push a row; `at_top` → insert a row at
0) set the new row's `x_offset` to the **moving window's current absolute left
edge**, captured before the detach (a new `column_left_x(r, c)` helper = the
absolute left x of column `c` in row `r`, i.e. `column_center_x` minus
`width/2` — or computed directly). The window becomes the sole column of the new
row at local x=0, so its absolute left edge == the row offset == where it just
was. It therefore drops/rises **straight down/up**.

Note (expected, by design): when the window leaves its old row, that row
**repacks** (the columns to its right slide left to close the gap). So a
straight-down `D` lands directly under **whatever column slid into its vacated
slot** (E in `A B C D E`), not necessarily its old left-neighbour. Snapping (§3b)
then walks it under any column.

**(b) Snap-nudge — move-left / move-right at a row edge.** Today, in
`move_horizontal`, a solo column with no neighbour to swap on the pressed side is
a **no-op** (`_ => return`). Reuse exactly those no-op cases: when the focused
window has no column to swap with on that side, shift the **whole row's**
`x_offset` so the window's left edge snaps to the **previous / next column edge of
a reference row**.
- **Reference row** = the adjacent row to snap against: the row **above**
  (`r-1`) if it exists, else the row **below** (`r+1`). (Above-preferred makes the
  common bottom-dropped row snap against the main strip.)
- **Stops** = the absolute left edges of the reference row's columns. Snap-left =
  the greatest stop `<` the window's current left edge; snap-right = the least stop
  `>` it. **Clamped** to `[first stop, last stop]` (can't slide left of the
  reference's first column or right of its last). One press = "under the next/prev
  window"; cycling `A → B → C → E`.
- **No reference row** (the window's row is the only row, or it's row 0 with no
  row below) → falls through to the existing **no-op**, so the top/main strip's
  edge moves behave exactly as today. This is what protects the main strip.
- **As shipped, the snap is gated to single-column (lone-window) rows.** A
  multi-column offset row's edge press stays a **no-op** (it does NOT shift the
  whole row) — whole-row shifting of a multi-column offset row is **deferred**,
  consistent with the multi-window non-goal above. (Original intent was to shift
  any row as a whole; scoped down during implementation to keep the snap simple
  and avoid the "which edge / shift by focused-column delta" ambiguity.)

**(c) Re-merge — move-up out of an offset row.** No new code: the existing
cross-row branch of `move_vertical` (not `at_top`) targets `r-1` and inserts at
`column_at_x(rows[r-1], src_x)`. With offset-aware `column_at_x`/`column_center_x`,
the window re-inserts into the row above at the matching column. An emptied offset
row is removed by the existing collapse. "Move back to C later" just works.

### 4. Focus verbs (focus-only) — `atlas-layout` + shell

- `Layout::focus_row_first()` / `focus_row_last()`: within the focused window's
  row, set focus to the **leftmost / rightmost column's active cell** — defined as
  the column's **top cell, first visible leaf** (`visible_leaves().first()`). No-op
  if nothing tiled is focused. (Refinement — preserving the cross-axis position
  within the target column — is deferred.)
- Shell: two `KeyAction`s `FocusRowFirst` / `FocusRowLast` → call the layout
  method, then `scroll_to_focus()` + `sync_layout()` (the established focus-verb
  pattern). The viewport scrolls/eases to the newly focused window like any focus
  move.

### 5. Edge cases & interactions

- **Byte-identity:** `x_offset == 0` everywhere ⇒ `place_grid` and all inverse
  walks produce identical output. Existing tests unchanged.
- **Groups:** `x_offset` is a `Row` field, so it rides with `detach_active_group`
  / `attach_group`; inactive groups' rows may carry offsets and lay out via
  `place_grid` (which is shared) identically. The overview renders groups via
  `placements()` (absolute) ⇒ offsets show.
- **Resize:** resizing an offset column changes its `width`, not the offset;
  snapping reads current reference-row widths each press, so it stays aligned.
- **Reversibility / cleanup:** moving the last window out of an offset row removes
  the row (existing collapse). Re-merge uses the existing path.
- **Empty space:** the plane area left of an offset row is just empty plane —
  pointer there hits nothing. `plane_bbox` includes the offset content (it unions
  absolute rects), so overview/settle frame the whole thing.
- **Negative / unbounded offset:** the auto-offset on drop = a real column's left
  edge (≥ origin); snapping is clamped to the reference row's column edges. So
  offsets stay within the cluster's occupied span — no special clamp needed.

### 6. Scope / config / binds

- **Default-on, no config toggle.** The straight-down change is the intended fix;
  the snap-nudge reuses keys that are no-ops at a row edge today; the focus verbs
  are new actions. (Nothing silently changes for contiguous single-row layouts.)
- **Binds:** `focus-row-first` / `focus-row-last` ship as **commented
  DEFAULT_CONFIG examples with no forced default bind** — consistent with how
  marks / anchors / groups shipped; the user binds them in the keybind-redesign
  pass. The snap-nudge needs **no new bind** (it rides `move-left`/`move-right`).
- **Active cluster only:** all of the above operate on `Layout.rows` (the active
  group), so "within the cluster" is automatic.

### 7. Testing

- **Pure `atlas-layout` unit tests (TDD):**
  - move-down on a solo bottom-row window creates an offset row whose `x_offset`
    == the window's source left edge (NOT 0); placement lands straight under the
    repacked slot.
  - symmetric move-up at the top edge creates an offset top row the same way.
  - snap-left / snap-right cycles the offset window's left edge through the
    reference row's column edges, clamped at the first/last.
  - move-up re-merges into the row above at the matching column; emptied offset
    row is removed.
  - `focus_row_first` / `focus_row_last` land on the leftmost / rightmost column's
    top visible leaf.
  - **byte-identity:** a representative existing multi-column single-row scenario
    produces identical `placements()` (offsets all 0).
- **Shell:** build + clippy gated; the drop / snap / re-merge / jump **feel** is
  **display-gated** (the user validates on real pixels — nested winit or a TTY).

## Implementation order (for the plan)

1. `Row.x_offset` field + geometry threading (forward + inverse), all sites set
   `0`; assert byte-identity. (No behaviour change yet.)
2. Straight-down/up: the two new-edge-row creators set the offset; `column_left_x`
   helper; tests.
3. Snap-nudge in `move_horizontal` (reference-row stops, clamp); tests.
4. `focus_row_first/last` + the two `KeyAction`s + DEFAULT_CONFIG commented
   examples; tests.
5. Shell wiring review (verbs parse, `scroll_to_focus`), clippy, gate.
