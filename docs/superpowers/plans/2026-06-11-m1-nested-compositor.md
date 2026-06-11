# M1 — Nested Compositor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A compositor running nested in a winit window: terminals spawn into tiled columns on one infinite plane, the viewport pans in X/Y, and focus moves directionally — milestone M1 of `docs/superpowers/specs/2026-06-11-core-model-design.md`.

**Architecture:** Cargo workspace with two crates. `atlas-layout` is pure Rust (zero Smithay deps): rows → columns → cells data structures, placement math, focus, and viewport — fully unit-tested. `atlaswm` is the Smithay 0.7 shell, ported from Smithay's `smallvil` example (v0.7.0 tag), that translates Wayland/input events into layout calls and renders the result. M1 deliberately omits: multiple rows created by users, container trees, tabs, floating, fullscreen, config, IPC (M2/M3).

**Tech Stack:** Rust 2021, Smithay 0.7.0 (`backend_winit`, `wayland_frontend`, `desktop` features), calloop, tracing. All commands run inside the Nix devshell.

---

## Context for the engineer

- **Every cargo command goes through nix:** `nix develop -c cargo <…>`. If a tool is missing, get it via nix (`nix shell nixpkgs#<tool>`), never via global installs.
- **Reference compositor:** the `atlaswm` crate is adapted from `smallvil` at https://github.com/Smithay/smithay/tree/v0.7.0/smallvil . All code you need is inlined in this plan; the link is for context only.
- **Run nested:** the user develops under Hyprland on NVIDIA. `nix develop -c cargo run -p atlaswm` opens a winit window that *is* the compositor. We use **Alt** as the M1 modifier because the host compositor owns Super.
- **Commit style:** short imperative subject, `Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>` trailer (see git log).
- Coordinates: plane coordinates are `i32` logical pixels. The viewport is the top-left plane coordinate the output looks at. The continuous sheet has **no gaps**.

## File structure

```
Cargo.toml                      workspace manifest (members: atlas-layout, atlaswm)
atlas-layout/
  Cargo.toml
  src/lib.rs                    module wiring + re-exports
  src/geometry.rs               Point, Size, Rect (pure math)
  src/layout.rs                 WindowId, Dir, Row/Column structs, Layout (ops + placement)
atlaswm/
  Cargo.toml
  src/main.rs                   entry point, event loop, CalloopData
  src/state.rs                  AtlasState (Smithay state + Layout + window map + sync_layout)
  src/handlers/mod.rs           seat / data-device / output handlers
  src/handlers/compositor.rs    compositor + shm handlers, commit hook
  src/handlers/xdg_shell.rs     toplevel/popup lifecycle → layout calls
  src/input.rs                  input events, Alt keybinds → actions
  src/winit.rs                  winit backend init, output, render loop
```

---

### Task 1: Convert repo to a Cargo workspace

**Files:**
- Modify: `Cargo.toml` (root)
- Create: `atlas-layout/Cargo.toml`, `atlas-layout/src/lib.rs`
- Create: `atlaswm/Cargo.toml`
- Move: `src/main.rs` → `atlaswm/src/main.rs`

- [ ] **Step 1: Replace root `Cargo.toml` with a workspace manifest**

```toml
[workspace]
resolver = "2"
members = ["atlas-layout", "atlaswm"]
```

- [ ] **Step 2: Move the binary crate**

```bash
mkdir -p atlaswm/src atlas-layout/src
git mv src/main.rs atlaswm/src/main.rs
rmdir src
```

- [ ] **Step 3: Create `atlaswm/Cargo.toml`**

```toml
[package]
name = "atlaswm"
version = "0.1.0"
edition = "2021"
license = "MIT"

[dependencies]
atlas-layout = { path = "../atlas-layout" }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }

[dependencies.smithay]
version = "0.7.0"
default-features = false
features = ["backend_winit", "wayland_frontend", "desktop"]
```

- [ ] **Step 4: Create `atlas-layout/Cargo.toml`**

```toml
[package]
name = "atlas-layout"
version = "0.1.0"
edition = "2021"
license = "MIT"

[dependencies]
```

- [ ] **Step 5: Create `atlas-layout/src/lib.rs`** — module declarations arrive with their files in Tasks 2–3; for now the crate is just:

```rust
//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.
```

- [ ] **Step 6: Verify the workspace builds (downloads smithay — slow the first time)**

Run: `nix develop -c cargo check --workspace`
Expected: `Finished` with no errors (warnings about unused deps are fine).

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "Convert to cargo workspace: atlas-layout + atlaswm

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 2: Geometry primitives

**Files:**
- Create: `atlas-layout/src/geometry.rs`
- Modify: `atlas-layout/src/lib.rs`

- [ ] **Step 1: Write the failing test** — create `atlas-layout/src/geometry.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_edges() {
        let r = Rect::new(10, 20, 30, 40);
        assert_eq!(r.right(), 40);
        assert_eq!(r.bottom(), 60);
    }

    #[test]
    fn rect_contains_rect() {
        let outer = Rect::new(0, 0, 100, 100);
        assert!(outer.contains_rect(&Rect::new(10, 10, 50, 50)));
        assert!(outer.contains_rect(&outer));
        assert!(!outer.contains_rect(&Rect::new(60, 0, 50, 50)));
        assert!(!outer.contains_rect(&Rect::new(0, -1, 10, 10)));
    }
}
```

And add to `atlas-layout/src/lib.rs`:

```rust
//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.

pub mod geometry;

pub use geometry::{Point, Rect, Size};
```

