# Plane anchors Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Named per-plane viewport positions: `anchor-set`/`anchor-jump`/`anchor-clear` (jump centers the viewport on the anchor), a config `anchors` section seeding plane 1, and `query anchors` + `anchor` events.

**Architecture:** An anchor is a named plane point stored per-plane (`Plane.anchors: BTreeMap<String, Point>`, shell-side). atlas-layout gains pure `center_on`/`viewport_center` viewport math; the named-bookmark concept stays in the shell. Mirrors the tags milestone (verbs + config + IPC, no default binds). Navigation-only — spawn-at-anchor is deferred.

**Tech Stack:** Rust, Smithay 0.7, `kdl` v6; `nix develop -c cargo …` for build/test.

**Spec:** `docs/superpowers/specs/2026-06-13-plane-anchors-design.md`

---

## File Structure

- **Modify** `atlas-layout/src/layout.rs` — `center_on(point)` + `viewport_center()` (pure, tested).
- **Create** `atlaswm/src/anchors.rs` — `AnchorMap` alias, `seed_config_anchors`, `AnchorRow` + `anchors_vec` aggregation (pure, tested).
- **Modify** `atlaswm/src/main.rs` — `mod anchors;`.
- **Modify** `atlas-ipc/src/lib.rs` — `Event::Anchor` + `AnchorInfo` (+ round-trip tests).
- **Modify** `atlaswm/src/config.rs` — `Config.anchors` field; `anchors` section parsing; `parse_action` anchor verbs (via a generalized `verb_arg`); commented `DEFAULT_CONFIG` example; thread through `collect`/`resolve`/`parse`.
- **Modify** `atlaswm/src/input.rs` — `KeyAction::AnchorSet/AnchorJump/AnchorClear` + `handle_action` dispatch.
- **Modify** `atlaswm/src/state.rs` — `Plane.anchors` field (+ both build sites); seed config anchors at startup + on reload; `anchor_set`/`anchor_jump`/`anchor_clear` methods.
- **Modify** `atlaswm/src/ipc.rs` — `query anchors` arm.

**Gate:** `nix develop -c cargo test --workspace` and `nix develop -c cargo clippy --workspace --all-targets`. Baseline before starting: **209 tests pass**, clippy clean.

---

## Task 1: atlas-layout — `center_on` + `viewport_center`

**Files:**
- Modify: `atlas-layout/src/layout.rs` (methods near `pan`/`viewport` ~line 561; tests in `mod tests`)

- [ ] **Step 1: Write the failing tests** — add to the `#[cfg(test)] mod tests` block:

```rust
    #[test]
    fn viewport_center_is_viewport_plus_half_visible() {
        let l = layout(); // 1280x720, zoom 1, viewport (0,0)
        assert_eq!(l.viewport_center(), Point { x: 640, y: 360 });
    }

    #[test]
    fn center_on_round_trips_the_center() {
        let mut l = layout();
        l.center_on(Point { x: 5000, y: -300 });
        assert_eq!(l.viewport(), Point { x: 5000 - 640, y: -300 - 360 });
        assert_eq!(l.viewport_center(), Point { x: 5000, y: -300 });
    }

    #[test]
    fn center_on_accounts_for_zoom() {
        let mut l = layout(); // 1280x720
        l.zoom_set(0.5); // visible region doubles to 2560x1440
        l.center_on(Point { x: 0, y: 0 });
        assert_eq!(l.viewport(), Point { x: -1280, y: -720 });
        assert_eq!(l.viewport_center(), Point { x: 0, y: 0 });
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout viewport_center center_on`
Expected: FAIL — `no method named viewport_center` / `center_on`.

- [ ] **Step 3: Implement the two methods** — after `pan` (ends ~line 567), add:

```rust
    /// The plane point currently at the CENTER of the visible region —
    /// what `anchor-set` records. Zoom-aware via `visible_size`.
    pub fn viewport_center(&self) -> Point {
        let v = self.visible_size();
        Point { x: self.viewport.x + v.w / 2, y: self.viewport.y + v.h / 2 }
    }

    /// Pan so `point` sits at the center of the visible region — what
    /// `anchor-jump` does. Unbounded plane: no clamping; saturates.
    pub fn center_on(&mut self, point: Point) {
        let v = self.visible_size();
        self.viewport = Point {
            x: point.x.saturating_sub(v.w / 2),
            y: point.y.saturating_sub(v.h / 2),
        };
    }
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout viewport_center center_on`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "atlas-layout: center_on + viewport_center (anchor viewport math)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: `anchors.rs` — pure per-plane bookkeeping

