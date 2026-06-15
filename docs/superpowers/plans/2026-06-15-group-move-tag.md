# Group bulk-move + group tag Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make a connected group (one disconnected-groups `Group`) a unit you can bulk-move to another plane (tiling preserved, follow) and tag wholesale.

**Architecture:** A `Group` is detached from the source plane's `Layout` as an opaque `DetachedGroup` token and attached intact to the target's (the `rows` tree moves wholesale; window ids unchanged so tags ride along). Group-tag iterates the active group's windows through the existing `crate::tags` helpers + `Event::Tag`. Temp-show needs no code — it reuses `gather`/`summon` on the group's tag.

**Tech Stack:** Rust workspace (`atlas-layout` pure core + `atlaswm` shell), Smithay 0.7, KDL config. Build/test ONLY via `nix develop -c cargo …` (plain cargo fails). **NEVER run `cargo fmt`** (repo is hand-formatted). Per-task gate: `nix develop -c cargo build` + `nix develop -c cargo clippy --workspace --all-targets` + `nix develop -c cargo test --workspace` all green. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-group-move-tag-design.md`

---

## File structure

- `atlas-layout/src/layout.rs` — add `DetachedGroup` (opaque) + `Layout::detach_active_group`, `Layout::attach_group`, `Layout::active_group_window_ids`. Pure, TDD. (Task 1)
- `atlaswm/src/tags.rs` — add `has(map, id, name) -> bool`. (Task 3)
- `atlaswm/src/state.rs` — add `move_focused_group_to_plane`, `move_focused_group_to_plane_n`, private `relocate_focused_group_to`, and `group_tag`. (Tasks 2, 3)
- `atlaswm/src/input.rs` — new `KeyAction` variants + dispatch arms. (Tasks 2, 3)
- `atlaswm/src/config.rs` — `parse_action` arms + parse tests + DEFAULT_CONFIG docs. (Tasks 2, 3, 4)
- `docs/config-reference.md` — byte-identical mirror of the DEFAULT_CONFIG comment change (drift test). (Task 4)

---

## Task 1: atlas-layout — detach / attach / enumerate a group

**Files:**
- Modify: `atlas-layout/src/layout.rs` (add `DetachedGroup` after the `Group` struct ~line 71; add three `Layout` methods near `add_group`/`group_next`; add tests in the `#[cfg(test)] mod tests`)

- [ ] **Step 1: Write the failing tests**

Add to the test module in `atlas-layout/src/layout.rs` (near `group_next_cycles_and_restores_focus`):

```rust
    #[test]
    fn detach_active_group_returns_its_windows_and_promotes_another() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // group A at (0,0)
        let b = l.add_group(Point { x: 2000, y: 0 }); // B active, A in others
        let detached = l.detach_active_group().expect("active group present");
        assert_eq!(detached.window_ids(), vec![b]);
        // A was promoted to active; the plane is not empty.
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.placements().len(), 1);
        assert_eq!(l.rect_of(a).map(|r| r.x), Some(0));
        assert!(l.rect_of(b).is_none());
    }

    #[test]
    fn detach_active_group_empties_plane_when_no_others() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let detached = l.detach_active_group().expect("active group present");
        assert_eq!(detached.window_ids(), vec![a]);
        assert_eq!(l.focused(), None);
        assert!(l.placements().is_empty());
    }

    #[test]
    fn detach_active_group_none_on_empty() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        assert!(l.detach_active_group().is_none());
    }

    #[test]
    fn attach_group_injects_at_origin_and_preserves_structure() {
        // Source: a column of two stacked windows (one column, two cells).
        let mut src = Layout::new(Size { w: 1000, h: 800 });
        let a = src.insert_window();
        let b = src.insert_window_below(); // column [a, b]
        let detached = src.detach_active_group().expect("group");

        // Target already has its own window at x=0.
        let mut dst = Layout::with_id_base(Size { w: 1000, h: 800 }, 1000);
        let existing = dst.insert_window();
        let bbox = dst.content_bbox().expect("target has content");
        let origin = Point { x: bbox.x + bbox.w, y: bbox.y };
        dst.attach_group(detached, origin);

        // The moved group is active; its focus (b) is restored.
        assert_eq!(dst.focused(), Some(b));
        // Both moved windows land at/after the origin, stacked (same x).
        let ra = dst.rect_of(a).expect("a present");
        let rb = dst.rect_of(b).expect("b present");
        assert_eq!(ra.x, origin.x);
        assert_eq!(rb.x, origin.x);
        assert!(rb.y > ra.y, "still a vertical stack");
        // The pre-existing target window is stashed but still placed.
        assert!(dst.rect_of(existing).is_some());
        assert_eq!(dst.placements().len(), 3);
    }

    #[test]
    fn active_group_window_ids_only_lists_the_active_group() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below(); // active group: a, b
        let c = l.add_group(Point { x: 3000, y: 0 }); // new active group: c; a,b in others
        assert_eq!(l.active_group_window_ids(), vec![c]);
        l.group_next(true); // switch back to the a/b group
        let ids = l.active_group_window_ids();
        assert!(ids.contains(&a) && ids.contains(&b) && !ids.contains(&c));
        assert_eq!(ids.len(), 2);
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout detach_active_group attach_group active_group_window_ids 2>&1 | tail -20`
Expected: FAIL — `no method named detach_active_group` / `attach_group` / `active_group_window_ids` / `DetachedGroup`.

