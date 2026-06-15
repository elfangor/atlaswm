# Seam / quadrant highlight Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show the seam (tiled) or edge/corner (float) a Mod+RightClick resize will move — predictively while Mod is held, and during the drag — as plane-space lines.

**Architecture:** Pure `Layout::seam_lines(&SeamGrab)` + `float_resize_edges`/`float_edge_segments` produce plane-space line segments. The shell renders them via the existing `tab_strips` pipeline (active output only), sourcing from a `drag_resize` stash during a drag (fixed seams, live geometry) or from a Mod-held hover (`element_under` → `seam_grab`/quadrant) at render time. Reuses the `resize-highlight` colour/width.

**Tech Stack:** Rust workspace (`atlas-layout` pure core + `atlaswm` shell), Smithay 0.7. Build/test ONLY via `nix develop -c cargo …` (plain cargo fails). **NEVER run `cargo fmt`** (hand-formatted). `cargo test` takes ONE positional filter (run multiple as separate commands). Per-task gate: `nix develop -c cargo build` + `nix develop -c cargo clippy --workspace --all-targets` + `nix develop -c cargo test --workspace` all green. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-seam-highlight-design.md`

---

## File structure

- `atlas-layout/src/resize.rs` — `Layout::seam_lines` + private `seam_segment`/`union_of`; free `float_resize_edges` + `float_edge_segments`. (Task 1)
- `atlas-layout/src/lib.rs` — re-export `seam_lines` is a method (already reachable); re-export `float_resize_edges`, `float_edge_segments` as `atlas_layout::…`. (Task 1)
- `atlaswm/src/grabs.rs` — `DragResizeViz` enum; clear `drag_resize` on grab release. (Task 2)
- `atlaswm/src/state.rs` — `drag_resize` field + `active_seam_strips`. (Task 2)
- `atlaswm/src/input.rs` — `mod_held` → `pub(crate)`; refactor the float quadrant to `float_resize_edges`; set `drag_resize` on grab start. (Task 2)
- `atlaswm/src/winit.rs` + `atlaswm/src/backend/drm/mod.rs` — concat `active_seam_strips()` into the strips slice at both call sites. (Task 2)

---

## Task 1: atlas-layout — seam + float-edge line geometry

**Files:**
- Modify: `atlas-layout/src/resize.rs` (add a method + two free fns + private helpers; tests in its `#[cfg(test)] mod tests`)
- Modify: `atlas-layout/src/lib.rs` (re-export the two free fns)

Context: `SeamGrab { x: Option<SeamTarget>, y: Option<SeamTarget> }` (Copy). `SeamTarget` variants (Copy): `ColumnWidth { r, c, start_px, sign, anchor }`, `RowHeight { r, start_px, sign, anchor }`, `CellBoundary { r, c, idx, extent_px, start_a, start_b, a, b }`, `SplitBoundary { window, depth, idx, horizontal, extent_px, start_a, start_b, a, b }`. `Layout` has `rows`, `rect_of(id) -> Option<Rect>`, `find`. `Node::contains(id)` + `Node::windows()` are `pub(crate)` (used in this module already). `Point { x, y }`, `Rect { x, y, w, h }` from `crate::geometry`. `seam_grab(id, at)` already exists in this file.

- [ ] **Step 1: Write the failing tests**

Add to the test module in `atlas-layout/src/resize.rs`:

