# Window marks Implementation Plan (Spec A)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** vim-style local/global marks on windows — `mark-set/mark-jump/mark-clear:<name>` (lowercase name = per-plane local, all-uppercase = global) plus a shared `focus_window` jump primitive and a `focus-window:<id>` IPC verb.

**Architecture:** A pure `marks` module (scope-by-name-case + `query marks` aggregation) mirrors `anchors`. Local marks live per-plane (`Plane.marks`), global in `AtlasState.global_marks`. `focus_window(id)` (switch plane → focus → center) is the jump primitive (reused by Spec B's label overlay). Verbs + a `focus-window:<id>` action wire through `KeyAction`. IPC mirrors anchors (`query marks` + `Mark` events). No rendering.

**Tech Stack:** `atlas-layout` (pure, TDD), `atlas-ipc` (wire types), `atlaswm` shell, KDL config. Build/check ONLY via `nix develop -c cargo …`; **never `cargo fmt`**. Gate each task: `nix develop -c cargo build` + `cargo clippy --workspace --all-targets` + `cargo test --workspace`.

**Spec:** `docs/superpowers/specs/2026-06-15-window-marks-design.md`

> **Note on transient dead-code:** the pure `marks` helpers (Task 3) are not consumed until Tasks 4/6. A `dead_code` warning is benign (the gate has no `-D warnings`); it clears by Task 6. During inline execution you may commit Tasks 3–6 in fewer commits to keep each gate warning-free.

---

## Task 1: atlas-layout — `WindowId::from_raw`

**Files:** Modify `atlas-layout/src/layout.rs` (near the `WindowId` definition, line ~8) + its `tests` module.

- [ ] **Step 1: Write the failing test**

Add to the `tests` module in `atlas-layout/src/layout.rs`:

```rust
#[test]
fn window_id_from_raw_round_trips() {
    assert_eq!(atlas_layout::WindowId::from_raw(42).raw(), 42);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `nix develop -c cargo test -p atlas-layout window_id_from_raw`
Expected: FAIL to compile — `no function or associated item named from_raw`.

- [ ] **Step 3: Implement**

Find the `impl WindowId` block that defines `raw` in `atlas-layout/src/layout.rs` (search `fn raw`). Add inside it:

```rust
    /// Build a `WindowId` from a raw id (the inverse of `raw()`). For the shell
    /// to turn an IPC/bind window id back into a `WindowId` (focus-window).
    pub fn from_raw(raw: u64) -> Self {
        WindowId(raw)
    }
```

(If there is no `impl WindowId` block, add `impl WindowId { … }` right after `pub struct WindowId(u64);`.)

- [ ] **Step 4: Run it to verify it passes**

Run: `nix develop -c cargo test -p atlas-layout window_id_from_raw`
Expected: PASS.

- [ ] **Step 5: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): WindowId::from_raw constructor"
```

---

## Task 2: atlas-ipc — `Mark` event + `MarkInfo`

**Files:** Modify `atlas-ipc/src/lib.rs` (Event enum ~line 89, structs ~line 154, tests).

- [ ] **Step 1: Write the failing test**

In `atlas-ipc/src/lib.rs` `tests` module add:

```rust
#[test]
fn mark_event_and_info_round_trip() {
    let e = Event::Mark { scope: "local".into(), name: "a".into(), change: "set".into() };
    let s = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Event>(&s).unwrap(), e);
    let i = MarkInfo { scope: "global".into(), name: "A".into(), window: 7, plane: 2 };
    let s = serde_json::to_string(&i).unwrap();
    assert_eq!(serde_json::from_str::<MarkInfo>(&s).unwrap(), i);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `nix develop -c cargo test -p atlas-ipc mark_event`
Expected: FAIL to compile — `no variant Mark` / `cannot find type MarkInfo`.

- [ ] **Step 3: Implement**

In `atlas-ipc/src/lib.rs`, add to the `Event` enum after the `Anchor { … }` variant:

```rust
    /// A window mark changed. change: "set" | "cleared". `scope` is
    /// "global" | "local"; `name` is the mark name.
    Mark { scope: String, name: String, change: String },
```

And after the `AnchorInfo` struct add:

```rust
/// `query marks` row: a window mark. `scope` is "global"|"local"; `window`
/// is the marked window's raw id; `plane` is the owning plane for a local
/// mark, or the window's current home plane for a global mark.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarkInfo {
    pub scope: String,
    pub name: String,
    pub window: u64,
    pub plane: u64,
}
```

- [ ] **Step 4: Run it to verify it passes**

Run: `nix develop -c cargo test -p atlas-ipc mark_event`
Expected: PASS.

- [ ] **Step 5: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlas-ipc/src/lib.rs
git commit -m "feat(ipc): Mark event + MarkInfo wire types"
```