- [ ] **Step 3: Add `DetachedGroup` after the `Group` struct**

Insert directly after the `Group` struct definition (after its closing `}`, ~line 71):

```rust
/// A group lifted out of one [`Layout`], ready to be attached to another
/// (the bulk-move-group-to-plane primitive). Opaque: the shell holds it
/// between `detach_active_group` and `attach_group` and only reads its window
/// ids (to re-home them in `window_plane` + trace). Window ids are preserved,
/// so tags (keyed by id, shell-side) ride along untouched.
pub struct DetachedGroup(Group);

impl DetachedGroup {
    /// Every window in the detached group, including hidden tab members.
    pub fn window_ids(&self) -> Vec<WindowId> {
        self.0
            .rows
            .iter()
            .flat_map(|row| row.columns.iter())
            .flat_map(|col| col.cells.iter())
            .flat_map(|cell| cell.node.windows())
            .collect()
    }
}
```

- [ ] **Step 4: Add the three `Layout` methods**

Insert just after `add_group` (after its closing `}`, ~line 257):

```rust
    /// Lift the active group out of this layout (the bulk-move source side).
    /// Promotes the next inactive group (`others[0]`) to active, restoring its
    /// focus; if there are none, the plane is left empty (no rows, focus None).
    /// Returns `None` when there is no tiled group (rows already empty).
    pub fn detach_active_group(&mut self) -> Option<DetachedGroup> {
        if self.rows.is_empty() {
            return None;
        }
        let leaving = Group {
            origin: self.active_origin,
            rows: std::mem::take(&mut self.rows),
            focus: self.focus,
        };
        if !self.others.is_empty() {
            let g = self.others.remove(0);
            self.load_group(g);
        } else {
            self.focus = None;
        }
        Some(DetachedGroup(leaving))
    }

    /// Attach a previously detached group, making it the active group laid from
    /// `origin` (the bulk-move target side). Stashes the current active group
    /// into `others` first (if non-empty), mirroring `add_group`. Restores the
    /// detached group's focus (or the first window if it went stale).
    pub fn attach_group(&mut self, group: DetachedGroup, origin: Point) {
        let DetachedGroup(g) = group;
        if !self.rows.is_empty() {
            let rows = std::mem::take(&mut self.rows);
            self.others.push(Group { origin: self.active_origin, rows, focus: self.focus });
        }
        self.active_origin = origin;
        self.rows = g.rows;
        self.focus = g
            .focus
            .filter(|id| self.find(*id).is_some())
            .or_else(|| self.placements().first().map(|(w, _)| *w));
    }

    /// Every window id structurally in the ACTIVE group only (this layout's
    /// `rows`), including hidden tab members; excludes `others` and floats.
    /// Used for group-wide tagging.
    pub fn active_group_window_ids(&self) -> Vec<WindowId> {
        self.rows
            .iter()
            .flat_map(|row| row.columns.iter())
            .flat_map(|col| col.cells.iter())
            .flat_map(|cell| cell.node.windows())
            .collect()
    }
```

- [ ] **Step 5: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout detach_active_group attach_group active_group_window_ids 2>&1 | tail -20`
Expected: PASS (5 tests).

- [ ] **Step 6: Full gate**

Run: `nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: build OK, clippy clean (no new warnings), all tests pass.

