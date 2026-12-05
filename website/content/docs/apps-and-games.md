+++
title = "Apps and games"
description = "X11 apps and games through XWayland, pointer lock for mouse-look, dialogs, which app gets focus when another asks for it, screen sharing and the clipboard."
weight = 150

[extra]
family = "reference"
+++

## X11 apps

X11 apps such as Steam, Discord and many games run through XWayland, which
atlaswm starts by itself. Programs atlaswm launches get `DISPLAY` set, so
`echo $DISPLAY` in a terminal prints something like `:1`.

X11 windows tile like any other. A tiled window can't move or resize itself,
because the layout decides its size; float it (`Mod+space`, or a `float #true`
rule) when an app needs to. See
[Troubleshooting](@/docs/troubleshooting.md#xwayland-app-issues) if an X11 app
misbehaves.

## Games

- **Fullscreen.** `Mod+f` toggles it. With `vrr="on-demand"` on the monitor,
  variable refresh rate turns on while a game is fullscreen (see
  [Multiple monitors](@/docs/multi-monitor.md#display-mode-and-refresh-rate)).
- **Mouse-look.** Games can lock the pointer and read relative motion, as they
  expect. The lock is released when focus moves to another window. To free
  the pointer from a game that won't let go, bind `pointer-unlock`:

  ```kdl
  binds {
      "Mod+Escape" "pointer-unlock"
  }
  ```

- **Staying awake.** A game or video player that inhibits idling keeps
  auto-lock from triggering.
- **Raw mouse input.** `accel-profile "flat"` turns off pointer acceleration;
  see [Input devices](@/docs/input.md#mouse-and-touchpad).
- **Not yet:** tearing (immediate presentation) for lower latency.

## Dialogs and small windows

Dialogs, file pickers, splash screens and fixed-size windows float, centred, at
the size they ask for, instead of reflowing your tiles. To keep one tiled, add
a rule with `float #false`:

```kdl
rules {
    rule {
        match app-id="^org.gnome.Calculator$"
        float #false
    }
}
```

## Focus and attention

Apps ask for focus in two situations. atlaswm tells them apart:

- **Hand-off.** You click a link in Discord, and the browser should come
  forward. When the request comes from the app you were using, within ten
  seconds of your click, atlaswm focuses the target window, switching plane
  or monitor if needed.
- **Anything else.** An app in the background asking for focus, or ringing
  the bell, doesn't take it. Its window gets the `border-urgent` colour until
  you visit it.

`window-focus-urgent` jumps to the oldest window waiting for attention, on any
plane or monitor:

```kdl
binds {
    "Mod+u" "window-focus-urgent"
}
```

Bars can show urgent windows too: `atlasctl subscribe` emits an event when a
window becomes urgent and when it stops being urgent. See
[Integration](@/docs/integration.md).

## Screen sharing and screenshots

Browsers, OBS and video-call apps can share a whole monitor, through
xdg-desktop-portal-wlr. When they ask, a picker lets you choose the monitor.
Sharing a single window isn't supported yet: to share one app, make it
fullscreen and share its monitor. Setup and fixes are in
[Troubleshooting](@/docs/troubleshooting.md#screen-sharing).

Screenshot and recording tools that use wlr-screencopy work directly, such as
`grim`, `grim -g "$(slurp)"` for a region and `wf-recorder`. Bind one with
`spawn:`:

```kdl
binds {
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/screenshot.png"
}
```

## Clipboard

Copy and paste work between Wayland and X11 apps. Selecting text and pasting
it with the middle button works too (primary selection). Clipboard managers
and `wl-copy`/`wl-paste` work through wlr-data-control.