---

## Task 3: `marks` pure module

**Files:** Create `atlaswm/src/marks.rs`; modify `atlaswm/src/main.rs` (add `mod marks;`).

- [ ] **Step 1: Create the module with tests**

Create `atlaswm/src/marks.rs`:

```rust
//! Pure window-mark bookkeeping: vim-style local/global marks pointing at a
//! window id. Local marks live per-plane; global marks in one session table.
//! Scope is decided by name case (all-uppercase letters = global). Shell-side
//! metadata, independent of layout geometry (like tags/anchors).
//! Spec: docs/superpowers/specs/2026-06-15-window-marks-design.md

use std::collections::BTreeMap;

use atlas_layout::WindowId;

/// One scope's marks: name → window id, sorted by name.
pub type MarkMap = BTreeMap<String, WindowId>;

/// True iff `name` is a GLOBAL mark: it has at least one letter and all its
/// letters are uppercase (vim's `mA`). Anything with a lowercase letter, or no
/// letters at all, is LOCAL (`ma`, `work`, `1`).
pub fn mark_is_global(name: &str) -> bool {
    name.chars().any(|c| c.is_uppercase()) && !name.chars().any(|c| c.is_lowercase())
}

/// One row of `query marks`.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkRow {
    pub scope: String,
    pub name: String,
    pub window: u64,
    pub plane: u64,
}

/// Flatten the global table + every plane's local table into `query marks`
/// rows, sorted by (scope, name). `local` yields `(plane_ordinal, &MarkMap)`;
/// `home_plane` resolves a global mark's current plane.
pub fn marks_vec<'a>(
    global: &MarkMap,
    local: impl Iterator<Item = (u64, &'a MarkMap)>,
    home_plane: impl Fn(WindowId) -> u64,
) -> Vec<MarkRow> {
    let mut rows: Vec<MarkRow> = Vec::new();
    for (name, &id) in global {
        rows.push(MarkRow {
            scope: "global".into(),
            name: name.clone(),
            window: id.raw(),
            plane: home_plane(id),
        });
    }
    for (plane, map) in local {
        for (name, &id) in map {
            rows.push(MarkRow { scope: "local".into(), name: name.clone(), window: id.raw(), plane });
        }
    }
    rows.sort_by(|a, b| (&a.scope, &a.name).cmp(&(&b.scope, &b.name)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_by_name_case() {
        assert!(mark_is_global("A"));
        assert!(mark_is_global("WORK"));
        assert!(!mark_is_global("a"));
        assert!(!mark_is_global("work"));
        assert!(!mark_is_global("Work")); // mixed -> local
        assert!(!mark_is_global("1")); // no letters -> local
        assert!(!mark_is_global(""));
    }

    #[test]
    fn marks_vec_flattens_sorted() {
        let mut global = MarkMap::new();
        global.insert("A".into(), WindowId::from_raw(7));
        let mut p0 = MarkMap::new();
        p0.insert("b".into(), WindowId::from_raw(1));
        p0.insert("a".into(), WindowId::from_raw(2));
        let mut p1 = MarkMap::new();
        p1.insert("a".into(), WindowId::from_raw(3));
        let rows = marks_vec(&global, [(0u64, &p0), (1u64, &p1)].into_iter(), |id| {
            if id == WindowId::from_raw(7) { 2 } else { 0 }
        });
        assert_eq!(
            rows,
            vec![
                MarkRow { scope: "global".into(), name: "A".into(), window: 7, plane: 2 },
                MarkRow { scope: "local".into(), name: "a".into(), window: 2, plane: 0 },
                MarkRow { scope: "local".into(), name: "a".into(), window: 3, plane: 1 },
                MarkRow { scope: "local".into(), name: "b".into(), window: 1, plane: 0 },
            ]
        );
    }
}
```

- [ ] **Step 2: Register the module**

In `atlaswm/src/main.rs`, add `mod marks;` with the other `mod` lines (alphabetical: after `mod input;`/before `mod overview;`).

- [ ] **Step 3: Run the tests**

