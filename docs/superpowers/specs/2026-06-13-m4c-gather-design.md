# M4c — Gather: design

**Date:** 2026-06-13 · **Status:** proposed (user delegated; OPEN items
flagged).

## Scope of the M4 decomposition

Core-spec §2 pairs two scratchpad verbs over a tag: **gather** (temporary
tiled view of the tag's windows) and **summon** (floating overlay). They
share a "borrow windows by tag, restore on dismiss" core but differ enough
in *display* (view-replacement vs float-overlay) that one clean milestone
each is better. **M4c = gather** (this doc). **Summon → M4c-2.**
Materialize-gather-into-a-real-plane, `scratchpad = true` config sugar, and
a default-scratchpad-tag bind are all deferred (noted at the end).

Updated: M4a planes ✅ · M4b tags ✅ · **M4c gather (this)** · M4c-2 summon ·
M4d global overview · M4-rules window rules.

## 1. Model

Gather shows every window carrying a tag in a temporary tiled view, on the
current output, **without moving anything** — dismissing restores the prior
view and the windows' homes are never touched (core-spec §2). The clean way
to get this for free (with full focus/move/resize machinery) is a
**transient `Layout`** that *adopts* the tag's windows by id:

- `AtlasState.gather: Option<Gather>` where
  `Gather { tag: String, layout: Layout }`.
- `active_layout()` / `active_layout_mut()` become **view-aware**: return
  `gather.layout` when `Some`, else the active plane's layout (today's
  behavior). Every existing input/render/sync caller then follows into the
  gather view automatically (focus, move, resize, zoom, pan, tab, seams all
  operate on the gathered windows).
- A window's id can be in BOTH its home plane's tree and the gather layout
  — harmless, because `Layout` holds *ids*, not windows, and only ONE
  layout is the active view at a time. The home plane is non-active while
  gathering, so its windows are unmapped; the gather layout's placements
  are what `sync_layout` maps. On dismiss the transient layout is dropped
  and the home planes map their windows back at their untouched positions.
- The gather layout **never allocates ids** (it only `adopt_window`s
  existing ones — spawn is routed away, §3), so its id-base is irrelevant;
  build it with the output size.

## 2. Verbs

Bindable + IPC-invocable, parsed like `tag-toggle:<name>`:

- `gather-toggle:<tag>` — if not gathering → gather `<tag>`; if gathering
  the SAME tag → dismiss; if gathering a DIFFERENT tag → re-gather the new
  one. **No-op (with a trace/log line) if no window carries the tag** —
  don't enter an empty view.
- `gather-dismiss` (no arg) — exit any active gather; no-op if not
  gathering.

On gather-enter: collect `window_tags` ids carrying the tag, build the
transient layout, adopt each as a column (focus the first), **clear
fullscreen**, sync. On dismiss: drop the gather, **clear fullscreen**, sync
(back to the active plane and its own focus).

Default binds: **none** (tags are user-specific, same call as M4b) — a
commented DEFAULT_CONFIG example only (`// "Mod+F2" "gather-toggle:work"`).

## 3. Interactions / edge cases (where bugs hide)

- **Spawn while gathering** must NOT land in the throwaway gather layout
  (it'd vanish on dismiss). Add `active_plane_layout_mut()` (always the
  real active plane, ignoring gather); `new_toplevel` uses it for the
  insert and records `window_plane[id] = self.active` (the real plane).
  The new window appears on its home plane when you dismiss. (The
  view-aware `active_layout_mut()` is for input/render only.)
- **Close while gathering**: `toplevel_destroyed` already routes removal to
  the home plane via `window_plane`; ALSO remove the id from
  `gather.layout` if present (else it'd place a dead window). Drop
  `window_tags[id]` as today.
- **Plane verbs while gathering** (next/prev/create/switch/move/close):
  **dismiss gather first**, then act — switching planes exits the gather
  view. (Keeps `self.active` meaningful and avoids a view that disagrees
  with the active plane.)
- **Fullscreen**: cleared on gather enter and dismiss (avoids a fullscreen
  pointer into a discarded transient layout). Within a gather you can still
  fullscreen a gathered window; it clears on dismiss.
- **Tagging while gathering** (`tag-toggle` etc. on the focused gathered
  window): operates on the real window by id (tags are id-keyed, §M4b) —
  works, but removing the gather's tag from a window doesn't pull it out of
  the current view (the view is a snapshot taken at enter; re-toggle gather
  to refresh). Acceptable; documented.
- **Config reload / live changes**: gather is session state, untouched by
  reload.

## 4. IPC

- Snapshot gains `gather: Option<String>` (the active gather tag, or null) —
  bars learn the scratchpad state on connect.
- `query gather` → `{tag}` or `null`.
- New event `{"event":"gather","tag":"work","change":"enter"|"dismiss"}`
  (on dismiss the `tag` is the one being left).
- `active_plane` in the snapshot/`query` stays the underlying real plane
  while gathering (you're "on" it, viewing a gather). `query planes`
  still lists real planes only — the gather is not a plane.
- Verbs IPC-invocable for free. Trace logs `gather enter "work" (n windows)`
  / `gather dismiss "work"`.

## 5. Testing

- atlas-layout: nothing new (adopt_window already tested; gather builds on
  it).
- atlaswm: a pure-ish `gather_ids(window_tags, tag) -> Vec<WindowId>`
  collector (sorted, deterministic) — unit-tested on a map. Verb parsing
  (`gather-toggle:work`, `gather-dismiss`, empty-name rejection). The
  view-routing (active_layout vs active_plane) and the dual-presence edge
  cases are compositor-side → acceptance.
- atlas-ipc: round-trips for the `gather` snapshot field and the `gather`
  event.
- Acceptance: tag windows on different planes, `gather-toggle:<tag>` shows
  them all tiled on one view; focus/resize/move work within it; dismiss
  restores every plane untouched (windows back home, sizes intact); spawn
  while gathered lands on the real plane (visible on dismiss); close a
  gathered window (gone from the view AND its home); a plane verb dismisses
  the gather; `atlasctl query gather` + the subscribe `gather` events;
  toggling the same tag dismisses, a different tag re-gathers.

## Out of scope (later)

- **Summon** (floating overlay over the current view) — M4c-2.
- **Materialize** a gather into a real plane (persist the arrangement).
- `scratchpad = true` tag config sugar + a default-scratchpad bare-keybind.
- Dismiss-to-focused-window's-home (an overview-style "jump", M4d).
- Gather across a *subset* of planes, or gather-of-multiple-tags.
