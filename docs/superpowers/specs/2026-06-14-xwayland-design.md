# XWayland support — design

**Goal:** run X11 applications (Discord, Steam and most games, Electron apps,
legacy tools) under atlaswm by embedding an XWayland server, so they display
and behave like native windows. This is the durable fix for the apps that are
fragile or broken on the native-Wayland path today (notably Discord — see the
"Discord freeze" investigation in CLAUDE.md — and Steam/Proton, which are X11).

**Status:** design. To be executed in gated phases (see the companion plan),
each hardware-tested by the user — exactly like the DRM backend (M5), the other
milestone of this size.

## Why a milestone, not a quick add

Smithay does the protocol heavy lifting (`xwayland` feature: `XWayland`,
`X11Wm`, `X11Surface`, the `XwmHandler` trait, `XWaylandShellState`). The work
is **integration into atlaswm's window model**, which today assumes every
window is an xdg toplevel:

- `smithay::desktop::Window` already wraps **either** kind
  (`WindowSurface::{Wayland(ToplevelSurface), X11(X11Surface)}`,
  `Window::new_x11_window`). So an X11 window CAN be a normal `Window` in
  `AtlasState.windows` / the `Space` / the render path. Good — render and the
  layout core (`atlas-layout`, geometric, surface-agnostic) need no changes.
- BUT `Window::toplevel()` returns `None` for X11 windows, and the shell uses
  `.toplevel().wl_surface()` (and `with_pending_state`, `send_configure`,
  `send_close`) in several core paths. Those must be made surface-kind-aware.

## Architecture

### Bring-up
- Enable the smithay `xwayland` feature.
- Advertise **xwayland-shell-v1**: `XWaylandShellState` on `AtlasState` +
  `delegate_xwayland_shell!` (modern XWayland uses it to associate X11 windows
  with their wl_surfaces).
- At startup spawn `XWayland::spawn(...)` (lazy is fine), insert its source into
  the calloop loop. On `XWaylandEvent::Ready { x11_socket, display_number }`:
  create an `X11Wm::start_wm(...)`, store it on `AtlasState`, and set
  `DISPLAY=:N` **in atlaswm's env and for spawned children** (so apps launched
  from the bar/binds find the X server). Keep the `XWayland` handle alive.
- On `XWaylandEvent::Error`/exit: log; X apps simply won't run (native Wayland
  unaffected).

### Window management (`XwmHandler` on `AtlasState`)
- `new_window` / `map_window_request`: wrap the `X11Surface` in
  `Window::new_x11_window`, mint a `WindowId`, and route through the existing
  **map path** (`map_window` + window rules) so it tiles like a Wayland window.
  Call `X11Surface::set_mapped(true)` and configure its geometry from the slot.
- `mapped_override_redirect_window`: menus/tooltips/popups — do **not** tile.
  Track them in a separate `Vec<Window>` of unmanaged overlays, rendered above
  the sheet at their requested geometry, never focusable as toplevels.
- `unmapped_window` / `destroyed_window`: remove from the layout (or the
  override-redirect list), `sync_layout`.
- `configure_request`: X11 windows don't self-size — honour the request for
  floats/override-redirect, otherwise reply with the tiled slot geometry.
- `configure_notify`: keep the `Space` element position in sync.
- `resize_request` / `move_request`: start the existing pointer grabs.
- `maximize_request` / `fullscreen_request` / `minimize_request`: map onto the
  existing fullscreen/float machinery (minimize → unmap/scratchpad later).
- Selection methods (`new_selection`/`send_selection`/`allow_selection_access`):
  bridge X11 ↔ Wayland clipboard/primary via `X11Wm` + the existing
  `SelectionHandler`. **Phase 3** (can stub to "no bridge" initially).

### The `.toplevel()` audit (the risky, pervasive part)
Every site that assumes an xdg toplevel must handle both kinds. Use
`Window::wl_surface()` (works for both) for identity/focus, and branch on
`Window::underlying_surface()` / `toplevel()` only where xdg-specific calls are
needed. Known sites to audit (grep `toplevel()` in the shell):
- `state::id_for_surface`, `surface_under` — match by `Window::wl_surface()`.
- `update_focus` — keyboard focus target is `Window::wl_surface()`; activation
  uses `X11Surface::set_activated` for X11, `set_activated` for xdg.
- `sync_layout` — sizing: xdg `toplevel.with_pending_state(size)+configure`;
  X11 `X11Surface::configure(rect)`. Factor a `configure_window(win, rect)`.
- `set_fullscreen`, close (`send_close` vs `X11Surface::close`),
  `toplevel_meta` (app_id/title from X11 class/title), the map-on-commit path
  (X11 has no xdg commit cycle — it maps via `map_window_request`).
- IPC `query windows` app_id/title for X11.

### Render & input
- Render: X11 managed windows are `Window`s in the `Space` → existing render
  paths (active + divergent + decorate borders/gaps) handle them unchanged.
  Override-redirect overlays render via a dedicated screen/plane-space pass
  above the sheet.
- Input: `surface_under` returns `Window::wl_surface()`; pointer/keyboard
  delegate to it as today. X11 keyboard focus also needs `X11Wm`/`X11Surface`
  activation so the X server routes keys.

## Risks / notes
- The pervasive `.toplevel()` changes must keep the **Wayland path
  byte-identical** — gate every phase nested (winit) to prove no regression
  before hardware-testing X apps.
- The Discord freeze (GPU/EGL stall, native-Wayland path) is *separate*;
  XWayland may sidestep it (X11 render path differs) but isn't a guaranteed fix
  for the underlying GL stall — keep the `session.log` investigation open.
- NVIDIA + XWayland is well-trodden (Hyprland uses it on this box), so no
  bring-up wildcard, unlike a fresh GPU.
- Out of scope initially: DnD between X11/Wayland, fine window-property
  handling (icons, window types beyond normal/dialog), `_NET_WM` niceties.

## Acceptance (end state)
`DISPLAY` is set in-session; `xterm`/`xeyes` tile and take input; Discord and a
Steam game display, move/resize/fullscreen, and take keyboard+mouse; copy/paste
works X11↔Wayland (Phase 3); native-Wayland clients are unchanged throughout.
