# atlaswm core design

Date: 2026-06-11
Status: approved (brainstormed interactively; all decisions below were validated by the user)

## Vision

A Wayland compositor where each desktop is an **infinite 2D plane** and each
monitor is a free **viewport** panning across it. Tiling by default, floating
supported. Keyboard-complete *and* touchscreen-complete. Intuitive defaults,
deeply customizable.

## 1. Layout model

A **plane** is an infinite 2D canvas. Its tiled content (the "sheet") is a
continuous mosaic — windows tile edge to edge, no gaps — organized as:

```
Plane
└── Rows        vertical sequence — ripple: growing a row pushes rows below
    └── Columns horizontal sequence within a row — ripple: growing a column
                pushes later columns in that row (niri-style)
        └── Cells vertical stack inside a column — share: cell heights trade
                  space within the column, proportionally
            └── Container tree — recursive, i3-style: h-split / v-split /
                                 tabbed; children sized proportionally
                └── Windows
```

### Resize semantics

- **Width** changes ripple along X: the column widens and later columns in the
  row slide over. Nothing ever shrinks to make room — the plane absorbs growth.
- **Height** changes are local: cells share space within their column. Growing
  a whole row ripples along Y (rows below slide down).
- Inside cells, container children resize **proportionally** by default.

### Defaults and details

