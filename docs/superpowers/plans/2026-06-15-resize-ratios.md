# Resize ratios & cycles — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bind keys that snap the focused window's size to a fraction of the screen — directly (`width-set:1/3`) and by cycling a sequence (`width-cycle:1/3,2/3,1`) — on width (column) and height (row), with the axes on separate binds.

**Architecture:** Pure ratio→geometry methods live in `atlas-layout` (`set_column_width_ratio`/`cycle_column_width_ratios` + row-height twins), mirroring the existing `cycle_column_width`. The shell adds four `KeyAction` variants, a dispatch arm each (calling those methods + `scroll_to_focus` + `sync_layout`), and `parse_ratio`/`parse_ratio_list` config parsers that build them. Ratio `1` = tiled-100% (a column/row that fills the viewport, neighbours absorbed by the plane) — distinct from the `Mod+f` fullscreen overlay.

**Tech Stack:** Rust, the `atlas-layout` pure crate (TDD), the `atlaswm` Smithay shell, KDL config. Build/check ONLY via `nix develop -c cargo …`; **never `cargo fmt`**. Gate each task: `nix develop -c cargo build` + `cargo clippy --workspace --all-targets` + `cargo test --workspace`.

**Spec:** `docs/superpowers/specs/2026-06-15-resize-ratios-design.md`

---

## File structure

- `atlas-layout/src/layout.rs` — add four pure methods next to `cycle_column_width` (line ~599), with unit tests in the existing `#[cfg(test)] mod tests`.
- `atlaswm/src/input.rs` — four `KeyAction` variants (enum at line ~78) + four dispatch arms in `handle_action` (`match action` at line ~756, beside `KeyAction::CycleWidth`).
- `atlaswm/src/config.rs` — `parse_ratio` + `parse_ratio_list` helpers (near `verb_arg`, line ~1327) + four `parse_action` arms (before the catch-all at line ~1322) + tests; `DEFAULT_CONFIG` commented examples.
- `docs/config-reference.md` — mirror the `DEFAULT_CONFIG` change (the `config_reference_doc_matches_default_config` drift test requires the ```kdl block to equal `DEFAULT_CONFIG` verbatim).

---

## Task 1: atlas-layout — column-width ratio set + cycle

**Files:**
- Modify: `atlas-layout/src/layout.rs` (add methods after `cycle_column_width`, ~line 620)
- Test: `atlas-layout/src/layout.rs` (`#[cfg(test)] mod tests`)

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `atlas-layout/src/layout.rs`:

```rust
#[test]
fn set_column_width_ratio_sets_fraction_of_reference() {
    let mut l = Layout::new(Size { w: 1200, h: 800 });
    let _a = l.insert_window();
    l.set_column_width_ratio(1.0 / 3.0);
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 400);
    l.set_column_width_ratio(1.0); // full = tiled 100%
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 1200);
}

#[test]
fn set_column_width_ratio_floors_at_min() {
    let mut l = Layout::new(Size { w: 1200, h: 800 });
    let _a = l.insert_window();
    l.set_column_width_ratio(0.001); // ~1px -> floored
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, MIN_COLUMN_PX);
}

#[test]
fn set_column_width_ratio_noop_without_focus() {
    let mut l = Layout::new(Size { w: 1200, h: 800 });
    l.set_column_width_ratio(0.5); // empty plane: must not panic
}

#[test]
fn cycle_column_width_ratios_steps_and_wraps() {
    let mut l = Layout::new(Size { w: 1200, h: 800 });
    let _a = l.insert_window(); // default column width = 600 (1/2)
    let ratios = [1.0 / 3.0, 2.0 / 3.0, 1.0]; // 400, 800, 1200
    // nearest to 600 ties 400/800 (|200| each); tie keeps the first (400) -> next 800
    l.cycle_column_width_ratios(&ratios);
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 800);
    l.cycle_column_width_ratios(&ratios); // 800 -> next 1200
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 1200);
    l.cycle_column_width_ratios(&ratios); // 1200 -> wrap 400
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 400);
}

#[test]
fn cycle_column_width_ratios_empty_is_noop() {
    let mut l = Layout::new(Size { w: 1200, h: 800 });
    let _a = l.insert_window();
    let before = l.rect_of(l.focused().unwrap()).unwrap().w;
    l.cycle_column_width_ratios(&[]);
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, before);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout set_column_width_ratio cycle_column_width_ratios`
Expected: FAIL to compile — `no method named set_column_width_ratio` / `cycle_column_width_ratios`.

- [ ] **Step 3: Implement the methods**

Add immediately after `cycle_column_width` (after its closing `}` at ~line 620) in `atlas-layout/src/layout.rs`:

```rust
    /// Set the focused window's column width to `ratio` × the reference width,
    /// floored at `MIN_COLUMN_PX`. No-op when nothing tiled is focused (a float
    /// or empty plane is ignored, like `cycle_column_width`). Later columns
    /// slide over — the plane absorbs the change.
    pub fn set_column_width_ratio(&mut self, ratio: f32) {
        let Some((r, c, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        self.rows[r].columns[c].width =
            ((self.reference_size.w as f32 * ratio) as i32).max(MIN_COLUMN_PX);
    }

    /// Cycle the focused window's column width through `ratios` (each a fraction
    /// of the reference width): pick the rung nearest the current width, then
    /// step forward (wrapping). Empty list or no tiled focus → no-op.
    pub fn cycle_column_width_ratios(&mut self, ratios: &[f32]) {
        if ratios.is_empty() {
            return;
        }
        let Some((r, c, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let presets: Vec<i32> = ratios
            .iter()
            .map(|f| ((self.reference_size.w as f32 * f) as i32).max(MIN_COLUMN_PX))
            .collect();
        let col = &mut self.rows[r].columns[c];
        let mut nearest = 0;
        for (idx, p) in presets.iter().enumerate() {
            if (col.width - p).abs() < (col.width - presets[nearest]).abs() {
                nearest = idx;
            }
        }
        col.width = presets[(nearest + 1) % presets.len()];
    }
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout set_column_width_ratio cycle_column_width_ratios`
Expected: PASS (5 tests).

- [ ] **Step 5: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): column-width ratio set + cycle"
```

---

## Task 2: atlas-layout — row-height ratio set + cycle

**Files:**
- Modify: `atlas-layout/src/layout.rs` (add methods after the Task 1 methods)
- Test: `atlas-layout/src/layout.rs` (`tests` module)

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module:

```rust
#[test]
fn set_row_height_ratio_sets_fraction_of_reference() {
    let mut l = Layout::new(Size { w: 1200, h: 900 });
    let _a = l.insert_window();
    l.set_row_height_ratio(0.5);
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 450);
    l.set_row_height_ratio(1.0); // full-height row
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 900);
}

