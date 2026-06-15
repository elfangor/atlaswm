# Disconnected groups (free placement) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax. This is a **phased milestone** (like M4/M5): Phase 1 is a large behavior-neutral refactor gated by the existing test suite; Phases 2–4 are additive features.

**Goal:** A plane can hold multiple disconnected tiled clusters ("groups"); `spawn-new-group` starts one at the viewport, `group-next`/`group-prev` move between them. Unblocks idea #1.

**Architecture:** `atlas-layout::Layout` changes from a single packed grid (`rows: Vec<Row>`) to `groups: Vec<Group>` where `Group { origin: Point, rows: Vec<Row> }` — each group is today's grid laid from `origin`. Every tiling op routes to the **active group** (the focused window's group); `placements`/cross-group lookups span all groups. With one group at `(0,0)` it is byte-identical to today — **the existing ~146 atlas-layout tests are the Phase-1 gate.**

**Tech Stack:** Rust, `atlas-layout` (pure, TDD), `atlaswm` shell. Build/check ONLY via `nix develop -c cargo …`; **never `cargo fmt`**. Gate each phase: build + clippy + workspace tests. Commit to master; trailer `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-disconnected-groups-design.md`

> **KDL test reminder:** one-line configs need `;`/newline node separators; properties are `name=#true`.

---

## Phase 1 — behavior-neutral multi-group model (`atlas-layout`)

**Files:** `atlas-layout/src/layout.rs` (the `Layout` struct + ~all methods touching `self.rows`), `atlas-layout/src/resize.rs` (its `self.rows` sites).