- Rows default to viewport height; columns to a preset fraction of viewport
  width (cyclable presets, like niri's width switcher). Both configurable.
- **Tabs** are a container kind, available at any nesting level — this is the
  "WM-level tabs" feature.
- **Floating** windows live above the sheet at fixed plane coordinates (they
  pan with the plane). Any window toggles tiled ⇄ floating.
- **Fullscreen** captures the *output* (viewport), not the plane; exiting
  returns the window to its slot.

## 2. Planes, tags, scratchpads

Three orthogonal concepts:

- **Planes are places** (spatial): every window has exactly one home — a
  position on one plane (in the sheet or floating). Planes live in one global
  pool, created/destroyed dynamically, numbered and optionally named.
- **Tags are labels** (logical): free-form, any window carries any number,
  fully orthogonal to planes. Window rules can auto-tag.
- **Scratchpad is a verb, not a kind of tag.** Two verbs work on *any* tag:
  - **Gather** — temporary tiled view of all windows with that tag (from every
    plane) on the current output. A live query, not a move: dismissing it
    returns windows to their homes untouched. A gathered view can optionally
    be *materialized* into a real plane.
  - **Summon** — overlay the tag's windows as floating on top of the current
    view (hyprland special-workspace feel); summon again to hide.

  `scratchpad = true` on a tag in config is sugar only: it picks which verb a
  bare keybind uses and sets default overlay geometry.

## 3. Monitors, viewports, zoom, overview

- Every output owns a **viewport**: `(plane, center x/y, zoom)`. Viewports are
  free: any output can show any plane, including two outputs roaming the
  **same plane** at different (even overlapping) regions. A window visible in
  two viewports renders twice; input focus remains one window globally.
- **Hot-plug:** a new monitor takes the most recently used undisplayed plane
  (or a fresh one). Unplugging detaches the viewport; the plane is untouched.
  No migration logic — windows belong to planes, not outputs.
- **Zoom ladder** per viewport, stepped by keybind/gesture:
  `100% → 50% → fit-plane` (steps configurable). **Fit-plane** zooms to the
  bounding box of the plane's windows — this *is* the per-plane overview, and
  stays interactive (click/tap a window to focus it and return to 1:1).
  Windows render scaled live.
- **Global overview** is a separate mode, not a zoom step — reached by
  keybind, or by continuing the zoom-out gesture past fit-plane: all planes
  as live mini-canvases in a grid (floating/scratchpad windows included). Click to jump; drag windows
  between planes.
- Discrete keyboard panning moves by structure steps (column/row); focus
  follows the viewport. Free pixel-smooth panning via mouse/trackpad/touch.

## 4. Focus, placement, navigation

- **Focus:** one focused window globally. Directional focus walks container
  tree → cells → columns → rows; it feels like spatial left/right/up/down.
  Focusing an off-screen window scrolls the viewport to it. Focus-follows-
  mouse is an off-by-default toggle. No focus stealing — urgent mark instead.
- **New windows:** default = new column right of the focused column, viewport
  nudges to show it. Keybind/rule modifiers: open-in-cell (split/tab into the
  focused container) and open-floating. Dialogs open floating, centered on
  their parent. Window rules (app-id/title) can override target plane, tags,
  floating, size, open-as-tab.
- **Moving:** keyboard move walks the same hierarchy as focus, reflowing the
  sheet. Mod+drag (or touch long-press) lifts a window: drop on a seam to
  re-slot, on empty plane space to start a new row/column there, or leave it
  floating. Dragging works in overview too (between planes).

## 5. Input completeness (core principle)

Every core WM operation must be reachable **two independent ways**: entirely
from the keyboard, and entirely from a touchscreen. This is a design gate for
every future feature: *what's the keybind, what's the gesture?*

Touch vocabulary (never collides with app input):

- **3+ finger gestures are the WM's.** 3-finger drag pans; 3-finger pinch
  steps the zoom ladder (pinch out far → fit-plane → global overview);
  4-finger swipe switches planes. 1–2 finger input inside a window goes to
  the app.
- **Edge swipes** (from bezel) are bindable like keys (e.g. bottom = summon
  default scratchpad, side = plane switcher).
- **Seams and borders are touch targets:** drag a seam to resize (generous
  hit area, wider for touch); long-press a border to lift the window into
  drag mode.
- **Overview is the touch power-mode:** zoomed out, windows become tappable/
  draggable pieces.
- Operations with no natural gesture get a **long-press touch menu** on the
  window border — last resort, not the main path.

## 6. Config & IPC

- **Config:** `~/.config/atlaswm/config.kdl` (KDL — nested binds/rules read
  well). Defaults are compiled in: an empty or missing config is a fully
  working desktop; the file states deltas. `atlasctl default-config` prints
  the annotated full default. **Live reload** on save; a config error never
  kills the session (keep last-good, notify). Sections: `input` (incl. touch
  gestures), `outputs`, `binds`, `rules`, `tags`, `zoom-steps`, `appearance`.
- **IPC:** JSON over a Unix socket; `atlasctl` CLI:
  - `atlasctl action <anything bindable>` — every bindable action invokable
  - `atlasctl query windows|planes|tags|viewports` — state as JSON
  - `atlasctl subscribe` — event stream for bars (waybar/eww) and scripts
- **Architectural rule:** keybinds, gestures, and IPC all dispatch one
  internal `Action` enum; every state change emits an `Event`. IPC is a
  serializer over both. **Lua hooks later** = an in-process subscriber/
  dispatcher over the same enums — no rewrite (this is why "static now,
  Lua later" is safe).

## 7. Ecosystem (bars, notifications, wallpaper, …)

Provided by external software via standard protocols; atlaswm's job is to
speak them:

- **`wlr-layer-shell`** — waybar, mako/dunst, swaybg/swww, rofi/fuzzel.
  Layer surfaces are per-output and viewport-fixed (they don't pan).
- **Target bar: noctalia** (Quickshell-based). Renders via layer-shell; its
  plane/tag widgets will consume `atlasctl subscribe` events, like its
  existing hyprland/niri integrations. A good early consumer to validate the
  IPC design against.
- `xdg-decoration`, `screencopy` + dmabuf export + `xdg-desktop-portal-wlr`
  (screenshots/recording/screenshare), `ext-session-lock` (swaylock),
  `idle-notify`, `foreign-toplevel-management` (taskbars/docks).
- Later, atlas-flavored: optional **per-plane wallpaper/tint** rendered by
  the compositor (orientation aid; makes global overview legible). V1 uses
  standard per-output wallpaper.

## 8. Code architecture

Cargo workspace, four crates:

- **`atlas-layout`** — the heart, zero Smithay/Wayland deps. Planes, rows,
  columns, cells, container trees, tags, viewports; `Action`/`Event` enums;
  geometry math. Deterministic: `apply(state, action) -> events`.
- **`atlas-ipc`** — serde types for the socket protocol.
- **`atlasctl`** — thin CLI over the socket.
- **`atlaswm`** — the compositor: Smithay state, protocols (xdg-shell,
  layer-shell, libinput incl. touch), renderer, backends. Translates Wayland
  events → `Action`s and layout `Event`s → configure/redraw.

**Backends:** winit first (nested window — the NVIDIA-safe dev path; user
runs Hyprland on an RTX 3080), DRM/KMS + libseat later. XWayland deferred
until the native path is solid.

## 9. Error handling

- A misbehaving client never takes down the session.
- Config errors: notify, keep last-good config.
- Layout invariant violations (overlap, negative size): `debug_assert` in
  dev; log + self-heal (recompute the sheet) in release.

## 10. Testing

- `atlas-layout`: unit + property tests (proptest) — e.g. "no resize sequence
  overlaps two tiles", "ripple preserves ordering", "gather→dismiss is
  identity on home positions". This is the payoff of the pure-core split.
- Compositor: manual nested runs + a headless smoke test booting the event
  loop without a GPU.

## 11. Milestones

1. **M1** — nested winit window, one plane: spawn terminals into columns,
   pan X/Y, directional focus
2. **M2** — full sheet: rows, cells, recursive containers, tabs, resize
   semantics, floating, fullscreen
3. **M3** — zoom ladder + fit-plane overview, KDL config + live reload,
   IPC + `atlasctl`
4. **M4** — tags: gather/summon, scratchpads, global overview
5. **M5** — DRM backend, multi-monitor free viewports, touchscreen
   vocabulary, layer-shell
6. **M6** — polish: animations, XWayland, Lua-hooks exploration

## Decisions log (alternatives considered)

- Tiling model: continuous tiled sheet — over niri²-lattice and snapping
  clusters (driftwm).
- Resize: hybrid push-X / share-Y — over pure push (fragments alignment) and
  pure shrink (wastes infinity).
- Cell nesting: full recursive tree — over one-level-only.
- Tags: planes-are-places + tags-are-labels — over planes-are-tags
  (workspaces renamed) and awesome-faithful multi-membership (no clean
  meaning for viewing two infinite canvases at once).
- Monitors: free viewports — over per-output planes (halley) and exclusive
  display (hyprland-ish). Note: exclusive display is a strict restriction of
  this model and could be offered as a config option later.
- Zoom: fixed steps + fit-plane — over 1:1-only and continuous zoom.
- Config: static KDL + IPC now, event-driven core keeps Lua hooks possible —
  over embedded-Lua-first.
- Architecture: pure layout core + shell — over integrated single crate and
  day-one daemon split.

## Deliberately deferred

- Animation design (M6)
- Lua hook API shape (after IPC stabilizes)
- XWayland timing (after native path is solid)
- Exact default keybind/gesture table (M1–M3, iterated in use)
- Per-plane wallpaper (post-V1)
