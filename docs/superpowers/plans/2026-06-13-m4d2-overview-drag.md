# M4d-2 — Overview Drag Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the global overview, drag a window from one plane's cell to another to move it between planes (by id); a plain click still jumps; the prospective drop cell highlights during the drag — per `docs/superpowers/specs/2026-06-13-m4d2-overview-drag-design.md`.

**Architecture:** A pure `drag_outcome` helper decides click-vs-drag at release. Overview press records `overview_drag` (no immediate action — M4d-1 jumped on press); release dispatches Move / Jump / Cancel. `move_window_to_plane` does the by-id move (remove from source, `adopt_window` on target, `window_plane` update) without following. The render brightens the cell under the cursor while dragging.

**Tech Stack:** Rust, smithay 0.7, KDL/IPC unchanged.

**Gate (every task):** `nix develop -c cargo test --workspace` + `nix develop -c cargo clippy --workspace --all-targets` — green, no new warnings. Work on master. The input wiring + render highlight are compile-verified; the move math is unit-tested; visual + interaction is the acceptance run (tested together with M4d-1).

**Execution order:** 1 → 2 → 3 → 4.

---

## File structure

- `atlaswm/src/overview.rs` — `DragOutcome` enum + `drag_outcome` pure helper; tests.
- `atlaswm/src/state.rs` — `OverviewDrag` struct; `overview_drag` field; `move_window_to_plane`.
- `atlaswm/src/input.rs` — overview press records / release decides; motion `under = None` in overview.
- `atlaswm/src/winit.rs` — drop-target cell highlight during drag.
- `README.md`, `CLAUDE.md` — docs.

---

### Task 1: `drag_outcome` helper + `move_window_to_plane` (TDD)

**Files:**
- Modify: `atlaswm/src/overview.rs`, `atlaswm/src/state.rs`

- [x] **Step 1: `drag_outcome` (TDD)**

In `overview.rs`:

```rust
/// What a release in overview should do, given the press hit and the
/// release point/hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragOutcome {
    /// Move the dragged window to this plane.
    Move(PlaneId),
    /// Treat as a click: jump to the pressed plane/window.
    Jump,
    /// Do nothing (drag within a cell, or off-grid).
    Cancel,
}

/// `has_window`: a window was under the press. `from_plane`: where it was.
/// `start`/`end`: raw screen press/release points. `release_hit`: the
/// (plane, _) under the release, if any. `threshold`: px to count as moved.
pub fn drag_outcome(
    has_window: bool,
    from_plane: PlaneId,
    start: Point,
    end: Point,
    release_hit: Option<(PlaneId, Point)>,
    threshold: i32,
) -> DragOutcome {
    let moved = (start.x - end.x).abs() > threshold || (start.y - end.y).abs() > threshold;
    if !moved {
        return DragOutcome::Jump;
    }
    if has_window {
        if let Some((to, _)) = release_hit {
            if to != from_plane {
                return DragOutcome::Move(to);
            }
        }
    }
    DragOutcome::Cancel
}
```

Tests:

```rust
    #[test]
    fn drag_outcome_decides_click_move_cancel() {
        let from = PlaneId(0);
        let to = PlaneId(1);
        let p = |x, y| Point { x, y };
        // no movement → jump (click)
        assert_eq!(drag_outcome(true, from, p(100, 100), p(103, 102), Some((to, p(0, 0))), 10), DragOutcome::Jump);
        // moved to a different plane's cell with a window → move
        assert_eq!(drag_outcome(true, from, p(100, 100), p(800, 100), Some((to, p(0, 0))), 10), DragOutcome::Move(to));
        // moved within the same plane → cancel
        assert_eq!(drag_outcome(true, from, p(100, 100), p(800, 100), Some((from, p(0, 0))), 10), DragOutcome::Cancel);
        // moved with no window under the press → cancel
        assert_eq!(drag_outcome(false, from, p(100, 100), p(800, 100), Some((to, p(0, 0))), 10), DragOutcome::Cancel);
        // moved off all cells → cancel
        assert_eq!(drag_outcome(true, from, p(100, 100), p(800, 100), None, 10), DragOutcome::Cancel);
    }
```

Run `nix develop -c cargo test -p atlaswm drag_outcome` → green.

- [x] **Step 2: `move_window_to_plane` (state.rs)**

```rust
    /// Move window `id` from plane `from` to plane `to` by id (the
    /// non-following sibling of `move_focused_to_plane`, used by overview
    /// drag). Keeps the id (disjoint id-bases keep it unique); the window's
    /// tags ride along. Does NOT change the active plane — you stay in the
    /// overview, the move shows in the cells.
    pub fn move_window_to_plane(&mut self, id: WindowId, from: PlaneId, to: PlaneId) {
        if from == to {
            return;
        }
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == from) {
            p.layout.remove_window(id);
        }
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == to) {
            p.layout.adopt_window(id);
        }
        self.window_plane.insert(id, to);
        if self.trace.is_enabled() {
            self.trace.log(&format!("overview move {} {}->{}", id.raw(), from.0, to.0));
        }
        self.sync_layout();
    }
```

