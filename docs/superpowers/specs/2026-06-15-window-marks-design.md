# Window marks — design (Spec A of the window-navigation pair)

**Status:** approved (brainstorm 2026-06-15), pending spec review.

**Context:** Part of the "window marks + jump-to-window" idea. Decomposed into
two cycles: **Spec A (this doc) — window marks** (no rendering), and **Spec B —
text rendering + jump-to-window label overlay** (built next, reuses the
`focus_window` primitive defined here). The user chose to build both; A ships
first.

## Goal

vim-style marks on *windows*: bind a key to record the focused window, and a key
to jump back to it (switching plane + centering the view). Two scopes via name
case — **local** (per-plane: the same name is a different window on each plane)
and **global** (one session-wide table; jump from anywhere, follows the window
across planes).

This is the window analog of **plane-anchors** (named *viewport* bookmarks) and
mirrors that feature's shape: named verbs, `verb_arg` parsing, per-plane storage,
`query`/event IPC, no default binds. Marks differ in two ways: they point at a
*window id* (not a coordinate), so they are **runtime-only** (no config seeding —
window identity isn't stable across sessions), and they have the global scope.

## Scope rule (name case)

A mark name is **global** iff it contains at least one letter and *all* its
letters are uppercase; otherwise it is **local**. Pure helper:

```rust
// in atlaswm/src/marks.rs
pub fn mark_is_global(name: &str) -> bool {
    name.chars().any(|c| c.is_uppercase()) && !name.chars().any(|c| c.is_lowercase())
}
```

Examples: `a`,`work`,`1`,`Work` → local; `A`,`WORK` → global. (Single letters via
a submap are the expected binding; `Shift` gives the uppercase = global variant.)

## Verbs

Bindable + `atlasctl action`, parsed via the existing `verb_arg` (trimmed,
non-empty), like the anchor verbs:

| Verb | Effect |
|---|---|
| `mark-set:<name>` | record the focused window under `name` in its scope's table (overwrites) |
| `mark-jump:<name>` | look up `name` → `focus_window(id)` |
| `mark-clear:<name>` | drop `name` from its scope's table |

No default binds. A commented `marks` submap example goes in `DEFAULT_CONFIG` +
`docs/config-reference.md` (drift test stays green), e.g. a set-submap
(`a` → `mark-set:a`) and a jump-submap (`a` → `mark-jump:a`).

## Storage

- **Local:** per-plane `Plane.marks: BTreeMap<String, WindowId>` (mirrors
  `Plane.anchors`).
- **Global:** `AtlasState.global_marks: BTreeMap<String, WindowId>`.

`mark-set`/`mark-jump`/`mark-clear` pick the table by `mark_is_global(name)`:
global → `global_marks`; local → the **active** plane's `marks`.

## The `focus_window(id)` primitive (shared with Spec B)

New `AtlasState::focus_window(id: WindowId)` — the single "go to this window"
action, also used by the label overlay's landing in Spec B:

1. Resolve the window's home plane via `window_plane[id]`; unknown id → no-op.
2. If that plane isn't active, switch to it (the existing plane-switch path,
   which emits the `plane switch` event).
3. Set that plane's layout focus to `id`.
4. Center the viewport on the window's rect center (`Viewport::center_on` with
   `rect_of(id)`'s center — the same centering anchors use).
5. `sync_layout()`.

Edge cases: a float/fullscreen/tabbed target still has a `rect_of` on its plane,
so centering works; a window with no rect (e.g. a hidden tab) falls back to
plane-switch + focus without centering.

## Behaviours & lifecycle

- **mark-set** overwrites silently (re-set moves the mark); one `set` event.
- **mark-jump** on a missing/stale name (window closed, or local name absent on
  this plane) is a logged no-op.
- **Auto-clear on close:** `remove_managed_window` drops the id from
  `global_marks` and every plane's `marks` (like tags). No per-mark close event
  — the `window closed` event covers it; a bar re-queries.
- **Runtime-only:** no config seeding.

## Overview interaction

- `mark-jump` **works in overview** — it's a navigation action, so it exits
  overview to the target (added to the overview guard's allow-list alongside the
  existing exit verbs).
- `mark-set` / `mark-clear` are **inert in overview** (no unambiguous focused
  window there), consistent with how anchor verbs are guarded.

## IPC

- `query marks` → `[{scope, name, window, plane}]`: `scope` is `"global"`/
  `"local"`; `window` is the raw id; `plane` is the owning plane for local marks
  and the window's *current* home plane for global marks (so a bar knows where a
  jump lands). Aggregated by a pure `marks::marks_vec(...)` helper (mirrors
  `anchors::anchors_vec`).
- `mark` event: `{change: "set"|"cleared", scope, name}` on set/clear (mirrors
  the `anchor` event).
- `focus-window:<id>` action — exposes `focus_window` over IPC (`atlasctl action
  focus-window:42`). Useful generally and the primitive an external window-picker
  would call. Parsed like `plane-switch:` (a numeric id).

## Trace

When `debug.trace` is on: `mark set <scope> <name> -> <id>`, `mark jump <scope>
<name> -> <id|miss>`, `mark clear <scope> <name>`, `focus-window <id>`.

## Testing

- **Pure (unit):** `mark_is_global` across the example cases; `marks_vec`
  aggregation (global + two planes' locals → expected rows); config parse
  round-trip for `mark-set:`/`mark-jump:`/`mark-clear:`/`focus-window:` →
  the right `KeyAction`; `focus-window:abc`/`focus-window:` rejected.
- **Shell (display-gated, user-confirmed):** set a local `a` on two planes →
  jump lands on the right window per plane; a global `A` jumps across planes +
  centers; auto-clear on close; jump-from-overview exits + lands; `query marks`
  shape.
- Gate: build + clippy + workspace tests; no `cargo fmt`.

## Out of scope (here)

- The jump-to-window **label overlay** and **text rendering** — Spec B.
- Config-declared marks; window-rule auto-marking (rules engine).
- Back/forward jump history (a possible later nicety).
