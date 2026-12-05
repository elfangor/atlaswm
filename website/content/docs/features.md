+++
title = "Feature overview"
description = "A tour of everything atlaswm does, grouped by what you use it for, with links to the details."
weight = 190

[extra]
family = "reference"
+++

Before you install, [Compatibility](@/docs/compatibility.md) says what was
checked, nested and as a login session, and on which machines.

atlaswm is a tiling Wayland compositor whose desktop is one infinite 2D plane.
Windows tile into rows and columns anywhere on it, and each monitor is a view
you pan and zoom across it. This page walks through every feature, grouped by
what you use it for, and links to the page with the details.

## Tiling on a plane

- **Rows, columns and cells.** New windows open as columns along a row. A
  column stacks cells, and a cell can split again, horizontally or vertically,
  or hold tabs. Moving a window past the top or bottom of the plane starts a
  new row. See [Mental model](@/docs/mental-model.md).
- **Floating, fullscreen, maximized.** Any window can float above the tiles
  (`Mod+space`), go fullscreen (`Mod+f`), or be maximized: its column and row
  take the whole screen, and it stays tiled.
  Dialogs, splash screens and fixed-size windows float on their own.
- **Groups.** Separate clusters of windows on the same plane, each tiled on its
  own, with keys to hop between them. See
  [Concepts](@/docs/concepts.md#groups).
- **Sizing.** Cycle column widths through presets (`Mod+s`), set a column or row
  to a fraction of the screen, resize step by step in the resize submap
  (`Mod+r`), or drag a seam with `Mod` and the right mouse button. A minimum
  size keeps windows usable.

## Getting around

- **Focus follows the keys.** `Mod+h/j/k/l` move focus, and the view glides to
  keep the focused window on screen.
- **Pan and zoom.** Pan the view freely (`Mod+Ctrl+h/j/k/l`, or a three-finger
  swipe), and zoom out along a ladder (`Mod+z`) that ends with the whole plane
  on screen.
- **Planes.** Like workspaces, but each is a whole plane: `Mod+1`…`Mod+0`
  switch, `Mod+Shift+1`… send the focused window there, and the overview
  (`Mod+o`) shows every plane at once. See
  [Concepts](@/docs/concepts.md#planes).
- **Jumping.** `Mod+Tab` lists recent windows, each with a letter to press.
  `window-jump` labels every window on screen. Marks name a window
  (`Mod+m`), anchors name a place on the plane, and `window-focus-back` returns
  to the window you came from.

## Organizing windows

- **Tags.** Free-form labels on windows, set by a key, a window rule or
  `atlasctl`.
- **Scratchpads.** Gather tiles every window with a tag into a temporary view;
  summon floats them over whatever you're doing. Both toggle back. See
  [Concepts](@/docs/concepts.md#scratchpads-gather-and-summon).
- **Window rules.** Match a window by app id or title and choose its plane,
  tags, size, whether it floats, or whether it opens as a tab. See
  [Concepts](@/docs/concepts.md#window-rules).

## Multiple monitors

Each monitor has its own view and can show any plane. Place them by connector name, rotate
them, pick a display mode such as 144 Hz, and turn on variable refresh rate.
Keys move focus or a window to another monitor. Unplugging one never disturbs
the other, and plugging it back restores its view. See
[Multiple monitors](@/docs/multi-monitor.md).

## Input devices

Binds match the physical key, so the defaults work on any keyboard layout.
Mice and touchpads take acceleration, tap-to-click, natural scrolling and more.
Touchpad gestures pan, zoom, switch planes and open the overview. Drawing
tablets report pressure and tilt. See [Input devices](@/docs/input.md).

## Look and feel

Pan, zoom, window moves and resizes, and new windows animate, with a choice of
easing curve, or none. Gaps, borders and their colours are yours to set, and a
window that wants your attention gets an urgent border. See
[Look and animations](@/docs/appearance.md).

## Apps and games

X11 apps and games run through XWayland, with pointer lock and relative motion
for mouse-look. Variable refresh rate can follow fullscreen games. Clicking a
link in one app brings your browser forward, while other apps can only ask for
attention. Screen sharing works for whole monitors. See
[Apps and games](@/docs/apps-and-games.md).

## Locking and the session

Lock the screen with any ext-session-lock locker (swaylock, hyprlock), by key
or automatically after a period without input. Playing video keeps the screen
awake. atlaswm starts the systemd targets that desktop services expect. See
[Locking and the session](@/docs/session.md).

## Configuration and tools

- **One file.** `~/.config/atlaswm/config.kdl` holds only what you change, and
  reloads as you save. A mistake keeps the last good config running and shows
  the error on screen. See [Configuration](@/docs/configuration.md).
- **Help on screen.** In a submap, `F1` lists its keys; `Mod+F1` lists every
  bind. See [Keybindings](@/docs/keybindings.md).
- **Scripting.** `atlasctl` runs any action, queries the state and streams
  events, and ships waybar modules for the current plane and submap. See
  [Integration](@/docs/integration.md).

## Supported protocols

For bars, launchers and other tools, these are the Wayland protocols atlaswm
implements:

- **Windows:** xdg-shell, xdg-decoration (borders are drawn by atlaswm),
  xdg-activation, wlr-layer-shell, XWayland.
- **Input:** pointer-constraints, relative-pointer, pointer-gestures,
  tablet-v2, keyboard-shortcuts-inhibit.
- **Session:** ext-session-lock, ext-idle-notify, idle-inhibit,
  xdg-system-bell.
- **Graphics:** linux-dmabuf, linux-drm-syncobj (explicit sync), viewporter,
  xdg-output.
- **Clipboard and capture:** data-device, primary-selection, wlr-data-control,
  wlr-screencopy.

Not supported yet: sharing a single window (ext-image-copy-capture),
taskbar-style window lists (ext-foreign-toplevel-list), tearing for games
(tearing-control) and fractional scaling.
