# M4a — Multiple planes: design

**Date:** 2026-06-13 · **Status:** proposed (user delegated implementation
while away — decisions below are my best-judgment defaults; the ones
flagged **OPEN** are worth the user's confirmation on return).

## M4 decomposition

The core spec's M4 ("tags: gather/summon, scratchpads, global overview")
spans several subsystems. Like M3, split into shippable sub-milestones,
each built on the last:

- **M4a — Multiple planes (this doc):** a pool of planes; one active
  plane shown in the single viewport; create/switch/move-window;
  spawn on the active plane; IPC. The foundation everything else needs.
- **M4b — Tags:** free-form labels on windows, orthogonal to planes;
  window-rule auto-tagging; query/IPC. (Needs nothing from gather yet.)
- **M4c — Gather / Summon:** the two scratchpad verbs over a tag
  (temporary tiled view / floating overlay), `scratchpad = true` sugar.
- **M4d — Global overview:** all planes as live mini-canvases past
  fit-plane; click to jump, drag windows between planes. Builds on
  M4a's pool + the M3e zoom/render path.

This doc is M4a only.

## 1. Model

Today: `AtlasState.layout: Layout` — one plane. M4a turns that into a
**pool**.

- **`PlaneId(u64)`** — stable id, allocated by a shell counter, never
  reused (so a destroyed-then-recreated plane is a distinct id; no
  index aliasing).
- **`Plane { id: PlaneId, layout: Layout, name: Option<String> }`** —
  in the shell (atlaswm), not the layout crate.
- **Pool** in `AtlasState`: an ordered `Vec<Plane>` plus `active:
  PlaneId`. Ordered so "next/prev plane" and numbering are stable;
  keyed lookups go by `PlaneId`. There is always ≥ 1 plane (the pool
  is never empty; closing the last plane's last window leaves an empty
  plane, it is not destroyed).
- **Active plane** = the one the single output's viewport shows.
  `AtlasState` gets `active_layout(&self) -> &Layout` /
  `active_layout_mut(&mut self) -> &mut Layout` accessors; the wide
  mechanical change is replacing `self.layout` with these throughout
  state/input/winit/ipc/handlers.

### Window identity (the crux)

Multiple `Layout`s must produce globally-unique `WindowId`s (the shell's
`windows: Vec<(WindowId, Window)>`, IPC, and the trace all assume a flat
unique id space). Chosen approach: **disjoint id-bases**.

- `Layout::new(size)` stays = `Layout::with_id_base(size, 0)`.
- New `Layout::with_id_base(size, base: u64)`: the plane allocates ids
  `base + 0, base + 1, …`.
- The shell assigns each new plane a base from a monotonic counter
  stepped by a large stride: `base = plane_ordinal * ID_STRIDE` with
  `ID_STRIDE = 1 << 40` (2^40 windows per plane, 2^24 planes before
  u64 pressure — ample; the counter is the *creation* ordinal, never
  reused, so bases never overlap even across destroy/recreate).
- **Consequence: zero layout-crate test churn** — single-plane tests
  use base 0 and get ids 0, 1, 2… exactly as today. Only `new`'s body
  and the one new constructor change in the crate.
- The shell does NOT decode the plane from id bits (bases are creation
  ordinals, not pool indices — decoding would break on reorder). The
  shell keeps an explicit `WindowId → PlaneId` map (`window_plane:
  HashMap<WindowId, PlaneId>`) for routing a window to its plane
  (close, focus-elsewhere, future move-to-plane). Ids stay opaque
  handles over IPC.

### Per-plane viewport (**OPEN** — reinterprets the spec slightly)

The core spec says the viewport (plane, center, zoom) is owned by the
*output*. With one output, the natural single-output behavior is that
**each plane remembers its own viewport + zoom** and switching restores
it — which is exactly what `Layout` already stores (`viewport`, `zoom`
per Layout). So M4a keeps viewport+zoom per-plane (free), and the
output simply shows the active plane's stored view. When multi-output
lands (M5) an output's viewport becomes `(which PlaneId, + that plane's
remembered view)`. Flagging because it moves viewport ownership from
output to plane vs the letter of §3; the feel (return to a plane where
you left it) is the WM-intuitive choice.

## 2. Verbs, binds, config

New `Action`s (bindable + IPC-invocable, one-Action-enum rule):

- `plane-next` / `plane-prev` — cycle the active plane through the pool
  order (wraps).
- `plane-create` — append a fresh empty plane and switch to it.
- `plane-switch:<n>` — switch to the n-th plane in pool order
  (1-based); if it doesn't exist yet, create planes up to n (niri/sway
  dynamic-workspace feel). Parsed like `submap:<name>`.
- `window-to-plane-next` / `window-to-plane-prev` — move the focused
  window to the adjacent plane (and follow it). Moving = re-home: pull
  the window out of the current plane's Layout, insert as a new column
  on the target plane.
- `plane-close` — destroy the active plane IF empty; no-op otherwise
  (a non-empty plane is never silently destroyed; its windows would be
  orphaned). With > 1 plane, switch to a neighbor first.

Default binds (**OPEN** — azerty-aware): the user runs **azerty/fr**
where top-row digits are shifted, so `Mod+1..9` is awkward. Default to a
**`planes` submap** (the established pattern — `pan`, `resize`), entered
by `Mod+o` ("overview-ish"; Mod+p is free too — pick on confirmation):

```kdl
binds {
    // … existing …
    "Mod+o" "submap:planes"
}
submaps {
    planes {
        "l" "plane-next"
        "h" "plane-prev"
        "n" "plane-create"
        "Shift+l" "window-to-plane-next"
        "Shift+h" "window-to-plane-prev"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
}
```

Plus two direct quick-switch binds outside the submap for muscle memory
(`Mod+Tab` is taken by tab-cycle; use `Mod+period`/`Mod+comma` — both
unshifted-reachable enough, and easily rebindable): `"Mod+period"
"plane-next"`, `"Mod+comma" "plane-prev"`. The full keybinding redesign
is still deferred to its own pass (roadmap); these are working defaults.

No new config *scalars* in M4a (planes are created at runtime, not
declared). Named/declared planes and anchors arrive with the
window-rules / anchors work.

## 3. Spawn, focus, close routing

- **Spawn** targets the **active** plane's Layout (today's behavior,
  now plane-scoped). The shell records the new id in `window_plane`.
- **Close / destroy** (`toplevel_destroyed`): look up the window's
  plane via `window_plane`, remove from that Layout, drop the map
  entry. Focus only changes if the closed window was focused on the
  *active* plane.
- **Focus is global but lives per-plane:** each Layout has its own
  `focus`. The "globally focused window" = the active plane's focused
  window. Switching planes changes which plane's focus is the global
  one; the keyboard focus follows. (Cross-plane directional focus is
  out of scope — planes are switched explicitly, not walked into.)
- **sync_layout** operates on the active plane only: it maps the active
  plane's windows into the Space and unmaps everything else.
  Non-active planes' windows are unmapped (not destroyed) — their
  client buffers idle until the plane is shown again. Frame callbacks
  go only to mapped (active-plane) windows.

## 4. IPC

- `query planes` → `[{id, name, active, window_count, focused_window}]`
  in pool order (new `PlaneInfo` type in `atlas-ipc`).
- `query windows` gains a `plane` field (the window's PlaneId raw) so a
  bar/script can group windows by plane.
- New events on the stream: `{"event":"plane","change":"switch","id":N}`
  on active-plane change, `"created"` / `"closed"` with the id. The
  snapshot event gains `active_plane`.
- All the new actions are IPC-invocable for free (they go through
  `parse_action`).
- Trace logs plane verbs (`plane switch -> id N (k of m)`).

## 5. Testing

- atlas-layout: the only crate change is `with_id_base` + base-aware
  `alloc_id`; add a test that two Layouts with bases 0 and `1<<40`
  produce disjoint ids, and that base-0 reproduces today's sequence
  (guards the zero-churn claim).
- atlaswm: pool operations are shell-side and mostly need a live
  compositor — unit-test what's pure (the `PlaneInfo`/event builders,
  pool next/prev index math extracted as a pure helper, `plane-switch:n`
  parsing). The rest is the acceptance checklist.
- Acceptance: create planes, switch (submap + quick binds + `plane-switch:2`
  autocreate), spawn lands on the active plane, switching shows the
  right windows and restores each plane's viewport/zoom, move-window-to
  -plane-next carries the window and follows, close-empty-plane,
  `atlasctl query planes | jq`, `atlasctl subscribe` shows plane events,
  two planes' windows don't bleed into each other, ids stay unique
  across planes (`query windows` plane field).

## Out of scope (M4b+)

- Tags, gather/summon, scratchpads (M4b/M4c).
- Global overview / multi-plane render (M4d).
- Declared/named planes in config, plane anchors (window-rules / anchors
  work).
- Multi-output viewports (M5).
- Cross-plane directional focus / drag-window-between-planes (overview).