- [ ] **Step 2: Run test to verify it fails**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `no function or associated item named 'new' found` (the impl doesn't exist yet).

- [ ] **Step 3: Write minimal implementation** — add to `geometry.rs` above the `tests` module:

```rust
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    /// True if `other` lies entirely inside `self`.
    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 2 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: geometry primitives

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 3: Layout — insert windows into columns

**Files:**
- Create: `atlas-layout/src/layout.rs`
- Modify: `atlas-layout/src/lib.rs`

- [ ] **Step 1: Write the failing tests** — create `atlas-layout/src/layout.rs`:

```rust
use crate::geometry::{Point, Rect, Size};

/// Opaque handle for a window. Allocated by [`Layout`]; the shell maps it
/// to its Wayland window object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// A column: a horizontal slot in a row holding a vertical stack of cells.
/// M1 cells are bare windows with equal heights (weights arrive in M2).
#[derive(Debug, Clone)]
struct Column {
    width: i32,
    cells: Vec<WindowId>,
}

/// A row: a horizontal strip of columns. M1 only ever creates one row, but
/// the structure (and placement math) already supports many.
#[derive(Debug, Clone)]
struct Row {
    height: i32,
    columns: Vec<Column>,
}

/// One infinite plane's tiled sheet plus focus and viewport.
/// All coordinates are logical pixels in plane space; the sheet starts at
/// (0, 0) and grows right/down. The viewport is the top-left plane
/// coordinate the output currently looks at.
pub struct Layout {
    rows: Vec<Row>,
    focus: Option<WindowId>,
    viewport: Point,
    viewport_size: Size,
    next_id: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::new(Size { w: 1280, h: 720 })
    }

    #[test]
    fn first_window_fills_first_column() {
        let mut l = layout();
        let id = l.insert_window();
        assert_eq!(l.focused(), Some(id));
        // default column width = half the viewport, row height = viewport height
        assert_eq!(l.placements(), vec![(id, Rect::new(0, 0, 640, 720))]);
    }

    #[test]
    fn sequential_inserts_append_columns_rightward() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720)));
    }
}
```

And update `atlas-layout/src/lib.rs` to its final form:

```rust
//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.

pub mod geometry;
pub mod layout;

pub use geometry::{Point, Rect, Size};
pub use layout::{Dir, Layout, WindowId};
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `Layout::new` and friends don't exist.

- [ ] **Step 3: Write the implementation** — add to `layout.rs` above the `tests` module:

```rust
impl Layout {
    pub fn new(viewport_size: Size) -> Self {
        Layout {
            rows: Vec::new(),
            focus: None,
            viewport: Point { x: 0, y: 0 },
            viewport_size,
            next_id: 0,
        }
    }

    fn alloc_id(&mut self) -> WindowId {
        let id = WindowId(self.next_id);
        self.next_id += 1;
        id
    }

    fn default_column_width(&self) -> i32 {
        (self.viewport_size.w / 2).max(1)
    }

    /// Locate a window: (row index, column index, cell index).
    fn find(&self, id: WindowId) -> Option<(usize, usize, usize)> {
        for (r, row) in self.rows.iter().enumerate() {
            for (c, col) in row.columns.iter().enumerate() {
                if let Some(i) = col.cells.iter().position(|w| *w == id) {
                    return Some((r, c, i));
                }
            }
        }
        None
    }

    /// Open a new column holding one window, to the right of the focused
    /// column (ripple: later columns shift right implicitly, because
    /// positions are computed from widths). Focuses the new window.
    pub fn insert_window(&mut self) -> WindowId {
        let id = self.alloc_id();
        let column = Column {
            width: self.default_column_width(),
            cells: vec![id],
        };
        match self.focus.and_then(|f| self.find(f)) {
            Some((r, c, _)) => self.rows[r].columns.insert(c + 1, column),
            None => {
                if self.rows.is_empty() {
                    self.rows.push(Row {
                        height: self.viewport_size.h,
                        columns: Vec::new(),
                    });
                }
                self.rows[0].columns.push(column);
            }
        }
        self.focus = Some(id);
        id
    }

    pub fn focused(&self) -> Option<WindowId> {
        self.focus
    }

    /// Every window's rectangle in plane coordinates. Rows stack from
    /// y = 0 downward; columns run from x = 0 rightward; a column's cells
    /// split its row's height equally, the last cell absorbing the
    /// remainder so heights sum exactly.
    pub fn placements(&self) -> Vec<(WindowId, Rect)> {
        let mut out = Vec::new();
        let mut y = 0;
        for row in &self.rows {
            let mut x = 0;
            for col in &row.columns {
                let n = col.cells.len() as i32;
                if n == 0 {
                    continue;
                }
                let base = row.height / n;
                let mut cy = y;
                for (i, id) in col.cells.iter().enumerate() {
                    let h = if i as i32 == n - 1 {
                        row.height - base * (n - 1)
                    } else {
                        base
                    };
                    out.push((*id, Rect::new(x, cy, col.width, h)));
                    cy += h;
                }
                x += col.width;
            }
            y += row.height;
        }
        out
    }

    pub fn rect_of(&self, id: WindowId) -> Option<Rect> {
        self.placements()
            .into_iter()
            .find(|(w, _)| *w == id)
            .map(|(_, r)| r)
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 4 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: columns, placement math, window insertion

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 4: set_focus + insert after the focused column (ripple)

**Files:**
- Modify: `atlas-layout/src/layout.rs`

- [ ] **Step 1: Write the failing tests** — add a test-only `WindowId` constructor to `layout.rs` (the raw field stays private outside tests):

```rust
impl WindowId {
    #[cfg(test)]
    pub(crate) fn test(raw: u64) -> Self {
        WindowId(raw)
    }
}
```

then add inside the `tests` module:

```rust
    #[test]
    fn set_focus_changes_focus_only_for_known_windows() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window();
        l.set_focus(a);
        assert_eq!(l.focused(), Some(a));
        l.set_focus(WindowId::test(999)); // unknown id: ignored
        assert_eq!(l.focused(), Some(a));
    }

    #[test]
    fn insert_after_focused_pushes_following_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // sheet: [a][b]
        l.set_focus(a);
        let c = l.insert_window(); // sheet: [a][c][b]
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert_eq!(l.rect_of(c), Some(Rect::new(640, 0, 640, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(1280, 0, 640, 720)));
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `set_focus` not found.

- [ ] **Step 3: Implement** — add to the `impl Layout` block:

```rust
    /// Focus a window by id (used by the shell for click-to-focus).
    /// Ignored if the id is unknown.
    pub fn set_focus(&mut self, id: WindowId) {
        if self.find(id).is_some() {
            self.focus = Some(id);
        }
    }
```

(The ripple behavior in the second test already works — `insert_window` from Task 3 inserts at `c + 1` and placements accumulate widths. The test pins it down.)

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 6 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: set_focus and mid-row insertion ripple test

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 5: Stack a window into the focused column

**Files:**
- Modify: `atlas-layout/src/layout.rs`

- [ ] **Step 1: Write the failing tests** — add inside the `tests` module:

```rust
    #[test]
    fn insert_below_stacks_in_focused_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 360)));
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 360, 640, 360)));
    }

    #[test]
    fn odd_heights_assign_remainder_to_last_cell() {
        let mut l = Layout::new(Size { w: 1280, h: 725 });
        let a = l.insert_window();
        let b = l.insert_window_below();
        let c = l.insert_window_below();
        // 725 / 3 = 241 with remainder 2 -> last cell gets 243
        assert_eq!(l.rect_of(a).unwrap().h, 241);
        assert_eq!(l.rect_of(b).unwrap().h, 241);
        assert_eq!(l.rect_of(c).unwrap().h, 243);
        let total: i32 = [a, b, c].iter().map(|w| l.rect_of(*w).unwrap().h).sum();
        assert_eq!(total, 725);
    }

    #[test]
    fn insert_below_without_focus_opens_a_column() {
        let mut l = layout();
        let a = l.insert_window_below();
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `insert_window_below` not found.

- [ ] **Step 3: Implement** — add to the `impl Layout` block:

```rust
    /// Stack a new window into the focused column, just below the focused
    /// cell. Cells share the column's height equally in M1. Falls back to
    /// [`Layout::insert_window`] when nothing is focused.
    pub fn insert_window_below(&mut self) -> WindowId {
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return self.insert_window();
        };
        let id = self.alloc_id();
        self.rows[r].columns[c].cells.insert(i + 1, id);
        self.focus = Some(id);
        id
    }
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 9 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: stack windows into a column (insert below)

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 6: Remove windows