Run: `nix develop -c cargo test -p atlaswm marks::`
Expected: PASS (2 tests). (A `dead_code` warning on `mark_is_global`/`marks_vec`/`MarkRow` is expected until Tasks 4/6 wire them — benign.)

- [ ] **Step 4: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/marks.rs atlaswm/src/main.rs
git commit -m "feat(marks): pure scope + query aggregation module"
```

---

## Task 4: state — storage, `focus_window`, set/jump/clear, auto-clear

**Files:** Modify `atlaswm/src/state.rs` (`Plane` struct ~line 87 + its constructors; `AtlasState` fields + `new`; new methods near `anchor_*` ~line 1774; `remove_managed_window` ~line 1009).

- [ ] **Step 1: Add the storage fields**

In the `Plane` struct, after `pub anchors: crate::anchors::AnchorMap,` add:

```rust
    /// Per-plane local window marks (name → window id). Global marks live on
    /// `AtlasState.global_marks`. See marks.rs / the window-marks spec.
    pub marks: crate::marks::MarkMap,
```

Every place that constructs a `Plane { … }` must init `marks: crate::marks::MarkMap::new()`. Find them: `grep -n "Plane {" atlaswm/src/state.rs` (the first-plane setup in `new`, and `create_plane`). Add the field to each.

In the `AtlasState` struct, near the xwayland/anchor fields, add:

```rust
    /// Global window marks (name → window id), shared across all planes.
    pub global_marks: crate::marks::MarkMap,
```

In `AtlasState::new`'s returned `Self { … }`, add `global_marks: crate::marks::MarkMap::new(),`.

- [ ] **Step 2: Add `focus_window` + the mark methods**

After the `anchor_clear` method in `atlaswm/src/state.rs`, add:

```rust
    /// Go to a window by id: leave overview/scratchpads, make its home plane
    /// active, focus it, and center the viewport on it. The shared "jump to
    /// this window" primitive (marks now, label overlay later). Unknown id →
    /// no-op.
    pub fn focus_window(&mut self, id: WindowId) {
        let Some(&plane) = self.window_plane.get(&id) else {
            return;
        };
        if self.overview {
            self.overview_set(false);
        }
        self.dismiss_scratchpads();
        if self.active != plane {
            self.switch_plane(plane);
        }
        self.active_plane_layout_mut().set_focus(id);
        if let Some(rect) = self.active_plane_layout().rect_of(id) {
            let center = atlas_layout::Point { x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 };
            self.viewport_mut().center_on(center);
        }
        self.sync_layout();
    }

    /// Record the focused window under `name` (scope by name case: lowercase =
    /// local/per-plane, UPPERCASE = global). Overwrites. No-op (logged) with
    /// nothing focused.
    pub fn mark_set(&mut self, name: String) {
        let Some(id) = self.active_layout().focused() else {
            if self.trace.is_enabled() {
                self.trace.log(&format!("mark set {name} -> no focus"));
            }
            return;
        };
        let global = crate::marks::mark_is_global(&name);
        let scope = if global { "global" } else { "local" };
        if global {
            self.global_marks.insert(name.clone(), id);
        } else {
            let plane = self.active;
            if let Some(p) = self.planes.iter_mut().find(|p| p.id == plane) {
                p.marks.insert(name.clone(), id);
            }
        }
        if self.trace.is_enabled() {
            self.trace.log(&format!("mark set {scope} {name} -> {}", id.raw()));
        }
        self.ipc.emit(&atlas_ipc::Event::Mark { scope: scope.into(), name, change: "set".into() });
    }

    /// Jump to mark `name` in its scope's table. Missing/stale → logged no-op.
    pub fn mark_jump(&mut self, name: String) {
        let global = crate::marks::mark_is_global(&name);
        let scope = if global { "global" } else { "local" };
        let id = if global {
            self.global_marks.get(&name).copied()
        } else {
            let plane = self.active;
            self.planes.iter().find(|p| p.id == plane).and_then(|p| p.marks.get(&name).copied())
        };
        match id {
            Some(id) if self.window_for(id).is_some() => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("mark jump {scope} {name} -> {}", id.raw()));
                }
                self.focus_window(id);
            }
            _ => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("mark jump {scope} {name} -> miss"));
                }
            }
        }
    }

    /// Drop mark `name` from its scope's table. Emits `cleared` only if present.
    pub fn mark_clear(&mut self, name: String) {
        let global = crate::marks::mark_is_global(&name);
        let scope = if global { "global" } else { "local" };
        let removed = if global {
            self.global_marks.remove(&name).is_some()
        } else {
            let plane = self.active;
            self.planes
                .iter_mut()
                .find(|p| p.id == plane)
                .and_then(|p| p.marks.remove(&name))
                .is_some()
        };
        if removed {
            if self.trace.is_enabled() {
                self.trace.log(&format!("mark clear {scope} {name}"));
            }
            self.ipc
                .emit(&atlas_ipc::Event::Mark { scope: scope.into(), name, change: "cleared".into() });
        } else if self.trace.is_enabled() {
            self.trace.log(&format!("mark clear {scope} {name} -> not found"));
        }
    }