```rust
    #[test]
    fn seam_lines_column_seam_is_vertical_at_the_boundary() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // column 0
        let b = l.insert_window(); // column 1, [a][b]
        let rb = l.rect_of(b).unwrap();
        // click in the LEFT half of b -> x-seam = boundary between a and b
        let at = Point { x: rb.x + 1, y: rb.y + rb.h / 2 };
        let grab = l.seam_grab(b, at).unwrap();
        let ra = l.rect_of(a).unwrap();
        let lines = l.seam_lines(&grab);
        assert!(
            lines.iter().any(|(p0, p1)| p0.x == p1.x && p0.x == ra.x + ra.w),
            "a vertical seam at a's right edge; got {lines:?}"
        );
    }

    #[test]
    fn seam_lines_cell_boundary_is_horizontal() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below(); // column 0 cells [a, b]
        let ra = l.rect_of(a).unwrap();
        // click in the LOWER half of a -> y-seam = cell boundary between a and b
        let at = Point { x: ra.x + ra.w / 2, y: ra.y + ra.h - 1 };
        let grab = l.seam_grab(a, at).unwrap();
        let lines = l.seam_lines(&grab);
        assert!(
            lines.iter().any(|(p0, p1)| p0.y == p1.y && p0.y == ra.y + ra.h),
            "a horizontal seam at a's bottom edge; got {lines:?}"
        );
    }

    #[test]
    fn seam_lines_split_seam_matches_orientation() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.split_spawn(true); // a|b h-split in one cell, focus b
        let ra = l.rect_of(a).unwrap();
        let rb = l.rect_of(b).unwrap();
        // click in the LEFT half of b -> x-seam = split boundary between a and b
        let at = Point { x: rb.x + 1, y: rb.y + rb.h / 2 };
        let grab = l.seam_grab(b, at).unwrap();
        let lines = l.seam_lines(&grab);
        assert!(
            lines.iter().any(|(p0, p1)| p0.x == p1.x && p0.x == ra.x + ra.w),
            "a vertical split seam at a's right edge; got {lines:?}"
        );
    }

    #[test]
    fn float_resize_edges_picks_the_quadrant() {
        let rect = Rect { x: 100, y: 100, w: 200, h: 100 };
        assert_eq!(float_resize_edges(rect, Point { x: 110, y: 110 }), (-1, -1)); // top-left
        assert_eq!(float_resize_edges(rect, Point { x: 290, y: 190 }), (1, 1)); // bottom-right
        assert_eq!(float_resize_edges(rect, Point { x: 290, y: 110 }), (1, -1)); // top-right
    }

    #[test]
    fn float_edge_segments_corner_yields_two() {
        let rect = Rect { x: 100, y: 100, w: 200, h: 100 };
        // bottom-right corner: right edge (vertical) + bottom edge (horizontal)
        let segs = float_edge_segments(rect, 1, 1);
        assert_eq!(segs.len(), 2);
        assert!(segs.iter().any(|(p0, p1)| p0.x == p1.x && p0.x == 300), "right edge");
        assert!(segs.iter().any(|(p0, p1)| p0.y == p1.y && p0.y == 200), "bottom edge");
        // a pure edge (one axis 0) yields one segment
        assert_eq!(float_edge_segments(rect, -1, 0).len(), 1);
    }
```