**Files:**
- Modify: `atlas-layout/src/layout.rs`

- [ ] **Step 1: Write the failing tests** — add inside the `tests` module:

```rust
    #[test]
    fn removing_focused_window_moves_focus_to_a_neighbor() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        let c = l.insert_window(); // [a][b][c], focus c
        l.remove_window(c);
        assert_eq!(l.focused(), Some(b));
        // b's column is still where it was; the sheet just lost its last column
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720)));
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn removing_a_cell_lets_siblings_reclaim_the_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // one column, two cells
        l.remove_window(a);
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn removing_the_last_window_empties_the_layout() {
        let mut l = layout();
        let a = l.insert_window();
        l.remove_window(a);
        assert_eq!(l.focused(), None);
        assert!(l.placements().is_empty());
    }

    #[test]
    fn removing_unfocused_window_keeps_focus() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.remove_window(a);
        assert_eq!(l.focused(), Some(b));
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `remove_window` not found.

- [ ] **Step 3: Implement** — add to the `impl Layout` block:

```rust
    /// Id of the window at clamped structural position (r, c, i), if any.
    fn window_at_clamped(&self, r: usize, c: usize, i: usize) -> Option<WindowId> {
        let row = self.rows.get(r.min(self.rows.len().checked_sub(1)?))?;
        let col = row.columns.get(c.min(row.columns.len().checked_sub(1)?))?;
        col.cells.get(i.min(col.cells.len().checked_sub(1)?)).copied()
    }

    /// Remove a window from the sheet. Empty columns and rows collapse
    /// (later siblings slide over — ripple in reverse). If the removed
    /// window was focused, focus moves to the nearest structural neighbor.
    pub fn remove_window(&mut self, id: WindowId) {
        let Some((r, c, i)) = self.find(id) else {
            return;
        };
        self.rows[r].columns[c].cells.remove(i);
        if self.rows[r].columns[c].cells.is_empty() {
            self.rows[r].columns.remove(c);
        }
        if self.rows[r].columns.is_empty() {
            self.rows.remove(r);
        }
        if self.focus == Some(id) {
            self.focus = self.window_at_clamped(r, c, i);
        }
    }
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 13 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: window removal with column/row collapse

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 7: Directional focus

**Files:**
- Modify: `atlas-layout/src/layout.rs`

- [ ] **Step 1: Write the failing tests** — add inside the `tests` module:

```rust
    #[test]
    fn focus_moves_left_and_right_across_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Left); // at the edge: no-op
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Right);
        assert_eq!(l.focused(), Some(b));
        l.focus_dir(Dir::Right); // at the edge: no-op
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn focus_moves_up_and_down_within_a_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.focus_dir(Dir::Up);
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Down);
        assert_eq!(l.focused(), Some(b));
        l.focus_dir(Dir::Down); // single row: no-op at the bottom
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn focus_right_lands_on_nearest_cell_index() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window_below(); // column 0: [a, b], focus b (index 1)
        let c = l.insert_window(); // column 1: [c]
        l.set_focus(b);
        l.focus_dir(Dir::Right); // column 1 has one cell: clamp index 1 -> 0
        assert_eq!(l.focused(), Some(c));
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `focus_dir` not found.

- [ ] **Step 3: Implement** — add to the `impl Layout` block:

```rust
    /// Move focus one step in a direction. Left/Right cross columns in the
    /// same row (landing on the clamped cell index); Up/Down walk cells in
    /// the column, then spill into the adjacent row (M2 creates those; the
    /// math is already row-aware). At the sheet's edge: no-op.
    pub fn focus_dir(&mut self, dir: Dir) {
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let target = match dir {
            Dir::Left => {
                if c > 0 {
                    let col = &self.rows[r].columns[c - 1];
                    Some(col.cells[i.min(col.cells.len() - 1)])
                } else {
                    None
                }
            }
            Dir::Right => self.rows[r].columns.get(c + 1).map(|col| {
                col.cells[i.min(col.cells.len() - 1)]
            }),
            Dir::Up => {
                if i > 0 {
                    Some(self.rows[r].columns[c].cells[i - 1])
                } else if r > 0 {
                    let row = &self.rows[r - 1];
                    let col = &row.columns[c.min(row.columns.len() - 1)];
                    col.cells.last().copied()
                } else {
                    None
                }
            }
            Dir::Down => {
                let col = &self.rows[r].columns[c];
                if i + 1 < col.cells.len() {
                    Some(col.cells[i + 1])
                } else {
                    self.rows.get(r + 1).map(|row| {
                        let col = &row.columns[c.min(row.columns.len() - 1)];
                        col.cells[0]
                    })
                }
            }
        };
        if let Some(t) = target {
            self.focus = Some(t);
        }
    }
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 16 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: directional focus across columns and cells

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 8: Viewport — pan, resize, scroll-to-focus

**Files:**
- Modify: `atlas-layout/src/layout.rs`