```

- [ ] **Step 3: Auto-clear on window close**

In `remove_managed_window`, right after the existing `self.window_tags.remove(&id);` line, add:

```rust
        // Drop any marks pointing at this window (global + every plane's local).
        self.global_marks.retain(|_, wid| *wid != id);
        for p in &mut self.planes {
            p.marks.retain(|_, wid| *wid != id);
        }
```

- [ ] **Step 4: Gate**

Run: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`
Expected: PASS. (`mark_set`/`mark_jump`/`mark_clear`/`focus_window` are now defined but unwired — a `dead_code` warning until Task 5; `mark_is_global` is now used so its warning clears. Benign.)

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "feat(marks): storage + focus_window + set/jump/clear + auto-clear"
```

---

## Task 5: input + config — verbs, dispatch, overview allowlist

**Files:** Modify `atlaswm/src/input.rs` (`KeyAction` enum ~line 129; overview guard ~line 759; `handle_action` match, anchor arms ~line 1019); `atlaswm/src/config.rs` (`parse_action` arms ~line 1321; tests).

- [ ] **Step 1: Add `KeyAction` variants**

In `atlaswm/src/input.rs`, after `AnchorClear(String),` add:

```rust
    MarkSet(String),
    MarkJump(String),
    MarkClear(String),
    /// Focus a window by raw id (the jump primitive; IPC + future overlay).
    FocusWindow(u64),
```

- [ ] **Step 2: Allow jumps in overview**

In `handle_action`, extend the overview guard's `matches!` allow-list:

```rust
        if self.overview
            && !matches!(
                action,
                KeyAction::OverviewToggle
                    | KeyAction::ZoomLadder(false)
                    | KeyAction::Quit
                    | KeyAction::MarkJump(_)
                    | KeyAction::FocusWindow(_)
            )
        {
            return;
        }
```

- [ ] **Step 3: Add the dispatch arms**

After the `KeyAction::AnchorClear(name) => self.anchor_clear(name),` arm add:

```rust
            KeyAction::MarkSet(name) => self.mark_set(name),
            KeyAction::MarkJump(name) => self.mark_jump(name),
            KeyAction::MarkClear(name) => self.mark_clear(name),
            KeyAction::FocusWindow(id) => self.focus_window(atlas_layout::WindowId::from_raw(id)),
```

- [ ] **Step 4: Add the `parse_action` arms**

In `atlaswm/src/config.rs`, before the catch-all `other => return Err(…)` arm, add:

```rust
        other if other.starts_with("mark-set:") => {
            KeyAction::MarkSet(verb_arg(other, "mark-set:")?)
        }
        other if other.starts_with("mark-jump:") => {
            KeyAction::MarkJump(verb_arg(other, "mark-jump:")?)
        }
        other if other.starts_with("mark-clear:") => {
            KeyAction::MarkClear(verb_arg(other, "mark-clear:")?)
        }
        other if other.starts_with("focus-window:") => {
            let id: u64 = other["focus-window:".len()..]
                .trim()
                .parse()
                .map_err(|_| format!("focus-window: expected a window id, got {other:?}"))?;
            KeyAction::FocusWindow(id)
        }
```

- [ ] **Step 5: Add parse tests**

In `atlaswm/src/config.rs` `tests` module add:

```rust
#[test]
fn parse_action_mark_verbs() {
    assert_eq!(parse_action("mark-set:a", 300).unwrap(), KeyAction::MarkSet("a".into()));
    assert_eq!(parse_action("mark-jump:A", 300).unwrap(), KeyAction::MarkJump("A".into()));
    assert_eq!(parse_action("mark-clear:work", 300).unwrap(), KeyAction::MarkClear("work".into()));
    assert_eq!(parse_action("focus-window:42", 300).unwrap(), KeyAction::FocusWindow(42));
    assert!(parse_action("mark-set:", 300).is_err());
    assert!(parse_action("focus-window:abc", 300).is_err());
}
```

- [ ] **Step 6: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/input.rs atlaswm/src/config.rs
git commit -m "feat(marks): bind verbs + focus-window action + dispatch"
```