- [ ] **Step 7: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "feat(layout): detach/attach a whole Group + active_group_window_ids

DetachedGroup opaque token moves a Group's rows tree intact between Layouts
(bulk-move primitive); active_group_window_ids lists the active group for
group-wide tagging.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: shell — bulk-move the focused group to a plane

**Files:**
- Modify: `atlaswm/src/state.rs` (add 2 pub methods + 1 private near `move_focused_to_plane`, ~line 865)
- Modify: `atlaswm/src/input.rs` (KeyAction variants ~line 124; dispatch arms ~line 1071)
- Modify: `atlaswm/src/config.rs` (parse_action arms ~line 1380; parse tests)

- [ ] **Step 1: Write the failing parse tests**

Add to the test module in `atlaswm/src/config.rs` (near `parse_action_spawn_new_group`):

```rust
    #[test]
    fn parse_action_group_to_plane() {
        assert_eq!(parse_action("group-to-plane-next", 200).unwrap(), KeyAction::GroupToPlaneNext);
        assert_eq!(parse_action("group-to-plane-prev", 200).unwrap(), KeyAction::GroupToPlanePrev);
        assert_eq!(parse_action("group-to-plane:2", 200).unwrap(), KeyAction::GroupToPlane(2));
        assert!(parse_action("group-to-plane:0", 200).is_err()); // 1-based
        assert!(parse_action("group-to-plane:x", 200).is_err()); // not a number
    }
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `nix develop -c cargo test -p atlaswm parse_action_group_to_plane 2>&1 | tail -20`
Expected: FAIL — `no variant named GroupToPlaneNext` (won't compile yet).

- [ ] **Step 3: Add the `KeyAction` variants**

In `atlaswm/src/input.rs`, after `GroupPrev,` (~line 124):

```rust
    /// Bulk-move the focused group to the next/previous plane, following it.
    GroupToPlaneNext,
    GroupToPlanePrev,
    /// Bulk-move the focused group to the n-th plane (1-based, autocreate),
    /// following it.
    GroupToPlane(usize),
```

- [ ] **Step 4: Add the `parse_action` arms**

In `atlaswm/src/config.rs`, after the `"window-to-plane-prev"` arm (~line 1380):

```rust
        "group-to-plane-next" => KeyAction::GroupToPlaneNext,
        "group-to-plane-prev" => KeyAction::GroupToPlanePrev,
        other if other.starts_with("group-to-plane:") => {
            let n: usize = other["group-to-plane:".len()..]
                .parse()
                .map_err(|_| format!("group-to-plane: expected a number, got {other:?}"))?;
            if n == 0 {
                return Err("group-to-plane: planes are 1-based (use group-to-plane:1 …)".into());
            }
            if n > crate::state::MAX_PLANES {
                return Err(format!(
                    "group-to-plane: max plane is {} (got {n})",
                    crate::state::MAX_PLANES
                ));
            }
            KeyAction::GroupToPlane(n)
        }
```

- [ ] **Step 5: Add the state methods**

In `atlaswm/src/state.rs`, after `move_focused_to_plane` (after its closing `}`, ~line 865):

```rust
    /// Bulk-move the focused (active) group to the next/previous plane and
    /// follow it. With only one plane a neighbour is created first. No-op when
    /// the active group has no tiled window (e.g. only floats).
    pub fn move_focused_group_to_plane(&mut self, forward: bool) {
        self.dismiss_scratchpads();
        if self.active_layout().active_group_window_ids().is_empty() {
            return;
        }
        if self.planes.len() == 1 {
            self.create_plane();
        }
        let n = self.planes.len();
        let idx = self.plane_index(self.active);
        let target_idx = if forward { (idx + 1) % n } else { (idx + n - 1) % n };
        let dest = self.planes[target_idx].id;
        self.relocate_focused_group_to(dest);
    }

    /// Bulk-move the focused (active) group to the n-th plane (1-based,
    /// autocreating the gap) and follow it. No-op when n is the current plane.
    pub fn move_focused_group_to_plane_n(&mut self, n: usize) {
        self.dismiss_scratchpads();
        let dest = self.ensure_plane(n);
        self.relocate_focused_group_to(dest);
    }

    /// Detach the active group from the current plane and attach it intact to
    /// `dest`, just right of `dest`'s existing content (no overlap), then
    /// follow. Re-homes every moved window in `window_plane`; tags ride along
    /// (ids unchanged). No-op when `dest` is already active or there is no
    /// tiled group to move.
    fn relocate_focused_group_to(&mut self, dest: PlaneId) {
        if dest == self.active {
            return;
        }
        let from = self.active;
        let Some(detached) = self.active_layout_mut().detach_active_group() else {
            return;
        };
        let ids = detached.window_ids();
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == dest) {
            let origin = p
                .layout
                .content_bbox()
                .map(|b| atlas_layout::Point { x: b.x + b.w, y: b.y })
                .unwrap_or(atlas_layout::Point { x: 0, y: 0 });
            p.layout.attach_group(detached, origin);
        }
        for id in &ids {
            self.window_plane.insert(*id, dest);
        }
        if self.trace.is_enabled() {
            let list: Vec<u64> = ids.iter().map(|i| i.raw()).collect();
            self.trace.log(&format!("group-to-plane {}->{} ids={:?}", from.0, dest.0, list));
        }
        self.switch_plane(dest);
        self.scroll_to_focus();
    }
