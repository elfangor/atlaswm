# Group move + group tag — design

**Date:** 2026-06-15
**Status:** approved (brainstorm), pending implementation
**Depends on:** disconnected-groups (`2026-06-15-disconnected-groups-design.md`)

## Goal

Make a *connected group* — one disconnected-groups `Group` (the active plane's
packed grid you're focused in) — a unit you can operate on as a whole:

1. **Bulk-move** the focused group to another plane, preserving its internal
   tiling, and follow it there.
2. **Tag the whole group** at once (the per-window tag verbs already let you tag
   a single window in a group; this is the group-wide companion).

"Temp-show a group on a plane" — the third capability from the original idea #1 —
needs **no new code**: once a group carries a tag, the existing
`gather-toggle:<tag>` (transient tiled borrow) and `summon-toggle:<tag>`
(floating overlay) already pull exactly those windows in front of you and snap
them home on dismiss. This spec therefore covers only the two new pieces.

## Background: groups vs tags (the two orthogonal axes)

- A **group** is a structural, spatial, persistent cluster on one plane. In the
  shipped model the *active* group is `Layout.rows` (laid from `active_origin`);
  inactive groups live in `Layout.others`. The focused window is always in the
  active group. Group identity is data-structure membership, **never** screen
  proximity — two groups can be panned so they visually touch/overlap yet stay
  separate structures.
- A **tag** is a flat label on a window, keyed by id
  (`AtlasState.window_tags: id → {names}`), independent of planes and groups. A
  window keeps its tags wherever it lives. Tagging windows across several
  groups/planes builds a cross-cutting working set; `gather`/`summon` give you a
  transient view of every window sharing a tag.

The two compose freely. `group-tag-*` is just a convenience that stamps one tag
across a whole group in a single keypress; the tag it writes is identical to one
written by the per-window verbs.

## Architecture decision: transfer the whole `Group`

Bulk-move **detaches the active `Group` from the source plane's `Layout` and
attaches it, intact, to the target's** — the `rows` tree moves wholesale, so the
internal arrangement (columns, splits, tabs) survives exactly. Window ids are
unchanged (disjoint per-plane id-bases keep them globally unique), so each
window's tags ride along for free.

Rejected alternative: re-adopting each window into the target one at a time
(`remove_window` + `adopt_window`). It reuses existing primitives but **flattens**
the cluster — every window becomes a plain fresh column — which defeats the goal.

## New atlas-layout API (pure, unit-tested)

`Group` is `pub(crate)`, so it cannot cross the crate boundary to the shell. The
transfer therefore moves through an **opaque token**:

```rust
/// A group lifted out of one Layout, to be attached to another. Opaque: the
/// shell holds it between detach and attach and only reads its window ids.
pub struct DetachedGroup(Group);

impl DetachedGroup {
    /// All window ids in the detached group (so the shell can re-home them in
    /// `window_plane` and trace), including hidden tab members.
    pub fn window_ids(&self) -> Vec<WindowId>;
}

impl Layout {
    /// Lift the active group out of this layout. Promotes the next inactive
    /// group (`others.remove(0)`) to active, restoring its focus; if there are
    /// no other groups, the plane is left empty (rows empty, focus None).
    /// Returns None when there is no tiled group (rows already empty).
    pub fn detach_active_group(&mut self) -> Option<DetachedGroup>;

    /// Attach a previously detached group, making it the active group at
    /// `origin`. Stashes the current active group into `others` first (if
    /// non-empty), mirroring `add_group`. Restores the detached group's focus.
    pub fn attach_group(&mut self, group: DetachedGroup, origin: Point);

    /// All window ids structurally in the ACTIVE group only (this layout's
    /// `rows`), including hidden tab members; excludes `others` and floats.
    /// For group-wide tagging.
    pub fn active_group_window_ids(&self) -> Vec<WindowId>;
}
```

The shell computes the landing origin from the existing `Layout::content_bbox()`
(which already unions every group's placements).

## Bulk-move (shell, `state.rs`)

Two public verbs resolve a destination plane, then share one private relocator:

- `move_focused_group_to_plane(forward: bool)` — next/prev. Resolves the
  destination exactly like `move_focused_to_plane`: wrap around the plane list,
  and if only one plane exists, create a neighbour first so there is somewhere
  to move to.
- `move_focused_group_to_plane_n(n: usize)` — absolute 1-based, via
  `ensure_plane(n)` (autocreates the gap, capped at `MAX_PLANES`).

Private `relocate_focused_group_to(dest: PlaneId)`:

1. `dismiss_scratchpads()` (gather/summon are mutually exclusive with plane ops).
2. If `dest == self.active` → no-op.
3. `let Some(detached) = self.active_layout_mut().detach_active_group() else
   return;` (no tiled group to move — e.g. focus is a float and `rows` is empty).
4. `let ids = detached.window_ids();` `let from = self.active;`
5. On the destination plane's layout: `origin = content_bbox().map(|b|
   Point { x: b.x + b.w, y: b.y }).unwrap_or(Point { x: 0, y: 0 })` — i.e.
   immediately right of existing content, or the origin on an empty plane.
   Then `attach_group(detached, origin)`.
6. Re-home every moved id: `window_plane.insert(id, dest)`.
7. Trace (when enabled): `group-to-plane <from.0>-><dest.0> ids=[..]`.
8. **Follow:** `switch_plane(dest)` then `scroll_to_focus()` — the moved group is
   the destination's active group with its focus restored, so the viewport
   settles onto it (off-screen-right is fine; the scroll lands it).

Tags need no handling — they are keyed by id and ids are unchanged.

### Bulk-move edge cases

- **Focus on a float:** the operation targets the active *tiled* group (`rows`).
  Floats are not part of a group and stay on the source plane. If `rows` is empty
  (only floats present), `detach_active_group` returns `None` → no-op.
- **Moving the only group off a plane:** the source plane is left empty (focus
  null), consistent with the shipped "closing the last window stays on the empty
  plane" rule. If the source had other groups, one is promoted to active.
- **Same plane / single plane:** `:n` of the current plane is a no-op; next/prev
  on a single plane creates a neighbour first.
- **Overview:** inert (the existing `handle_action` overview guard; these verbs
  are not in the overview allow-list — use overview-drag there).

## Group tag (shell, `state.rs`)

`group_tag(verb: TagVerb)` operates on `active_group_window_ids()`, reusing the
`crate::tags` helpers and the same trace + `Event::Tag` emission as the
per-window `tag_focused`, looped over the group:

- **Toggle(name):** group-aware. If *every* window in the group already has the
  tag → remove it from all; otherwise add it to all. Emits one `tag` event per
  window actually changed.
- **Add(name) / Remove(name):** force add/remove on each window; emit only for
  windows that changed.
- **Clear:** drop *all* tags from every window in the group; emit one `removed`
  per tag actually dropped.

No tiled windows in the active group → no-op (traced `group-tag -> no windows`).

## Verbs

| Verb | Action |
|------|--------|
| `group-to-plane-next` | bulk-move focused group to the next plane, follow |
| `group-to-plane-prev` | bulk-move focused group to the previous plane, follow |
| `group-to-plane:<n>` | bulk-move focused group to plane `n` (1-based, autocreate), follow |
| `group-tag-toggle:<name>` | toggle `<name>` across the whole focused group |
| `group-tag-add:<name>` | add `<name>` to every window in the focused group |
| `group-tag-remove:<name>` | remove `<name>` from every window in the focused group |
| `group-tag-clear` | strip all tags from every window in the focused group |

Parsing mirrors the existing arg verbs (`plane-switch:<n>`, `tag-toggle:<name>`)
via the shared `verb_arg` splitter: the `:` variants take a trimmed, non-empty
argument; `group-to-plane:<n>` parses a 1-based `usize` validated at parse time
(`1..=MAX_PLANES`); `group-to-plane-next/-prev` and `group-tag-clear` are
exact-match no-arg verbs. New `KeyAction` variants: `GroupToPlaneNext`,
`GroupToPlanePrev`, `GroupToPlane(usize)`, `GroupTagToggle(String)`,
`GroupTagAdd(String)`, `GroupTagRemove(String)`, `GroupTagClear`. No collision
with the existing `group-next`/`group-prev` (group switching) or `tag-*` verbs.

## IPC

No new IPC types.

- **Bulk-move** changes each moved window's `plane`, visible via `query windows`
  (same as overview-drag, which emits no dedicated event).
- **Group tag** emits the existing per-window `Event::Tag { id, tag, change }`,
  one per window per change — identical to manual tagging.

## Docs

Extend the commented `groups` submap example in `DEFAULT_CONFIG` (and the
byte-identical block in `docs/config-reference.md`, so the
`config_reference_doc_matches_default_config` drift test stays green) to pair the
new verbs with the existing group verbs, e.g.:

```kdl
// submaps { groups oneshot=#true {
//     "n" "spawn-new-group"; "l" "group-next"; "h" "group-prev";
//     "L" "group-to-plane-next"; "H" "group-to-plane-prev";
//     "t" "group-tag-toggle:work"
// } }
```

## Testing

- **atlas-layout (pure):**
  - `detach_active_group` returns the active group's windows; promotes
    `others[0]` to active when present; empties the plane when there are no
    others; returns `None` on an empty `rows`.
  - `attach_group` injects at the given origin, makes it active, stashes the
    prior active into `others`, restores the detached focus, preserves ids.
  - Detach-from-A / attach-to-B round-trip: B's `placements()` gain the moved
    ids offset by the origin; A no longer contains them; internal structure
    (a split/tab cell) is preserved.
  - `active_group_window_ids` lists only the active group's windows (including
    hidden tab members), excluding `others` and floats.
- **config parse tests** for every new verb (round-trip string → `KeyAction`),
  following the existing per-verb parse-test pattern; `group-to-plane:0` and an
  out-of-range `n` are rejected.
- The end-to-end move-and-follow feel and the group-tag-then-gather flow are
  **display-gated**, validated in daily use (consistent with the project's
  acceptance pattern).

## Non-goals / future

- Moving windows *between* groups, repositioning a group, geometric cross-group
  focus — out of scope (carried over from disconnected-groups). The design reads
  the live `rows` at call time and caches no group membership, so it stays
  forward-compatible if inter-group moves arrive later.
- A configurable gap between the moved group and existing target content: the
  group lands immediately to the right (touching). A visible gap can be tuned
  after the feel test if the adjacency reads as "merged".
- Bulk-move into the global overview / cross-plane drag of a whole group: the
  per-window overview-drag already exists; a group variant is a later add.
