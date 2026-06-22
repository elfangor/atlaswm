# Offset Rows (B-lite) + Row Focus Jumps — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A window pushed into a new edge row drops straight down/up (the new row carries a horizontal offset = the window's current left edge), can be snap-slid left/right to sit under any column of the adjacent row, and moved back up to re-merge — plus focus-jump to the first/last column of a row.

**Architecture:** Add one field, `Row.x_offset`, to the `atlas-layout` packed-grid model and thread it through the single forward geometry walk (`place_grid`) and the three inverse sites (`column_at_x`, `column_center_x`, the float-retile lookup). Then make the two new-edge-row creators in `move_vertical` set the offset, add a snap helper to `move_horizontal`, and add two focus methods + their shell verbs. `x_offset == 0` everywhere is byte-identical to today.

**Tech Stack:** Rust, the pure `atlas-layout` crate (unit-tested, TDD) + the `atlaswm` shell (KeyAction/config wiring). Build/test via `nix develop -c cargo …`.

**Spec:** `docs/superpowers/specs/2026-06-22-offset-rows-design.md`

---

## File Structure

| File | Responsibility / change |
| --- | --- |
| `atlas-layout/src/layout.rs` | `Row.x_offset` field; thread it through `place_grid` (forward) + `column_at_x` / `column_center_x` / the L181 float-retile lookup (inverse); new `column_left_x` helper; `move_vertical`'s two new-row creators set the offset; `move_horizontal` solo-edge → new `snap_row_offset`; new `focus_row_first` / `focus_row_last` (+ private `focus_row_edge`). All new unit tests live in the existing `#[cfg(test)] mod tests`. |
| `atlaswm/src/input.rs` | `KeyAction::FocusRowFirst` / `FocusRowLast` enum variants + their `handle_action` arms (focus → `scroll_to_focus` → `sync_layout`, the established pattern). NOT added to the overview allow-list (inert in overview, like `Move`). |
| `atlaswm/src/config.rs` | Parse `"focus-row-first"` / `"focus-row-last"`; commented DEFAULT_CONFIG examples (no forced default bind); parse unit tests. |
| `docs/config-reference.md` | The same commented example lines, byte-identical to DEFAULT_CONFIG (the drift-guard test). |

**Test commands** (run inside the repo root):
- atlas-layout: `nix develop -c cargo test -p atlas-layout <name>`
- atlaswm: `nix develop -c cargo test -p atlaswm <name>`
- gate: `nix develop -c cargo clippy --workspace --all-targets` then `nix develop -c cargo test --workspace`

---

## Task 1: `Row.x_offset` field + geometry threading (byte-identical)

Add the field (default 0 at every construction site) and thread it through the one forward + three inverse sites. No behaviour changes yet: `+0` everywhere.

**Files:**
- Modify: `atlas-layout/src/layout.rs` (struct ~L54, `place_grid` ~L572, `column_at_x` ~L1448, `column_center_x` ~L1440, float-retile ~L181, six `Row { … }` literals)
- Test: `atlas-layout/src/layout.rs` `#[cfg(test)] mod tests`

- [ ] **Step 1: Write the failing test**

