# XWayland input positioning — design

**Date:** 2026-06-24
**Status:** approved (design), pending implementation plan
**Area:** `atlaswm` shell — XWayland coordinate handling (no `atlas-layout` changes)

## Problem

Mouse input does not reach managed XWayland windows that are not at plane
origin. Confirmed live with Steam: hovering/clicking does nothing (the app's
own banner animation and atlaswm's focus border give a false impression of
liveness); keyboard works because it is focus-based, not position-based.

### Root cause (confirmed with hard evidence)

atlaswm is an **infinite-plane** compositor; XWayland has a **bounded, flat X
screen**. Two facts collide:

1. **The X screen is 1920×1080 with both monitors stacked at `+0+0`.** atlaswm
   deliberately advertises every output to Wayland clients at origin and does
   its own multi-monitor pointer routing via `OutputState.global_pos`
   (`drm/mod.rs:734` — *"Stack every output at (0,0) for now; multi-output
   positioning is Phase 3 … Space/wl_output stay at origin for now — only the
   pointer/cursor use global_pos"*). XWayland, a Wayland client, therefore sees
   one overlapping 1920×1080 screen. Verified: `xrandr -d :0` → `current 1920 x
   1080`, both outputs `1920x1080+0+0`.
2. **Managed X11 windows are configured at their plane coordinates.**
   `configure_window`'s X11 arm calls `x11.configure(rect)` with `rect` = the
   plane slot (`state.rs:2151`). Steam's slot is at plane-x **1920**, so the X
   server parks its window entirely off the right edge of the 1920-wide screen.
   The pointer can never enter it → zero pointer events. Verified: Steam
   (`WM_CLASS "steamwebhelper","steam"`) reported by IPC at `x:1920`; moving it
   in front of Firefox (plane-x 0) immediately restored mouse input.

smithay 0.7's `X11Wm` exposes **no API to resize the X screen** (only
`set_randr_primary_output`), so the fix cannot simply enlarge the screen — it
must change how atlaswm *positions* X11 windows.

## Goal & scope

**Goal:** the X11 window the user is actually interacting with — focused or
hovered, tiled or fullscreen, on **either** monitor, including its
override-redirect menus — receives correct mouse and keyboard input.

**Non-goals (explicitly out of scope):**
- Two X11 windows simultaneously interactive across *both* monitors. They share
  the single 1920×1080 X screen and may overlap in X space; the focused window
  is raised on top and wins, so the only casualty is hovering a *second,
  unfocused* X11 window that overlaps the focused one.
- Pixel-accurate X11 input *during* a pan/zoom animation. Input is correct when
  the viewport is **settled**.
- X11 input while the plane is **zoomed** (≠ 1:1). Best-effort only; X11 cannot
  scale its buffer, so true zoom support is deferred.
- Changing output advertisement for Wayland clients. The deliberate
  "all outputs at origin" Phase-3 simplification is left intact.

## Design

### Key idea: decouple two values that are currently identical

Today the plane slot `(rect.x, rect.y)` is used for **both**:
- `space.map_element(window, (rect.x, rect.y))` — atlaswm's *internal* hit-test
  surface (plane space, consumed by `surface_under`), and
- `x11.configure(rect)` — the position handed to **XWayland**.

The fix **splits** them:
- The Space mapping stays in **plane coords** — unchanged. `surface_under` and
  all atlaswm-internal geometry are untouched.
- The X11 `configure` position becomes the window's **output-local** position
  (where it is actually visible on its monitor).

### The transform

For a managed X11 window whose plane `P` is currently shown on output `O`
(`O.attached == P` — the active output if it shows `P`, else the first output
that does), its output-local position is the same transform the renderer
already uses:

    screen_local = (plane_pos − O.viewport.pan_point()) · O.viewport.zoom()
                   + O.usable.loc            // exclusive-zone (bar) offset

At the supported `zoom == 1`: `screen_local = plane_pos − pan + content_offset`.

Because **both** monitors are advertised at X origin, output-local coordinates
for either monitor fall inside the shared `[0,1920]×[0,1080]` X screen. Input
then lands correctly with **no change to the pointer path**: `surface_under`
still returns a surface-local offset in `[0, size]` (plane space), and XWayland
maps it to X-root `= screen_local + surface_local`, which is inside the window's
X rect by construction.

