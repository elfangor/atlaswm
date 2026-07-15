# SMELL-A Batch Placement Lookup — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminate the "full-layout rebuild for a single lookup" waste (SMELL-A / PERF-07/09/10) by adding two batch primitives to `Layout` and converting the multi-lookup hot callers off per-id `rect_of`.

**Architecture:** Add `Layout::placement_map()` (one placement walk → `HashMap<WindowId, Rect>`) and `Layout::union_rect(ids)` (bounding box in one walk) to the pure `atlas-layout` core. Convert `union_of`, `subtree_extent`, `active_highlight_strips`, `seam_segment` (Cell/Split branches), and `entry_leaf_for` to use them. Pure, stateless, behaviour-preserving — the existing ~200 resize/seam/layout test assertions are the equivalence proof.

**Tech Stack:** Rust, `atlas-layout` (pure, no Smithay deps, unit-tested), `atlaswm` (Smithay shell). Build/test always via the flake: `nix develop -c cargo ...`.

**Design doc:** `docs/superpowers/specs/2026-07-15-smell-a-placement-lookup-design.md`

---

### Task 1: Add `placement_map()` + `union_rect()` primitives (TDD)

**Files:**
- Modify: `atlas-layout/src/layout.rs` — add two methods after `rect_of` (currently ends at `:618`); add tests in the `mod tests` block (starts `:1620`).

- [ ] **Step 1: Write the failing tests**

Add these to the `mod tests` block in `atlas-layout/src/layout.rs` (the `layout()` helper there returns a 1280×720 `Layout`; `insert_window()` returns a `WindowId`; two inserts tile side-by-side as `a=(0,0,640,720)`, `b=(640,0,640,720)`):

```rust
    #[test]
    fn placement_map_matches_rect_of() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        let map = l.placement_map();
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&a).copied(), l.rect_of(a));
        assert_eq!(map.get(&b).copied(), l.rect_of(b));
    }

    #[test]
    fn union_rect_bounds_a_two_window_row() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(l.union_rect(&[a, b]), Some(Rect::new(0, 0, 1280, 720)));
    }

    #[test]
    fn union_rect_single_id_is_that_rect() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(l.union_rect(&[b]), l.rect_of(b));
    }

    #[test]
    fn union_rect_empty_slice_is_none() {
        let mut l = layout();
        l.insert_window();
        assert_eq!(l.union_rect(&[]), None);
    }

    #[test]
    fn union_rect_skips_unplaced_ids() {
        let mut l = layout();
        let a = l.insert_window();
        let ghost = WindowId::from_raw(999_999);
        assert_eq!(l.union_rect(&[a, ghost]), l.rect_of(a));
        assert_eq!(l.union_rect(&[ghost]), None);
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout placement_map_matches_rect_of union_rect`
Expected: FAIL — `no method named placement_map`/`union_rect found for struct Layout` (compile error).

- [ ] **Step 3: Implement the two methods**

Insert immediately after the `rect_of` method (after `:618`) in `atlas-layout/src/layout.rs`:

```rust
    /// One placement walk → a `WindowId`→`Rect` map for O(1) repeated lookups.
    /// Prefer this over calling `rect_of` in a loop.
    pub fn placement_map(&self) -> std::collections::HashMap<WindowId, Rect> {
        self.placements().into_iter().collect()
    }

    /// Bounding box (plane coords) of the placed windows in `ids`, computed in a
    /// single placement walk. `None` if none of the ids are currently placed
    /// (e.g. all hidden tabs). O(N + k) vs. O(N·k) for `rect_of` per id.
    pub fn union_rect(&self, ids: &[WindowId]) -> Option<Rect> {
        let map = self.placement_map();
        ids.iter().filter_map(|id| map.get(id).copied()).reduce(|acc, r| {
            let x = acc.x.min(r.x);
            let y = acc.y.min(r.y);
            let right = (acc.x + acc.w).max(r.x + r.w);
            let bottom = (acc.y + acc.h).max(r.y + r.h);
            Rect { x, y, w: right - x, h: bottom - y }
        })
    }
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout placement_map_matches_rect_of union_rect`
Expected: PASS (5 tests).

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "$(cat <<'MSG'
perf(layout): add placement_map() + union_rect() batch primitives (SMELL-A)

