# Plane anchors (named viewport positions): design

**Date:** 2026-06-13 · **Status:** proposed (user-approved scope +
decisions). Implements the roadmap's **plane anchors** (2026-06-11 user
request): named positions on a plane, vim-marks style — set dynamically and
in config, with a jump action that **centers the viewport** on the anchor.

**v1 is navigation-only.** Spawn-at-anchor is **deferred** (the packed-grid
layout makes "a tiled column at a free coordinate" ill-defined; only floats
live at free coordinates — settle spawn semantics from real use later). The
milestone mirrors the **tags** milestone's shape (verbs + config + IPC, no
default binds), so it stays consistent with the rest of atlaswm.

## 0. Decisions (locked with the user, 2026-06-13)

- **Scope:** navigation only — `set` / `jump` / `clear`, config `anchors`
  section, IPC. **No spawn-at-anchor** in v1.
- **Per-plane:** anchors belong to the active plane; jump pans within the
  current plane (does not switch planes).
- **Jump = center** the viewport on the anchor point (one verb; no separate
  top-left "jump" variant).
- **Anchor verbs are inert while in overview** (like other binds — overview
  is its own navigation mode; the existing top-of-`handle_action` guard
  covers them).

## 1. Model

An anchor is a **named plane point** (a viewport target), stored per-plane.
The plane is a packed grid that the viewport pans over freely; an anchor is
a bookmark into that pan space. Because the stored value is a plane
coordinate, it is **zoom-independent** — set at 50%, jump at 100%, you land
on the same spot (centering re-derives the viewport from the current
`visible_size`).

- **Storage:** each `Plane` (shell, `state.rs`) gains `anchors:
  BTreeMap<String, Point>`. `atlas_layout::Point` is `{ x: i32, y: i32 }`
  (plane coordinates). The `atlas-layout` crate stays geometric — it gains
  the viewport math but never the named-bookmark concept.
- **Active-plane scope:** the verbs read/write the **active plane's** map
  (`active_plane_*`, never a gather/summon view). Like the plane verbs, an
  anchor verb **dismisses any scratchpad first** (`dismiss_scratchpads()`) so
  the result is shown on the real plane.

## 2. atlas-layout — viewport math (pure, tested)

Two methods on `Layout` (near `pan`/`viewport` at layout.rs:~561):

```rust
/// The plane point currently at the CENTER of the visible region — what
/// `anchor-set` records. Zoom-aware via `visible_size`.
pub fn viewport_center(&self) -> Point {
    let v = self.visible_size();
    Point { x: self.viewport.x + v.w / 2, y: self.viewport.y + v.h / 2 }
}

/// Pan so `point` sits at the center of the visible region — what
/// `anchor-jump` does. Unbounded plane: no clamping; arithmetic saturates.
pub fn center_on(&mut self, point: Point) {
    let v = self.visible_size();
    self.viewport = Point {
        x: point.x.saturating_sub(v.w / 2),
        y: point.y.saturating_sub(v.h / 2),
    };
}
```

`visible_size()` already divides by zoom, so both are correct at any zoom.
`center_on` then `viewport_center` round-trips to the same point (modulo the
integer `/2`), which the unit tests assert.

## 3. Shell — verbs (state.rs)

`AtlasState` methods, all on the **active plane**, dismissing scratchpads
first:

- `anchor_set(name: String)` — `dismiss_scratchpads()`; capture `let p =
  self.active_plane_layout().viewport_center()`; insert into the active
  plane's `anchors`; trace `anchor set <name> (x,y) on plane <ordinal>`; emit
  the `anchor` `set` IPC event. (A re-set overwrites — same name, new point.)
- `anchor_jump(name: String)` — `dismiss_scratchpads()`; look the name up in
  the active plane's `anchors`. **Hit:** `active_plane_layout_mut().center_on(p)`;
  `sync_layout()`; trace `anchor jump <name> -> (x,y)`. **Miss:** a logged
  no-op (`anchor jump <name> -> unknown`), no IPC event. Stays on the plane
  (non-following).
- `anchor_clear(name: String)` — `dismiss_scratchpads()`; remove from the
  active plane's `anchors`. If it existed: trace `anchor clear <name>`; emit
  the `anchor` `cleared` event. Absent: logged no-op, no event.

Anchor storage helper / IPC aggregation lives in a small pure module
`atlaswm/src/anchors.rs` (mirrors `tags.rs`): the per-plane `AnchorMap`
type alias (`BTreeMap<String, Point>`) and a pure
`anchors_vec(planes) -> Vec<AnchorRow>` that flattens every plane's map into
`[(plane_ordinal, name, x, y)]` (sorted by plane then name) for `query
anchors`. Set/clear are plain `BTreeMap` ops inline in state; the pure,
test-worthy piece is the aggregation + the `center_on`/`viewport_center`
math (in atlas-layout).

## 4. Verbs / parsing (config.rs)

- `parse_action` gains `anchor-set:<name>`, `anchor-jump:<name>`,
  `anchor-clear:<name>`, parsed exactly like `tag-toggle:` via the existing
  `tag_arg`-style helper (trim, reject empty). New `KeyAction` variants
  `AnchorSet(String)` / `AnchorJump(String)` / `AnchorClear(String)`,
  dispatched in `handle_action` to the state methods above.
- **No default binds.** A commented DEFAULT_CONFIG example shows a `marks`
  submap (`Mod+m` enters it; `a` → `anchor-set:a`, etc.) and direct binds,
  but nothing active (anchor names are user-specific, like tags).

