# Disconnected groups (free placement) — design

**Status:** approved (brainstorm 2026-06-15), pending spec review.

**Context:** Idea #3 of the user's feature list, and the prerequisite for idea
#1 (tag/move a *connected group*) — which was paused because, in today's packed
sheet, every tiled window is contiguous (one connected cluster per plane). This
spec lets a plane hold **multiple disconnected tiled clusters ("groups")** at
arbitrary plane positions, created by spawning into empty space. After it lands,
a "connected group" is exactly one `Group`, so #1 becomes group-tag / group-move.

## Goal

`spawn-new-group` starts a fresh tiled cluster at the current viewport position,
disconnected from the existing one(s); a plane can hold several. Each group is a
normal packed grid internally (all existing column/row/cell/split/tab/resize
behavior). `group-next`/`group-prev` move focus between groups.

## Model (`atlas-layout`)

Today `Layout` is a single packed grid (`rows: Vec<Row>` laid from `(0,0)`). New
model:

```text
Group  = { origin: Point, rows: Vec<Row> }   // today's grid, laid from `origin`
Layout = { groups: Vec<Group>, focus: Option<WindowId>,
           reference_size: Size, next_id: u64, floating: Vec<(WindowId, Rect)> }
```

- **`placements()`** iterates every group, accumulating each group's
  rows/columns from `group.origin` (instead of `(0,0)`) — so a group's windows
  land at `origin + (packed offset)`. Floats stay plane-level (unchanged).
- **`find(id)`** returns `(group_index, r, c, i)`.
- **Every tiling op acts on the focused window's group.** `insert_*`,
  `remove_window`, `focus_dir`, the resize verbs, `move_window_dir`, splits,
  tabs, width/height ratios — each first resolves the focused group, then runs
  today's logic *within* that group. Moves/focus that hit a group edge stay in
  the group (no auto cross-group; that's `group-next`).
- **Focus + groups:** `Layout.focus` remains a single `WindowId` (a tiled window
  in some group, or a float). Each group remembers its most-recently-focused
  window so `group-next`/`group-prev` can restore it (exact field layout is an
  implementation detail for the plan; the *behavior* is "switching groups
  returns you to where you were in that group").

**Behavior-neutral baseline:** with exactly one group at origin `(0,0)`, all of
the above reduces to today's single-grid behavior — the existing ~146
`atlas-layout` tests are the gate for the refactor.

## Creation

A new `InsertMode::NewGroup { origin: Point }` (origin in plane coords). The
`spawn-new-group` bind sets the next spawn's insert mode to `NewGroup` with
`origin = the active output's viewport top-left` (the viewport pan point), then
spawns. When the window maps, `map_window` adds a new `Group { origin, … }`
holding that one window and focuses it. All other spawn modes are unchanged
(they append to the focused group).

Group placement is **as-spawned** (anchored at the viewport top-left). Groups
**may overlap** — you place them by panning to empty space first, so overlap is
a user-driven edge case; the focused group renders on top (z-order by active).
No auto free-space search, no post-creation group repositioning (future).

## Navigation

- `focus-left/down/up/right` operate **within** the focused group (today's
  `focus_dir`, scoped to that group; a group edge is a no-op).
- `group-next` / `group-prev` cycle the groups in creation order, set focus to
  the target group's remembered window, and the shell `scroll_to_focus`es so the
  viewport lands on it. No-op with 0–1 groups.

## Lifecycle

Closing a group's last window removes the group (drop it from `groups`). A plane
with zero groups is empty (focus `None`), exactly like today's empty plane. The
existing close-edge settle + `scroll_to_focus` use the union `content_bbox`
(which already spans all groups via `placements()`).

## Interactions (mostly free via `placements()`)

Because `placements()` / `content_bbox()` span all groups, these keep working
with no special-casing:

- **Overview** — a plane's mini-canvas bbox now covers all its groups; the grid
  renders them scaled together.
- **Close-edge settle** (`settle_to_content`) — clamps to the union bbox.
- **gather / summon** — borrow windows by tag regardless of group.
- **`sync_layout`** — maps every window from every group.
- **resize / splits / tabs / move / width-height ratios** — act within the
  focused group (today's logic, group-scoped).
- **Floats / fullscreen / marks / jump-to-window** — window-id based, unaffected
  (jump-to-window labels all viewport-visible windows across groups).

## Shell wiring

- `KeyAction::SpawnNewGroup` → sets `next_insert = NewGroup{origin = viewport
  pan}` then spawns (mirrors the existing `Spawn { mode }` path).
- `KeyAction::GroupNext` / `GroupPrev` → `Layout::group_next/prev` + `scroll_to_focus`.
- Config verbs `spawn-new-group`, `group-next`, `group-prev`; commented
  DEFAULT_CONFIG examples (no default binds, like other recent verbs).
- The map path passes the plane-coord origin into `map_window` for the
  `NewGroup` mode (the viewport pan point captured at spawn time, like the
  existing spawn snapshot).

## IPC

None for v1 — groups are intra-plane structure a bar rarely needs. (`query
windows` geometry already reflects each window's group position via
`placements()`.) A `query groups` / group ids could be added later if needed.

## Testing

- **atlas-layout (TDD, the bulk):** `placements` offsets a group by its origin;
  `find` returns the right group; insert/remove/focus_dir/resize/move/tabs act
  within the focused group and leave other groups untouched; `group_next/prev`
  cycle + restore focus; empty-group removal; **the existing ~146 tests stay
  green through the behavior-neutral refactor** (one group at origin 0,0).
- **shell:** `spawn-new-group` creates a group at the viewport (display-gated for
  feel); `group-next/prev` + scroll; config parse round-trips for the verbs.
- Gate per phase: build + clippy + workspace tests; no `cargo fmt`.

## Out of scope (future cycles)

- Moving windows **between** groups (merge / eject-into-group) — and **idea #1**
  (group-tag + bulk-move a Group to another plane) is the immediate follow-up
  this unblocks.
- Repositioning / moving a group after creation; auto free-space placement
  (overlap avoidance); geometric cross-group directional focus.
- Per-group IPC.

## Build order (for the plan — a phased milestone, like M4/M5)

1. **Behavior-neutral multi-group model** in `atlas-layout`: introduce `Group`,
   `Layout.groups`, route every op to the focused group, offset `placements` by
   origin. One group at `(0,0)` = today; the existing tests are the gate.
   (Highest-risk phase.)
2. **spawn-new-group** + `InsertMode::NewGroup{origin}` + group lifecycle
   (creation at a given origin, empty-group removal).
3. **group-next/prev** navigation (+ shell `scroll_to_focus`).
4. **Shell wiring + verifs**: the verbs, viewport-origin capture at spawn,
   DEFAULT_CONFIG/config-reference, and confirming overview/settle/gather/summon
   behave across groups.
