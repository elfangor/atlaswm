# Resize-target highlight Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** While the resize submap is active, outline the region a resize affects (focused window on entry; the actual ResizeTarget after each press) so the row fall-through is never invisible.

**Architecture:** A pure `Layout::resize_target_windows(target)` selects the windows in a target's scope; the shell unions their rects into a highlight rectangle and renders it as four `SolidColorBuffer` edges in plane space, above windows, on the active output only — reusing the existing `tab_strips` render path. State is `AtlasState.resize_highlight: Option<ResizeTarget>` (None during a resize submap = highlight the focused window), gated at render by whether the active submap contains a resize verb.

**Tech Stack:** Rust workspace (`atlas-layout` pure core + `atlaswm` shell), Smithay 0.7, KDL config. Build/test ONLY via `nix develop -c cargo …` (plain cargo fails). **NEVER run `cargo fmt`** (repo is hand-formatted). `cargo test` takes ONE positional filter (run multiple as separate commands). Per-task gate: `nix develop -c cargo build` + `nix develop -c cargo clippy --workspace --all-targets` + `nix develop -c cargo test --workspace` all green. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-resize-target-highlight-design.md`

---

## File structure

- `atlas-layout/src/layout.rs` — add `Layout::resize_target_windows(&ResizeTarget) -> Vec<WindowId>` (pure, TDD). (Task 1)
- `atlaswm/src/config.rs` — `resize_highlight` colour + `resize_highlight_width` (struct, overrides, parse, defaults) + DEFAULT_CONFIG/config-reference docs + parse test. (Task 2)
- `docs/config-reference.md` — byte-identical mirror of the DEFAULT_CONFIG change (drift test). (Task 2)
- `atlaswm/src/state.rs` — `resize_highlight` field, `is_resize_submap_active`, `active_highlight_strips`. (Task 3)
- `atlaswm/src/input.rs` — reset highlight on submap entry; set it from the ResizeTarget in the three resize arms. (Task 3)
- `atlaswm/src/winit.rs` + `atlaswm/src/backend/drm/mod.rs` — concat the highlight strips into the slice passed to `output_elements` at the two call sites. (Task 3)

---

## Task 1: atlas-layout — `resize_target_windows`

**Files:**
- Modify: `atlas-layout/src/layout.rs` (add a method on `Layout`, near `active_group_window_ids`; add tests in the `#[cfg(test)] mod tests`)

Context: `ResizeTarget` (in `resize.rs`, re-exported) variants are `SplitShare { horizontal, child }`, `ColumnWidth { r, c, px }`, `CellShare { r, c, i }`, `RowHeight { r, px }`, `Float { w, h }`. `Layout` has `rows: Vec<Row>`, `Row { columns: Vec<Column> }`, `Column { cells: Vec<Weighted> }`, `cell.node.windows()` (all windows incl. hidden tabs), `self.focus: Option<WindowId>`, `find(id) -> Option<(usize,usize,usize)>`, `is_floating(id) -> bool`. `ResizeTarget` is already in scope in layout.rs (used by resize.rs which is part of the crate); if not imported, add `use crate::resize::ResizeTarget;` at the top.

- [ ] **Step 1: Write the failing tests**

Add to the test module in `atlas-layout/src/layout.rs`:

```rust
    #[test]
    fn resize_target_windows_row_spans_the_whole_row() {
        // Two columns in one row; RowHeight should span both.
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b] in row 0
        let t = atlas_layout::ResizeTarget::RowHeight { r: 0, px: 800 };
        let ws = l.resize_target_windows(&t);
        assert!(ws.contains(&a) && ws.contains(&b), "row spans both columns");
        assert_eq!(ws.len(), 2);
    }

    #[test]
    fn resize_target_windows_column_and_cell() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below(); // column 0 has cells [a, b]
        let _c = l.insert_window(); // column 1 has [c]
        let col = atlas_layout::ResizeTarget::ColumnWidth { r: 0, c: 0, px: 500 };
        let mut cws = l.resize_target_windows(&col);
        cws.sort();
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(cws, want, "column scope = its cells");
        let cell = atlas_layout::ResizeTarget::CellShare { r: 0, c: 0, i: 0 };
        assert_eq!(l.resize_target_windows(&cell), vec![a], "cell scope = that cell");
    }

    #[test]
    fn resize_target_windows_split_uses_focused_cell() {
        // A horizontal split in one cell; focus inside it; SplitShare -> the cell.
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.split_spawn(true); // a|b share a cell (h-split), focus b
        let t = atlas_layout::ResizeTarget::SplitShare { horizontal: true, child: 0 };
        let mut ws = l.resize_target_windows(&t);
        ws.sort();
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(ws, want, "split scope = the focused window's cell");
    }

    #[test]
    fn resize_target_windows_float_is_the_focused_float() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        l.toggle_floating(); // a becomes a focused float
        let t = atlas_layout::ResizeTarget::Float { w: 100, h: 100 };
        assert_eq!(l.resize_target_windows(&t), vec![a]);
    }
```