```

- [ ] **Step 6: Add the dispatch arms**

In `atlaswm/src/input.rs`, after the `KeyAction::GroupPrev => { … }` arm (~line 1071):

```rust
            KeyAction::GroupToPlaneNext => {
                self.move_focused_group_to_plane(true);
                self.trace_plane("group-to-next");
            }
            KeyAction::GroupToPlanePrev => {
                self.move_focused_group_to_plane(false);
                self.trace_plane("group-to-prev");
            }
            KeyAction::GroupToPlane(n) => {
                self.move_focused_group_to_plane_n(n);
                self.trace_plane("group-to-n");
            }
```

- [ ] **Step 7: Run the parse test to verify it passes**

Run: `nix develop -c cargo test -p atlaswm parse_action_group_to_plane 2>&1 | tail -20`
Expected: PASS.

- [ ] **Step 8: Full gate**

Run: `nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: build OK, clippy clean, all tests pass.

- [ ] **Step 9: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/config.rs
git commit -m "feat: group-to-plane bulk-move verbs (next/prev/:n)

Detach the focused group and attach it intact just right of the target
plane's content, then follow. Bindable + atlasctl action.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: shell — tag the whole focused group

**Files:**
- Modify: `atlaswm/src/tags.rs` (add `has`; add a test)
- Modify: `atlaswm/src/state.rs` (add `group_tag`)
- Modify: `atlaswm/src/input.rs` (KeyAction variants; dispatch arms)
- Modify: `atlaswm/src/config.rs` (parse_action arms; parse tests)

- [ ] **Step 1: Write the failing tests**

In `atlaswm/src/tags.rs` test module, add:

```rust
    #[test]
    fn has_reports_membership() {
        let mut l = Layout::new(Size { w: 800, h: 600 });
        let a = l.insert_window();
        let mut m = TagMap::new();
        assert!(!has(&m, a, "work"));
        add(&mut m, a, "work");
        assert!(has(&m, a, "work"));
        assert!(!has(&m, a, "other"));
    }
```

In `atlaswm/src/config.rs` test module, add:

```rust
    #[test]
    fn parse_action_group_tag() {
        assert_eq!(
            parse_action("group-tag-toggle:work", 200).unwrap(),
            KeyAction::GroupTagToggle("work".into())
        );
        assert_eq!(
            parse_action("group-tag-add:work", 200).unwrap(),
            KeyAction::GroupTagAdd("work".into())
        );
        assert_eq!(
            parse_action("group-tag-remove:work", 200).unwrap(),
            KeyAction::GroupTagRemove("work".into())
        );
        assert_eq!(parse_action("group-tag-clear", 200).unwrap(), KeyAction::GroupTagClear);
        assert!(parse_action("group-tag-toggle:", 200).is_err()); // empty arg rejected
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `nix develop -c cargo test -p atlaswm has_reports_membership parse_action_group_tag 2>&1 | tail -20`
Expected: FAIL — `cannot find function has` / `no variant named GroupTagToggle`.

- [ ] **Step 3: Add `tags::has`**

In `atlaswm/src/tags.rs`, after `remove` (~line 50):

```rust
/// Whether `id` carries `name`.
pub fn has(map: &TagMap, id: WindowId, name: &str) -> bool {
    map.get(&id).is_some_and(|s| s.contains(name))
}
```

- [ ] **Step 4: Add the `KeyAction` variants**

In `atlaswm/src/input.rs`, after the `GroupToPlane(usize),` variant added in Task 2:

```rust
    /// Tag every window in the focused group at once (group-wide companion to
    /// the per-window tag verbs).
    GroupTagToggle(String),
    GroupTagAdd(String),
    GroupTagRemove(String),
    /// Strip all tags from every window in the focused group.
    GroupTagClear,
