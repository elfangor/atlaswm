# M4c-2 — Summon: design

**Date:** 2026-06-13 · **Status:** proposed (user delegated; OPEN items
flagged).

The second scratchpad verb over a tag (core-spec §2): **summon** overlays
the tag's windows as floating on top of the current view; summon again to
hide (Hyprland special-workspace feel). Pairs with M4c **gather** (which
*replaced* the view with a tiled arrangement).

## 1. Model — the easy half of gather

Where gather built a transient replacement `Layout`, summon needs no view
replacement and **no new render path**: it temporarily adds the tag's
windows as **floats on the active plane**. Floats already render above the
tiled sheet and are fully interactive (move/resize via existing machinery),
so summon is mostly bookkeeping:

- `AtlasState.summon: Option<Summon>` where
  `Summon { tag: String, ids: Vec<WindowId> }` — the active tag and the
  exact ids currently floated onto the active plane (for a clean dismiss).
- **Borrowed, not moved**: a summoned window stays in its home plane's tree
  (that plane is non-active → unmapped); while summoned it ALSO sits in the
  active plane's float list, so it's mapped once, floating over the active
  plane. Dismiss removes those floats from the active plane — the window is
  then only in its home again. Homes are never mutated.
- **Exclusion rule:** summon floats only the tag's windows whose home is
  **NOT the active plane** (`window_plane[id] != self.active`). A tagged
  window already on the active plane is already visible (tiled) — summon
  *complements* it: local tagged windows stay tiled, remote ones float in,
  together you see the whole tag. (Avoids a window being both tiled and
  floated = double-mapped.) **OPEN:** the alternative "lift local tiled
  ones into floats too" is more disruptive; exclusion chosen.
- **Mutually exclusive with gather** — only one scratchpad view at a time.
  `summon-toggle` dismisses any gather first; `gather-toggle` dismisses any
  summon first.

## 2. New layout-crate surface (small)

- `Layout::add_float(id: WindowId, rect: Rect)` — insert a foreign id into
  the float list at `rect` and focus it (mirror of `adopt_window`, but
  floating). Never allocates. `remove_window` already drops a float, so
  dismiss reuses it.
- `Layout::visible_size()` made `pub` (overlay geometry needs the
  zoom-aware visible rect; it's already the right value, just visibility).

## 3. Overlay geometry

A pure shell helper `summon_rects(viewport: Point, visible: Size, n) ->
Vec<Rect>` (in `summon.rs`, tested): each float sized to ~3/5 of the
visible rect, centered, cascaded by a fixed step (e.g. +40,+40 per window,
wrapping so they stay on-screen). Plane coordinates (viewport-anchored).
Refinable later by the `scratchpad` config sugar (default geometry).

## 4. Verbs

Bindable + IPC-invocable, parsed like `gather-toggle:<tag>`:

- `summon-toggle:<tag>` — same tag → dismiss; different (or none) →
  dismiss any other scratchpad, collect the tag's non-active-plane
  windows, `add_float` each at its cascade rect, **clear fullscreen**,
  record `Summon { tag, ids }`, sync. **No-op (logged) if the tag has no
  off-plane windows.**
- `summon-dismiss` (no arg) — for each `summon.ids`, `remove_window` it
  from the active plane; clear the state; clear fullscreen; sync.

Default binds: **none** (tag-specific, like gather) — commented
DEFAULT_CONFIG example.

## 5. Edge cases

- **Spawn while summoned**: normal — a new tiled window on the active plane,
  coexisting with the summoned floats. No special handling.
- **Close a summoned window**: `toplevel_destroyed` routes removal to the
  home plane (window_plane) as usual; ALSO, if it's in `summon.ids`, remove
  it from the active plane's floats (it was added there) and drop it from
  `summon.ids`. If `summon.ids` becomes empty → auto-dismiss (no empty
  scratchpad, mirroring gather).
- **Plane verbs** (next/prev/create/switch/move/close): dismiss any
  scratchpad first (a shared `dismiss_scratchpads()` = gather + summon),
  then act. (Summon floats live on the active plane; switching would strand
  them.)
- **Fullscreen**: cleared on summon enter and dismiss (a summoned float
  fullscreened then dismissed must not dangle).
- **Tagging while summoned**: id-keyed (M4b), works; doesn't re-collect the
  live summon (snapshot at enter; re-toggle to refresh).
- **Zoom/pan while summoned**: floats pan with the plane (existing
  behavior); the overlay rects were placed in the visible region at summon
  time.

## 6. IPC

- Snapshot gains `summon: Option<String>` (active summon tag) AFTER
  `gather`. `query summon` → tag or null.
- Event `{"event":"summon","tag":"comms","change":"enter"|"dismiss"}`.
- `active_plane` stays the real plane (you summon *onto* it).
- Trace: `summon enter "comms" (n floats)` / `summon dismiss "comms"`.

## 7. Testing

- atlas-layout: `add_float` test (foreign id appears as a float, focused,
  next alloc unperturbed; `remove_window` drops it).
- atlaswm: `summon_rects` pure geometry test (n rects, sized/cascaded,
  on-screen); verb parsing. The float-add/remove + exclusion + edge cases
  are compositor-side → acceptance.
- atlas-ipc: round-trips for the `summon` snapshot field + `summon` event.
- Acceptance: tag windows on other planes `comms`; `summon-toggle:comms`
  floats them over the current plane; move/resize them; `summon-dismiss`
  (or same tag) removes them, homes intact; a tagged window ON the active
  plane is NOT re-floated (stays tiled); summon then gather the same tag —
  gather dismisses the summon; close a summoned float (gone everywhere,
  auto-dismiss when last); a plane verb dismisses the summon; `atlasctl
  query summon` + subscribe `summon` events.

## Out of scope (later)

- `scratchpad = true` tag config sugar (picks summon vs gather for a bare
  keybind + sets default overlay geometry).
- Lifting active-plane tiled windows into the summon overlay.
- A combined "scratchpad-dismiss" verb (plane verbs already dismiss both).
- Animated slide-in (M6 eye-candy).