- [x] **Step 3: Gate + commit**

`nix develop -c cargo test --workspace` + clippy green. (`move_window_to_plane` is unused until Task 2 → `#[allow(dead_code)] // used by overview drag in Task 2` if clippy flags it.)

```bash
git add -A && git commit -m "atlaswm: drag_outcome helper + move_window_to_plane (by-id, non-following)"
```

---

### Task 2: Overview drag input (press records, release decides)

**Files:**
- Modify: `atlaswm/src/state.rs`, `atlaswm/src/input.rs`

- [x] **Step 1: `OverviewDrag` state**

state.rs:

```rust
/// An in-progress overview drag: the hit captured at press, used to
/// decide click-vs-move at release.
#[derive(Debug, Clone, Copy)]
pub struct OverviewDrag {
    /// The window under the press point (None = pressed empty cell area).
    pub window: Option<WindowId>,
    pub from_plane: PlaneId,
    /// Plane coordinate of the press (for the click-jump focus).
    pub coord: atlas_layout::Point,
    /// Raw screen press position (for the move threshold).
    pub start_screen: atlas_layout::Point,
}
```

`AtlasState` field `pub overview_drag: Option<OverviewDrag>,`; init `None`. Module const `const OVERVIEW_DRAG_THRESHOLD: i32 = 10;` (in input.rs where used).

- [x] **Step 2: Press records (input.rs)**

Replace the M4d-1 overview press block (the `if ButtonState::Pressed && self.overview { ... overview_jump ...; return; }`) with: record the hit instead of jumping.

```rust
                if ButtonState::Pressed == button_state && self.overview {
                    let out = self.active_plane_layout().viewport_size();
                    let planes: Vec<_> =
                        self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                    let grid = crate::overview::overview_grid(&planes, out);
                    let screen = self.last_pointer_screen;
                    let spt = atlas_layout::Point { x: screen.x as i32, y: screen.y as i32 };
                    self.overview_drag = crate::overview::overview_hit(&grid, spt).map(|(plane, coord)| {
                        // the window under the press point on that plane, if any
                        let window = self
                            .planes
                            .iter()
                            .find(|p| p.id == plane)
                            .and_then(|p| {
                                p.layout.placements().into_iter().find(|(_, r)| {
                                    coord.x >= r.x && coord.x < r.x + r.w && coord.y >= r.y && coord.y < r.y + r.h
                                })
                            })
                            .map(|(id, _)| id);
                        crate::state::OverviewDrag { window, from_plane: plane, coord, start_screen: spt }
                    });
                    pointer.frame(self);
                    return;
                }
```

- [x] **Step 3: Release decides (input.rs)**

Add a release handler in the `PointerButton` arm (before the normal release path), for `Released && self.overview`:

```rust
                if ButtonState::Released == button_state && self.overview {
                    if let Some(d) = self.overview_drag.take() {
                        let out = self.active_plane_layout().viewport_size();
                        let planes: Vec<_> =
                            self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                        let grid = crate::overview::overview_grid(&planes, out);
                        let screen = self.last_pointer_screen;
                        let ept = atlas_layout::Point { x: screen.x as i32, y: screen.y as i32 };
                        let hit = crate::overview::overview_hit(&grid, ept);
                        match crate::overview::drag_outcome(
                            d.window.is_some(),
                            d.from_plane,
                            d.start_screen,
                            ept,
                            hit,
                            OVERVIEW_DRAG_THRESHOLD,
                        ) {
                            crate::overview::DragOutcome::Move(to) => {
                                // guard a stale id (window closed mid-drag)
                                if let Some(id) = d.window.filter(|id| self.windows.iter().any(|(w, _)| w == id)) {
                                    self.move_window_to_plane(id, d.from_plane, to);
                                }
                            }
                            crate::overview::DragOutcome::Jump => {
                                self.overview_jump(d.from_plane, d.coord);
                            }
                            crate::overview::DragOutcome::Cancel => {}
                        }
                    }
                    pointer.frame(self);
                    return;
                }
```