A pure `Viewport::plane_to_screen(plane_pos) -> screen_local` helper (inverse of
the existing `screen → plane` math in `input.rs`) carries this transform and is
**unit-tested in `atlas-layout`** (the one TDD-able piece).

### Components / touch points (all XWayland-path; Wayland untouched)

1. **`Viewport::plane_to_screen` (atlas-layout)** — new pure method + tests
   (round-trips with the existing screen→plane inversion).

2. **Managed-window configure (`state.rs` `sync_layout`)** — for X11 windows,
   compute `screen_local` for the showing output and pass *that* to
   `configure_window` instead of `rect.x/rect.y`. The Space `map_element` keeps
   plane coords. A shared `AtlasState::x11_configure_pos(window, plane_slot)`
   helper centralises the lookup (showing output → transform → park fallback)
   for all X11 configure sites.

3. **Fullscreen override (`state.rs:~2715`)** — fullscreen X11 windows configure
   at output-local **(0,0)** (they render at the output origin, full mode),
   replacing the current `(vp.x, vp.y)`.

4. **`configure_request` / honour paths (`xwayland.rs:~317,335`)** — route X11
   configures through the same `x11_configure_pos` helper so client-driven
   configures stay consistent with the slot.

5. **Parking** — a window whose plane is shown on *no* output (other plane,
   hidden tab) configures at an off-screen X position (right of the screen,
   `x = screen_w`). atlaswm never delivers pointer events to it anyway; this is
   belt-and-suspenders against X-server-side overlap.

6. **Override-redirect menus (`render::override_redirect_elements`,
   `surface_under` x11_unmanaged loop, `xwayland.rs:213` note)** — an OR window's
   `geometry().loc` is reported by the X client in X-root coords, which are now
   **output-local**, not plane. Convert output-local → plane via the **active
   output's** viewport (`plane = pan + (loc − content_offset)/zoom`) before the
   existing plane-space render and hit-test. (OR menus belong to the focused
   window, which is on the active output.) This is the one genuinely fiddly part.

7. **Pan/zoom settle (`state.rs` viewport-anim completion)** — panning changes
   `screen_local` without a layout change, so reconfigure X11 windows when a
   pan/zoom animation settles (a targeted `reconfigure_x11_positions()` rather
   than a full `sync_layout`). Mid-animation staleness is accepted (non-goal).

## Data flow (after the change)

    layout slot (plane coords)
       ├─ space.map_element(plane)        → surface_under (atlaswm internal, unchanged)
       └─ x11_configure_pos(window, slot)
              → showing output? ─ yes → plane_to_screen → x11.configure(screen_local)
                                └ no  → x11.configure(park)
    pointer over window:
       surface_under (plane) → surface_local ∈ [0,size]
       → XWayland: X-root = screen_local + surface_local ∈ window rect → delivered ✓

## Testing strategy

- **atlas-layout (TDD):** `Viewport::plane_to_screen` unit tests, including
  round-trip against the screen→plane inverse, at `zoom == 1` and a non-unit
  zoom (documents the best-effort behaviour).
- **Shell:** validated by **daily use** (project norm) plus targeted live checks
  on the DRM session:
  - `xrandr -d :0` unchanged (still 1920×1080 — we did *not* touch advertisement).
  - Steam at plane-x 1920 (second column / second monitor): hover highlights,
    clicks navigate, right-click/dropdown menus land correctly.
  - Fullscreen X11 (a game, or Steam Big Picture): cursor and clicks aligned.
  - Pan the plane with Steam on it, release: input correct after settle.
- Must be exercised on the **real DRM session** (XWayland input can't be
  validated nested in the same way); iterate carefully per the project's
  TTY/session-test discipline.

## Risks & mitigations

- **OR-menu coordinate conversion** is the highest-risk piece (wrong output /
  wrong inverse → menus render or click in the wrong place). Mitigate by
  reusing the exact inverse of the established `input.rs` transform and testing
  with a real Steam dropdown.
- **Multiple X11 windows overlapping in X space** — accepted non-goal; the
  raise-on-focus behaviour keeps the interactive one correct.
- **No regression for Wayland clients** — the change is confined to the X11
  configure value and OR handling; Wayland windows never enter these paths.