```

- [ ] **Step 5: Add the `parse_action` arms**

In `atlaswm/src/config.rs`, after the `group-to-plane` arms added in Task 2:

```rust
        "group-tag-clear" => KeyAction::GroupTagClear,
        other if other.starts_with("group-tag-toggle:") => {
            KeyAction::GroupTagToggle(verb_arg(other, "group-tag-toggle:")?)
        }
        other if other.starts_with("group-tag-add:") => {
            KeyAction::GroupTagAdd(verb_arg(other, "group-tag-add:")?)
        }
        other if other.starts_with("group-tag-remove:") => {
            KeyAction::GroupTagRemove(verb_arg(other, "group-tag-remove:")?)
        }
```

- [ ] **Step 6: Add the `group_tag` state method**

In `atlaswm/src/state.rs`, after `tag_focused` (after its closing `}`, ~line 1171):

```rust
    /// Apply a tag verb to every window in the focused (active) group at once.
    /// Toggle is group-aware: if every window already has the tag it is removed
    /// from all, otherwise it is added to all. Emits one IPC `tag` event per
    /// window actually changed (same as per-window tagging). No-op (logged)
    /// when the active group has no tiled window.
    pub fn group_tag(&mut self, verb: TagVerb) {
        let ids = self.active_layout().active_group_window_ids();
        if ids.is_empty() {
            if self.trace.is_enabled() {
                self.trace.log("group-tag -> no windows");
            }
            return;
        }
        let changes: Vec<(WindowId, String, &'static str)> = match verb {
            TagVerb::Toggle(name) => {
                let all_have = ids.iter().all(|id| crate::tags::has(&self.window_tags, *id, &name));
                ids.iter()
                    .filter_map(|id| {
                        if all_have {
                            crate::tags::remove(&mut self.window_tags, *id, &name)
                                .then(|| (*id, name.clone(), "removed"))
                        } else {
                            crate::tags::add(&mut self.window_tags, *id, &name)
                                .then(|| (*id, name.clone(), "added"))
                        }
                    })
                    .collect()
            }
            TagVerb::Add(name) => ids
                .iter()
                .filter_map(|id| {
                    crate::tags::add(&mut self.window_tags, *id, &name)
                        .then(|| (*id, name.clone(), "added"))
                })
                .collect(),
            TagVerb::Remove(name) => ids
                .iter()
                .filter_map(|id| {
                    crate::tags::remove(&mut self.window_tags, *id, &name)
                        .then(|| (*id, name.clone(), "removed"))
                })
                .collect(),
            TagVerb::Clear => ids
                .iter()
                .flat_map(|id| {
                    crate::tags::clear(&mut self.window_tags, *id)
                        .into_iter()
                        .map(move |t| (*id, t, "removed"))
                })
                .collect(),
        };
        for (id, tag, change) in changes {
            if self.trace.is_enabled() {
                self.trace.log(&format!("group-tag {change} {tag:?} on {}", id.raw()));
            }
            self.ipc.emit(&atlas_ipc::Event::Tag {
                id: id.raw(),
                tag,
                change: change.to_string(),
            });
        }
    }
```

- [ ] **Step 7: Add the dispatch arms**

In `atlaswm/src/input.rs`, after the `KeyAction::GroupToPlane(n) => { … }` arm from Task 2:

```rust
            KeyAction::GroupTagToggle(name) => self.group_tag(crate::state::TagVerb::Toggle(name)),
            KeyAction::GroupTagAdd(name) => self.group_tag(crate::state::TagVerb::Add(name)),
            KeyAction::GroupTagRemove(name) => self.group_tag(crate::state::TagVerb::Remove(name)),
            KeyAction::GroupTagClear => self.group_tag(crate::state::TagVerb::Clear),