**Files:**
- Create: `atlaswm/src/anchors.rs`
- Modify: `atlaswm/src/main.rs` (add `mod anchors;`)

- [ ] **Step 1: Declare the module** — in `atlaswm/src/main.rs`, add `mod anchors;` alongside the other `mod` lines (e.g. next to `mod tags;`).

- [ ] **Step 2: Write the module with failing tests** — create `atlaswm/src/anchors.rs`:

```rust
//! Pure anchor bookkeeping: per-plane named viewport points. An anchor is
//! a plane coordinate (a bookmark into pan space), stored per plane. Like
//! tags, anchors are shell-side metadata independent of layout geometry.
//! Spec: docs/superpowers/specs/2026-06-13-plane-anchors-design.md

use std::collections::BTreeMap;

use atlas_layout::Point;

/// One plane's anchors: name → plane point, sorted by name.
pub type AnchorMap = BTreeMap<String, Point>;

/// One row of `query anchors`: which plane, the name, and the point.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorRow {
    pub plane: u64,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// Seed config-declared anchors into a plane's map (startup + reload):
/// insert/overwrite each. Additive — never removes a non-config name.
pub fn seed_config_anchors(map: &mut AnchorMap, config_anchors: &[(String, Point)]) {
    for (name, point) in config_anchors {
        map.insert(name.clone(), *point);
    }
}

/// Flatten every plane's anchors into rows for `query anchors`, sorted by
/// (plane, name). `planes` yields `(plane_ordinal, &AnchorMap)`.
pub fn anchors_vec<'a>(
    planes: impl Iterator<Item = (u64, &'a AnchorMap)>,
) -> Vec<AnchorRow> {
    let mut rows: Vec<AnchorRow> = planes
        .flat_map(|(plane, map)| {
            map.iter().map(move |(name, p)| AnchorRow {
                plane,
                name: name.clone(),
                x: p.x,
                y: p.y,
            })
        })
        .collect();
    rows.sort_by(|a, b| (a.plane, &a.name).cmp(&(b.plane, &b.name)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_inserts_and_overwrites() {
        let mut m = AnchorMap::new();
        m.insert("a".into(), Point { x: 1, y: 1 });
        seed_config_anchors(
            &mut m,
            &[("a".into(), Point { x: 9, y: 9 }), ("b".into(), Point { x: 2, y: 2 })],
        );
        assert_eq!(m.get("a"), Some(&Point { x: 9, y: 9 })); // overwritten
        assert_eq!(m.get("b"), Some(&Point { x: 2, y: 2 })); // added
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn anchors_vec_flattens_sorted_skips_empty() {
        let mut p0 = AnchorMap::new();
        p0.insert("mail".into(), Point { x: 10, y: 20 });
        p0.insert("code".into(), Point { x: 0, y: 0 });
        let mut p1 = AnchorMap::new();
        p1.insert("chat".into(), Point { x: 5, y: 5 });
        let empty = AnchorMap::new();
        let rows = anchors_vec([(0u64, &p0), (1u64, &p1), (2u64, &empty)].into_iter());
        assert_eq!(
            rows,
            vec![
                AnchorRow { plane: 0, name: "code".into(), x: 0, y: 0 },
                AnchorRow { plane: 0, name: "mail".into(), x: 10, y: 20 },
                AnchorRow { plane: 1, name: "chat".into(), x: 5, y: 5 },
            ]
        );
    }
}
```

- [ ] **Step 3: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlaswm anchors::tests`
Expected: PASS (2 tests). (Dead-code warnings for `seed_config_anchors`/`anchors_vec`/`AnchorRow` are expected until later tasks wire them in — do NOT suppress.)

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/main.rs atlaswm/src/anchors.rs
git commit -m "atlaswm: anchors.rs — per-plane AnchorMap + seed/aggregate (pure)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: atlas-ipc — `Event::Anchor` + `AnchorInfo`

**Files:**
- Modify: `atlas-ipc/src/lib.rs` (Event enum ~line 32; Info structs ~line 100; round-trip tests ~line 290)

- [ ] **Step 1: Write the failing test** — find the existing event round-trip test (search for `Event::Tag` in the `#[cfg(test)]` block, ~line 294). Add a new test alongside it:

```rust
    #[test]
    fn anchor_event_round_trips() {
        round_trip_event(&Event::Anchor {
            plane: 0,
            name: "mail".into(),
            x: 4000,
            y: 0,
            change: "set".into(),
        });
    }

    #[test]
    fn anchor_info_round_trips() {
        let info = AnchorInfo { plane: 1, name: "code".into(), x: 0, y: 0 };
        let json = serde_json::to_value(&info).unwrap();
        let back: AnchorInfo = serde_json::from_value(json).unwrap();
        assert_eq!(info, back);
    }
```

NOTE: use whatever the existing event round-trip helper is named (search the test module — it is likely `round_trip_event` or an inline `serde_json::to_string`/`from_str` pattern). If events are round-tripped inline rather than via a helper, mirror that exact inline style instead of `round_trip_event`.

- [ ] **Step 2: Run the test to verify it fails**

Run: `nix develop -c cargo test -p atlas-ipc anchor`
Expected: FAIL — `no variant Anchor` / `cannot find type AnchorInfo`.

- [ ] **Step 3: Add the variant and struct** — in the `Event` enum (after the `Overview` variant ~line 70), add:

```rust
    /// A plane anchor changed. change: "set" | "cleared" — `cleared`
    /// carries the point the anchor had. `plane` is the raw PlaneId
    /// ordinal.
    Anchor { plane: u64, name: String, x: i32, y: i32, change: String },
```

After the `PlaneInfo` struct (~line 115), add:

```rust
/// `query anchors` row: a named viewport position on a plane. `plane` is
/// the raw PlaneId ordinal.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AnchorInfo {
    pub plane: u64,
    pub name: String,
    pub x: i32,
    pub y: i32,
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `nix develop -c cargo test -p atlas-ipc anchor`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add atlas-ipc/src/lib.rs
git commit -m "atlas-ipc: Anchor event + AnchorInfo query row

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 4: config — `anchors` section

**Files:**
- Modify: `atlaswm/src/config.rs` (Config field + `resolve`/`collect`/`parse` threading + `DEFAULT_CONFIG` example + tests)

- [ ] **Step 1: Write the failing tests** — add to the `#[cfg(test)] mod tests` block in `config.rs`:

```rust
    #[test]
    fn anchors_parse_into_config() {
        let c = Config::parse(
            r#"
            anchors {
                "mail" x=4000 y=0
                "code" x=0    y=-12
            }
            "#,
        )
        .unwrap();
        assert_eq!(
            c.anchors,
            vec![
                ("mail".to_string(), atlas_layout::Point { x: 4000, y: 0 }),
                ("code".to_string(), atlas_layout::Point { x: 0, y: -12 }),
            ]
        );
    }

    #[test]
    fn anchor_missing_coord_is_error() {
        let err = Config::parse(r#"anchors { "mail" x=4000 }"#).unwrap_err();
        assert!(err.contains("missing y"), "got: {err}");
    }

    #[test]
    fn anchor_noninteger_coord_is_error() {
        assert!(Config::parse(r#"anchors { "mail" x="nope" y=0 }"#).is_err());
    }

    #[test]
    fn anchor_duplicate_name_is_error() {
        let err = Config::parse(
            r#"
            anchors {
                "mail" x=1 y=2
                "mail" x=3 y=4
            }
            "#,
        )
        .unwrap_err();
        assert!(err.contains("duplicate"), "got: {err}");
    }

    #[test]
    fn default_config_has_no_active_anchors() {
        assert!(Config::default().anchors.is_empty());
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlaswm config::tests::anchor config::tests::default_config_has_no_active_anchors`
Expected: FAIL — `no field anchors on type Config` (compile error).

- [ ] **Step 3: Add the `anchors` field to `Config`** — in `pub struct Config`, after `pub rules: Vec<crate::rules::Rule>,` add:

```rust
    pub anchors: Vec<(String, atlas_layout::Point)>,
```

In `ScalarOverrides::resolve`'s returned `Config { … }`, after `rules: Vec::new(),` add:

```rust
            anchors: Vec::new(),
```