(Place both the Pressed and Released overview blocks together at the top of the `PointerButton` arm. The Pressed block above no longer calls `overview_jump`. Remove the now-unused `overview_jump` import path only if nothing else uses it — it's still used here in the Jump arm.)

- [x] **Step 4: Motion gives no client focus in overview (input.rs)**

In `PointerMotionAbsolute`, where it computes `under = self.surface_under(pos)` and calls `pointer.motion(self, under, ...)`: when `self.overview`, pass `None` instead of `under` (no client gets pointer focus while the overview is up). Keep `last_pointer_screen` updating as it does.

```rust
                let under = if self.overview { None } else { self.surface_under(pos) };
```

- [x] **Step 5: Gate + commit**

`nix develop -c cargo test --workspace` + clippy green. Remove Task 1's `#[allow(dead_code)]` on `move_window_to_plane`.

```bash
git add -A && git commit -m "atlaswm: overview drag — press records, release moves (cross-plane) or jumps (click)"
```

---

### Task 3: Drop-target highlight during drag (winit.rs)

**Files:**
- Modify: `atlaswm/src/winit.rs`

- [x] **Step 1: Highlight the hovered cell while dragging**

In the overview render branch, alongside the active-plane highlight: when `state.overview_drag` is `Some` AND the cursor has moved past the threshold from the drag start, also frame the cell currently under `state.last_pointer_screen` with the accent color (the prospective drop target). Reuse the same 4-bar `SolidColorBuffer` frame the active highlight uses; compute the hovered cell from the grid + `last_pointer_screen`.

```rust
                // (after building `grid` and the active highlight)
                let drag_target: Option<usize> = state.overview_drag.as_ref().and_then(|d| {
                    let s = state.last_pointer_screen;
                    let moved = (s.x as i32 - d.start_screen.x).abs() > 10
                        || (s.y as i32 - d.start_screen.y).abs() > 10;
                    if !moved {
                        return None;
                    }
                    grid.iter().position(|c| {
                        let sx = s.x as i32;
                        let sy = s.y as i32;
                        sx >= c.cell.x && sx < c.cell.x + c.cell.w && sy >= c.cell.y && sy < c.cell.y + c.cell.h
                    })
                });
                // build the drop-target frame buffers (same pattern as the
                // active-cell frame) for grid[drag_target] if Some, into the
                // local highlight Vec so they outlive render_output.
```

(Use the SAME accent color or a distinct one — your call; accent is fine. The drop-target frame is built into the existing local highlight-buffer Vec before `render_output`. If the active cell IS the hovered cell, drawing both is harmless. Keep the borrow structure that already works for the active highlight.)

- [x] **Step 2: Gate + commit**

`nix develop -c cargo build` + clippy clean. (No tests — visual, acceptance-gated.) Do NOT run the compositor.

```bash
git add -A && git commit -m "atlaswm: highlight the drop-target cell while dragging in overview"
```

---

### Task 4: Docs + acceptance

**Files:**
- Modify: `README.md`, `CLAUDE.md`

- [x] **Step 1: README** — extend the Overview section: in overview you can **drag a window from one plane's cell to another to move it there** (the drop cell highlights while you drag); a plain click still jumps. Note the dragged window doesn't follow the cursor as a ghost yet (the drop-cell highlight is the cue). The moved window keeps its id and tags; `query windows` shows its new `plane`.

- [x] **Step 2: CLAUDE.md** (read current first): Next step → M4d-2 (overview drag) shipped pending acceptance (checklist below); note **M4d (global overview) is now complete** (render + click-jump + drag); next per the decomposition: M4-rules (window rules + auto-tagging); DRM end-goal intact. Decision queue gains the M4d-2 acceptance run (note: test together with M4d-1 — the overview render is the shared manual-gated piece). Keep history intact.

- [x] **Step 3: Full gate**, commit:

```bash
git add -A && git commit -m "Complete M4d-2: overview drag (move windows between planes)"
```

- [ ] **Step 4: User acceptance checklist (manual, nested) — test with M4d-1**

1. Enter overview with windows on ≥2 planes. Press a window in one cell and drag to another plane's cell, release → the window moves to that plane (gone from the source cell, present in the target).
2. While dragging (after a small move), the cell under the cursor highlights (the drop target).
3. A plain click (press+release, no move) on a window still jumps to its plane focused and exits overview.
4. Dragging within the same cell, or releasing off all cells, does nothing (stays in overview, no move).
5. `atlasctl query windows | jq` after a move: the moved window's `plane` changed, its `id` is unchanged; a tag on it (M4b) is still present.
6. Drag a window to an EMPTY plane's cell → it becomes that plane's only window.
7. Drag the only window off a plane → that plane's cell goes empty (plane still in the pool).
8. The trace shows `overview move <id> <from>-><to>`.

---

## Self-review notes

- Spec §1 press-records/release-decides → Task 2; the click-vs-drag rule is the pure `drag_outcome` (Task 1, tested). §2 by-id move → Task 1 (`move_window_to_plane`). §3 drop highlight → Task 3. §4 edge cases: same-plane→Cancel, empty-plane target (adopt_window handles), stale-id guard (Task 2 release filter), tags ride (id unchanged). §5 testing → drag_outcome test (Task 1), acceptance (Task 4).
- Type consistency: `DragOutcome`/`drag_outcome` (overview.rs) used in input.rs; `OverviewDrag`/`overview_drag`/`move_window_to_plane` (state.rs) used in input.rs + winit.rs; reuses `overview_hit`/`overview_grid` (M4d-1).
- M4d-1's press-time jump is REPLACED by release-time (press records). The click feel is unchanged (click = press+release with no move → Jump). Confirm M4d-1 acceptance item "click a window → jump" still holds (it does, now on release).
- YAGNI: no dragged-window ghost, no plane reorder, no new IPC event — deferred per the spec.