Add to `mod tests`:
```rust
    #[test]
    fn row_x_offset_defaults_to_zero_and_geometry_unchanged() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b]
        assert!(l.rows.iter().all(|row| row.x_offset == 0), "offsets default to 0");
        // geometry identical to pre-offset: a at x=0, b at x=640
        assert_eq!(l.rect_of(a).unwrap().x, 0);
        assert_eq!(l.rect_of(b).unwrap().x, 640);
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `nix develop -c cargo test -p atlas-layout row_x_offset_defaults_to_zero_and_geometry_unchanged`
Expected: FAIL to **compile** — `no field x_offset on type Row`.

- [ ] **Step 3: Add the field**

In the `Row` struct (`layout.rs:54`):
```rust
#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub(crate) height: i32,
    /// Plane px added to this row's left edge — free horizontal placement of
    /// the row within its cluster. `0` = the original left-packed layout.
    pub(crate) x_offset: i32,
    pub(crate) columns: Vec<Column>,
}
```

- [ ] **Step 4: Add `x_offset: 0` to every `Row { … }` literal**

There are six construction sites; set `x_offset: 0` in each (the two in `move_vertical` get the real offset in Task 2). They are at roughly:
- `layout.rs:164` (float-retile ensure-a-row), `:268` (`add_group`), `:387` (`insert_window` ensure-a-row), `:412` (`adopt_window` ensure-a-row), and the two inside `move_vertical`'s `target` match (`:1400` the `Dir::Up` `rows.insert(0, Row { … })` and `:1414` the `Dir::Down` `rows.push(Row { … })`).

Each becomes, e.g.:
```rust
self.rows.push(Row {
    height: self.reference_size.h,
    x_offset: 0,
    columns: Vec::new(),
});
```
(and the `vec![Row { height: …, x_offset: 0, columns: … }]` in `add_group`, and the `rows.insert(0, Row { height: …, x_offset: 0, columns: Vec::new() })` form.)

- [ ] **Step 5: Thread the offset through the forward walk**

In `place_grid` (`layout.rs:572`), change the per-row start x:
```rust
        for row in rows {
            let mut x = origin.x + row.x_offset;
```

- [ ] **Step 6: Thread the offset through the three inverse sites**

`column_at_x` (`layout.rs:1448`) — start the running x at the offset:
```rust
    fn column_at_x(row: &Row, x: i32) -> usize {
        let mut cx = row.x_offset;
        for (idx, col) in row.columns.iter().enumerate() {
            cx += col.width;
            if x < cx {
                return idx;
            }
        }
        row.columns.len()
    }
```

`column_center_x` (`layout.rs:1440`) — include the offset:
```rust
    fn column_center_x(&self, r: usize, c: usize) -> i32 {
        let row = &self.rows[r];
        let x: i32 = row.x_offset + row.columns[..c].iter().map(|col| col.width).sum::<i32>();
        x + row.columns[c].width / 2
    }
```

The float-retile drop lookup (`layout.rs:181`) — seed `x` with the offset (the `row` binding is `&mut self.rows[r]` just above at L179):
```rust
            let mut idx = row.columns.len();
            let mut x = row.x_offset;
            for (ci, col) in row.columns.iter().enumerate() {
```

- [ ] **Step 7: Run the new test + the full atlas-layout suite (byte-identity guard)**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: PASS — the new test passes and **all existing tests still pass** (every existing layout has `x_offset == 0`, so `+0` is identical).

- [ ] **Step 8: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): add Row.x_offset, thread through geometry (no-op at 0)"
```

---

## Task 2: Straight-down / straight-up offset on new edge rows

When `move_vertical` creates a new edge row, set its `x_offset` to the moving window's current absolute left edge, so it drops/rises straight from where it was.

**Files:**
- Modify: `atlas-layout/src/layout.rs` (`column_left_x` helper, `move_vertical` ~L1344)
- Test: `atlas-layout/src/layout.rs` `mod tests`

- [ ] **Step 1: Write the failing tests**

Add to `mod tests`:
```rust
    #[test]
    fn move_down_new_row_keeps_horizontal_offset() {
        let mut l = layout();
        let _a = l.insert_window();        // col 0
        let _b = l.insert_window();        // col 1
        let c = l.insert_window();         // col 2, focused
        let c_left = l.rect_of(c).unwrap().x; // 1280 (two 640 columns to the left)
        assert!(c_left > 0, "C is not the leftmost column");
        l.move_window_dir(Dir::Down);
        let rc = l.rect_of(c).unwrap();
        assert_eq!(rc.x, c_left, "C drops STRAIGHT down, not to x=0");
        assert!(rc.y > 0, "C is in a lower row");
        assert_eq!(l.rows.len(), 2, "a new row was created");
        assert_eq!(l.rows[1].x_offset, c_left, "the new row carries C's left edge");
    }

    #[test]
    fn move_up_new_top_row_keeps_horizontal_offset() {
        let mut l = layout();
        let _a = l.insert_window();        // col 0
        let _b = l.insert_window();        // col 1
        let c = l.insert_window();         // col 2, focused
        let c_left = l.rect_of(c).unwrap().x;
        l.move_window_dir(Dir::Up);
        let rc = l.rect_of(c).unwrap();
        assert_eq!(rc.x, c_left, "C rises STRAIGHT up, not to x=0");
        assert_eq!(rc.y, 0, "C is in the new top row");
    }

    #[test]
    fn move_up_re_merges_an_offset_row_into_the_row_above() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window();
        let c = l.insert_window();    // A B C, focus C
        l.move_window_dir(Dir::Down); // C -> offset row 1
        assert_eq!(l.rows.len(), 2);
        l.move_window_dir(Dir::Up);   // C re-merges into the row above
        assert_eq!(l.rows.len(), 1, "the emptied offset row collapsed");
        assert_eq!(l.rect_of(c).unwrap().y, 0, "C is back in the single row");
    }
```

- [ ] **Step 2: Run to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout move_down_new_row_keeps_horizontal_offset move_up_new_top_row_keeps_horizontal_offset move_up_re_merges`
Expected: FAIL — `move_down…`/`move_up…new_top…` land at `x == 0` so their `assert_eq!(rc.x, c_left)` fails. (`move_up_re_merges…` may already pass — it asserts collapse/y, which Task 1's threading already supports; it's here as the spec's re-merge guard.)

- [ ] **Step 3: Add the `column_left_x` helper**

Next to `column_center_x` in `layout.rs`:
```rust
    /// Absolute left x (plane coords) of column `c` in row `r`, including the
    /// row's horizontal offset.
    fn column_left_x(&self, r: usize, c: usize) -> i32 {
        let row = &self.rows[r];
        row.x_offset + row.columns[..c].iter().map(|col| col.width).sum::<i32>()
    }
```

- [ ] **Step 4: Capture the source left edge + set the new row's offset**

In `move_vertical` (`layout.rs`), just after the existing `let src_x = self.column_center_x(r, c);` (~L1386) add:
```rust
        let src_left = self.column_left_x(r, c);
```
Then in the `target` match, set `x_offset: src_left` on the two row creators:
```rust
            Dir::Up => {
                if at_top {
                    self.rows.insert(
                        0,
                        Row { height: self.reference_size.h, x_offset: src_left, columns: Vec::new() },
                    );
                    0
                } else {
                    r - 1
                }
            }
            Dir::Down => {
                if at_bottom {
                    self.rows.push(Row {
                        height: self.reference_size.h,
                        x_offset: src_left,
                        columns: Vec::new(),
                    });
                    self.rows.len() - 1
                } else if row_removed {
                    r
                } else {
                    r + 1
                }
            }
```
(Leave the existing `pos = column_at_x(&rows[target], src_x)` insert untouched — on the new empty row it returns 0, so the window's column sits at local x=0 ⇒ absolute left = `origin.x + src_left` = its old left edge.)

- [ ] **Step 5: Run the new tests + the existing row-move tests**

Run: `nix develop -c cargo test -p atlas-layout move_ ` then `nix develop -c cargo test -p atlas-layout`
Expected: PASS. The existing `moving_down_past_the_bottom_creates_a_row` / `moving_up_past_the_top_creates_a_row` / `moving_into_an_existing_row_joins_it_as_a_column` / `a_sole_window_cannot_create_rows` still pass — each moves a **leftmost** (or sole) column, whose left edge is `0`, so `src_left == 0` reproduces the old result.

- [ ] **Step 6: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): new edge rows keep the window's horizontal offset"
```

---

## Task 3: Snap-nudge — slide an offset row under a column of the adjacent row

When the focused window is a single-column row with no neighbour to swap with on the pressed side, slide the whole row's `x_offset` to the previous/next column edge of the adjacent row (above preferred, else below), clamped at its ends.

**Files:**
- Modify: `atlas-layout/src/layout.rs` (`move_horizontal` ~L1174, new `snap_row_offset`)
- Test: `atlas-layout/src/layout.rs` `mod tests`

- [ ] **Step 1: Write the failing test**

Add to `mod tests`:
```rust
    #[test]
    fn snap_slides_an_offset_row_under_adjacent_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        let c = l.insert_window();          // row0: A B C, focus C
        l.move_window_dir(Dir::Down);       // C -> offset row1 at C's old left (right of B)
        let ax = l.rect_of(a).unwrap().x;   // 0
        let bx = l.rect_of(b).unwrap().x;   // 640
        // reference row0 now = [A, B]; stops = [ax, bx]
        l.move_window_dir(Dir::Left);       // snap under B
        assert_eq!(l.rect_of(c).unwrap().x, bx, "C snaps under B");
        l.move_window_dir(Dir::Left);       // snap under A
        assert_eq!(l.rect_of(c).unwrap().x, ax, "C snaps under A");
        l.move_window_dir(Dir::Left);       // clamped at the first column
        assert_eq!(l.rect_of(c).unwrap().x, ax, "C clamped under A");
        l.move_window_dir(Dir::Right);      // back under B
        assert_eq!(l.rect_of(c).unwrap().x, bx, "C snaps back under B");
        l.move_window_dir(Dir::Right);      // clamped at the last column
        assert_eq!(l.rect_of(c).unwrap().x, bx, "C clamped under B");
    }

    #[test]
    fn single_row_edge_move_is_still_a_noop() {
        // Guard: with no adjacent row to snap against, an edge move stays a no-op.
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();           // [a][b], focus b
        l.move_window_dir(Dir::Left);        // [b][a]
        l.move_window_dir(Dir::Left);        // edge, no reference row -> no-op
        assert_eq!(l.rect_of(b).unwrap().x, 0);
    }
```

- [ ] **Step 2: Run to verify the first fails**

Run: `nix develop -c cargo test -p atlas-layout snap_slides_an_offset_row_under_adjacent_columns`
Expected: FAIL — `move_window_dir(Dir::Left)` on the lone row-1 window is currently a no-op, so C stays right of B (`assert_eq!(…, bx)` fails on the first snap).

- [ ] **Step 3: Add `snap_row_offset` + wire it into `move_horizontal`**

Add the helper:
```rust
    /// Slide the whole single-column row `r` so its window's left edge snaps to
    /// the previous/next column edge of a reference row (the row above if any,
    /// else below). Clamped at the reference's first/last column. No-op when
    /// there is no reference row (the top/main strip) — preserving the old
    /// edge-move no-op. (Multi-column offset rows are left for a future pass.)
    fn snap_row_offset(&mut self, r: usize, dir: Dir) {
        if self.rows[r].columns.len() != 1 {
            return;
        }
        let reference = if r > 0 {
            Some(r - 1)
        } else if r + 1 < self.rows.len() {
            Some(r + 1)
        } else {
            None
        };
        let Some(ref_r) = reference else { return };
        // Stops = absolute left edges of the reference row's columns.
        let mut stops = Vec::new();
        let mut x = self.rows[ref_r].x_offset;
        for col in &self.rows[ref_r].columns {
            stops.push(x);
            x += col.width;
        }
        let cur = self.rows[r].x_offset; // single column => the row's left edge IS the window's
        let target = match dir {
            Dir::Left => stops.iter().rev().find(|&&s| s < cur).copied(),
            Dir::Right => stops.iter().find(|&&s| s > cur).copied(),
            _ => None,
        };
        if let Some(t) = target {
            self.rows[r].x_offset = t;
        }
    }
```

Rewrite `move_horizontal` (`layout.rs:1174`) so the solo-column edge no-op becomes a snap (the stacked-extract `else` branch is unchanged):
```rust
    fn move_horizontal(&mut self, r: usize, c: usize, i: usize, dir: Dir) {
        if self.rows[r].columns[c].cells.len() == 1 {
            // solo: the cell IS its column — swap with the neighbour, or, at the
            // row's edge with no neighbour, snap-slide the whole row's offset.
            let len = self.rows[r].columns.len();
            match dir {
                Dir::Left if c > 0 => self.rows[r].columns.swap(c, c - 1),
                Dir::Right if c + 1 < len => self.rows[r].columns.swap(c, c + 1),
                Dir::Left | Dir::Right => self.snap_row_offset(r, dir),
                _ => {}
            }
        } else {
            // stacked: extract the node into a fresh column beside this one
            // (sole cell of a fresh column: weight resets to 1.0)
            let width = self.default_column_width();
            let cell = self.rows[r].columns[c].cells.remove(i);
            let new_c = if dir == Dir::Left { c } else { c + 1 };
            self.rows[r].columns.insert(
                new_c,
                Column { width, cells: vec![Weighted::new(cell.node)] },
            );
        }
    }
```

- [ ] **Step 4: Run the new tests + the full suite**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: PASS — both new tests pass; `moving_a_solo_window_swaps_columns` (single row → no reference → still no-op) and the stacked-extract tests are unchanged.

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): snap-slide an offset row under the adjacent row's columns"
```

---

## Task 4: `focus_row_first` / `focus_row_last` + shell verbs

Two pure focus methods + their `KeyAction`s, config parsing, and commented DEFAULT_CONFIG examples (no forced default bind).

**Files:**
- Modify: `atlas-layout/src/layout.rs` (the two methods + `focus_row_edge`), test in `mod tests`
- Modify: `atlaswm/src/input.rs` (`KeyAction` variants + `handle_action` arms)
- Modify: `atlaswm/src/config.rs` (parse + DEFAULT_CONFIG comment + parse test)
- Modify: `docs/config-reference.md` (mirror the comment, drift guard)

- [ ] **Step 1: Write the failing layout test**

Add to `mod tests`:
```rust
    #[test]
    fn focus_row_first_and_last_jump_to_row_edges() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window();
        let c = l.insert_window(); // A B C, focus C
        l.focus_row_first();
        assert_eq!(l.focused(), Some(a));
        l.focus_row_last();
        assert_eq!(l.focused(), Some(c));
    }