- [ ] **Step 4: Thread anchors through `collect` and `parse`**

(a) The `collect` return type is a tuple aliased as `CollectResult` (added during M4-rules). Find that alias and extend it to a 5-tuple by appending `Vec<(String, atlas_layout::Point)>`:
```rust
type CollectResult = (
    ScalarOverrides,
    RawPairs,
    Vec<(String, RawPairs)>,
    Vec<crate::rules::Rule>,
    Vec<(String, atlas_layout::Point)>,
);
```
(Match the existing alias's exact element types for the first four — only append the fifth.)

(b) In `collect`, add an accumulator next to `rules`:
```rust
    let mut anchors: Vec<(String, atlas_layout::Point)> = Vec::new();
```

(c) Add the `anchors` arm to the section `match name { … }`, before the catch-all `other =>`:
```rust
            "anchors" => {
                let children = node.children().ok_or("anchors: expected a children block")?;
                for anchor_node in children.nodes() {
                    let name = anchor_node.name().value().trim().to_string();
                    if name.is_empty() {
                        return Err("anchors: anchor name must not be empty".into());
                    }
                    if anchors.iter().any(|(n, _)| n == &name) {
                        return Err(format!("anchors: duplicate anchor {name:?}"));
                    }
                    let mut x: Option<i32> = None;
                    let mut y: Option<i32> = None;
                    for entry in anchor_node.entries() {
                        let Some(key) = entry.name() else {
                            return Err(format!(
                                "anchor {name:?}: expected x=/y= properties, not a bare argument"
                            ));
                        };
                        let v = parse_i32_entry(
                            &format!("anchor {name} {}", key.value()),
                            entry.value(),
                        )?;
                        match key.value() {
                            "x" => x = Some(v),
                            "y" => y = Some(v),
                            other => return Err(format!("anchor {name:?}: unknown key {other:?}")),
                        }
                    }
                    let x = x.ok_or_else(|| format!("anchor {name:?}: missing x"))?;
                    let y = y.ok_or_else(|| format!("anchor {name:?}: missing y"))?;
                    anchors.push((name, atlas_layout::Point { x, y }));
                }
            }
```

(d) Change the final `Ok((scalars, bind_pairs, submap_pairs, rules))` to:
```rust
    Ok((scalars, bind_pairs, submap_pairs, rules, anchors))
```

(e) In `parse`, update BOTH `collect(...)` destructures to 5-tuples and build the field:
```rust
        let (default_scalars, default_binds, default_submap_pairs, default_rules, default_anchors) =
            collect(DEFAULT_CONFIG)?;
        let (user_scalars, user_binds, user_submap_pairs, user_rules, user_anchors) = collect(text)?;
```
and after the `rules` line near the return:
```rust
        let anchors: Vec<(String, atlas_layout::Point)> =
            default_anchors.into_iter().chain(user_anchors).collect();
        Ok(Config { binds, submaps, rules, anchors, ..resolved })
```

- [ ] **Step 5: Add the commented `DEFAULT_CONFIG` example** — the raw string already ends with the commented `rules { … }` example then `"##;`. Insert an anchors example just before the closing `"##;`. Replace:
```
// }
"##;
```
(the final `// }` closing the rules example comment, immediately before `"##;`) with:
```
// }

// Plane anchors: named viewport positions, per plane. anchor-set:<name>
// records the current view center; anchor-jump:<name> re-centers on it;
// anchor-clear:<name> drops it (bindable + `atlasctl action`, like tags;
// no default binds). The anchors below seed plane 1. Uncomment and edit:
//
// anchors {
//     "mail" x=4000 y=0
//     "code" x=0    y=0
// }
"##;
```
(If the exact trailing lines differ, anchor on the unique final `}\n"##;` — append the anchors comment block right before `"##;`, after the rules example.)

- [ ] **Step 6: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlaswm config::tests`
Expected: PASS — the 5 new tests plus every pre-existing config test.

- [ ] **Step 7: Commit**

```bash
git add atlaswm/src/config.rs
git commit -m "atlaswm: parse the anchors config section into Config.anchors

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 5: state — `Plane.anchors` + seeding + the verb methods

**Files:**
- Modify: `atlaswm/src/state.rs` (Plane struct + 2 build sites; constructor + `apply_config` seeding; 3 methods)

Smithay glue — compile + clippy verified (no `AtlasState` unit-test harness); exercised by Task 6's wiring + the manual acceptance run.

- [ ] **Step 1: Add the `anchors` field to `Plane`** — in `pub struct Plane` (~line 46), after `pub name: Option<String>,` add:

```rust
    pub anchors: crate::anchors::AnchorMap,
```

- [ ] **Step 2: Initialize anchors at both build sites + seed plane 1 at startup**

In the constructor (~line 221), where `let first = Plane { … };` is built, add the field and seed from config (the `config` parameter is in scope):
```rust
        let mut first = Plane {
            id: PlaneId(0),
            layout: Layout::new(LayoutSize { w: 1280, h: 720 }),
            name: None,
            anchors: crate::anchors::AnchorMap::new(),
        };
        crate::anchors::seed_config_anchors(&mut first.anchors, &config.anchors);
```
(Adjust to the real surrounding code — keep the existing `id`/`layout`/`name` values; only add `anchors` + the seed call, and make `first` `mut`. If `first` is pushed into `planes: vec![first]`, that still works.)

In `create_plane` (~line 369), the `Plane { id, layout: …, name: None }` literal gains:
```rust
            name: None,
            anchors: crate::anchors::AnchorMap::new(),
```
(New planes start with no anchors — config anchors only seed plane 1.)

- [ ] **Step 3: Re-seed plane 1 on reload** — in `apply_config`, after `self.config = new;` (~line 1092), add:

```rust
        // Re-seed plane 1's config anchors (additive; see anchors.rs).
        // Clone out first so the &self.config borrow doesn't fight the
        // &mut self.planes borrow.
        let cfg_anchors = self.config.anchors.clone();
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == PlaneId(0)) {
            crate::anchors::seed_config_anchors(&mut p.anchors, &cfg_anchors);
        }
```

- [ ] **Step 4: Add the verb methods** — add to the `impl AtlasState` block (a natural spot is near the plane methods / `move_window_to_plane`):

```rust
    /// Record the active plane's current viewport center as anchor `name`
    /// (overwriting any existing). Dismisses scratchpads first so it
    /// captures the real plane.
    pub fn anchor_set(&mut self, name: String) {
        self.dismiss_scratchpads();
        let point = self.active_plane_layout().viewport_center();
        let plane = self.active;
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == plane) {
            p.anchors.insert(name.clone(), point);
        }
        if self.trace.is_enabled() {
            self.trace
                .log(&format!("anchor set {name} ({},{}) on plane {}", point.x, point.y, plane.0));
        }
        self.ipc.emit(&atlas_ipc::Event::Anchor {
            plane: plane.0,
            name,
            x: point.x,
            y: point.y,
            change: "set".into(),
        });
    }

    /// Center the active plane's viewport on anchor `name`. No-op (logged)
    /// if the name is unknown on this plane. Stays on the plane.
    pub fn anchor_jump(&mut self, name: String) {
        self.dismiss_scratchpads();
        let plane = self.active;
        let point = self
            .planes
            .iter()
            .find(|p| p.id == plane)
            .and_then(|p| p.anchors.get(&name).copied());
        match point {
            Some(pt) => {
                self.active_plane_layout_mut().center_on(pt);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("anchor jump {name} -> ({},{})", pt.x, pt.y));
                }
                self.sync_layout();
            }
            None => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("anchor jump {name} -> unknown"));
                }
            }
        }
    }

    /// Drop anchor `name` from the active plane. Emits `cleared` (with the
    /// point it had) only if it existed.
    pub fn anchor_clear(&mut self, name: String) {
        self.dismiss_scratchpads();
        let plane = self.active;
        let removed = self
            .planes
            .iter_mut()
            .find(|p| p.id == plane)
            .and_then(|p| p.anchors.remove(&name));
        if let Some(pt) = removed {
            if self.trace.is_enabled() {
                self.trace.log(&format!("anchor clear {name}"));
            }
            self.ipc.emit(&atlas_ipc::Event::Anchor {
                plane: plane.0,
                name,
                x: pt.x,
                y: pt.y,
                change: "cleared".into(),
            });
        }
    }
```

- [ ] **Step 5: Build + lint**

Run: `nix develop -c cargo build -p atlaswm`
Expected: compiles. (`anchor_*` are `pub` and unused until Task 6 — fine.)
Run: `nix develop -c cargo clippy -p atlaswm --all-targets`
Expected: no NEW warnings.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "atlaswm: Plane.anchors + seeding + anchor_set/jump/clear

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 6: verbs + dispatch + query

**Files:**
- Modify: `atlaswm/src/input.rs` (`KeyAction` variants + `handle_action` arms)
- Modify: `atlaswm/src/config.rs` (generalize `tag_arg` → `verb_arg`; `parse_action` anchor arms; tests)
- Modify: `atlaswm/src/ipc.rs` (`query anchors` arm)

- [ ] **Step 1: Add the `KeyAction` variants** — in `atlaswm/src/input.rs`, in the `KeyAction` enum, after the `TagClear` variant add:

```rust
    AnchorSet(String),
    AnchorJump(String),
    AnchorClear(String),
```

- [ ] **Step 2: Add the `handle_action` dispatch arms** — in `handle_action`, next to the `KeyAction::TagClear` arm (~line 781), add:

```rust
            KeyAction::AnchorSet(name) => self.anchor_set(name),
            KeyAction::AnchorJump(name) => self.anchor_jump(name),
            KeyAction::AnchorClear(name) => self.anchor_clear(name),
```

(No overview special-casing needed — the existing `if self.overview && !matches!(...)` guard at the top of `handle_action` already makes these inert in overview.)

- [ ] **Step 3: Generalize `tag_arg` → `verb_arg`** — in `config.rs`, rename `fn tag_arg` to `fn verb_arg` and make its error message generic:

```rust
fn verb_arg(action: &str, prefix: &str) -> Result<String, String> {
    let name = action[prefix.len()..].trim();
    if name.is_empty() {
        return Err(format!("{prefix}<name>: name must not be empty"));
    }
    Ok(name.to_string())
}
```

Update the three existing tag call sites in `parse_action` (`tag-toggle:`, `tag-add:`, `tag-remove:`) to call `verb_arg` instead of `tag_arg`.

- [ ] **Step 4: Add the anchor `parse_action` arms** — in `parse_action`, near the tag arms, add:

```rust
        other if other.starts_with("anchor-set:") => {
            KeyAction::AnchorSet(verb_arg(other, "anchor-set:")?)
        }
        other if other.starts_with("anchor-jump:") => {
            KeyAction::AnchorJump(verb_arg(other, "anchor-jump:")?)
        }
        other if other.starts_with("anchor-clear:") => {
            KeyAction::AnchorClear(verb_arg(other, "anchor-clear:")?)
        }
```

- [ ] **Step 5: Add the `parse_action` tests** — in `config.rs` `mod tests`, near the tag parse tests:

```rust
    #[test]
    fn parse_action_anchor_verbs() {
        assert_eq!(parse_action("anchor-set:mail", 200).unwrap(), KeyAction::AnchorSet("mail".into()));
        assert_eq!(parse_action("anchor-jump:  mail ", 200).unwrap(), KeyAction::AnchorJump("mail".into()));
        assert_eq!(parse_action("anchor-clear:mail", 200).unwrap(), KeyAction::AnchorClear("mail".into()));
        assert!(parse_action("anchor-set:", 200).is_err());
        assert!(parse_action("anchor-jump:   ", 200).is_err());
    }
```

- [ ] **Step 6: Add the `query anchors` arm** — in `atlaswm/src/ipc.rs`, add `AnchorInfo` to the `use atlas_ipc::{…}` import, and add an arm to `run_query`'s `match query` (next to `"planes"`/`"tags"`):

```rust
        "anchors" => {
            let rows = crate::anchors::anchors_vec(state.planes.iter().map(|p| (p.id.0, &p.anchors)));
            let infos: Vec<AnchorInfo> = rows
                .into_iter()
                .map(|r| AnchorInfo { plane: r.plane, name: r.name, x: r.x, y: r.y })
                .collect();
            serde_json::to_value(infos).expect("AnchorInfo serializes")
        }
```

- [ ] **Step 7: Build, lint, and run the full suite**

Run: `nix develop -c cargo build -p atlaswm`
Expected: compiles (the `KeyAction` match in `handle_action` is now exhaustive).
Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: clean (the anchors.rs dead-code warnings are now gone — everything is wired).
Run: `nix develop -c cargo test --workspace`
Expected: PASS — pre-existing + new (~209 + ~12 new), no regressions.

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/input.rs atlaswm/src/config.rs atlaswm/src/ipc.rs
git commit -m "atlaswm: anchor verbs (set/jump/clear) + dispatch + query anchors

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 7: docs + acceptance checklist

**Files:**
- Modify: `CLAUDE.md`

- [ ] **Step 1: Update `CLAUDE.md`** — prepend a **plane-anchors shipped, pending user acceptance** entry to the Next step section: summarize what landed (per-plane named viewport points; `anchor-set`/`-jump`/`-clear`, jump=center; config `anchors` section seeding plane 1, additive reload; pure `center_on`/`viewport_center` + `anchors.rs`; `query anchors` + `anchor` events; no default binds; inert in overview; spawn-at-anchor deferred). Note the next milestone is the **DRM backend (M5)** — the real-session end-goal — starting with a minimal NVIDIA feasibility spike. Add the acceptance checklist below as a numbered Decision-queue item.

- [ ] **Step 2: Run the final gate**

Run: `nix develop -c cargo test --workspace`
Expected: PASS.
Run: `nix develop -c cargo clippy --workspace --all-targets`
Expected: clean.

- [ ] **Step 3: Commit**

```bash
git add CLAUDE.md
git commit -m "Complete plane-anchors: named viewport positions

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

- [ ] **Step 4: Manual acceptance run** (nested under Hyprland, azerty/fr, kitty; `atlasctl` + `jq`):

1. Bind or `atlasctl action anchor-set:a` after panning somewhere; pan away; `anchor-jump:a` → the viewport re-centers on the saved spot.
2. `atlasctl query anchors | jq` shows `{plane:0, name:"a", x, y}`; `subscribe` shows an `anchor set` event, and `anchor cleared` on `anchor-clear:a`.
3. Set the same name at a new spot → it moves (overwrite, one `set` event).
4. `anchor-jump:nope` (unknown) → no-op; trace (with `debug { trace #true }`) shows `anchor jump nope -> unknown`.
5. Set an anchor at 100% and one at 50% zoom; jump to each from a different zoom → lands on the same plane spot regardless.
6. Config `anchors { "mail" x=4000 y=0 }` → on startup `anchor-jump:mail` on plane 1 centers there; live-edit the coord + save → jump uses the new coord (additive reload).
7. Set an anchor on plane 2, switch to plane 1, jump the same name → no-op (per-plane); switch back → works.
8. While in overview, an anchor verb is inert; exit overview → it works again.

---

## Self-Review

**1. Spec coverage**

- §1 model (per-plane named point, zoom-independent, active-plane scope, dismiss-scratchpads) → Tasks 1, 5. ✓
- §2 atlas-layout `center_on`/`viewport_center` → Task 1. ✓
- §3 verbs `anchor_set`/`jump`/`clear` + `anchors.rs` (`AnchorMap`, `anchors_vec`) → Tasks 2, 5. ✓
- §4 verb parsing + no default binds → Task 6 (+ `DEFAULT_CONFIG` example in Task 4). ✓
- §5 config `anchors` section, plane-1 seeding (startup + additive reload), errors → Tasks 4, 5. ✓
- §6 IPC `query anchors` + `anchor` event, no snapshot field, u64 plane → Tasks 3, 5, 6. ✓
- §7 testing (pure layout, pure anchors.rs, config parsing, ipc round-trip, manual) → Tasks 1–6 tests + Task 7 checklist. ✓

**2. Placeholder scan:** No TBD/TODO; every code step shows complete code. ✓

**3. Type consistency:** `AnchorMap = BTreeMap<String, Point>`, `seed_config_anchors(&mut AnchorMap, &[(String, Point)])`, `anchors_vec(Iterator<(u64, &AnchorMap)>) -> Vec<AnchorRow>`, `Event::Anchor { plane: u64, name, x, y, change }`, `AnchorInfo { plane: u64, name, x, y }`, `Config.anchors: Vec<(String, Point)>`, `KeyAction::Anchor{Set,Jump,Clear}(String)`, `anchor_set/jump/clear(&mut self, String)`, `center_on(Point)`/`viewport_center() -> Point`, `verb_arg(&str,&str) -> Result<String,String>` — consistent across tasks. ✓
