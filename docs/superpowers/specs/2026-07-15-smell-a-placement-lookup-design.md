# SMELL-A: batch placement lookup — design

**Status:** approved (design), pending implementation plan.
**Origin:** the "SMELL-A" root cause named in
`docs/reviews/2026-07-15-performance-review.md` — closes PERF-07, PERF-09,
PERF-10.

## Problem

Several `atlas-layout` / `atlaswm` functions recompute the **entire** placement
list to answer a one-window or one-set question. `Layout::placements()` calls
`layout_geometry()`, a full recursive walk of the rows → columns → cells →
split/tab tree that heap-allocates a fresh `Vec<(WindowId, Rect)>` each call.
Callers that need several windows' rects call the single-window `rect_of` (which
does a whole walk) once per id — turning an O(N) question into O(N·k) with O(k)
allocations. The hot offenders run **per rendered frame during an interactive
resize drag / Mod-held seam hover**, and — because `drag_resize` drives
`sync_layout` on every pointer-motion event — effectively at mouse-report rate:

- `Layout::rect_of` (`layout.rs`) — full rebuild per single lookup (PERF-07).
- `union_of` (`resize.rs`) — `rect_of` per id → k rebuilds (PERF-09).
- `subtree_extent` (`resize.rs`) — one walk, but an O(N·k) `Vec::contains`
  membership scan (PERF-10).
- `active_highlight_strips` (`state.rs:1076`) — folds `rect_of` per id, per
  frame while the resize submap is active.
- `seam_grab` / `entry_leaf_for` — multiple `rect_of` in one scope.

## Goals

- Answer any multi-window rect question with **one** placement walk.
- **Zero behaviour change** — byte-identical results; the existing ~200 layout /
  resize / seam test assertions are the regression net and must stay green.
- Keep `atlas-layout` **pure and stateless** — no cache, no dirty flag, no
  interior mutability (the memoization alternative was explicitly rejected: a
  missed invalidation would produce stale window rects, a serious correctness
  bug, in the one module correctness matters most).

## Non-goals

- Memoizing `placements()` (rejected — see above).
- Converting genuine **one-off** `rect_of` callers (ipc, winit single lookup,
  `state.rs:3473`, `resize.rs:304`, `layout.rs:202/752`) — the primitive is for
  *multi*-lookup paths only; a one-off `rect_of` is already O(N) with no win.
- The **overview badge loops** (`drm/mod.rs:1340/1350`, `winit.rs:211/449`):
  they index *per-plane* layouts across entries (potentially different planes),
  so a single shared map does not fit cleanly. Deferred to a follow-up; noted in
  the perf tracker.

## Design

### New `Layout` API (pure core)

```rust
/// One placement walk → a WindowId→Rect map for O(1) repeated lookups.
/// Prefer this over calling `rect_of` in a loop.
pub fn placement_map(&self) -> HashMap<WindowId, Rect>;

/// Bounding box of the placed windows in `ids`, in one walk. `None` if none of
/// the ids are currently placed (e.g. all hidden tabs). O(N + k).
pub fn union_rect(&self, ids: &[WindowId]) -> Option<Rect>;
```

`union_rect` is built on `placement_map` (or one `placements()` collect) + the
same bounding-box fold `union_of` uses today. `rect_of` stays for genuine
one-offs.

### Conversions (all behaviour-preserving)

| Caller | Now | After |
|---|---|---|
| `union_of` (resize.rs) | `rect_of` per id | delegate to / replace with `union_rect` |
| `subtree_extent` (resize.rs) | walk + `Vec::contains` | `union_rect(ids).map(\|r\| if horizontal { r.w } else { r.h })` |
| `active_highlight_strips` (state.rs:1076, `Some(t)` branch) | `rect_of` fold | `union_rect(&resize_target_windows(t))` |
| `seam_grab`, `entry_leaf_for` | multiple `rect_of` | `placement_map()` once, index |

### Behaviour-equivalence rationale (the non-obvious ones)

- **`subtree_extent` ≡ `union_rect` axis size.** Today it computes
  `lo = min(x)` / `hi = max(x + w)` over the placed subset, returns
  `(hi − lo).max(1)`. The union rect's width is exactly `max(x+w) − min(x) = hi
  − lo`; height likewise. So the extent is `union_rect(ids).map(axis).unwrap_or(1).max(1)`.
  Empty subset: today `lo=0, hi=1 → 1`; `union_rect` → `None` → `1`. Match.
  The hidden-tab lower-bound behaviour (documented on `subtree_extent`) is
  inherited unchanged because both read the same `placements()`.
- **`union_of` ≡ `union_rect`.** Same ids, same rects (from the same
  `placements()`), same order-independent min/max fold. `union_of` becomes a thin
  wrapper or is deleted in favour of `union_rect`.
- **`active_highlight_strips`** `Some(t)` branch is the identical union fold over
  `resize_target_windows(t)`; the `None` branch (single focused `rect_of`) is a
  one-off and stays.

### Testing (TDD)

1. **Red:** add `atlas-layout` unit tests first —
   - `placement_map` returns every placed window with the same rect `rect_of`
     gives; excludes hidden tabs (matches `placements()`).
   - `union_rect`: union of a 2-window row/column equals the hand-computed
     bounding box; single id → that window's rect; empty slice → `None`; a
     not-currently-placed id (hidden tab) is skipped; all-unplaced → `None`.
2. **Green:** implement `placement_map` + `union_rect`.
3. **Refactor:** convert the callers; the existing seam/resize/highlight tests
   (which assert concrete pixel rects and extents) plus the new ones must all
   stay green — that is the equivalence proof.

## Risks

- **Low.** Pure, stateless, behaviour-preserving; the dense existing test suite
  pins the exact numeric results the callers produce. The only new surface is two
  small read-only methods. `atlas-layout` has zero Smithay deps, so this is
  unit-tested end-to-end with no live-session dependency (unlike the DRM/lock
  fixes earlier in this review pass).

## Out of scope / follow-ups

- Overview badge loops (per-plane indexing) — separate item.
- SMELL-B (`self.windows` Vec → `HashMap<WindowId, Window>` index) — the other
  root cause; independent, not touched here.