#[test]
fn set_row_height_ratio_noop_without_focus() {
    let mut l = Layout::new(Size { w: 1200, h: 900 });
    l.set_row_height_ratio(0.5); // empty plane: must not panic
}

#[test]
fn cycle_row_height_ratios_steps_and_wraps() {
    let mut l = Layout::new(Size { w: 1200, h: 900 });
    let _a = l.insert_window(); // default row height = reference h = 900
    let ratios = [0.5, 1.0]; // 450, 900
    // nearest to 900 is 900 (idx 1) -> next wraps to 450
    l.cycle_row_height_ratios(&ratios);
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 450);
    l.cycle_row_height_ratios(&ratios); // 450 (idx0) -> next 900
    assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 900);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout set_row_height_ratio cycle_row_height_ratios`
Expected: FAIL to compile — methods not found.

- [ ] **Step 3: Implement the methods**

Add after the Task 1 methods in `atlas-layout/src/layout.rs`:

```rust
    /// Set the focused window's row height to `ratio` × the reference height,
    /// floored at 1px. No-op when nothing tiled is focused. Rows below slide
    /// down — the plane absorbs the change.
    pub fn set_row_height_ratio(&mut self, ratio: f32) {
        let Some((r, _, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        self.rows[r].height = ((self.reference_size.h as f32 * ratio) as i32).max(1);
    }

    /// Cycle the focused window's row height through `ratios` (each a fraction
    /// of the reference height): nearest rung → next (forward, wrapping). Empty
    /// list or no tiled focus → no-op.
    pub fn cycle_row_height_ratios(&mut self, ratios: &[f32]) {
        if ratios.is_empty() {
            return;
        }
        let Some((r, _, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let presets: Vec<i32> = ratios
            .iter()
            .map(|f| ((self.reference_size.h as f32 * f) as i32).max(1))
            .collect();
        let h = self.rows[r].height;
        let mut nearest = 0;
        for (idx, p) in presets.iter().enumerate() {
            if (h - p).abs() < (h - presets[nearest]).abs() {
                nearest = idx;
            }
        }
        self.rows[r].height = presets[(nearest + 1) % presets.len()];
    }
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout set_row_height_ratio cycle_row_height_ratios`
Expected: PASS (3 tests).

- [ ] **Step 5: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): row-height ratio set + cycle"
```

---

## Task 3: config — `parse_ratio` + `parse_ratio_list` helpers

**Files:**
- Modify: `atlaswm/src/config.rs` (helpers near `verb_arg`, ~line 1333)
- Test: `atlaswm/src/config.rs` (`tests` module)

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `atlaswm/src/config.rs`:

```rust
#[test]
fn parse_ratio_accepts_fractions_decimals_ints() {
    assert!((parse_ratio("1/3").unwrap() - 1.0 / 3.0).abs() < 1e-6);
    assert_eq!(parse_ratio("0.5").unwrap(), 0.5);
    assert_eq!(parse_ratio("1").unwrap(), 1.0);
    assert!((parse_ratio(" 2/3 ").unwrap() - 2.0 / 3.0).abs() < 1e-6);
}

#[test]
fn parse_ratio_rejects_bad_values() {
    assert!(parse_ratio("1/0").is_err());
    assert!(parse_ratio("0").is_err());
    assert!(parse_ratio("-1").is_err());
    assert!(parse_ratio("abc").is_err());
    assert!(parse_ratio("").is_err());
}

#[test]
fn parse_ratio_list_splits_and_rejects_empty() {
    assert_eq!(parse_ratio_list("1/3,2/3,1").unwrap(), vec![1.0 / 3.0, 2.0 / 3.0, 1.0]);
    assert!(parse_ratio_list(",").is_err()); // all-empty entries
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlaswm parse_ratio`
Expected: FAIL to compile — `cannot find function parse_ratio` / `parse_ratio_list`.

- [ ] **Step 3: Implement the helpers**

Add immediately after the `verb_arg` function (after its closing `}` at ~line 1333) in `atlaswm/src/config.rs`:

```rust
/// Parse a size ratio: a fraction `a/b`, a decimal `0.5`, or an integer `1`
/// (full). Must be > 0. Used by the width/height set + cycle verbs.
fn parse_ratio(s: &str) -> Result<f32, String> {
    let s = s.trim();
    let v = if let Some((num, den)) = s.split_once('/') {
        let num: f32 = num
            .trim()
            .parse()
            .map_err(|_| format!("ratio {s:?}: bad numerator"))?;
        let den: f32 = den
            .trim()
            .parse()
            .map_err(|_| format!("ratio {s:?}: bad denominator"))?;
        if den == 0.0 {
            return Err(format!("ratio {s:?}: division by zero"));
        }
        num / den
    } else {
        s.parse()
            .map_err(|_| format!("ratio {s:?}: expected a number or an a/b fraction"))?
    };
    if v <= 0.0 {
        return Err(format!("ratio {s:?}: must be > 0"));
    }
    Ok(v)
}

/// Parse a comma-separated, non-empty list of ratios (for the cycle verbs).
fn parse_ratio_list(s: &str) -> Result<Vec<f32>, String> {
    let ratios = s.split(',').map(parse_ratio).collect::<Result<Vec<f32>, _>>()?;
    if ratios.is_empty() {
        return Err("cycle: needs at least one ratio".into());
    }
    Ok(ratios)
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlaswm parse_ratio`
Expected: PASS (3 tests). (clippy may warn the helpers are unused until Task 4 — that's fine for this commit since `cargo build`/`test` only warn, not error; the gate's clippy has no `-D warnings`. If clippy is configured to deny warnings in your shell, proceed straight into Task 4 before gating.)

- [ ] **Step 5: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/config.rs
git commit -m "feat(config): parse_ratio + parse_ratio_list helpers"
```

---

## Task 4: shell — `KeyAction` variants, dispatch, and `parse_action` arms

**Files:**
- Modify: `atlaswm/src/input.rs` (`KeyAction` enum ~line 78; `handle_action` match ~line 756)
- Modify: `atlaswm/src/config.rs` (`parse_action` arms ~line 1321; tests)

This task adds the variants AND their dispatch AND the parser together, so the build stays green (a new enum variant without a match arm would break `handle_action`'s exhaustive match).

- [ ] **Step 1: Add the `KeyAction` variants**

In `atlaswm/src/input.rs`, in `enum KeyAction`, immediately after the `CycleWidth(bool),` line, add:

```rust
    /// Set the focused column width to a fraction of the screen width.
    WidthSet(f32),
    /// Set the focused row height to a fraction of the screen height.
    HeightSet(f32),
    /// Cycle the focused column width through the given fractions (nearest → next).
    WidthCycle(Vec<f32>),
    /// Cycle the focused row height through the given fractions (nearest → next).
    HeightCycle(Vec<f32>),
```

- [ ] **Step 2: Add the dispatch arms**

In `atlaswm/src/input.rs`, in `handle_action`'s `match action {`, immediately after the `KeyAction::CycleWidth(forward) => { … }` arm, add:

```rust
            KeyAction::WidthSet(ratio) => {
                self.active_layout_mut().set_column_width_ratio(ratio);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::HeightSet(ratio) => {
                self.active_layout_mut().set_row_height_ratio(ratio);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::WidthCycle(ratios) => {
                self.active_layout_mut().cycle_column_width_ratios(&ratios);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::HeightCycle(ratios) => {
                self.active_layout_mut().cycle_row_height_ratios(&ratios);
                self.scroll_to_focus();
                self.sync_layout();
            }
```

(`handle_action` takes `action: KeyAction` by value, so `ratio` is an `f32` and `ratios` a `Vec<f32>` — pass `&ratios`. The central bind trace already records the action string, so no per-arm trace is needed.)

- [ ] **Step 3: Add the `parse_action` arms**

In `atlaswm/src/config.rs`, in `parse_action`, immediately before the catch-all `other => return Err(format!("unknown action {other:?}")),` arm, add:

```rust
        other if other.starts_with("width-set:") => {
            KeyAction::WidthSet(parse_ratio(&verb_arg(other, "width-set:")?)?)
        }
        other if other.starts_with("height-set:") => {
            KeyAction::HeightSet(parse_ratio(&verb_arg(other, "height-set:")?)?)
        }
        other if other.starts_with("width-cycle:") => {
            KeyAction::WidthCycle(parse_ratio_list(&verb_arg(other, "width-cycle:")?)?)
        }
        other if other.starts_with("height-cycle:") => {
            KeyAction::HeightCycle(parse_ratio_list(&verb_arg(other, "height-cycle:")?)?)
        }
```

- [ ] **Step 4: Add the parse round-trip tests**

In `atlaswm/src/config.rs` `tests` module add:

```rust
#[test]
fn parse_action_ratio_verbs() {
    assert_eq!(parse_action("width-set:1/2", 300).unwrap(), KeyAction::WidthSet(0.5));
    assert_eq!(parse_action("height-set:1", 300).unwrap(), KeyAction::HeightSet(1.0));
    assert_eq!(
        parse_action("width-cycle:1/3,2/3,1", 300).unwrap(),
        KeyAction::WidthCycle(vec![1.0 / 3.0, 2.0 / 3.0, 1.0])
    );
    assert_eq!(
        parse_action("height-cycle:1/2,1", 300).unwrap(),
        KeyAction::HeightCycle(vec![0.5, 1.0])
    );
    assert!(parse_action("width-set:0", 300).is_err());
    assert!(parse_action("width-cycle:", 300).is_err()); // empty arg rejected by verb_arg
    assert!(parse_action("height-set:abc", 300).is_err());
}
```

- [ ] **Step 5: Gate (build + clippy + tests) to verify**

Run: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`
Expected: PASS — `parse_action_ratio_verbs` green, full suite green, clippy clean (the Task 3 helpers are now used).

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/input.rs atlaswm/src/config.rs
git commit -m "feat: width/height ratio set + cycle bind verbs"
```

---

## Task 5: DEFAULT_CONFIG examples + config-reference mirror

**Files:**
- Modify: `atlaswm/src/config.rs` (`DEFAULT_CONFIG` const, the `binds { … }` comment area ~line 133)
- Modify: `docs/config-reference.md` (the ```kdl block — must equal `DEFAULT_CONFIG` verbatim)

- [ ] **Step 1: Add commented examples to `DEFAULT_CONFIG`**

In `atlaswm/src/config.rs`, inside `DEFAULT_CONFIG`'s `binds { … }` block, immediately after the `//   "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"` line (the spawn examples, ~line 133), add:

```kdl
    // Snap the focused window to a fraction of the screen. Width sets the
    // column, height sets the row; "1" = full (still tiled, not the Mod+f
    // overlay). width-cycle/height-cycle step a sequence (nearest -> next):
    //   "Mod+u" "width-set:1/3"
    //   "Mod+i" "width-set:2/3"
    //   "Mod+p" "width-set:1"
    //   "Mod+g" "width-cycle:1/3,2/3,1"
    //   "Mod+Shift+g" "width-cycle:1/4,2/4,3/4,1"
    //   "Mod+y" "height-cycle:1/2,1"
```

(These are comments — they add the verbs to the documented surface without changing default keybinds. The existing `"Mod+s" "cycle-width"` default stays.)

- [ ] **Step 2: Mirror the exact same lines into `docs/config-reference.md`**

Open `docs/config-reference.md`, find the ```kdl block, and insert the identical six-comment block at the identical position (right after the `spawn:grim` example line). The drift-guard test compares the doc's fenced block to `DEFAULT_CONFIG` byte-for-byte, so the indentation and text must match exactly.

- [ ] **Step 3: Run the drift test**

Run: `nix develop -c cargo test -p atlaswm config_reference_doc_matches_default_config`
Expected: PASS. If it fails, the doc block and `DEFAULT_CONFIG` differ — diff them and align whitespace/text exactly.

- [ ] **Step 4: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "docs: document width/height ratio verbs in DEFAULT_CONFIG + config-reference"
```

---

## Self-review notes

- **Spec coverage:** width-set/height-set (Tasks 1,2,4), width-cycle/height-cycle (Tasks 1,2,4), fraction/decimal/`1` syntax + rejections (Task 3), `full`=tiled-100% (Task 1 test asserts `w == 1200` at ratio 1, plus the comment in Task 5), height=row / width=column (Tasks 1 vs 2), floats/no-focus no-op (Task 1/2 tests), legacy `cycle-width` untouched (no task removes it), config examples + drift guard (Task 5). No IPC change (per spec).
- **Type consistency:** `set_column_width_ratio(f32)`, `cycle_column_width_ratios(&[f32])`, `set_row_height_ratio(f32)`, `cycle_row_height_ratios(&[f32])`; `KeyAction::{WidthSet(f32), HeightSet(f32), WidthCycle(Vec<f32>), HeightCycle(Vec<f32>)}`; `parse_ratio(&str)->Result<f32,String>`, `parse_ratio_list(&str)->Result<Vec<f32>,String>`. Names identical across tasks.
- **Floors:** width `MIN_COLUMN_PX` (100), height `1px` — matches spec.
- **Green at each commit:** Tasks 1–2 are additive pure code; Task 3 adds unused-until-Task-4 helpers (build/test green; clippy clean only after Task 4 wires them — note in Task 3 Step 4); Task 4 adds variants + dispatch + parser together (exhaustive match preserved); Task 5 is docs + drift test.