- [ ] **Step 1: Write the failing tests** — add inside the `tests` module:

```rust
    #[test]
    fn pan_moves_viewport_freely() {
        let mut l = layout();
        l.pan(100, -50);
        assert_eq!(l.viewport(), Point { x: 100, y: -50 });
        l.pan(-100, 50);
        assert_eq!(l.viewport(), Point { x: 0, y: 0 });
    }

    #[test]
    fn inserting_off_screen_scrolls_viewport_to_reveal() {
        let mut l = layout();
        let _a = l.insert_window(); // x 0..640    visible
        let _b = l.insert_window(); // x 640..1280 visible
        let _c = l.insert_window(); // x 1280..1920 off-screen right
        // focused rect must be fully visible: viewport.x = 1920 - 1280
        assert_eq!(l.viewport(), Point { x: 640, y: 0 });
    }

    #[test]
    fn focusing_back_left_scrolls_viewport_back() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window();
        let _c = l.insert_window(); // viewport now at x = 640
        l.set_focus(a);
        l.focus_dir(Dir::Right); // no scroll needed: b is visible at 640..1280
        assert_eq!(l.viewport(), Point { x: 640, y: 0 });
        l.focus_dir(Dir::Left); // a (0..640) is off-screen left -> scroll
        assert_eq!(l.viewport(), Point { x: 0, y: 0 });
    }

    #[test]
    fn viewport_resize_updates_future_layout_math() {
        let mut l = layout();
        l.set_viewport_size(Size { w: 2000, h: 1000 });
        let a = l.insert_window();
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 1000, 1000)));
    }
```

**Note:** `set_focus` deliberately does NOT scroll (click-to-focus targets are already visible); `insert_window`, `insert_window_below`, and `focus_dir` DO scroll.

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: COMPILE ERROR — `pan` / `viewport` / `set_viewport_size` not found.

- [ ] **Step 3: Implement** — add to the `impl Layout` block:

```rust
    pub fn viewport(&self) -> Point {
        self.viewport
    }

    /// Free panning (keyboard step or, later, gestures). The plane is
    /// infinite: no clamping.
    pub fn pan(&mut self, dx: i32, dy: i32) {
        self.viewport.x += dx;
        self.viewport.y += dy;
    }

    /// The output told us its size changed (winit window resize).
    /// Affects default sizes of future columns/rows and visibility math;
    /// existing geometry is not rewritten.
    pub fn set_viewport_size(&mut self, size: Size) {
        self.viewport_size = size;
    }

    /// Slide the viewport the minimal distance that makes the focused
    /// window fully visible. Oversized windows align their top-left edge.
    fn scroll_to_focus(&mut self) {
        let Some(rect) = self.focus.and_then(|f| self.rect_of(f)) else {
            return;
        };
        let vp = Rect::new(
            self.viewport.x,
            self.viewport.y,
            self.viewport_size.w,
            self.viewport_size.h,
        );
        if vp.contains_rect(&rect) {
            return;
        }
        if rect.x < vp.x || rect.w >= vp.w {
            self.viewport.x = rect.x;
        } else if rect.right() > vp.right() {
            self.viewport.x = rect.right() - vp.w;
        }
        if rect.y < vp.y || rect.h >= vp.h {
            self.viewport.y = rect.y;
        } else if rect.bottom() > vp.bottom() {
            self.viewport.y = rect.bottom() - vp.h;
        }
    }
```

Then add `self.scroll_to_focus();` as the LAST line (before returning `id` / after setting focus) of **three existing methods**:

1. `insert_window` — after `self.focus = Some(id);`:

```rust
        self.focus = Some(id);
        self.scroll_to_focus();
        id
```

2. `insert_window_below` — after `self.focus = Some(id);`:

```rust
        self.focus = Some(id);
        self.scroll_to_focus();
        id
```

3. `focus_dir` — inside the final `if let`:

```rust
        if let Some(t) = target {
            self.focus = Some(t);
            self.scroll_to_focus();
        }
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout`
Expected: `test result: ok. 20 passed`

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: viewport panning and scroll-to-focus

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 9: Compositor skeleton (smallvil port)

A faithful port of Smithay 0.7.0's `smallvil` example, minus pointer move/resize grabs (M1 is keyboard-tiled; mouse grabs return in M2 with floating). After this task the compositor runs nested and shows one terminal at (0,0) — layout integration is Task 10.

**Files:**
- Replace: `atlaswm/src/main.rs`
- Create: `atlaswm/src/state.rs`
- Create: `atlaswm/src/handlers/mod.rs`
- Create: `atlaswm/src/handlers/compositor.rs`
- Create: `atlaswm/src/handlers/xdg_shell.rs`
- Create: `atlaswm/src/input.rs`
- Create: `atlaswm/src/winit.rs`

- [ ] **Step 1: Replace `atlaswm/src/main.rs`**

```rust
#![allow(irrefutable_let_patterns)]

mod handlers;
mod input;
mod state;
mod winit;

use smithay::reexports::{
    calloop::EventLoop,
    wayland_server::{Display, DisplayHandle},
};
pub use state::AtlasState;

pub struct CalloopData {
    state: AtlasState,
    display_handle: DisplayHandle,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let mut event_loop: EventLoop<CalloopData> = EventLoop::try_new()?;

    let display: Display<AtlasState> = Display::new()?;
    let display_handle = display.handle();
    let state = AtlasState::new(&mut event_loop, display);

    let mut data = CalloopData {
        state,
        display_handle,
    };

    crate::winit::init_winit(&mut event_loop, &mut data)?;

    input::spawn_terminal();

    event_loop.run(None, &mut data, move |_| {
        // atlaswm is running
    })?;

    Ok(())
}
```

- [ ] **Step 2: Create `atlaswm/src/state.rs`**

