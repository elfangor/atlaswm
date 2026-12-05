+++
title = "Input devices"
description = "Keyboard layout and binds, mouse and touchpad settings, touchpad gestures, drawing tablets, touchscreens, and apps that take over the keyboard."
weight = 130

[extra]
family = "reference"
+++

Everything here lives in the `input` block, the `gestures` block or your
binds. Pointer and touchpad settings apply to the real session; when atlaswm
runs nested, the host compositor handles those devices.

## Keyboard

```kdl
input {
    xkb-layout "fr"
    xkb-variant ""
    xkb-options "caps:escape"
    repeat-delay 200
    repeat-rate 25
}
```

- `xkb-layout`, `xkb-variant` and `xkb-options` take the usual XKB names. Left
  empty, they fall back to the `XKB_DEFAULT_*` environment variables. A name
  that doesn't exist is reported as a config error, and the last good layout
  stays.
- `repeat-delay` is how long a key is held before it repeats, in milliseconds;
  `repeat-rate` is how many repeats per second.
- The Caps Lock, Num Lock and Scroll Lock lights follow their state.

**Binds match the physical key.** `Mod+1` is the key with 1 on it, on any
layout. On azerty it types `&`, and you still write `Mod+1`. Letters work the
same way: `Mod+q` is the key that types `q` in your layout. Caps Lock and Num
Lock never change what a bind matches. See [Keybindings](@/docs/keybindings.md).

## Mouse and touchpad

Mice and touchpads are set separately. A touchpad is any pointer device that
can tap-to-click; everything else counts as a mouse.

```kdl
input {
    mouse {
        accel-speed 0.0
        accel-profile "flat"
    }
    touchpad {
        tap #true
        natural-scroll #true
        dwt #true
        click-method "clickfinger"
    }
}
```

- `accel-speed` runs from -1.0 (slowest) to 1.0 (fastest); 0.0 is the device's
  default.
- `accel-profile` is `"adaptive"` (faster movements go further, the default) or
  `"flat"` (no acceleration curve, which many gamers prefer).
- `tap` turns tap-to-click on or off.
- `natural-scroll` makes content follow your fingers, as on a phone.
- `dwt` disables the touchpad while you type.
- `click-method` is `"clickfinger"` (one, two or three fingers click left,
  right or middle) or `"button-areas"` (the bottom corners are the buttons).

Settings you leave out keep the device's own default.

### With the mouse

- Clicking a window focuses it.
- `Mod` + left drag moves a floating window.
- `Mod` + right drag resizes a floating window from the corner nearest the
  pointer.
- `Mod` + right drag on a tiled window moves the edges nearest the pointer.
- `Mod` + scroll wheel zooms along the zoom ladder: down zooms out, up zooms
  in.

## Touchpad gestures

```kdl
gestures {
    pan-fingers 3
    switch-fingers 4
    zoom-fingers 3
}
```

- A swipe with `pan-fingers` pans the plane; the content follows your fingers.
- A swipe with `switch-fingers` left or right switches plane; up or down opens
  or closes the overview.
- A pinch with `zoom-fingers` zooms around the pointer.
- `Mod` + two-finger scroll zooms as well.

Set a count to 0 to turn that gesture off. Two-finger scrolling and pinching
always go to the app under the pointer.

## Drawing tablets

Graphics tablets work in apps that support them (Krita, GIMP, Xournal++), with
pressure and tilt. The pen covers the active monitor, and the pointer follows
it. There is nothing to configure.

## Touchscreens

A touch acts like a pointer on the window under your finger, on the active
monitor. One or two fingers go to the app, so you can scroll and pinch-zoom in
it. With more fingers, the touchscreen uses the touchpad's gestures and the
same `gestures { }` counts: by default, three fingers pan the plane and pinch
to zoom it; four fingers swipe left or right to switch plane, up or down to
open or close the overview.

## Apps that take over the keyboard

Virtual machines, remote desktops and some games can ask to receive every key,
including the ones atlaswm binds. While such a window has focus, atlaswm's
binds pass through to it. Only the virtual-terminal switches
(`Ctrl+Alt+F1`…`F6`) still act. Click another window to get your binds back.