**Strategy (apply uniformly):**
- `Group { origin: Point, rows: Vec<Row> }`; `Layout { groups: Vec<Group>, active_group: usize, focus: Option<WindowId>, reference_size: Size, next_id: u64, floating: Vec<(WindowId, Rect)> }`. (`focus` stays a single id in Phase 1; `active_group` = the group of the focused tiled window, unchanged by floats. Per-group focus *memory* is added in Phase 3.)
- **Every method that today reads/writes `self.rows` to operate on the focused grid** routes to the active group: read `reference_size`/ids into locals first (avoid borrow clashes), then `let rows = &mut self.groups[self.active_group].rows;` (or `&self.groups[self.active_group].rows`). The internal `(r, c, i)` shape is unchanged.
- **`find(id)`** (within-active) stays `Option<(usize,usize,usize)>` but searches `self.groups[self.active_group].rows` — used by the focus-relative ops. **Add** `locate(id) -> Option<(usize,usize,usize,usize)>` (group, r, c, i) searching ALL groups — used by `remove_window`, `rect_of`, and anything that may target a non-active group.
- **First insert into an empty layout** creates `groups = [Group { origin: Point{0,0}, rows }]` (today's first window lands at (0,0) — neutral).
- **`remove_window`** drops an emptied group from `groups` (extends today's empty-row/column collapse); if the active group vanished, clamp `active_group`.
- Keep `active_group` in sync: `set_focus`/`focus_dir`/insert update it to the focused window's group (via `locate`).

- [ ] **Step 1: Types + the geometry offset (the keystone)**

Define `Group`, change `Layout`'s fields. Rewrite `layout_geometry` to iterate groups, offsetting each group's accumulation by `origin`:
```rust
    fn layout_geometry(&self) -> GeometryOut {
        let mut out = Vec::new();
        let mut strips = Vec::new();
        for group in &self.groups {
            let mut y = group.origin.y;
            for row in &group.rows {
                let mut x = group.origin.x;
                for col in &row.columns {
                    let n = col.cells.len();
                    if n == 0 { continue; }
                    let total: f32 = col.cells.iter().map(|c| c.w).sum();
                    let mut cy = y;
                    for (i, cell) in col.cells.iter().enumerate() {
                        let h = if i == n - 1 { y + row.height - cy } else { share_px(row.height, cell.w, total) };
                        cell.node.place(Rect::new(x, cy, col.width, h), &mut out, &mut strips);
                        cy += h;
                    }
                    x += col.width;
                }
                y += row.height;
            }
        }
        out.extend(self.floating.iter().map(|(w, r)| (*w, *r)));
        (out, strips)
    }
```
(With one group at `(0,0)`, identical to today.)

- [ ] **Step 2: Active-group accessors + `find`/`locate`**

```rust
    /// The focused window's group (or the active group; falls back to the last
    /// group). `None` only when there are no groups.
    fn active_idx(&self) -> Option<usize> {
        if self.groups.is_empty() { None } else { Some(self.active_group.min(self.groups.len() - 1)) }
    }
    /// Within the active group: (row, col, cell).
    pub(crate) fn find(&self, id: WindowId) -> Option<(usize, usize, usize)> {
        let g = self.active_idx()?;
        Self::find_in(&self.groups[g].rows, id)
    }
    /// Across all groups: (group, row, col, cell).
    pub(crate) fn locate(&self, id: WindowId) -> Option<(usize, usize, usize, usize)> {
        for (g, group) in self.groups.iter().enumerate() {
            if let Some((r, c, i)) = Self::find_in(&group.rows, id) { return Some((g, r, c, i)); }
        }
        None
    }
    fn find_in(rows: &[Row], id: WindowId) -> Option<(usize, usize, usize)> {
        for (r, row) in rows.iter().enumerate() {
            for (c, col) in row.columns.iter().enumerate() {
                if let Some(i) = col.cells.iter().position(|c| c.node.contains(id)) { return Some((r, c, i)); }
            }
        }
        None
    }
```
(`find` is active-group-scoped; the focused window is always in the active group, so all focus-relative callers keep working. `locate` is for arbitrary-id targets.)

- [ ] **Step 3: Transform the remaining `self.rows` methods**

Mechanically convert each method below to operate on the active group's rows (`self.groups[self.active_group].rows`), reading `reference_size`/ids into locals first. The internal logic is unchanged — only the `rows` it touches. **The existing tests are the proof.** Method checklist (layout.rs + resize.rs):
  - insert: `insert_window`, `insert_window_below`, the split/tab inserts, `insert_float`/`add_float` (floats stay Layout-level; only their focus interacts).
  - structure: `toggle_floating` (retile lands in the active group), `toggle_tabbed`, the split/eject helpers, `move_window_dir`.
  - focus: `focus_dir`, `set_focus` (update `active_group` via `locate`), `entry_leaf_for`/`tree_neighbor` callers, `window_at_clamped`.
  - sizing: `cycle_column_width`, `set_column_width_ratio`, `cycle_column_width_ratios`, `set_row_height_ratio`, `cycle_row_height_ratios`, and all of `resize.rs` (`seam_grab`, the grow/shrink, weights).
  - lifecycle: `remove_window` (drop an empty group; clamp `active_group`), `content_bbox`/`rect_of` (use `locate`/all groups).

- [ ] **Step 4: New unit tests for the multi-group invariants**

Add tests that construct a 2-group layout (Phase 2 adds the public creation verb; for now use a test-only helper or `add_group`) and assert: `placements` offsets the second group by its origin; `locate` finds a window in either group; an op on the active group leaves the other group's rects unchanged; removing a group's last window drops the group. (If a public `add_group` doesn't exist yet, gate these behind Phase 2 and keep Phase 1's gate = the existing suite staying green.)

- [ ] **Step 5: Gate + commit (the behavior-neutral proof)**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
```
The existing ~146 atlas-layout tests + the full workspace MUST stay green (behavior-neutral). Commit:
```bash
git add atlas-layout/src
git commit -m "refactor(layout): multi-group model (behavior-neutral; one group = today)"
```

---

## Phase 2 — spawn-new-group + lifecycle

**Files:** `atlas-layout/src/layout.rs` (`add_group`), `atlaswm/src/state.rs` (`InsertMode::NewGroup`, map path), `atlaswm/src/input.rs` (`KeyAction::SpawnNewGroup` + dispatch), `atlaswm/src/config.rs` (verb).

- [ ] **Step 1 (atlas-layout):** `pub fn add_group(&mut self, origin: Point) -> WindowId` — push a new `Group { origin, rows: [one column/cell with a fresh window] }`, set `active_group` to it, focus the window. Unit test: two `add_group`s → two groups at their origins, `placements` reflects both, focus on the second.
- [ ] **Step 2 (shell):** add `InsertMode::NewGroup { origin: atlas_layout::Point }`. In the map path (`map_window`), when the pending insert mode is `NewGroup{origin}`, call the plane layout's `add_group(origin)` instead of the normal insert. (Mirror how the existing `InsertMode` variants branch.)
- [ ] **Step 3 (shell):** `KeyAction::SpawnNewGroup` → set `next_insert = NewGroup { origin = self.viewport().pan_point() }` then spawn the terminal (mirror `KeyAction::Spawn`). Config verb `"spawn-new-group"`.
- [ ] **Step 4:** lifecycle already handled by Phase 1's `remove_window` (empty group dropped). Verify by closing the last window of a non-active group.
- [ ] **Gate + commit** (`feat(groups): spawn-new-group at the viewport`).

---

## Phase 3 — group-next / group-prev navigation

**Files:** `atlas-layout/src/layout.rs` (per-group focus + `group_next/prev`), `atlaswm/src/input.rs` (verbs + dispatch), `atlaswm/src/config.rs`.

- [ ] **Step 1 (atlas-layout):** give each `Group` a remembered focus (e.g. `Group.focus: Option<WindowId>`, kept in sync by `set_focus`). `pub fn group_next(&mut self, forward: bool)` — move `active_group` one step (wrap), set `Layout.focus` to that group's remembered window (or its first window). No-op with 0–1 groups. Unit tests: cycle order + focus restore.
- [ ] **Step 2 (shell):** `KeyAction::GroupNext/GroupPrev` → `active_layout_mut().group_next(fwd)` + `scroll_to_focus()` + `sync_layout()`. Config verbs `"group-next"`/`"group-prev"`.
- [ ] **Gate + commit** (`feat(groups): group-next/prev navigation`).

---

## Phase 4 — wiring, docs, interaction verification

**Files:** `atlaswm/src/config.rs` (DEFAULT_CONFIG), `docs/config-reference.md`; verification across existing features.

- [ ] **Step 1:** DEFAULT_CONFIG commented examples for `spawn-new-group` / `group-next` / `group-prev` (+ a note they pair well with a `oneshot` groups submap); mirror in config-reference.md; drift test green.
- [ ] **Step 2: Verify interactions** (display-gated; reason + spot-check tests where pure): overview renders all groups (bbox spans them — `content_bbox` already aggregates); close-edge `settle_to_content` uses the union; gather/summon borrow across groups; jump-to-window labels viewport-visible windows across groups; resize/splits/tabs stay within the active group. Add any pure regression test that's cheap.
- [ ] **Gate + commit** (`docs: document group verbs + verify interactions`). Update CLAUDE.md.

---

## Self-review notes

- **Spec coverage:** multi-group model + active-group routing (Phase 1); spawn-new-group at viewport + lifecycle (Phase 2); group-next/prev + scroll (Phase 3); overlap-allowed/active-on-top (render order is shell-side — groups just produce non-overlapping rects unless the user overlaps them; no special code); interactions free via `placements` (Phase 4 verify); out-of-scope (inter-group moves, group repositioning, geometric cross-group focus) not built.
- **Type consistency:** `Group { origin, rows[, focus] }`; `Layout { groups, active_group, focus, … }`; `find→(r,c,i)` active-scoped + `locate→(g,r,c,i)`; `add_group(Point)->WindowId`; `group_next(bool)`; `InsertMode::NewGroup{origin}`; `KeyAction::{SpawnNewGroup, GroupNext, GroupPrev}`.
- **Risk:** Phase 1 is the large mechanical refactor; its correctness is proven by the existing ~146 atlas-layout tests staying green at every step. Convert methods in small batches and run the suite frequently. Phases 2–4 are small and additive.
- **Display-gated:** the on-screen feel (groups at viewport, switching, overview of multiple groups) needs a real session; the layout math is unit-tested.
