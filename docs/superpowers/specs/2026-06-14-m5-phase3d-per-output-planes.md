# M5 Phase 3d — per-output plane attachment

**Goal:** let each monitor show its **own plane** (independent workspaces),
while still allowing two monitors to show the **same** plane (the shared
canvas of today). Flexible, not forced-different.

## Agreed model (user sign-off 2026-06-14)
- Each output has an **attached plane** (`OutputState.attached: PlaneId`).
- **Default: every output starts on plane 1** (= today's behaviour — nothing
  changes unless asked). **Configurable** per output via the existing
  `outputs { }` block: an optional `plane=N` (1-based, like `plane-switch:N`):
  ```kdl
  outputs {
      "DP-1"     x=0    y=0 plane=1
      "HDMI-A-1" x=1920 y=0 plane=2
  }
  ```
- **Switching is per-monitor:** `plane-next` / `plane-prev` / `plane-switch:N`
  / `plane-create` act on the **active output** (the monitor the mouse is on,
  per 3a) — they set that output's `attached`. The other monitor is untouched.
- **Two monitors may share a plane** (allowed, not swapped): each keeps its
  own per-output viewport (pan/zoom) into it — the current shared-canvas
  behaviour falls out as the both-on-plane-1 case.
- **Keyboard verbs disambiguate cleanly now:** active output (mouse) → its
  attached plane → that's where focus/spawn/zoom act (resolves the old 3b
  ambiguity — per-output planes give the active output a definite plane).
- `state.active` (the global "active plane") is redefined as **the active
  output's attached plane** (so spawn / plane verbs / IPC `active-plane`
  follow the mouse's monitor).

## Implementation — least-invasive (active via Space, others direct)
The deep risk is that `sync_layout` maps ONE active plane into the single
`Space`, and the render + input paths read that Space. Rather than refactor
to per-plane Spaces, reuse the **overview's direct-render** precedent:

- **Active output** (mouse's monitor) shows its attached plane through the
  **existing Space path, unchanged** — `sync_layout` maps that plane, input
  (`surface_under`) hit-tests it, `render_surface`/winit render it. So the
  single-monitor (winit) path and the common active-output case are
  **behaviour-neutral**.
- **A non-active output whose attached plane differs** renders that plane's
  windows **directly** (à la M4d overview: `Window::render_elements` per
  window at the plane's placements, wrapped in the output's zoom + the
  layer-shell offset), and gets **frame callbacks** so its clients stay live.
- Two outputs on the **same** plane: the active one via the Space, the other
  directly — both show it. (If neither is "active", render both directly.)
- Layer surfaces stay per-output (already are); the cursor stays per-output
  (3a).

## Staging (each gated + committed; hardware-tested by the user)
1. **3d-1 groundwork (behaviour-neutral):** add `OutputState.attached`
   (default = the startup plane), the `outputs { … plane=N }` config, and
   route the plane verbs through the active output's `attached` instead of a
   single global `active` (with all outputs defaulting to the same plane, so
   nothing visibly changes). winit unaffected. Unit-test the config + the
   verb routing.
2. **3d-2 render (the deep part, HARDWARE-GATED):** render a non-active
   output's differing attached plane directly; frame callbacks to its
   windows. This is the part only the dual-monitor box validates.
3. **3d-3 polish:** spawn/IPC/anchors consistency per active output; a
   `move-window-to-output` style verb if wanted.

## Risks / notes
- This is the **deepest** multi-output change (the single-active-plane
  assumption runs through sync_layout + render + input). 3d-1 is safe
  (behaviour-neutral, unit-gated); **3d-2 is the risk** and must not regress
  the working single-active-plane session — guarded by keeping the active
  path on the Space and only adding a parallel direct-render for the
  secondary output.
- Input on the **non-active** output's plane is out of scope for v1 (you
  interact with the monitor your mouse/focus is on = the active output; the
  other is a live view). Full per-output input is a later step.
- Out of scope: per-output independent keyboard focus rings; moving a window
  between planes via drag across monitors (overview drag already moves by id).

## Testing
- 3d-1: unit tests (config `plane=N`, verb routing on the active output).
- 3d-2/3: hardware feel-test on the dual-monitor box (the user).