```rust
use std::{ffi::OsString, sync::Arc};

use smithay::{
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{Seat, SeatState},
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::XdgShellState,
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

use crate::CalloopData;

pub struct AtlasState {
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,

    pub space: Space<Window>,
    pub loop_signal: LoopSignal,

    // Smithay state
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<AtlasState>,
    pub data_device_state: DataDeviceState,
    pub popups: PopupManager,

    pub seat: Seat<Self>,
}

impl AtlasState {
    pub fn new(event_loop: &mut EventLoop<CalloopData>, display: Display<Self>) -> Self {
        let start_time = std::time::Instant::now();

        let dh = display.handle();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let popups = PopupManager::default();

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "winit");
        seat.add_keyboard(Default::default(), 200, 25).unwrap();
        seat.add_pointer();

        let space = Space::default();

        let socket_name = Self::init_wayland_listener(display, event_loop);

        let loop_signal = event_loop.get_signal();

        Self {
            start_time,
            display_handle: dh,

            space,
            loop_signal,
            socket_name,

            compositor_state,
            xdg_shell_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            popups,
            seat,
        }
    }

    fn init_wayland_listener(
        display: Display<AtlasState>,
        event_loop: &mut EventLoop<CalloopData>,
    ) -> OsString {
        let listening_socket = ListeningSocketSource::new_auto().unwrap();
        let socket_name = listening_socket.socket_name().to_os_string();
        let loop_handle = event_loop.handle();

        loop_handle
            .insert_source(listening_socket, move |client_stream, _, state| {
                state
                    .display_handle
                    .insert_client(client_stream, Arc::new(ClientState::default()))
                    .unwrap();
            })
            .expect("Failed to init the wayland event source.");

        loop_handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                |_, display, state| {
                    // Safety: we don't drop the display
                    unsafe {
                        display.get_mut().dispatch_clients(&mut state.state).unwrap();
                    }
                    Ok(PostAction::Continue)
                },
            )
            .unwrap();

        socket_name
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.space.element_under(pos).and_then(|(window, location)| {
            window
                .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + location).to_f64()))
        })
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}
```

- [ ] **Step 3: Create `atlaswm/src/handlers/mod.rs`**

```rust
mod compositor;
mod xdg_shell;

use crate::AtlasState;

//
// Wl Seat
//

use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Resource;
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
    ServerDndGrabHandler,
};
use smithay::wayland::selection::SelectionHandler;
use smithay::{delegate_data_device, delegate_output, delegate_seat};

impl SeatHandler for AtlasState {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<AtlasState> {
        &mut self.seat_state
    }

    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        _image: smithay::input::pointer::CursorImageStatus,
    ) {
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|s| dh.get_client(s.id()).ok());
        set_data_device_focus(dh, seat, client);
    }
}

delegate_seat!(AtlasState);

//
// Wl Data Device
//

impl SelectionHandler for AtlasState {
    type SelectionUserData = ();
}

impl DataDeviceHandler for AtlasState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for AtlasState {}
impl ServerDndGrabHandler for AtlasState {}

delegate_data_device!(AtlasState);

//
// Wl Output & Xdg Output
//

impl OutputHandler for AtlasState {}
delegate_output!(AtlasState);
```

- [ ] **Step 4: Create `atlaswm/src/handlers/compositor.rs`**

```rust
use crate::{state::ClientState, AtlasState};
use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    delegate_compositor, delegate_shm,
    reexports::wayland_server::{
        protocol::{wl_buffer, wl_surface::WlSurface},
        Client,
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, is_sync_subsurface, CompositorClientState, CompositorHandler,
            CompositorState,
        },
        shm::{ShmHandler, ShmState},
    },
};

use super::xdg_shell;

impl CompositorHandler for AtlasState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self
                .space
                .elements()
                .find(|w| w.toplevel().unwrap().wl_surface() == &root)
            {
                window.on_commit();
            }
        };

        xdg_shell::handle_commit(&mut self.popups, &self.space, surface);
    }
}

impl BufferHandler for AtlasState {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for AtlasState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_compositor!(AtlasState);
delegate_shm!(AtlasState);
```

- [ ] **Step 5: Create `atlaswm/src/handlers/xdg_shell.rs`**

(`move_request` / `resize_request` are deliberately no-ops: M1 windows are tiled by the layout engine; interactive grabs return with floating in M2.)

```rust
use smithay::{
    delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, PopupKind, PopupManager, Space,
        Window,
    },
    reexports::{
        wayland_server::protocol::{wl_seat, wl_surface::WlSurface},
        wayland_protocols::xdg::shell::server::xdg_toplevel,
    },
    utils::Serial,
    wayland::{
        compositor::with_states,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

use crate::AtlasState;

impl XdgShellHandler for AtlasState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window, (0, 0), false);
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, _surface: ToplevelSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // Tiled in M1: interactive move arrives with floating support (M2).
    }

    fn resize_request(
        &mut self,
        _surface: ToplevelSurface,
        _seat: wl_seat::WlSeat,
        _serial: Serial,
        _edges: xdg_toplevel::ResizeEdge,
    ) {
        // Tiled in M1: interactive resize arrives with floating support (M2).
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // TODO popup grabs (M2)
    }
}

delegate_xdg_shell!(AtlasState);

/// Should be called on `WlSurface::commit`
pub fn handle_commit(popups: &mut PopupManager, space: &Space<Window>, surface: &WlSurface) {
    // Handle toplevel commits.
    if let Some(window) = space
        .elements()
        .find(|w| w.toplevel().unwrap().wl_surface() == surface)
        .cloned()
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });

        if !initial_configure_sent {
            window.toplevel().unwrap().send_configure();
        }
    }

    // Handle popup commits.
    popups.commit(surface);
    if let Some(popup) = popups.find_popup(surface) {
        match popup {
            PopupKind::Xdg(ref xdg) => {
                if !xdg.is_initial_configure_sent() {
                    // NOTE: This should never fail as the initial configure
                    // is always allowed.
                    xdg.send_configure().expect("initial configure failed");
                }
            }
            PopupKind::InputMethod(ref _input_method) => {}
        }
    }
}

impl AtlasState {
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().unwrap().wl_surface() == &root)
        else {
            return;
        };

        let output = self.space.outputs().next().unwrap();
        let output_geo = self.space.output_geometry(output).unwrap();
        let window_geo = self.space.element_geometry(window).unwrap();

        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}
```

- [ ] **Step 6: Create `atlaswm/src/input.rs`**

(Keyboard forwards everything for now; Alt keybinds land in Task 11. `spawn_terminal` lives here from the start because `main.rs` calls it.)