(Verify helper names by reading: `insert_window`, `insert_window_below`, `split_spawn(bool)`, `rect_of`, `seam_grab`. If `split_spawn` differs, adjust the test setup to make an h-split with focus on the right child, keeping the assertion that the x-seam is vertical at the left child's right edge.)

- [ ] **Step 2: Run the tests to verify they fail**

Run each filter separately, e.g. `nix develop -c cargo test -p atlas-layout seam_lines_column_seam_is_vertical_at_the_boundary 2>&1 | tail -15`.
Expected: FAIL — `no method named seam_lines` / `cannot find function float_resize_edges`.

- [ ] **Step 3: Implement the free functions** (add to `atlas-layout/src/resize.rs`, e.g. after the `SeamGrab` struct or near the bottom of the non-impl items):

```rust
/// The float edge(s) a Mod+RightClick resize at `at` (plane coords) grabs:
/// `-1` = left/top edge, `+1` = right/bottom, per axis (the quadrant under the
/// pointer). Shared by the pointer grab and the seam-highlight hover.
pub fn float_resize_edges(rect: crate::geometry::Rect, at: Point) -> (i32, i32) {
    let edge_x = if at.x < rect.x + rect.w / 2 { -1 } else { 1 };
    let edge_y = if at.y < rect.y + rect.h / 2 { -1 } else { 1 };
    (edge_x, edge_y)
}

/// Plane-space line segments along a float's grabbed edge(s): one per nonzero
/// axis (`edge_x`/`edge_y` in {-1, 0, +1}); a corner (both nonzero) yields two.
pub fn float_edge_segments(
    rect: crate::geometry::Rect,
    edge_x: i32,
    edge_y: i32,
) -> Vec<(Point, Point)> {
    let mut segs = Vec::new();
    if edge_x != 0 {
        let x = if edge_x > 0 { rect.x + rect.w } else { rect.x };
        segs.push((Point { x, y: rect.y }, Point { x, y: rect.y + rect.h }));
    }
    if edge_y != 0 {
        let y = if edge_y > 0 { rect.y + rect.h } else { rect.y };
        segs.push((Point { x: rect.x, y }, Point { x: rect.x + rect.w, y }));
    }
    segs
}
```

- [ ] **Step 4: Implement `seam_lines` + helpers** (add to `impl Layout` in `resize.rs`):

```rust
    /// Plane-space line segments for the seams a drag controls, for the seam
    /// highlight. Mirrors `drag_seam`'s anchor-validated resolution; a seam
    /// whose anchors no longer match the current layout is skipped.
    pub fn seam_lines(&self, grab: &SeamGrab) -> Vec<(Point, Point)> {
        let mut out = Vec::new();
        if let Some(t) = grab.x.as_ref().and_then(|t| self.seam_segment(t)) {
            out.push(t);
        }
        if let Some(t) = grab.y.as_ref().and_then(|t| self.seam_segment(t)) {
            out.push(t);
        }
        out
    }

    fn union_of(&self, ids: &[WindowId]) -> Option<crate::geometry::Rect> {
        ids.iter().filter_map(|id| self.rect_of(*id)).reduce(|acc, r| {
            let x = acc.x.min(r.x);
            let y = acc.y.min(r.y);
            let right = (acc.x + acc.w).max(r.x + r.w);
            let bottom = (acc.y + acc.h).max(r.y + r.h);
            crate::geometry::Rect { x, y, w: right - x, h: bottom - y }
        })
    }

    fn seam_segment(&self, target: &SeamTarget) -> Option<(Point, Point)> {
        match target {
            SeamTarget::ColumnWidth { r, c, sign, anchor, .. } => {
                let col = self.rows.get(*r)?.columns.get(*c)?;
                if !col.cells.iter().any(|cell| cell.node.contains(*anchor)) {
                    return None;
                }
                let ids: Vec<WindowId> =
                    col.cells.iter().flat_map(|cell| cell.node.windows()).collect();
                let bbox = self.union_of(&ids)?;
                let x = if *sign >= 0 { bbox.x + bbox.w } else { bbox.x };
                Some((Point { x, y: bbox.y }, Point { x, y: bbox.y + bbox.h }))
            }
            SeamTarget::RowHeight { r, sign, anchor, .. } => {
                let row = self.rows.get(*r)?;
                if !row
                    .columns
                    .iter()
                    .any(|col| col.cells.iter().any(|cell| cell.node.contains(*anchor)))
                {
                    return None;
                }
                let ids: Vec<WindowId> = row
                    .columns
                    .iter()
                    .flat_map(|col| col.cells.iter())
                    .flat_map(|cell| cell.node.windows())
                    .collect();
                let bbox = self.union_of(&ids)?;
                let y = if *sign >= 0 { bbox.y + bbox.h } else { bbox.y };
                Some((Point { x: bbox.x, y }, Point { x: bbox.x + bbox.w, y }))
            }
            SeamTarget::CellBoundary { a, b, .. } => {
                let ra = self.rect_of(*a)?;
                self.rect_of(*b)?; // pair must still exist
                let y = ra.y + ra.h;
                Some((Point { x: ra.x, y }, Point { x: ra.x + ra.w, y }))
            }
            SeamTarget::SplitBoundary { a, b, horizontal, .. } => {
                let ra = self.rect_of(*a)?;
                self.rect_of(*b)?;
                if *horizontal {
                    let x = ra.x + ra.w;
                    Some((Point { x, y: ra.y }, Point { x, y: ra.y + ra.h }))
                } else {
                    let y = ra.y + ra.h;
                    Some((Point { x: ra.x, y }, Point { x: ra.x + ra.w, y }))
                }
            }
        }
    }
```

- [ ] **Step 5: Re-export the free fns** in `atlas-layout/src/lib.rs`

Find the existing `pub use crate::resize::{…}` (or wherever `ResizeTarget`/`SeamGrab` are re-exported) and add `float_resize_edges, float_edge_segments` to it. If `resize` items are re-exported individually, add two `pub use crate::resize::float_resize_edges;` / `…float_edge_segments;` lines. Confirm `SeamGrab` and `SeamTarget` are already `pub` and re-exported (they are used by the shell).

- [ ] **Step 6: Run the tests to verify they pass**

Run each of the five filters; all PASS.

- [ ] **Step 7: Full gate**

`nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green.

- [ ] **Step 8: Commit**

```bash
git add atlas-layout/src/resize.rs atlas-layout/src/lib.rs
git commit -m "feat(layout): seam_lines + float edge geometry for the seam highlight

seam_lines maps a SeamGrab to plane-space line segments (anchor-validated like
drag_seam); float_resize_edges/float_edge_segments give the float quadrant +
edge lines (shared with the pointer grab).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: shell — stash, hover, and render the seam highlight

**Files:**
- Modify: `atlaswm/src/grabs.rs` (add `DragResizeViz`; clear on grab release)
- Modify: `atlaswm/src/state.rs` (add `drag_resize` field + `active_seam_strips`)
- Modify: `atlaswm/src/input.rs` (`mod_held` → `pub(crate)`; refactor float quadrant; set `drag_resize` on grab start)
- Modify: `atlaswm/src/winit.rs` + `atlaswm/src/backend/drm/mod.rs` (concat at both call sites)

Render glue — no new unit test (display-gated). Verify via build + clippy + the suite staying green, and by reading the diff. READ each region first.

- [ ] **Step 1: `DragResizeViz` enum (`atlaswm/src/grabs.rs`)**

Near `DragMode` (which is `pub enum DragMode`), add:

```rust
/// What the active resize drag is moving, for the seam highlight overlay
/// (stashed on `AtlasState.drag_resize` so the render can draw it; the line
/// geometry is recomputed from the live layout each frame). `MoveFloat` sets
/// none (move isn't a resize).
#[derive(Debug, Clone, Copy)]
pub enum DragResizeViz {
    Seam(atlas_layout::SeamGrab),
    Float { id: WindowId, edge_x: i32, edge_y: i32 },
}
```

(Confirm `WindowId` is in scope in grabs.rs — it is, via the existing `DragMode` variants. If not, `use atlas_layout::WindowId;`.)

- [ ] **Step 2: Clear `drag_resize` on grab release (`atlaswm/src/grabs.rs`)**

In `PlaneDragGrab::button`, inside the `if event.state == …Released && event.button == self.start_data.button {` block, before (or after) `handle.unset_grab(...)`, add:

```rust
            data.drag_resize = None;
```

- [ ] **Step 3: `drag_resize` field (`atlaswm/src/state.rs`)**

In `struct AtlasState`, near `pending_float_anchor` (another drag-related field), add:

```rust
    /// What the active resize drag is moving (for the seam highlight), or the
    /// hover preview source when no drag is active (see `active_seam_strips`).
    /// Set when a seam/float-resize grab starts; cleared when it ends.
    pub drag_resize: Option<crate::grabs::DragResizeViz>,
```

In `AtlasState::new(...)`, where the struct literal is built, add `drag_resize: None,`.

- [ ] **Step 4: `mod_held` → `pub(crate)` (`atlaswm/src/input.rs`)**

Change `fn mod_held(&self) -> bool {` to `pub(crate) fn mod_held(&self) -> bool {` (it must be callable from `state.rs`).

- [ ] **Step 5: refactor the float quadrant + stash on grab start (`atlaswm/src/input.rs`)**

In the float-resize branch (where `DragMode::ResizeFloat { id, initial, edge_x, edge_y }` is built), replace the inline `edge_x`/`edge_y` computation:
```rust
                                    let edge_x =
                                        if (loc.x as i32) < rect.x + rect.w / 2 { -1 } else { 1 };
                                    let edge_y =
                                        if (loc.y as i32) < rect.y + rect.h / 2 { -1 } else { 1 };
```
with:
```rust
                                    let (edge_x, edge_y) = atlas_layout::float_resize_edges(
                                        rect,
                                        atlas_layout::Point { x: loc.x as i32, y: loc.y as i32 },
                                    );
                                    self.drag_resize = Some(crate::grabs::DragResizeViz::Float {
                                        id,
                                        edge_x,
                                        edge_y,
                                    });
```
In the `MoveFloat` branch (the `button == BTN_LEFT` arm), add `self.drag_resize = None;` so a move clears any stale viz.
In the tiled-seam branch, after `if let Some(seams) = self.active_layout().seam_grab(id, at) {` and before/while building the grab, add:
```rust
                                    self.drag_resize = Some(crate::grabs::DragResizeViz::Seam(seams));
```
(`seams` is `SeamGrab` (Copy), so it's still usable in `DragMode::Seam(seams)` below.)

- [ ] **Step 6: `active_seam_strips` (`atlaswm/src/state.rs`)**

Add to `impl AtlasState` (near `active_highlight_strips`):

```rust
    /// The seam/edge highlight as plane-space border rects: from the active
    /// resize drag (`drag_resize`, fixed seams, live geometry) if one is
    /// running, else a Mod-held hover preview of the seam/edge under the
    /// pointer. Empty when off. Same colour/width as the resize-target
    /// highlight; rendered alongside `tab_strips` (active output only).
    pub fn active_seam_strips(&self) -> Vec<(atlas_layout::Point, SolidColorBuffer)> {
        let w = self.config.resize_highlight_width;
        if w <= 0 {
            return Vec::new();
        }
        let layout = self.active_layout();
        let segments: Vec<(atlas_layout::Point, atlas_layout::Point)> = if let Some(viz) =
            self.drag_resize
        {
            match viz {
                crate::grabs::DragResizeViz::Seam(g) => layout.seam_lines(&g),
                crate::grabs::DragResizeViz::Float { id, edge_x, edge_y } => layout
                    .float_rect(id)
                    .map(|r| atlas_layout::float_edge_segments(r, edge_x, edge_y))
                    .unwrap_or_default(),
            }
        } else if self.mod_held()
            && !self.overview
            && !self.locked
            && self.fullscreen.is_none()
        {
            let Some(ptr) = self.seat.get_pointer() else {
                return Vec::new();
            };
            let loc = ptr.current_location();
            let at = atlas_layout::Point { x: loc.x as i32, y: loc.y as i32 };
            let Some(win) = self.space.element_under(loc).map(|(w, _)| w.clone()) else {
                return Vec::new();
            };
            let Some(id) = win.wl_surface().and_then(|s| self.id_for_surface(&s)) else {
                return Vec::new();
            };
            if layout.is_floating(id) {
                match layout.float_rect(id) {
                    Some(r) => {
                        let (ex, ey) = atlas_layout::float_resize_edges(r, at);
                        atlas_layout::float_edge_segments(r, ex, ey)
                    }
                    None => return Vec::new(),
                }
            } else {
                match layout.seam_grab(id, at) {
                    Some(g) => layout.seam_lines(&g),
                    None => return Vec::new(),
                }
            }
        } else {
            return Vec::new();
        };
        let color = self.config.resize_highlight;
        segments
            .into_iter()
            .map(|(p0, p1)| {
                let (x, y, bw, bh) = if p0.x == p1.x {
                    // vertical line
                    (p0.x - w / 2, p0.y.min(p1.y), w, (p0.y - p1.y).abs())
                } else {
                    // horizontal line
                    (p0.x.min(p1.x), p0.y - w / 2, (p0.x - p1.x).abs(), w)
                };
                (
                    atlas_layout::Point { x, y },
                    SolidColorBuffer::new((bw.max(1), bh.max(1)), color),
                )
            })
            .collect()
    }
```

(Confirm: `self.seat.get_pointer()`, `ptr.current_location()`, `self.space.element_under(loc)` → `Option<(&Window, _)>`, `win.wl_surface()` → `Option<WlSurface>`, `self.id_for_surface(&s)`, `layout.is_floating(id)`, `layout.float_rect(id)`, `layout.seam_grab(id, at)`, `self.overview`/`self.locked`/`self.fullscreen` all exist — they do per the codebase. `SolidColorBuffer` is already imported in state.rs.)

- [ ] **Step 7: concat at the winit call site (`atlaswm/src/winit.rs`)**

Where Task-3 of the resize-target-highlight feature added `let highlight = state.active_highlight_strips();` (before the backend `&mut` borrow) and built the combined `strips` Vec, also compute the seam strips and chain them:
- Add next to the `highlight` line:
  ```rust
                    let seam = state.active_seam_strips();
  ```
- Change the combined `strips` build to chain both overlays:
  ```rust
                        let strips: Vec<_> = state
                            .tab_strips
                            .iter()
                            .cloned()
                            .chain(highlight.iter().cloned())
                            .chain(seam.iter().cloned())
                            .collect();
  ```
  (Both `highlight` and `seam` are owned Vecs computed before the renderer borrow.)

- [ ] **Step 8: concat at the DRM call site (`atlaswm/src/backend/drm/mod.rs`)**

Mirror Step 7 in the DRM active-output (`None =>`) arm: add `let seam = state.active_seam_strips();` next to the existing `let highlight = …;`, and chain `.chain(seam.iter().cloned())` into the combined `strips` Vec. Leave the divergent `Some(_) =>` arm unchanged.

- [ ] **Step 9: Full gate**

`nix develop -c cargo build 2>&1 | tail -10 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -10 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: build OK, clippy clean, all tests pass (no new tests this task; nothing regresses).

- [ ] **Step 10: Commit**

```bash
git add atlaswm/src/grabs.rs atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat: render the seam/quadrant resize highlight (active output)

Mod-held hover preview of the seam/edge under the pointer + a during-drag
highlight (drag_resize stash, live geometry) for Mod+RightClick tiled seams
and float edges, as plane-space line rects in the tab-strips pipeline. Reuses
the resize-highlight colour/width; float quadrant logic shared with the grab.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final verification (after all tasks)

- [ ] Whole gate green: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`.
- [ ] Update `CLAUDE.md`: shipped note (seam/quadrant highlight, feel-test-pending) and mark the interaction-feedback visual half complete (keyboard + pointer); remaining interaction-feedback is polish.

## Display-gated (user feel-test, not blocking)

- Hold Mod and move over a tiled window: the seam(s) you'd grab highlight under the cursor and update as you move; near a corner, both an x and a y seam show.
- The corner case reveals the whole-row height seam you'd also grab.
- Mod+RightClick-drag: the highlight stays on the grabbed seam and tracks it as the windows resize.
- Hold Mod over a float: the nearest edge/corner highlights; Mod+RightClick-drag resizes from it.
- Release Mod (no drag) → highlight disappears. Overview/lock/fullscreen → none. Mod+left move-float → no resize highlight.
- Colour/width follow `appearance { resize-highlight resize-highlight-width }`; width 0 = off.