One placement walk for multi-window rect lookups, replacing rect_of-per-id
(O(N·k) → O(N+k)). Pure/stateless. Callers converted in follow-ups.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
MSG
)"
```

---

### Task 2: Convert `union_of` → `union_rect` (PERF-09)

**Files:**
- Modify: `atlas-layout/src/resize.rs` — delete `union_of` (`:409-417`); update its two callers in `seam_segment` (`:428`, `:447`).

- [ ] **Step 1: Replace the two `union_of` call sites**

At `:428` and `:447`, change `self.union_of(&ids)?` to `self.union_rect(&ids)?` (both call sites are `let bbox = self.union_of(&ids)?;`).

- [ ] **Step 2: Delete the now-unused `union_of` method**

Remove the whole method at `atlas-layout/src/resize.rs:409-417`:

```rust
    fn union_of(&self, ids: &[WindowId]) -> Option<crate::geometry::Rect> {
        ids.iter().filter_map(|id| self.rect_of(*id)).reduce(|acc, r| {
            let x = acc.x.min(r.x);
            let y = acc.y.min(r.y);
            let right = (acc.x + acc.w).max(r.x + r.w);
            let bottom = (acc.y + acc.h).max(r.y + r.h);
            crate::geometry::Rect { x, y, w: right - x, h: bottom - y }
        })
    }
```

- [ ] **Step 3: Run tests + clippy to verify no behaviour change and no dead code**

Run: `nix develop -c cargo test -p atlas-layout && nix develop -c cargo clippy -p atlas-layout`
Expected: PASS, no `union_of` dead-code warning, no clippy warnings. (`union_rect` is behaviour-identical to `union_of` — same ids, same rects, same fold — so all seam tests stay green.)

- [ ] **Step 4: Commit**

```bash
git add atlas-layout/src/resize.rs
git commit -m "$(cat <<'MSG'
perf(resize): fold seam bbox via union_rect, one walk (PERF-09)

Replace union_of (rect_of per id → k full placement walks) with the new
union_rect (one walk). Delete the now-redundant union_of. Behaviour-identical.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
MSG
)"
```

---

### Task 3: Convert `subtree_extent` → `union_rect` (PERF-10)

**Files:**
- Modify: `atlas-layout/src/resize.rs` — rewrite `subtree_extent` body (`:523-534`).

- [ ] **Step 1: Rewrite the method body**

Replace the body of `subtree_extent` (keep the doc comment above it):

```rust
    fn subtree_extent(&self, children: &[Weighted], horizontal: bool) -> i32 {
        let ids: Vec<WindowId> = children.iter().flat_map(|c| c.node.windows()).collect();
        self.union_rect(&ids)
            .map_or(1, |r| if horizontal { r.w } else { r.h })
            .max(1)
    }
```

Equivalence: the old code returned `(max(x+w) − min(x)).max(1)` over the placed subset — exactly the union rect's width (or height), `1` when the subset is empty. `union_rect` reads the same `placements()`, so the hidden-tab lower-bound behaviour is preserved.

- [ ] **Step 2: Run tests + clippy**

Run: `nix develop -c cargo test -p atlas-layout && nix develop -c cargo clippy -p atlas-layout`
Expected: PASS (the split-drag / `SplitBoundary` seam tests assert concrete `extent_px`; they pin the equivalence).

- [ ] **Step 3: Commit**

```bash
git add atlas-layout/src/resize.rs
git commit -m "$(cat <<'MSG'
perf(resize): subtree_extent via union_rect, no O(N·k) contains (PERF-10)

The axis extent IS the union rect's width/height; fold from one placement
walk instead of a walk plus a Vec::contains membership scan. Same result.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
MSG
)"
```

---

### Task 4: Convert `active_highlight_strips` → `union_rect` (PERF-07 shell caller)

**Files:**
- Modify: `atlaswm/src/state.rs` — the `Some(t)` arm of `active_highlight_strips` (`:1075-1085`).

- [ ] **Step 1: Replace the per-id fold with `union_rect`**

Change the `Some(t)` arm (`:1075-1085`) from:

```rust
            Some(t) => {
                layout.resize_target_windows(t).iter().filter_map(|id| layout.rect_of(*id)).reduce(
                    |acc, r| {
                        let x = acc.x.min(r.x);
                        let y = acc.y.min(r.y);
                        let right = (acc.x + acc.w).max(r.x + r.w);
                        let bottom = (acc.y + acc.h).max(r.y + r.h);
                        atlas_layout::Rect { x, y, w: right - x, h: bottom - y }
                    },
                )
            }
```

to:

```rust
            Some(t) => layout.union_rect(&layout.resize_target_windows(t)),
```

(`resize_target_windows` returns `Vec<WindowId>`; `&…` coerces to `&[WindowId]`; `union_rect` returns `Option<atlas_layout::Rect>` — the same type this arm produced before.)

- [ ] **Step 2: Build, test, clippy the workspace (this is shell code)**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace`
Expected: PASS, clippy clean.

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "$(cat <<'MSG'
perf(state): fold resize-highlight bbox via union_rect (PERF-07)

