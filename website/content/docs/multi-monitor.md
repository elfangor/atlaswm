+++
title = "Multiple monitors"
description = "Arrange monitors, give each a plane, pick a display mode and refresh rate, and move between them. Hotplug never disturbs the other screens."
weight = 120

[extra]
family = "reference"
+++

Every monitor is a view onto a plane. Two monitors can show two different
planes, side by side, or the same plane twice. The planes and their windows
belong to the session, not to a monitor, so plugging and unplugging screens
never moves a window.

Most settings on this page apply to the real session (the DRM backend). When
atlaswm runs nested in a window, that window is its only monitor.

## Arranging monitors

The `outputs` block places each monitor by its connector name. `x` grows to
the right and `y` downwards, in logical pixels:

```kdl
outputs {
    "DP-1"     x=0    y=0  plane=1
    "HDMI-A-1" x=1920 y=0  plane=2
}
```

- A monitor you don't list is placed to the right of the others.
- `plane=N` is the plane a monitor starts on. Without it, the monitor shows the
  plane that is active when it comes up.
- `transform="90"`, `"180"` or `"270"` rotates a monitor, for a portrait screen.
  Its logical size becomes height × width.
- `scale=2` (whole numbers only) makes a high-density monitor use twice as many
  pixels per logical pixel. A 3840×2160 monitor at scale 2 is 1920×1080 wide in
  the layout, so its right-hand neighbour sits at `x=1920`. Scaling is new and
  lightly tested.

To find the connector names, look in `~/.local/state/atlaswm/session.log`
for the `DRM: bringing up connector` lines.

## Display mode and refresh rate

By default a monitor uses the mode it prefers, which is often 60 Hz even on a
faster panel. `mode="WxH@Hz"` picks another:

```kdl
outputs {
    "DP-1" x=0 y=0 mode="2560x1440@144"
}
```

If the monitor doesn't offer that mode, atlaswm logs the modes it does offer
and keeps the preferred one. A mode change applies as soon as you save.

`vrr` turns on variable refresh rate (adaptive sync), so the screen refreshes
when a new frame is ready instead of on a fixed clock:

- `vrr="on-demand"` only while a fullscreen window is on that monitor: games
  and video get it, the desktop doesn't. This is a good default.
- `vrr="always"` whenever the monitor is on.
- `vrr="off"` is the default.

On NVIDIA cards, variable refresh rate works over DisplayPort only.

## The active monitor

Keyboard actions act on the active monitor: the one under the pointer, or the
one you last picked with `output-focus`. Switching plane, opening a terminal,
panning and zooming all happen there.

Planes are shared by all monitors. `plane-switch:3` shows plane 3 on the
active monitor. If plane 3 is already on the other monitor, both now show it,
each with its own view. That's deliberate: one monitor can follow a part of
the plane while the other shows another.

## Moving between monitors

There are no default binds for these; add the ones you want:

```kdl
binds {
    "Mod+Alt+l"       "output-focus:right"
    "Mod+Alt+h"       "output-focus:left"
    "Mod+Alt+Shift+l" "window-to-output:right"
    "Mod+Alt+Shift+h" "window-to-output:left"
}
```

- `output-focus` makes another monitor the active one, without moving the
  pointer.
- `window-to-output` sends the focused window to the plane another monitor
  shows, and focus follows it.

Both take a direction (`left`, `right`, `up`, `down`), a number or a connector
name (`DP-1`). Monitors are numbered left to right, then top to bottom, so
`output-focus:1` is always the leftmost one, whatever order they were plugged
in.

## Plugging and unplugging

Monitors come and go while the session runs:

- **Unplugging** a monitor removes its view. The other monitors keep exactly
  what they showed, and no window moves.
- **Plugging it back** restores the plane, position and zoom it had, matched
  by connector name.
- **Unplugging the last monitor** leaves the session running, with no screen.

The `outputs` block applies to a monitor whenever it appears, so a screen you
connect later is placed and configured like the others.