```

- [ ] **Step 2: Run to verify it fails**

Run: `nix develop -c cargo test -p atlas-layout focus_row_first_and_last_jump_to_row_edges`
Expected: FAIL to compile — `no method focus_row_first`.

- [ ] **Step 3: Add the focus methods**

In `impl Layout` (near `focus_dir`):
```rust
    /// Focus the leftmost column of the focused window's row (its top cell's
    /// first visible leaf). No-op if nothing tiled is focused.
    pub fn focus_row_first(&mut self) {
        self.focus_row_edge(true);
    }

    /// Focus the rightmost column of the focused window's row.
    pub fn focus_row_last(&mut self) {
        self.focus_row_edge(false);
    }

    fn focus_row_edge(&mut self, first: bool) {
        let Some(id) = self.focus else { return };
        let Some((r, _, _)) = self.find(id) else { return };
        if self.rows[r].columns.is_empty() {
            return;
        }
        let c = if first { 0 } else { self.rows[r].columns.len() - 1 };
        let Some(cell) = self.rows[r].columns[c].cells.first() else { return };
        let mut leaves = Vec::new();
        visible_leaves(&cell.node, &mut leaves);
        if let Some(&w) = leaves.first() {
            self.focus = Some(w);
        }
    }
```
(`visible_leaves` is already imported at `layout.rs:2`; `self.find` already exists.)

- [ ] **Step 4: Run the layout test**

Run: `nix develop -c cargo test -p atlas-layout focus_row_first_and_last_jump_to_row_edges`
Expected: PASS.

- [ ] **Step 5: Add the `KeyAction` variants + handlers (shell)**

In `atlaswm/src/input.rs`, add to the `KeyAction` enum (near `Maximize`):
```rust
    /// Focus the first / last column of the focused window's row.
    FocusRowFirst,
    FocusRowLast,
