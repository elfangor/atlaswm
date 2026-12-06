+++
title = "Configuration"
description = "One live-reloaded KDL file sets the mod key, input, binds, submaps, appearance, animations, rules and more."
weight = 110

[extra]
family = "reference"
+++

atlaswm reads one file: `$XDG_CONFIG_HOME/atlaswm/config.kdl` (i.e.
`~/.config/atlaswm/config.kdl`). The file is written in [KDL](https://kdl.dev)
and is **live-reloaded** within a second of saving. A mistake never takes the
session down: the last good config keeps running, and the error shows in a red
banner at the top of the screen for ten seconds. Your file only needs the lines
you want to change; everything else falls back to the compiled-in defaults.

{{ shot(name="config-error", alt="A red banner at the top of the screen reports a config error.", caption="A typo in the config. The banner names the problem, and the previous config stays active.") }}

To start from a documented baseline:

```sh
atlasctl default-config > ~/.config/atlaswm/config.kdl
```

`atlasctl default-config` asks the running session for the text. Before your
first session, copy it from the [config reference](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md)
instead.

## How it merges

A missing or empty file means all the defaults.

- **Sections override.** Set `appearance { border-width 0 }` and only that key
  changes; the rest of `appearance` keeps its defaults.
- **Binds merge.** A bind with the same key pattern as a default overrides it;
  a new pattern is added on top. You don't have to list every default bind
  again.
- **Bad config is inert.** If the file has a typo, an unknown verb, a broken
  regex or a keyboard layout that doesn't exist, the reload fails. The error
  shows on screen and in the log, and the previously loaded config keeps
  running. Fix the file and save to apply it again. To check a file without
  applying it, run `atlaswm --check-config [path]`.

Two points about keys:

- Binds match the **physical key** that carries the symbol: `Mod+1` is the key
  with 1 on it, even on azerty, and `Mod+q` is the key that types `q` in your
  layout. Caps Lock and Num Lock never affect binds.
- `input { xkb-layout "fr" }` is how azerty works without `XKB_DEFAULT_*` env
  vars.

## The main blocks

The table below shows what each block controls. Every block is optional; leave
one out to keep its defaults.

| Block | What it controls |
|---|---|
| `mod "auto"` | The modifier all binds reference. `auto` = Alt nested, Super on a real session. Override with `alt` or `super`. |
| `input { … }` | XKB layout / variant / options, key `repeat-delay` / `repeat-rate`, and `mouse { }` / `touchpad { }` settings. See [Input devices](@/docs/input.md). |
| `pan-step 200` | Pixels moved per pan action. |
| `gaps 0` | Spacing (px) between tiled windows. `0` = gapless. |
| `zoom-steps 1.0 0.5` | The zoom ladder: descending factors in `(0, 1]`, at least one. Fit-plane is always appended as the last rung, and a step that would zoom out past it is skipped. |
| `resize { step-px step-share }` | Keyboard resize steps. `step-px`: pixels for absolute targets (column width, row height, floats), must be > 0. `step-share`: a share fraction for weighted targets (splits, cells), strictly between 0 and 0.5. |
| `animations { enable duration-ms curve }` | Pan/zoom/window-move easing. `enable #false` (or `duration-ms 0`) = instant. |
| `gestures { … }` | Finger counts for the touchpad and touchscreen pan, plane-switch and zoom gestures. See [Input devices](@/docs/input.md#touchpad-gestures). |
| `layout { min-size }` | The smallest column width / row height (px) that resizing will leave. |
| `debug { trace #false }` | When on, appends every action and its resolved target to `~/.local/state/atlaswm/trace.log`. |
| `appearance { … }` | Tab strip colours, window border width/colours, the resize-target highlight, and the jump-to-window label font/size/colours/keys. See [Look and animations](@/docs/appearance.md). |
| `binds { … }` | The keybind table, one `"<pattern>" "<action>"` per line. See [Keybindings](@/docs/keybindings.md). |
| `submaps { … }` | Modal bind tables (resize / planes / pan / your own). See [Keybindings](@/docs/keybindings.md#submaps). |
| `rules { … }` | Window rules: match by app-id/title (regex), override target plane / tags / float / size / open-as-tab. See [Concepts](@/docs/concepts.md#window-rules). |
| `anchors { … }` | Named viewport bookmarks seeded onto plane 1. See [Concepts](@/docs/concepts.md#anchors). |
| `spawn-at-startup "cmd" "args"…` | Launch a program once at session start (a bar, wallpaper, …). Repeatable; not re-run on live reload. |
| `outputs { … }` | Place monitors by connector name, and set each one's starting plane, rotation, scale, display mode and variable refresh rate. See [Multiple monitors](@/docs/multi-monitor.md). |
| `idle { timeout command }` | Built-in auto-lock: after `timeout` seconds idle, run `command` (your locker). Off by default. See [Locking and the session](@/docs/session.md). |

## A minimal config

A handful of lines is usually enough. A common starting point:

```kdl
mod "super"
gaps 8

input {
    xkb-layout "fr"
}

animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}

spawn-at-startup "waybar"
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"

binds {
    "Mod+d" "spawn:wofi --show drun"
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
}
```

This keeps every default bind, adds two of your own, picks Super as the mod,
turns on 8 px gaps and animations, sets azerty, and starts a bar and a
wallpaper with the session.

## The full reference

The configuration reference lists every key with its compiled-in default value
and an inline comment. It is reproduced verbatim from `DEFAULT_CONFIG`, and a
unit test keeps it from drifting from the code, so it is the authoritative
list:

- In the repo: [`docs/config-reference.md`](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md)
- Or print it from a running session: `atlasctl default-config`

Copy the exact syntax for `rules`, `anchors`, `outputs`, `idle`, the
width/height ratio verbs, marks, groups and the rest from the reference. They
are all shown as commented examples that you can uncomment and edit.