(Verify the helper names by reading first: `insert_window`, `insert_window_below`, `split_spawn(bool)`, `toggle_floating`. If `split_spawn` returns the new window id and focuses it, the test above is correct; if its signature differs, adjust the test to build an h-split with focus inside it and keep the assertion that the result is the cell's windows.)

- [ ] **Step 2: Run the tests to verify they fail**

Run each (separate filters):
`nix develop -c cargo test -p atlas-layout resize_target_windows_row_spans_the_whole_row 2>&1 | tail -15`
Expected: FAIL — `no method named resize_target_windows`.

- [ ] **Step 3: Implement the method**

Add to `impl Layout` (near `active_group_window_ids`):

```rust
    /// The windows in a resize target's structural scope (active group), for
    /// the resize-target highlight. `RowHeight` → every window in the row;
    /// `ColumnWidth` → the column's windows; `CellShare` → that cell's windows;
    /// `SplitShare` → the focused window's whole cell (coarse but unambiguous);
    /// `Float` → the focused float. Includes hidden tab members.
    pub fn resize_target_windows(&self, target: &ResizeTarget) -> Vec<WindowId> {
        let cell_windows = |r: usize, c: usize, i: usize| -> Vec<WindowId> {
            self.rows
                .get(r)
                .and_then(|row| row.columns.get(c))
                .and_then(|col| col.cells.get(i))
                .map(|cell| cell.node.windows())
                .unwrap_or_default()
        };
        match target {
            ResizeTarget::RowHeight { r, .. } => self
                .rows
                .get(*r)
                .map(|row| {
                    row.columns
                        .iter()
                        .flat_map(|col| col.cells.iter())
                        .flat_map(|cell| cell.node.windows())
                        .collect()
                })
                .unwrap_or_default(),
            ResizeTarget::ColumnWidth { r, c, .. } => self
                .rows
                .get(*r)
                .and_then(|row| row.columns.get(*c))
                .map(|col| col.cells.iter().flat_map(|cell| cell.node.windows()).collect())
                .unwrap_or_default(),
            ResizeTarget::CellShare { r, c, i } => cell_windows(*r, *c, *i),
            ResizeTarget::SplitShare { .. } => self
                .focus
                .and_then(|f| self.find(f))
                .map(|(r, c, i)| cell_windows(r, c, i))
                .unwrap_or_default(),
            ResizeTarget::Float { .. } => self
                .focus
                .filter(|f| self.is_floating(*f))
                .map(|f| vec![f])
                .unwrap_or_default(),
        }
    }
```

If `ResizeTarget` is not already imported in `layout.rs`, add `use crate::resize::ResizeTarget;` near the other `use` statements.

- [ ] **Step 4: Run the tests to verify they pass**

Run each of the four filters; all PASS.

- [ ] **Step 5: Full gate**

`nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green.

- [ ] **Step 6: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): resize_target_windows for the resize highlight

Map a ResizeTarget to the windows in its scope (row/column/cell/split/float)
so the shell can outline the affected region.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: config — resize-highlight colour + width

**Files:**
- Modify: `atlaswm/src/config.rs` (Config struct ~line 302, ScalarOverrides ~363/393/424/455, parse appearance ~816, DEFAULT_CONFIG appearance block, parse test)
- Modify: `docs/config-reference.md` (byte-identical DEFAULT_CONFIG mirror)

- [ ] **Step 1: Write the failing parse test**

Add to the test module in `atlaswm/src/config.rs`:

```rust
    #[test]
    fn appearance_resize_highlight_parse() {
        let c = Config::parse(
            "appearance {\n  resize-highlight \"#e0af68\"\n  resize-highlight-width 6\n}",
        )
        .unwrap();
        assert_eq!(c.resize_highlight, [0.878, 0.686, 0.408, 1.0]);
        assert_eq!(c.resize_highlight_width, 6);
        // defaults
        assert_eq!(Config::default().resize_highlight_width, 4);
    }
```

(Note: the colour assertion uses the parsed floats for `#e0af68`. If `parse_color` rounds differently, adjust the expected array to match `parse_color("#e0af68")` — the point is the field round-trips and the width default is 4. If a strict float compare is fragile, compare each channel with `(x - want).abs() < 0.01`.)

- [ ] **Step 2: Run the test to verify it fails**

`nix develop -c cargo test -p atlaswm appearance_resize_highlight_parse 2>&1 | tail -20`
Expected: FAIL — `no field resize_highlight` (won't compile).

- [ ] **Step 3: Add the `Config` fields**

In `atlaswm/src/config.rs`, in `struct Config` after `pub border_float: [f32; 4],` (~line 302):

```rust
    /// Resize-target highlight: while the resize submap is active, the region a
    /// resize will affect is outlined in `resize_highlight` (width
    /// `resize_highlight_width` px, 0 = off).
    pub resize_highlight: [f32; 4],
    pub resize_highlight_width: i32,
```

- [ ] **Step 4: Add the `ScalarOverrides` plumbing**

In `struct ScalarOverrides` after `border_float: Option<[f32; 4]>,` (~line 363):
```rust
    resize_highlight: Option<[f32; 4]>,
    resize_highlight_width: Option<i32>,
```
In `ScalarOverrides::empty()` after `border_float: None,` (~line 393):
```rust
            resize_highlight: None,
            resize_highlight_width: None,
```
In `merged_with` after `border_float: other.border_float.or(self.border_float),` (~line 424):
```rust
            resize_highlight: other.resize_highlight.or(self.resize_highlight),
            resize_highlight_width: other.resize_highlight_width.or(self.resize_highlight_width),
```
In `resolve` after `border_float: self.border_float.unwrap_or([0.33, 0.35, 0.46, 1.0]),` (~line 455):
```rust
            resize_highlight: self.resize_highlight.unwrap_or([0.878, 0.686, 0.408, 1.0]),
            resize_highlight_width: self.resize_highlight_width.unwrap_or(4),
```

- [ ] **Step 5: Add the parse arms**

In the appearance-block `match cname` in `atlaswm/src/config.rs`, after the `"border-float" => { … }` arm (~line 821):

```rust
                        "resize-highlight" => {
                            let s = single_arg(child, "resize-highlight")?
                                .as_string()
                                .ok_or("resize-highlight: expected a color string")?;
                            scalars.resize_highlight = Some(parse_color(s)?);
                        }
                        "resize-highlight-width" => {
                            scalars.resize_highlight_width = Some(parse_non_negative(
                                "resize-highlight-width",
                                single_arg(child, "resize-highlight-width")?,
                            )?);
                        }
```

- [ ] **Step 6: Add to DEFAULT_CONFIG and config-reference (identical edits)**

In `atlaswm/src/config.rs`'s `DEFAULT_CONFIG` const, in the `appearance { … }` block, insert after the `    border-float "#545c75"` line (before the `    // Jump-to-window label overlay` comment):

```
    // Resize-target highlight: while the resize submap is active, the region a
    // resize will affect is outlined in this colour (resize-highlight-width 0
    // turns it off; it is drawn thicker than the focus border on purpose).
    resize-highlight "#e0af68"
    resize-highlight-width 4
```

Make the **identical** insertion (same 4-space indentation, same lines) inside the ```kdl block in `docs/config-reference.md`, after its `    border-float "#545c75"` line.

- [ ] **Step 7: Run the parse + drift tests**

`nix develop -c cargo test -p atlaswm appearance_resize_highlight_parse 2>&1 | tail -20`
`nix develop -c cargo test -p atlaswm config_reference_doc_matches_default_config 2>&1 | tail -20`
Expected: both PASS. If the drift test fails, align the two inserted blocks byte-for-byte.

- [ ] **Step 8: Full gate**

`nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green.

- [ ] **Step 9: Commit**

```bash
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "feat(config): resize-highlight colour + width (appearance)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: shell — track + render the highlight

**Files:**
- Modify: `atlaswm/src/state.rs` (field on `AtlasState` ~line 275; two methods in `impl AtlasState`)
- Modify: `atlaswm/src/input.rs` (Submap arm ~984; three resize arms ~995–1027)
- Modify: `atlaswm/src/winit.rs` (the `output_elements(...)` call ~644)
- Modify: `atlaswm/src/backend/drm/mod.rs` (the `output_elements(...)` call ~874)

This task is render glue — no unit test (display-gated). Verify by build + clippy + the full suite staying green, and by reading the diff.

- [ ] **Step 1: Add the `resize_highlight` field**

In `atlaswm/src/state.rs`, in `struct AtlasState` after `pub active_submap: Option<String>,` (~line 275):

```rust
    /// The resize-target highlight while a resize submap is active. `None` while
    /// a resize submap is active = highlight the focused window (the entry
    /// state); `Some(t)` = highlight the region of the last resize. Rendered
    /// only when `is_resize_submap_active()` (see `active_highlight_strips`).
    pub resize_highlight: Option<atlas_layout::ResizeTarget>,
```

In `AtlasState::new(...)`, where the struct is constructed (the same place `active_submap: None,` is set), add:
```rust
            resize_highlight: None,
```

- [ ] **Step 2: Add the two methods**

In `impl AtlasState` (near `sync_layout`/`decorate` usage), add:

```rust
    /// Whether the active submap is a resize submap (contains a resize verb).
    /// Drives whether the resize-target highlight renders — robust to renaming
    /// the submap, and never true for the pan/planes submaps.
    fn is_resize_submap_active(&self) -> bool {
        self.active_submap
            .as_ref()
            .and_then(|n| self.config.submap(n))
            .map(|s| {
                s.binds.iter().any(|b| {
                    matches!(
                        b.action,
                        crate::input::KeyAction::ResizeX(_)
                            | crate::input::KeyAction::ResizeY(_)
                            | crate::input::KeyAction::ResizeRow(_)
                    )
                })
            })
            .unwrap_or(false)
    }

    /// The resize-target highlight as plane-space border rects (four edges),
    /// or empty when no resize submap is active / nothing to show. Rendered
    /// alongside `tab_strips` (same plane-space, above-windows pipeline), so
    /// only the active output draws it.
    pub fn active_highlight_strips(&self) -> Vec<(atlas_layout::Point, SolidColorBuffer)> {
        if !self.is_resize_submap_active() {
            return Vec::new();
        }
        let b = self.config.resize_highlight_width;
        if b <= 0 {
            return Vec::new();
        }
        let layout = self.active_layout();
        let rect = match &self.resize_highlight {
            None => layout.focused().and_then(|f| layout.rect_of(f)),
            Some(t) => layout
                .resize_target_windows(t)
                .iter()
                .filter_map(|id| layout.rect_of(*id))
                .reduce(|acc, r| {
                    let x = acc.x.min(r.x);
                    let y = acc.y.min(r.y);
                    let right = (acc.x + acc.w).max(r.x + r.w);
                    let bottom = (acc.y + acc.h).max(r.y + r.h);
                    atlas_layout::Rect { x, y, w: right - x, h: bottom - y }
                }),
        };
        let Some(rect) = rect else {
            return Vec::new();
        };
        let color = self.config.resize_highlight;
        let edges = [
            (rect.x - b, rect.y - b, rect.w + 2 * b, b),      // top
            (rect.x - b, rect.y + rect.h, rect.w + 2 * b, b), // bottom
            (rect.x - b, rect.y, b, rect.h),                  // left
            (rect.x + rect.w, rect.y, b, rect.h),             // right
        ];
        edges
            .into_iter()
            .map(|(x, y, w, h)| {
                (atlas_layout::Point { x, y }, SolidColorBuffer::new((w, h), color))
            })
            .collect()
    }
```

(`SolidColorBuffer` is already imported in `state.rs`; `atlas_layout::Rect`/`Point`/`ResizeTarget` are public. Confirm `Config::submap(name)` returns `Option<&Submap>` with a `binds: Vec<Bind>` and `Bind { action: KeyAction }` — it does.)

- [ ] **Step 3: Reset the highlight on submap entry**

In `atlaswm/src/input.rs`, in the `KeyAction::Submap(name) => { … }` arm, after `self.active_submap = Some(name);` (~line 984):

```rust
                // Entering a (resize) submap resets the highlight to the focused
                // window; the first resize press sets it to the actual target.
                self.resize_highlight = None;
```

- [ ] **Step 4: Set the highlight from each resize action**

In `atlaswm/src/input.rs`, in EACH of the three resize arms, after the `let target = …;` line and the trace block, before `self.scroll_to_focus();`, add:

```rust
                self.resize_highlight = target;
```

So `KeyAction::ResizeX` (~line 1004), `KeyAction::ResizeY` (~line 1015), and `KeyAction::ResizeRow` (~line 1024) each get `self.resize_highlight = target;` inserted before their `self.scroll_to_focus();`. (`target` is `Option<ResizeTarget>` in all three, matching the field type.)

- [ ] **Step 5: Concat the highlight into the winit render strips**

In `atlaswm/src/winit.rs`, the render closure that calls `output_elements` (~line 636–654). BEFORE the backend is borrowed mutably (`let backend = state.backend.as_mut()…;` ~line 637), compute the highlight (it borrows `state` immutably and returns owned, so the borrow ends before the mut borrow):

```rust
                    let highlight = state.active_highlight_strips();
```

Then change the `output_elements(…)` call's `&state.tab_strips` argument to a combined slice. Replace:
```rust
                        output_elements(
                            renderer,
                            &state.space,
                            &state.tab_strips,
                            vp,
                            ...
```
with:
```rust
                        let strips: Vec<_> =
                            state.tab_strips.iter().cloned().chain(highlight.iter().cloned()).collect();
                        output_elements(
                            renderer,
                            &state.space,
                            &strips,
                            vp,
                            ...
```
(Keep the remaining args — `zoom`, `size`, `&output`, `content_offset` — unchanged. If the borrow checker complains about computing `highlight` after `renderer` is bound, move the `let highlight = …` line earlier, before the `backend`/`renderer` binding. The combined `strips` Vec borrows only `state.tab_strips` immutably + the owned `highlight`, which coexists with the renderer borrow exactly as `&state.tab_strips` did.)

- [ ] **Step 6: Concat the highlight into the DRM render strips**

In `atlaswm/src/backend/drm/mod.rs`, the `output_elements(…)` call in the `None =>` (active-output) arm (~line 874). Before the `match &divergent {` (or before `device.renderer` is borrowed), compute:
```rust
        let highlight = state.active_highlight_strips();
```
Then in the `None =>` arm replace `&state.tab_strips,` with a combined slice:
```rust
            None => {
                let strips: Vec<_> =
                    state.tab_strips.iter().cloned().chain(highlight.iter().cloned()).collect();
                output_elements(
                    &mut device.renderer,
                    &state.space,
                    &strips,
                    pan,
                    zoom,
                    size,
                    &output,
                    content_offset,
                )
            }
```
Leave the `Some((placements, strips)) =>` divergent arm UNCHANGED (the highlight must not appear on a divergent output). If `state` cannot be borrowed for `active_highlight_strips()` at that point due to an existing `&mut` on a `state` field, compute `highlight` earlier in the function where `state` is freely borrowable and reuse the local. The `highlight` local is owned, so it composes with later borrows.

- [ ] **Step 7: Full gate**

`nix develop -c cargo build 2>&1 | tail -8 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -8 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: build OK, clippy clean, all tests pass (no new tests this task; nothing regresses).

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat: render the resize-target highlight (active output)

Outline the region a resize affects while the resize submap is active —
focused window on entry, the ResizeTarget after each press — as plane-space
solid-rect edges in the tab-strips pipeline. Gated on the active submap
containing a resize verb; active output only.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final verification (after all tasks)

- [ ] Whole gate green: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`.
- [ ] Update `CLAUDE.md`: add a shipped note (resize-target highlight, feel-test-pending) and mark the interaction-feedback *visual half* as begun (the bar half already ships via `contrib/waybar/atlas-submap`).

## Display-gated (user feel-test, not blocking)

- Enter the resize submap (Mod+r): the focused window is outlined in the highlight colour.
- Press grow-y on a solo column: the WHOLE ROW lights up (the fall-through is now visible) — you stop before over-growing.
- Press grow-x: the column outline; inside a split: the cell; on a float: the float.
- The outline pans/zooms with the content and clears when you leave the submap.
- A divergent monitor (showing a different plane) shows no highlight.
- Colour/width configurable via `appearance { resize-highlight resize-highlight-width }`; `resize-highlight-width 0` turns it off.
