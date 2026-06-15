# Resize-target highlight — design

**Date:** 2026-06-15
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Interaction-feedback UX — the in-compositor *visual* half (the
bar/indicator half already ships as `contrib/waybar/atlas-submap` via `atlasctl
subscribe`).

## Goal

While the resize submap is active, draw an on-screen highlight showing **which
region a resize is affecting**, so the target is never invisible. Directly fixes
the confirmed pain: growing a row to 2179px because `grow-y` on a solo column
fell through to the whole ROW with zero on-screen cue. **Reactive**: on entering
the resize submap the focused window is outlined; after each resize keypress the
region actually affected (column / cell / row / split / float) is outlined —
revealing the row fall-through on the first press.

Scope is the **keyboard resize submap only**. The Mod+RightClick seam/quadrant
hover highlight is a deliberate follow-up (different trigger: pointer-driven).

## Background

- `atlas_layout::resize::ResizeTarget` (returned by `Layout::resize_focused` and
  `resize_row`) already names exactly what a resize affected:
  `ColumnWidth { r, c, px }`, `CellShare { r, c, i }`, `RowHeight { r, px }`,
  `SplitShare { horizontal, child }`, `Float { w, h }`.
- The shell already renders compositor-drawn solids via `SolidColorBuffer`
  (`decorate()` builds tab strips + window borders as `(Point, SolidColorBuffer)`
  in plane space). The highlight reuses this technique.
- `AtlasState.active_submap: Option<String>` tracks the active submap;
  `Config::submap(name)` exposes a submap's binds.

## Architecture decision: store a structural descriptor, resolve the rect at render

Keep a structural descriptor on the shell and resolve it to a plane-space rect at
render time by **unioning the placement rects of the windows in the target's
scope**. This reuses existing window placements (no new geometry math) and stays
correct if the layout reflows during the submap session.

Rejected: snapshotting a raw `Rect` at action time — goes stale if anything
reflows before the next frame.

```rust
// atlaswm shell
enum ResizeHighlight {
    Focused(WindowId),        // on submap entry, before any resize
    Target(ResizeTarget),     // after a resize action
}
// AtlasState.resize_highlight: Option<ResizeHighlight>
```

## Trigger lifecycle (not name-hardcoded)

The highlight is tied to "a resize submap is active", detected by content, not by
the literal name `"resize"` (so renaming the submap still works, and pan/planes
submaps never trigger it):

- **On entering a submap** (`Submap(name)` action): if `Config::submap(name)`'s
  binds contain any resize verb (`KeyAction::ResizeX` / `ResizeY` / `ResizeRow`),
  set `resize_highlight = Some(Focused(id))` where `id` is the focused window
  (`None` if nothing is focused, so no highlight).
- **On each resize action** (`ResizeX` / `ResizeY` / `ResizeRow`): set
  `resize_highlight = Some(Target(t))` from the `ResizeTarget` the resize
  returned (`None` clears it if the resize was a no-op / returned `None`).
- **On submap exit** (`SubmapExit`, Escape, the active submap going `None`, or
  entering a *non*-resize submap): clear `resize_highlight = None`.

The detection runs once at submap entry (cheap). Verbs that resize but aren't the
weighted trio (`cycle-width`, `width-set`, …) do not drive the highlight in this
iteration — out of scope, see Non-goals.

## Pure core (atlas-layout, unit-tested)

```rust
impl Layout {
    /// The windows in a resize target's structural scope (active group),
    /// for highlighting. RowHeight -> every window in the row; ColumnWidth ->
    /// the column; CellShare -> the cell; SplitShare -> the focused window's
    /// cell (coarse but unambiguous); Float -> the float window.
    pub fn resize_target_windows(&self, target: &ResizeTarget) -> Vec<WindowId>;
}
```

The shell resolves a highlight rect by unioning those windows' `rect_of(id)`:

- `Focused(id)` → `rect_of(id)` (single window).
- `Target(t)` → union of `rect_of` over `resize_target_windows(t)`.

`SplitShare` maps to the focused window's whole cell (the cell containing the
split) — coarser than the two resized siblings, but always a clear, contiguous
region. `Float { .. }` maps to the focused float (the only resizable float is the
focused one).

## Render

A colored border (four thin `SolidColorBuffer` rects) hugging the highlight rect:

- **Plane space** — pans/zooms with content (it marks plane content, not the
  screen), wrapped in the same zoom/relocate transform as windows/tab strips.
- **Above windows**, below the cursor and jump-to-window labels.
- **Active output only** (resizing happens on the active/mouse output; a
  divergent output showing the same plane does not draw it — keeps the divergent
  path untouched).
- Built alongside `decorate()`'s strips (or in the same render assembly), as
  extra `(Point, SolidColorBuffer)` entries.

Config (`appearance`):

- `resize-highlight "#e0af68"` — the highlight colour (default a distinct warm
  accent, visually separate from the blue focus border).
- `resize-highlight-width 4` — border thickness in px (default 4, thicker than
  the focus `border-width` so it reads as "action target").

## IPC

None. Pure render state driven by submap + resize actions. No new events, no
snapshot field.

## Edge cases

- No focused window on entry → `Focused` is `None` → no highlight.
- Resize action returns `None` (no-op, e.g. at min size) → clears the highlight
  (nothing meaningful to show) — acceptable; the next successful resize re-shows.
- Overview: resize actions are already inert (the `handle_action` overview
  guard), so the highlight never appears there.
- Lock screen: actions are no-ops while locked; no highlight.
- Float resize → highlights the focused float.
- The highlight rect tracks the post-resize layout (resolved from current
  placements each frame), so it always hugs the current size.

## Docs

Add `resize-highlight` + `resize-highlight-width` to the `appearance` block in
`DEFAULT_CONFIG` and the byte-identical block in `docs/config-reference.md`
(the `config_reference_doc_matches_default_config` drift test enforces equality).

## Testing

- **atlas-layout (pure):** `resize_target_windows` per variant —
  `RowHeight` returns every window in the row (the fall-through case: a solo
  column's row spans all its windows), `ColumnWidth` the column's windows,
  `CellShare` the cell's window(s), `SplitShare` the focused cell's windows,
  `Float` the float.
- **config parse test:** `appearance { resize-highlight "#.." resize-highlight-width N }`
  round-trips; the drift test stays green.
- The on-screen appearance (colour, thickness, z-order, plane-space tracking
  while panning/zooming, the row-fall-through reveal) is **display-gated**,
  validated in daily use.

## Non-goals / future

- **Mod+RightClick seam/quadrant hover highlight** — the pointer-driven half of
  interaction-feedback; a separate follow-up.
- **Predictive (pre-press) both-axis highlight** — showing what each axis *would*
  affect before you press; the reactive model was chosen for simplicity.
- Fades/animations on the highlight — belongs to the eye-candy/animation
  milestone; here the highlight simply persists while the submap is active.
- Highlights for the non-weighted width verbs (`cycle-width`, `width-set`,
  `height-set`, `width-cycle`, `height-cycle`) — could be added later by mapping
  their effect to a target; out of scope now.
- Per-output highlight on a divergent monitor showing the same plane.