```rust
use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
    },
    input::{
        keyboard::FilterResult,
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::SERIAL_COUNTER,
};

use crate::state::AtlasState;

/// Spawn the user's terminal: $ATLASWM_TERM if set, else the first of a
/// fallback list found on PATH. Children inherit WAYLAND_DISPLAY (set to
/// our socket in winit.rs) and so connect to atlaswm.
pub fn spawn_terminal() {
    if let Ok(term) = std::env::var("ATLASWM_TERM") {
        if std::process::Command::new(&term).spawn().is_ok() {
            return;
        }
        tracing::warn!(term, "ATLASWM_TERM failed to spawn, trying fallbacks");
    }
    for term in ["foot", "alacritty", "kitty", "weston-terminal"] {
        if std::process::Command::new(term).spawn().is_ok() {
            return;
        }
    }
    tracing::warn!("no terminal emulator found (set $ATLASWM_TERM)");
}

impl AtlasState {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);

                self.seat.get_keyboard().unwrap().input::<(), _>(
                    self,
                    event.key_code(),
                    event.state(),
                    serial,
                    time,
                    |_, _, _| FilterResult::Forward,
                );
            }
            InputEvent::PointerMotion { .. } => {}
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let output = self.space.outputs().next().unwrap();

                let output_geo = self.space.output_geometry(output).unwrap();

                let pos = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();

                let serial = SERIAL_COUNTER.next_serial();

                let pointer = self.seat.get_pointer().unwrap();

                let under = self.surface_under(pos);

                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: pos,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let keyboard = self.seat.get_keyboard().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();

                if ButtonState::Pressed == button_state && !pointer.is_grabbed() {
                    if let Some((window, _loc)) = self
                        .space
                        .element_under(pointer.current_location())
                        .map(|(w, l)| (w.clone(), l))
                    {
                        self.space.raise_element(&window, true);
                        keyboard.set_focus(
                            self,
                            Some(window.toplevel().unwrap().wl_surface().clone()),
                            serial,
                        );
                        self.space.elements().for_each(|window| {
                            window.toplevel().unwrap().send_pending_configure();
                        });
                    } else {
                        self.space.elements().for_each(|window| {
                            window.set_activated(false);
                            window.toplevel().unwrap().send_pending_configure();
                        });
                        keyboard.set_focus(self, Option::<WlSurface>::None, serial);
                    }
                };

                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();

                let horizontal_amount = event.amount(Axis::Horizontal).unwrap_or_else(|| {
                    event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.
                });
                let vertical_amount = event.amount(Axis::Vertical).unwrap_or_else(|| {
                    event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.
                });
                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                if horizontal_amount != 0.0 {
                    frame = frame.value(Axis::Horizontal, horizontal_amount);
                    if let Some(discrete) = horizontal_amount_discrete {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical_amount != 0.0 {
                    frame = frame.value(Axis::Vertical, vertical_amount);
                    if let Some(discrete) = vertical_amount_discrete {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }

                if source == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }

                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }
}
```

- [ ] **Step 7: Create `atlaswm/src/winit.rs`**

```rust
use std::time::Duration;

use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker, element::surface::WaylandSurfaceRenderElement,
            gles::GlesRenderer,
        },
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::{Rectangle, Transform},
};

use crate::{AtlasState, CalloopData};

pub fn init_winit(
    event_loop: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
) -> Result<(), Box<dyn std::error::Error>> {
    let display_handle = &mut data.display_handle;
    let state = &mut data.state;

    let (mut backend, winit) = winit::init()?;

    let mode = Mode {
        size: backend.window_size(),
        refresh: 60_000,
    };

    let output = Output::new(
        "winit".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "atlaswm".into(),
            model: "Winit".into(),
        },
    );
    let _global = output.create_global::<AtlasState>(display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    state.space.map_output(&output, (0, 0));

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

    std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);

    event_loop.handle().insert_source(winit, move |event, _, data| {
        let display = &mut data.display_handle;
        let state = &mut data.state;

        match event {
            WinitEvent::Resized { size, .. } => {
                output.change_current_state(
                    Some(Mode {
                        size,
                        refresh: 60_000,
                    }),
                    None,
                    None,
                    None,
                );
            }
            WinitEvent::Input(event) => state.process_input_event(event),
            WinitEvent::Redraw => {
                let size = backend.window_size();
                let damage = Rectangle::from_size(size);

                {
                    let (renderer, mut framebuffer) = backend.bind().unwrap();
                    smithay::desktop::space::render_output::<
                        _,
                        WaylandSurfaceRenderElement<GlesRenderer>,
                        _,
                        _,
                    >(
                        &output,
                        renderer,
                        &mut framebuffer,
                        1.0,
                        0,
                        [&state.space],
                        &[],
                        &mut damage_tracker,
                        [0.1, 0.1, 0.1, 1.0],
                    )
                    .unwrap();
                }
                backend.submit(Some(&[damage])).unwrap();

                state.space.elements().for_each(|window| {
                    window.send_frame(
                        &output,
                        state.start_time.elapsed(),
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    )
                });

                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // Ask for redraw to schedule new frame.
                backend.window().request_redraw();
            }
            WinitEvent::CloseRequested => {
                state.loop_signal.stop();
            }
            _ => (),
        };
    })?;

    Ok(())
}
```

- [ ] **Step 8: Verify it compiles**

Run: `nix develop -c cargo check --workspace`
Expected: success. If smithay 0.7.0 signatures differ from this code, consult the matching example: https://github.com/Smithay/smithay/tree/v0.7.0/smallvil (this code is that example, renamed).

- [ ] **Step 9: Smoke-run nested (requires a graphical session)**

Run: `nix develop -c cargo run -p atlaswm` from a terminal inside the user's Hyprland session.
Expected: a winit window opens with a dark background; a terminal appears at the top-left. Typing into it works after clicking it. Close the window to exit.
If no terminal appears, check the log for "no terminal emulator found" — set `ATLASWM_TERM` or add `foot` to the devshell (`nix shell nixpkgs#foot`).

- [ ] **Step 10: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: smallvil-based compositor skeleton (winit, xdg-shell)

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 10: Wire the layout engine into the compositor

New toplevels enter the layout; placements drive window size/position; the output is mapped at the viewport origin so panning is just re-mapping the output.

**Files:**
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/handlers/xdg_shell.rs`
- Modify: `atlaswm/src/winit.rs`

- [ ] **Step 1: Add layout fields to `AtlasState`** — in `state.rs`, extend the imports:

```rust
use atlas_layout::{Layout, Size as LayoutSize, WindowId};
use smithay::output::Output;
```

Add to the `AtlasState` struct (after `pub seat: Seat<Self>,`):

```rust
    // Layout
    pub layout: Layout,
    pub windows: Vec<(WindowId, Window)>,
    pub output: Option<Output>,
    pub next_insert: InsertMode,