```
And in `handle_action` (next to the `Maximize` arm):
```rust
            KeyAction::FocusRowFirst => {
                self.active_layout_mut().focus_row_first();
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::FocusRowLast => {
                self.active_layout_mut().focus_row_last();
                self.scroll_to_focus();
                self.sync_layout();
            }
```
(Do NOT add them to the `if self.overview && !matches!(…)` allow-list — they stay inert in overview, like `Move`.)

- [ ] **Step 6: Write the failing config parse test**

In `atlaswm/src/config.rs` `mod tests` (next to the existing `parse_action("focus-left", …)` assertion):
```rust
        assert_eq!(parse_action("focus-row-first", 300).unwrap(), KeyAction::FocusRowFirst);
        assert_eq!(parse_action("focus-row-last", 300).unwrap(), KeyAction::FocusRowLast);
```

- [ ] **Step 7: Run to verify it fails**

Run: `nix develop -c cargo test -p atlaswm config::tests`
Expected: FAIL — `parse_action("focus-row-first", …)` returns `Err` (unknown verb).

- [ ] **Step 8: Add the parse arms**

In `parse_action` (`config.rs`, next to the `"focus-left" => …` arms):
```rust
        "focus-row-first" => KeyAction::FocusRowFirst,
        "focus-row-last" => KeyAction::FocusRowLast,
```

- [ ] **Step 9: Add the commented DEFAULT_CONFIG example (+ mirror the doc)**

In `config.rs` DEFAULT_CONFIG, just after the four focus binds (`"Mod+l" "focus-right"`), add:
```
    // Jump focus to the first / last column of the row (no default bind):
    // "Mod+Home" "focus-row-first"
    // "Mod+End" "focus-row-last"
```
Make the **identical** edit in `docs/config-reference.md` at the same spot (the `config_reference_doc_matches_default_config` drift test requires byte-equality).

- [ ] **Step 10: Run the config + drift tests**

Run: `nix develop -c cargo test -p atlaswm config`
Expected: PASS — parse arms resolve and `config_reference_doc_matches_default_config` stays green.

- [ ] **Step 11: Commit**

```bash
git add atlas-layout/src/layout.rs atlaswm/src/input.rs atlaswm/src/config.rs docs/config-reference.md
git commit -m "feat(layout): focus-row-first/last verbs (jump to row edges)"
```

---

## Task 5: Whole-feature gate

- [ ] **Step 1: Clippy the workspace**

Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: Finishes with no warnings (only the benign "Git tree is dirty" note).

- [ ] **Step 2: Full workspace test run**

Run: `nix develop -c cargo test --workspace`
Expected: PASS — all green. atlas-layout gains ~7 new tests (Task 1: 1, Task 2: 3, Task 3: 2, Task 4: 1); atlaswm's config parse test gains two assertions (same test fn, count unchanged); the existing suites are unchanged.

- [ ] **Step 3: Sanity-confirm byte-identity of the common path**

Confirm in the test output that the **pre-existing** atlas-layout tests (especially `moving_down_past_the_bottom_creates_a_row`, `moving_up_past_the_top_creates_a_row`, `moving_a_solo_window_swaps_columns`, `moving_into_an_existing_row_joins_it_as_a_column`) all still pass — proving no regression to contiguous single-row / leftmost-column layouts.

- [ ] **Step 4: Final commit (if any cleanup)**

```bash
git add -A
git commit -m "chore(offset-rows): clippy clean, full suite green" --allow-empty
```

---

## Self-review notes (for the implementer)

- **Feel is display-gated:** the drop / snap / re-merge / row-jump *look* is only validatable on real pixels (nested winit under Hyprland, or a TTY). Land the code green; the user feel-tests.
- **Re-merge needs no new code:** moving a window UP out of an offset row hits `move_vertical`'s existing cross-row branch (`target = r-1`, insert at `column_at_x(rows[r-1], src_x)`), now offset-aware via Task 1 — it re-inserts at the matching column and the emptied offset row is collapsed by the existing logic. (No dedicated task; covered by Task 1 + 2 threading. A quick manual check while feel-testing: drop C down, snap it around, press move-up → it rejoins the top row at the matching column.)
- **Scope guard:** snap is intentionally limited to **single-column** rows (the lone-window case). A multi-column offset row won't snap as a whole — deferred, per the spec non-goals.