---

## Task 6: ipc `query marks` + config docs

**Files:** Modify `atlaswm/src/ipc.rs` (imports ~line 10; `run_query` ~line 475); `atlaswm/src/config.rs` (`DEFAULT_CONFIG` binds comment area); `docs/config-reference.md`.

- [ ] **Step 1: Add the `query marks` arm**

In `atlaswm/src/ipc.rs`, add `MarkInfo` to the `use atlas_ipc::{…}` import. Then in `run_query`'s match, after the `"anchors" => { … }` arm add:

```rust
        "marks" => {
            let rows = crate::marks::marks_vec(
                &state.global_marks,
                state.planes.iter().map(|p| (p.id.0, &p.marks)),
                |id| state.window_plane.get(&id).map(|p| p.0).unwrap_or(0),
            );
            let infos: Vec<MarkInfo> = rows
                .into_iter()
                .map(|r| MarkInfo { scope: r.scope, name: r.name, window: r.window, plane: r.plane })
                .collect();
            serde_json::to_value(infos).expect("MarkInfo serializes")
        }
```

- [ ] **Step 2: Add a commented example to `DEFAULT_CONFIG`**

In `atlaswm/src/config.rs`, in `DEFAULT_CONFIG`'s `binds { … }` comment block (right after the anchors/`marks`-style comment examples — search for the existing tag/gather/anchor comment lines and add after them), insert:

```kdl
    // Window marks (vim-style): a lowercase name is local (per-plane), an
    // UPPERCASE name is global (jumps across planes). No defaults; wire a set
    // submap + a jump submap, e.g.:
    //   "Mod+m" "submap:mark"
    //   "Mod+apostrophe" "submap:jump"
    // with: submaps { mark { "a" "mark-set:a" }  jump { "a" "mark-jump:a" } }
```

- [ ] **Step 3: Mirror into `docs/config-reference.md`**

Insert the identical five comment lines at the identical position in the ```kdl block in `docs/config-reference.md` (the drift-guard compares it byte-for-byte to `DEFAULT_CONFIG`).

- [ ] **Step 4: Run the drift test + gate**

Run: `nix develop -c cargo test -p atlaswm config_reference_doc_matches_default_config`
Expected: PASS. Then full gate:
`nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`
Expected: PASS, clippy clean (all marks helpers now used).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/ipc.rs atlaswm/src/config.rs docs/config-reference.md
git commit -m "feat(marks): query marks IPC + DEFAULT_CONFIG/config-reference example"
```

---

## Self-review notes

- **Spec coverage:** scope-by-case (`mark_is_global`, Task 3 + tests); verbs + parsing (Task 5); local per-plane + global storage (Task 4); `focus_window` switch+focus+center, overview-exit, scratchpad-dismiss (Task 4); jump-from-overview allowlist (Task 5 Step 2); auto-clear on close (Task 4 Step 3); runtime-only (no config seeding — none added); IPC `query marks` + `Mark` events + `focus-window` action (Tasks 2,4,5,6); trace lines (Task 4); commented example (Task 6). No back/forward history (out of scope).
- **Type consistency:** `WindowId::from_raw(u64)`/`raw()`; `MarkMap = BTreeMap<String, WindowId>`; `mark_is_global(&str)->bool`; `marks_vec(&MarkMap, iter, Fn)->Vec<MarkRow>`; `Plane.marks` / `AtlasState.global_marks`; `KeyAction::{MarkSet,MarkJump,MarkClear,FocusWindow}`; `Event::Mark{scope,name,change}` / `MarkInfo{scope,name,window,plane}`. Names identical across tasks.
- **Green at each commit:** transient `dead_code` on the `marks` helpers (Task 3) and the state methods (Task 4) is benign and clears by Tasks 5/6; everything else compiles + tests clean. During inline execution, Tasks 3–6 may be batched into fewer commits to keep gates warning-free.
- **Display-gated:** the actual jump feel (plane switch + center, per-plane vs global behavior, overview exit) is confirmed only in a real session — the unit tests cover the pure scope/aggregation/parse logic.