```

Add next to `ClientState` at the bottom of the file:

```rust
/// Where the next new toplevel goes; set by the spawn keybinds and
/// consumed by `new_toplevel`.
#[derive(Debug, Clone, Copy, Default)]
pub enum InsertMode {
    /// New column right of the focused column (the default).
    #[default]
    Column,
    /// Stack below the focused cell in its column.
    Below,
}
```

In `AtlasState::new`, initialize them in the final struct literal (the placeholder size is replaced by the first `Resized` event before any window can map):

```rust
            popups,
            seat,

            layout: Layout::new(LayoutSize { w: 1280, h: 720 }),
            windows: Vec::new(),
            output: None,
            next_insert: InsertMode::default(),
```

- [ ] **Step 2: Add the sync + lookup methods** — append to `impl AtlasState` in `state.rs`:

```rust
    pub fn window_for(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|(w, _)| *w == id).map(|(_, win)| win)
    }

    pub fn id_for_surface(&self, surface: &WlSurface) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|(_, win)| {
                win.toplevel()
                    .map(|t| t.wl_surface() == surface)
                    .unwrap_or(false)
            })
            .map(|(id, _)| *id)
    }

    /// Push the layout's current truth into the Wayland world: window
    /// sizes/positions, viewport (= output position in the Space), focus
    /// and activation. The single choke point called after every action.
    pub fn sync_layout(&mut self) {
        for (id, rect) in self.layout.placements() {
            let Some(window) = self.window_for(id).cloned() else {
                continue;
            };
            let toplevel = window.toplevel().unwrap().clone();
            let new_size = Some((rect.w, rect.h).into());
            let changed = toplevel.with_pending_state(|s| {
                let changed = s.size != new_size;
                s.size = new_size;
                changed
            });
            if changed {
                toplevel.send_pending_configure();
            }
            self.space.map_element(window, (rect.x, rect.y), false);
        }

        if let Some(output) = self.output.clone() {
            let vp = self.layout.viewport();
            self.space.map_output(&output, (vp.x, vp.y));
        }

        self.update_focus();
    }

    fn update_focus(&mut self) {
        let focused = self.layout.focused().and_then(|id| self.window_for(id).cloned());

        let windows: Vec<Window> = self.space.elements().cloned().collect();
        for window in &windows {
            let active = focused.as_ref() == Some(window);
            if window.set_activated(active) {
                window.toplevel().unwrap().send_pending_configure();
            }
        }
        if let Some(window) = &focused {
            self.space.raise_element(window, true);
        }

        let keyboard = self.seat.get_keyboard().unwrap();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let target = focused
            .as_ref()
            .and_then(|w| w.toplevel().map(|t| t.wl_surface().clone()));
        keyboard.set_focus(self, target, serial);
    }
```

- [ ] **Step 3: Route toplevel lifecycle through the layout** — in `handlers/xdg_shell.rs`, add imports:

```rust
use crate::state::InsertMode;
```

Replace `new_toplevel` with:

```rust
    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        let id = match std::mem::take(&mut self.next_insert) {
            InsertMode::Column => self.layout.insert_window(),
            InsertMode::Below => self.layout.insert_window_below(),
        };
        self.windows.push((id, window.clone()));
        let rect = self.layout.rect_of(id).expect("just inserted");
        window
            .toplevel()
            .unwrap()
            .with_pending_state(|s| s.size = Some((rect.w, rect.h).into()));
        self.space.map_element(window, (rect.x, rect.y), false);
        self.sync_layout();
    }
```

Add a `toplevel_destroyed` override inside `impl XdgShellHandler for AtlasState` (after `new_toplevel`):

```rust
    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            if let Some(pos) = self.windows.iter().position(|(w, _)| *w == id) {
                let (_, window) = self.windows.remove(pos);
                self.space.unmap_elem(&window);
            }
            self.layout.remove_window(id);
            self.sync_layout();
        }
    }
```

- [ ] **Step 4: Feed output size changes to the layout** — in `winit.rs`:

After `state.space.map_output(&output, (0, 0));` add:

```rust
    state.output = Some(output.clone());
    state.layout.set_viewport_size(atlas_layout::Size {
        w: mode.size.w,
        h: mode.size.h,
    });
```

In the `WinitEvent::Resized` arm, after `output.change_current_state(...)`, add:

```rust
                state.layout.set_viewport_size(atlas_layout::Size {
                    w: size.w,
                    h: size.h,
                });
                state.sync_layout();
```

- [ ] **Step 5: Verify**

Run: `nix develop -c cargo check --workspace && nix develop -c cargo test -p atlas-layout`
Expected: clean check, 20 tests pass.

Run: `nix develop -c cargo run -p atlaswm` (inside the graphical session)
Expected: the startup terminal now fills the LEFT HALF of the window at full height (first column = half the viewport width).

- [ ] **Step 6: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: drive window geometry from atlas-layout

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 11: Alt keybinds — spawn, focus, pan, close, quit

**Files:**
- Modify: `atlaswm/src/input.rs`

M1 keybindings (hardcoded; the config file is M3):

| Keys | Action |
|---|---|
| `Alt+Return` | spawn terminal in a new column |
| `Alt+Shift+Return` | spawn terminal stacked below in the focused column |
| `Alt+h/j/k/l` | focus left / down / up / right |
| `Alt+Shift+h/j/k/l` | pan the viewport 200 px left / down / up / right |
| `Alt+q` | close the focused window |
| `Alt+Shift+e` | quit atlaswm |

- [ ] **Step 1: Add the action type and keysym mapping** — in `input.rs`, extend imports:

```rust
use atlas_layout::Dir;
use smithay::backend::input::KeyState;
use smithay::input::keyboard::{Keysym, ModifiersState};
```

Add below `spawn_terminal`:

```rust
const PAN_STEP: i32 = 200;

#[derive(Debug, Clone, Copy)]
enum KeyAction {
    Spawn { below: bool },
    Focus(Dir),
    Pan(i32, i32),
    Close,
    Quit,
}