```

- [ ] **Step 8: Run the tests to verify they pass**

Run: `nix develop -c cargo test -p atlaswm has_reports_membership parse_action_group_tag 2>&1 | tail -20`
Expected: PASS.

- [ ] **Step 9: Full gate**

Run: `nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: build OK, clippy clean, all tests pass.

- [ ] **Step 10: Commit**

```bash
git add atlaswm/src/tags.rs atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/config.rs
git commit -m "feat: group-tag verbs (toggle/add/remove/clear) over the focused group

Tag every window in the active group at once, reusing the tag store + IPC
tag events; toggle is group-aware (all-have -> remove-all). Bindable +
atlasctl action.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 4: docs — DEFAULT_CONFIG + config-reference (drift-guarded)

**Files:**
- Modify: `atlaswm/src/config.rs` (DEFAULT_CONFIG groups comment, ~lines 178–182)
- Modify: `docs/config-reference.md` (the byte-identical `kdl` block, ~lines 153–157)

The `config_reference_doc_matches_default_config` test asserts the ```kdl block in `docs/config-reference.md` is byte-identical to `DEFAULT_CONFIG`. **Apply the exact same edit to both files.**

- [ ] **Step 1: Edit the DEFAULT_CONFIG comment in `atlaswm/src/config.rs`**

Replace this block (the current groups comment):

```kdl
    // Disconnected groups: spawn-new-group starts a fresh tiled cluster at the
    // viewport top-left; group-next/group-prev switch between clusters. Pairs
    // well with a one-shot submap, e.g.:
    //   "Mod+g" "submap:groups"
    // with: submaps { groups oneshot=#true { "n" "spawn-new-group"; "l" "group-next"; "h" "group-prev" } }
```

with:

```kdl
    // Disconnected groups: spawn-new-group starts a fresh tiled cluster at the
    // viewport top-left; group-next/group-prev switch between clusters. Move the
    // whole focused group to another plane with group-to-plane-next /
    // group-to-plane-prev / group-to-plane:<n> (follows it), or tag every window
    // in the group at once with group-tag-toggle:<name> / group-tag-add:<name> /
    // group-tag-remove:<name> / group-tag-clear. Pairs well with a one-shot
    // submap, e.g.:
    //   "Mod+g" "submap:groups"
    // with: submaps { groups oneshot=#true { "n" "spawn-new-group"; "l" "group-next"; "h" "group-prev"; "L" "group-to-plane-next"; "H" "group-to-plane-prev"; "t" "group-tag-toggle:work" } }
```

- [ ] **Step 2: Make the identical edit in `docs/config-reference.md`**

Apply the exact same old→new replacement inside the ```kdl block in `docs/config-reference.md`.

- [ ] **Step 3: Run the drift test to verify it passes**

Run: `nix develop -c cargo test -p atlaswm config_reference_doc_matches_default_config 2>&1 | tail -20`
Expected: PASS (both files identical; if it FAILS, the two edits diverged — diff and align them).

- [ ] **Step 4: Full gate**

Run: `nix develop -c cargo build 2>&1 | tail -5 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -5 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: build OK, clippy clean, all tests pass.

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "docs: document group-to-plane + group-tag verbs in DEFAULT_CONFIG + config-reference

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final verification (after all tasks)

- [ ] Whole gate green: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`.
- [ ] Verbs reachable both ways: bind in config (`group-to-plane-next`, `group-tag-toggle:work`) AND `atlasctl action group-to-plane-next` (both flow through `parse_action`).
- [ ] Update `CLAUDE.md` "Next step" with a shipped note for group bulk-move + group tag (idea #1), feel-test-pending (display-gated): bulk-move follow feel, no-overlap landing, group-tag-then-gather flow.

## Display-gated (user feel-test, not blocking)

These cannot be verified in CI (no display) — confirmed in daily use, per the project's acceptance pattern:
- Bulk-move follows to the target and the viewport lands on the moved cluster (off-screen-right is fine — `scroll_to_focus` settles it).
- The moved group sits right of existing content (reads as a separate cluster; tune a gap later if it looks merged).
- `group-tag-toggle:work` then `gather-toggle:work` / `summon-toggle:work` pulls exactly the group's windows (the temp-show path).
- Moving the only group off a plane leaves it empty; a plane with other groups promotes one.
```