active_highlight_strips built the resize-target union with rect_of per id
(k full walks) every frame the resize submap is active. Use union_rect.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
MSG
)"
```

---

### Task 5: Convert `seam_segment` Cell/Split branches + `entry_leaf_for` → `placement_map`

**Files:**
- Modify: `atlas-layout/src/resize.rs` — `seam_segment` `CellBoundary` (`:451-456`) and `SplitBoundary` (`:457-466`) branches.
- Modify: `atlas-layout/src/layout.rs` — `entry_leaf_for` (`:844-851`).

- [ ] **Step 1: Convert the `CellBoundary` branch**

Replace `:451-456`:

```rust
            SeamTarget::CellBoundary { a, b, .. } => {
                let map = self.placement_map();
                let ra = *map.get(a)?;
                map.get(b)?; // pair must still exist
                let y = ra.y + ra.h;
                Some((Point { x: ra.x, y }, Point { x: ra.x + ra.w, y }))
            }
```

- [ ] **Step 2: Convert the `SplitBoundary` branch**

Replace the head of `:457-459` (`let ra = self.rect_of(*a)?; self.rect_of(*b)?;`) so the branch reads:

```rust
            SeamTarget::SplitBoundary { a, b, horizontal, .. } => {
                let map = self.placement_map();
                let ra = *map.get(a)?;
                map.get(b)?;
                if *horizontal {
                    let x = ra.x + ra.w;
                    Some((Point { x, y: ra.y }, Point { x, y: ra.y + ra.h }))
                } else {
                    let y = ra.y + ra.h;
                    Some((Point { x: ra.x, y }, Point { x: ra.x + ra.w, y }))
                }
            }
```

(`a`/`b` are `&WindowId` here since `target: &SeamTarget`; `map.get(a)` takes `&WindowId`; `*map.get(a)?` yields the `Rect` by copy. Behaviour-identical to `self.rect_of(*a)?`.)

- [ ] **Step 3: Convert `entry_leaf_for` in `layout.rs`**

Insert `let map = self.placement_map();` after the `visible_leaves(node, &mut leaves);` line (`:847`), and change the closure's rect lookup (`:851`) from `let r = self.rect_of(id).unwrap_or(Rect::new(0, 0, 0, 0));` to:

```rust
                let r = map.get(&id).copied().unwrap_or(Rect::new(0, 0, 0, 0));
```

- [ ] **Step 4: Run tests + clippy**

Run: `nix develop -c cargo test -p atlas-layout && nix develop -c cargo clippy -p atlas-layout`
Expected: PASS (the `CellBoundary`/`SplitBoundary` seam tests and the directional-focus/`focus_dir` tests pin the equivalence).

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/resize.rs atlas-layout/src/layout.rs
git commit -m "$(cat <<'MSG'
perf(layout,resize): seam + entry-leaf lookups via placement_map (PERF-07)

seam_segment's Cell/Split branches did 2 rect_of walks; entry_leaf_for did
one rect_of per leaf. Build placement_map once and index. Same results.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
MSG
)"
```

---

### Task 6: Full gate + mark PERF-07/09/10 fixed in the tracker

**Files:**
- Modify: `docs/reviews/2026-07-15-performance-review.md` — status board rows PERF-07/09/10 and their section resolved-notes.

- [ ] **Step 1: Full workspace gate**

Run: `nix develop -c cargo test --workspace && nix develop -c cargo clippy --workspace`
Expected: PASS (all workspace tests, up from the 417 baseline by the 5 new Task-1 tests → 422), clippy clean.

- [ ] **Step 2: Flip the tracker statuses**

In `docs/reviews/2026-07-15-performance-review.md`, set the PERF-07, PERF-09, PERF-10 status-board cells to `✅ fixed 2026-07-15 (SMELL-A)` and add a one-line `**✅ Fixed 2026-07-15 (SMELL-A):**` note to each of their detail sections referencing `placement_map`/`union_rect`. Update the SMELL-A callout box to note it is now implemented.

- [ ] **Step 3: Commit**

```bash
git add docs/reviews/2026-07-15-performance-review.md
git commit -m "$(cat <<'MSG'
docs(reviews): mark PERF-07/09/10 fixed (SMELL-A batch lookup)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
MSG
)"
```

---

## Self-review

- **Spec coverage:** placement_map + union_rect (Task 1); union_of→union_rect / PERF-09 (Task 2); subtree_extent / PERF-10 (Task 3); active_highlight_strips / PERF-07 shell (Task 4); seam_segment + entry_leaf_for / PERF-07 core (Task 5); tracker update (Task 6). One-off `rect_of` callers and the overview badge loops are intentionally out of scope per the spec — not tasked. ✓
- **Placeholder scan:** every code step shows complete code; every run step shows the exact command + expected result. ✓
- **Type consistency:** `placement_map() -> HashMap<WindowId, Rect>` and `union_rect(&[WindowId]) -> Option<Rect>` are used identically in Tasks 2–5; `Rect` = `atlas_layout::Rect` in shell code, bare `Rect` in `atlas-layout` (matches existing imports at `layout.rs:1`). ✓