/// Alt is the M1 modifier: nested under another compositor, the host owns
/// Super. Shift selects the secondary variant of each bind.
fn action_for(modifiers: &ModifiersState, sym: Keysym) -> Option<KeyAction> {
    if !modifiers.alt {
        return None;
    }
    let shift = modifiers.shift;
    match sym {
        Keysym::Return => Some(KeyAction::Spawn { below: shift }),
        // Unshifted: directional focus.
        Keysym::h => Some(KeyAction::Focus(Dir::Left)),
        Keysym::j => Some(KeyAction::Focus(Dir::Down)),
        Keysym::k => Some(KeyAction::Focus(Dir::Up)),
        Keysym::l => Some(KeyAction::Focus(Dir::Right)),
        // Shifted (modified_sym yields uppercase): pan the viewport.
        Keysym::H => Some(KeyAction::Pan(-PAN_STEP, 0)),
        Keysym::J => Some(KeyAction::Pan(0, PAN_STEP)),
        Keysym::K => Some(KeyAction::Pan(0, -PAN_STEP)),
        Keysym::L => Some(KeyAction::Pan(PAN_STEP, 0)),
        Keysym::q => Some(KeyAction::Close),
        Keysym::E => Some(KeyAction::Quit),
        _ => None,
    }
}
```

- [ ] **Step 2: Intercept in the keyboard handler** — replace the `InputEvent::Keyboard` arm of `process_input_event` with:

```rust
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);
                let key_state = event.state();

                let action = self.seat.get_keyboard().unwrap().input::<KeyAction, _>(
                    self,
                    event.key_code(),
                    key_state,
                    serial,
                    time,
                    |_, modifiers, handle| {
                        if key_state == KeyState::Pressed {
                            if let Some(action) = action_for(modifiers, handle.modified_sym()) {
                                return FilterResult::Intercept(action);
                            }
                        }
                        FilterResult::Forward
                    },
                );

                if let Some(action) = action {
                    self.handle_action(action);
                }
            }
```

- [ ] **Step 3: Implement `handle_action`** — add to the `impl AtlasState` block in `input.rs`:

```rust
    fn handle_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Spawn { below } => {
                self.next_insert = if below {
                    crate::state::InsertMode::Below
                } else {
                    crate::state::InsertMode::Column
                };
                spawn_terminal();
            }
            KeyAction::Focus(dir) => {
                self.layout.focus_dir(dir);
                self.sync_layout();
            }
            KeyAction::Pan(dx, dy) => {
                self.layout.pan(dx, dy);
                self.sync_layout();
            }
            KeyAction::Close => {
                if let Some(window) =
                    self.layout.focused().and_then(|id| self.window_for(id))
                {
                    window.toplevel().unwrap().send_close();
                }
            }
            KeyAction::Quit => {
                self.loop_signal.stop();
            }
        }
    }
```

- [ ] **Step 4: Route click-to-focus through the layout** — in the `InputEvent::PointerButton` arm, replace the body of `if let Some((window, _loc)) = ...` with:

```rust
                        if let Some(id) = self
                            .id_for_surface(window.toplevel().unwrap().wl_surface())
                        {
                            self.layout.set_focus(id);
                            self.sync_layout();
                        } else {
                            self.space.raise_element(&window, true);
                            keyboard.set_focus(
                                self,
                                Some(window.toplevel().unwrap().wl_surface().clone()),
                                serial,
                            );
                        }
```

(The `else` branch keeps smallvil's behavior for any surface the layout doesn't know — defensive only. The empty-click `else` branch of the outer `if` stays unchanged.)

- [ ] **Step 5: Verify**

Run: `nix develop -c cargo check --workspace`
Expected: clean. The `keyboard` variable in the pointer arm may now be unused-warning-free or warn — if it warns, prefix with underscore where appropriate.

- [ ] **Step 6: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: Alt keybinds for spawn, focus, pan, close, quit

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 12: End-to-end verification

**Files:** none (manual verification + final tidy)

- [ ] **Step 1: Full test suite**

Run: `nix develop -c cargo test --workspace`
Expected: all atlas-layout tests pass (20), no compositor test failures (it has none yet).

- [ ] **Step 2: Lint**

Run: `nix develop -c cargo clippy --workspace 2>&1 | tail -20`
Expected: no errors; fix warnings that are trivial (unused imports), leave style-only lints.

- [ ] **Step 3: Manual nested run — the M1 acceptance checklist**

Run inside the graphical session: `nix develop -c cargo run -p atlaswm`

Walk through each item:

1. Window opens; one terminal fills the left half.
2. `Alt+Return` ×2 — two more columns appear; the viewport scrolls right so the newest is visible.
3. `Alt+h` / `Alt+l` — focus moves between columns; the viewport scrolls back when focusing off-screen windows; the focused terminal shows an active cursor.
4. `Alt+Shift+Return` — a terminal stacks below the focused one; the column splits evenly.
5. `Alt+j` / `Alt+k` — focus moves within the column.
6. `Alt+Shift+h/j/k/l` — the whole sheet pans under the viewport in all four directions, including into empty plane space.
7. Click a visible window — it focuses (no scroll jump).
8. `Alt+q` — the focused window closes; its column collapses; focus lands on a neighbor.
9. Type into a terminal — keys not matching Alt-binds reach the app.
10. `Alt+Shift+e` — compositor exits cleanly.

If an item fails: STOP and debug (superpowers:systematic-debugging) before continuing.

- [ ] **Step 4: Update CLAUDE.md current state** — replace the "Current state" section body with:

```markdown
## Current state (update the date)

M1 complete: cargo workspace with `atlas-layout` (pure layout core: columns,
cells, focus, viewport — unit-tested) and `atlaswm` (Smithay 0.7 winit
compositor). Runs nested: terminals tile into columns, Alt keybinds for
spawn/focus/pan/close/quit. Design spec: docs/superpowers/specs/, M1 plan:
docs/superpowers/plans/. Next: M2 (rows, container trees, tabs, resize,
floating, fullscreen).
```

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "Complete M1: nested compositor with tiled columns and panning

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

## Out of scope for M1 (do not implement, even if tempting)

- Multiple rows reachable by users (the data structure supports them; nothing creates them) — M2
- Container trees / tabs inside cells, floating, fullscreen, window resize binds — M2
- Zoom, overview, config file, IPC, tags, scratchpads — M3/M4
- DRM backend, multi-monitor, touch — M5