## 5. Config `anchors` section (config.rs)

```kdl
anchors {
    "mail" x=4000 y=0
    "code" x=0    y=0
}
```

- Each child node: the **node name is the anchor name** (a string, like a
  bind key); `x` and `y` are required i32 **properties** (read via
  `entries()` / `entry.name()`, the same property-reading used by the rule
  `match` node). A missing/non-integer `x` or `y` is a config error; a
  duplicate name within the block is an error.
- Parsed into `Config.anchors: Vec<(String, Point)>` (document order;
  duplicates already rejected).
- **v1: config anchors seed plane 1** (the startup plane, `PlaneId(0)`).
  Applied at startup AND re-applied on live reload: for each config anchor,
  `insert` (overwrite) it into plane 1's map. Dynamically-set names on plane
  1 that share a config name are overwritten on reload (config is the
  declarative source for its names); dynamic names not in config, and all
  other planes' anchors, are untouched. **Reload is additive** — an anchor
  *removed* from the config between reloads is not pruned (it lingers on
  plane 1 until `anchor-clear` or restart); avoiding source-tracking keeps
  v1 simple, and a stale bookmark is harmless. Per-plane config declaration
  is a later enhancement (noted §8).
- Same KDL same-line-tokens caveat as the rest of the config (the crate-wide
  single-argument guard is a separate hardening pass) — but `x=`/`y=` are
  named properties, so the gotcha doesn't bite the way bare args do.

## 6. IPC (atlas-ipc + ipc.rs) — mirrors tags, no snapshot field

- **`query anchors`** → `[{plane, name, x, y}]` aggregated across all planes
  (via `anchors::anchors_vec`), `plane` the raw 0-based ordinal.
- **Event** `anchor`: `{"event":"anchor","change":"set"|"cleared","plane":N,
  "name":"mail","x":..,"y":..}` (one per set/clear; `cleared` carries the
  point it had). New `atlas_ipc::Event::Anchor { plane: u64, name: String,
  x: i32, y: i32, change: String }` + an `AnchorInfo { plane: u64, name:
  String, x: i32, y: i32 }` for the query (`plane` is the raw `PlaneId`
  ordinal, `u64` to match `Event::Plane`/`active_plane`).
- **No snapshot field** — anchors are config-ish per-plane state, not a
  transient mode (tags aren't in the snapshot either; gather/summon/overview
  are, because they're modes). `query anchors` + the event stream suffice.

## 7. Testing

- **atlas-layout (pure):** `viewport_center` returns viewport+visible/2;
  `center_on(p)` sets viewport so `viewport_center()` returns ~`p`
  (round-trip); both correct at zoom ≠ 1 (set zoom 0.5, assert the centered
  viewport accounts for the doubled visible region); no clamping (a far
  point pans there).
- **anchors.rs (pure):** `anchors_vec` flattens multiple planes' maps,
  sorted by (plane, name); empty planes contribute nothing.
- **config.rs:** an `anchors { "mail" x=4000 y=0 }` block parses into
  `Config.anchors`; a missing `x`/`y` is an error; a non-integer coord is an
  error; a duplicate name is an error; the default config has no active
  anchors. `parse_action` round-trips `anchor-set:mail` /
  `anchor-jump:mail` / `anchor-clear:mail`, trims whitespace, rejects empty.
- **atlas-ipc:** round-trip the `anchor` event and the `AnchorInfo` query
  shape.
- **Manual (acceptance — the shell glue):**
  1. Pan somewhere, `anchor-set:a` (bind or `atlasctl action anchor-set:a`);
     pan away; `anchor-jump:a` → the viewport re-centers on the saved spot.
  2. `query anchors | jq` shows `{plane:0, name:"a", x, y}`; `subscribe`
     shows an `anchor set` event, and an `anchor cleared` on
     `anchor-clear:a`.
  3. Set the same name again at a new spot → it moves (overwrite).
  4. `anchor-jump:nope` (unknown) → no-op, trace `anchor jump nope ->
     unknown`.
  5. Set anchors at two zoom levels (100% and 50%) and confirm jump lands on
     the same plane spot regardless of the zoom you jump from.
  6. Config `anchors { "mail" x=4000 y=0 }` → on startup, `anchor-jump:mail`
     on plane 1 centers there; live-edit the coord + reload → jump uses the
     new coord.
  7. Set an anchor on plane 2, switch to plane 1, jump the same name → no-op
     (per-plane; plane 1 doesn't have it); switch back to plane 2 → it works.
  8. While in overview, an anchor verb is inert (overview suppresses it);
     exit overview, the verb works again.

## 8. Out of scope (later / other milestones)

- **Spawn-at-anchor** (deferred per the user) — revisit once anchors-as-
  bookmarks are in use; the float-at-anchor vs pan-then-spawn semantics need
  real-world input. Will reuse the M4-rules `RuleMatcher` (an `anchor`
  rules action) when it lands.
- **Per-plane config declaration** (config anchors for planes other than 1).
- **Global / cross-plane anchors** (a name → (plane, point); jump switches
  planes).
- **Anchor labels in the overview** — needs text rendering (a later
  eye-candy/docs pass), as the roadmap notes.
- **Session persistence** of dynamically-set anchors (writing them back
  somewhere) — a broader state-persistence feature.
- A raw **top-left "jump"** variant — jump centers; YAGNI otherwise.
- The crate-wide single-argument KDL guard (separate config-hardening pass).
