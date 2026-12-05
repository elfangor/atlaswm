+++
title = "Keybindings"
description = "The default binds, how to rebind them, the resize / planes submaps, and how mod \"auto\" picks Alt or Super."
weight = 100

[extra]
family = "reference"
+++

Each bind is a line in the `binds` block: `"<key pattern>" "<action>"`. Every
bind below can be rebound. The only hard-wired behaviour is that **Escape
always exits a submap** (it can't be rebound, so a submap can never trap you).

## The mod key

```kdl
mod "auto"
```

`Mod` is the modifier every bind references. `auto` (the default) resolves to
**Alt when running nested** (the host compositor owns Super) and **Super on a
real session** (the DRM backend), so the same config works both nested and in
a session. Override it explicitly with `mod "alt"` or `mod "super"`; an
explicit value always wins. Throughout the docs, `Mod` means whatever this
resolves to.

Key patterns combine modifiers with `+`: `Mod`, `Shift`, `Ctrl`, `Alt`, `Super`,
then the key (`Return`, `space`, `Tab`, `period`, a letter, …). Binds follow the
**physical key that carries the symbol** (on any level of your layout). On
azerty, `Mod+q` is the key that types `q`, and `Mod+1` is the `&`/`1` key,
unshifted. A single uppercase letter means Shift (`"Mod+L"` = `Mod+Shift+l`).

## Default binds

The defaults come in three layers: `Mod` navigates, `Mod+Shift` moves the
window, and `Mod+Ctrl` moves the viewport. Less common structural verbs live in
submaps. Inside a submap, `F1` lists its keys at the bottom of the screen
(press it again to hide them). `Mod+F1` shows every bind, and
`atlasctl query binds` prints them as JSON.

{{ shot(name="cheatsheet", alt="The bind cheatsheet: every bind and its action, in columns over the desktop.", caption="`Mod+F1` lists every bind. Escape closes the list.") }}

| Keys | Action |
|---|---|
| `Mod+Return` / `Mod+Shift+Return` | new terminal in a new column / stacked below |
| `Mod+h/j/k/l` | move focus |
| `Mod+1` … `Mod+0` | switch to plane 1 … 10 |
| `Mod+semicolon` / `Mod+comma` | next / previous plane |
| `Mod+Tab` | recent windows: press the letter shown to jump there |
| `Mod+n` / `Mod+Shift+n` | next / previous tab |
| `Mod+o` | overview (every plane) |
| `Mod+m` / `Mod+Shift+m` | set / jump to a mark (the next key names it; Shift+letter = global) |
| `Mod+F1` | cheatsheet of every bind |
| `Mod+Shift+h/j/k/l` | move the window (creates a new row at the top/bottom edge) |
| `Mod+Shift+1` … `Mod+Shift+0` | send the window to plane 1 … 10 |
| `Mod+Ctrl+h/j/k/l` | pan the viewport |
| `Mod+Ctrl+plus` / `minus` / `0` | zoom in / out / reset |
| `Mod+Ctrl+f` | fit the whole plane on screen (toggle) |
| `Mod+z` / `Mod+Shift+z` | zoom out / in along the ladder |
| `Mod+scroll` | the same ladder by mouse wheel (down = out, up = in); the app under the pointer never sees the scroll |
| `Mod+s` / `Mod+Shift+s` | cycle column-width presets |
| `Mod+t` | tab / untab the focused column |
| `Mod+space` | float / re-tile the focused window |
| `Mod+f` | fullscreen toggle |
| `Mod+q` | close the focused window |
| `Mod+Shift+e` | quit |
| `Mod+w` / `Mod+r` / `Mod+p` | pan / resize / planes submap |
| `Mod+e` | structure submap: eject (`h/j/k/l`), split (`s`/`v`), stack below (`b`), tabs, float, maximize |
| `Mod+g` | groups submap: new group (`n`), next / previous (`l`/`h`), send the group to a plane (`Shift+l/h`) |
| `Mod+LeftClick` drag | move a floating window (left button only) |
| `Mod+RightClick` drag | resize: drag tiled seams, or a float's corner |

## Rebinding

Put the lines you want in your `binds` block. A line with the same pattern as a
default overrides it; a new pattern is added. You don't need to list the rest
again.

```kdl
binds {
    // override a default: make Mod+Return spawn your launcher instead
    "Mod+Return" "spawn:wofi --show drun"
    // add binds for actions that have none by default
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    "Mod+slash" "window-jump"
}
```

Action strings use the same vocabulary as `atlasctl action`, so anything you
can bind you can also run from a script. Actions that take an argument use a
colon: `spawn:<cmd>`, `window-tag-toggle:<name>`, `plane-switch:<n>`,
`column-width-set:<ratio>`, `mark-jump:<name>`. See
[Configuration](@/docs/configuration.md) and the config reference for the full
list.

The zoom verbs: `view-zoom:out` / `view-zoom:in` step the ladder,
`view-zoom:reset` jumps to 100% (`Mod+Ctrl+0`), `view-zoom:fit` jumps straight
to fit-plane (no default bind), and `view-fit-toggle` (`Mod+Ctrl+f`) flips
between fit-plane and 100%.

## Submaps

A submap is a modal bind table, like Hyprland submaps or i3 modes. A bind with
the `"submap-enter:<name>"` action enters the mode. While it is active, **its
table replaces the normal binds** (usually bare keys, without chords), unbound
keys are swallowed instead of reaching the focused app, and **Escape always
exits**. The shortcut that *entered* a submap also exits it (as a toggle), in
addition to Escape.

To try the default `pan` submap, press `Mod+w`, pan around with bare `h/j/k/l`,
and press `Escape` to leave.

> In a submap, `F1` lists its keys on screen. For an indicator that stays
> visible, the `atlas-submap` waybar module (see
> [Integration](@/docs/integration.md)) shows the active submap in your bar.

### The resize submap (`Mod+r`)

Resize verbs target **innermost-first**: they resize the nearest part of the
layout around the focused window that can change size on that axis, and move
outward when there isn't one.

{{ shot(name="submap-help", alt="Inside the resize submap, F1 shows the submap's keys at the bottom of the screen.", caption="In a submap, `F1` lists its keys. This is the resize submap.") }}

| Key (in the submap) | Action |
|---|---|
| `h` / `l` | shrink / grow horizontally (nearest split share, else the column width; later columns slide over) |
| `j` / `k` | shrink / grow vertically (nearest split share, else the cell share, else the row height) |
| `Shift+j` / `Shift+k` | shrink / grow the whole row (rows below slide) |
| `s` | cycle column-width presets |
| `Escape` / `Return` | leave the submap |

While the resize submap is active, the region a resize will affect is
**outlined on screen** in the `resize-highlight` colour, so you can always see
which target innermost-first has picked. Floats resize with the same keys, in
pixel steps. Step sizes come from `resize { step-px step-share }`.

Cell and split sizes are share **weights**, so they survive structure changes.
A window spawned into a resized column gets an equal share and the others keep
their ratios. Closing one child of a split keeps the others at their on-screen
sizes.

By mouse, `Mod+RightClick`-drag on a tiled window grabs the two seams nearest
the press point, one per axis (the quadrant you press in picks them), so a
diagonal drag resizes both at once. Where there is no seam, at the outer left
edge of column 0 or the top edge of row 0, the drag resizes that column or row
itself. On a float, the drag resizes from the corner nearest the pointer, and
the app's own resize handles (CSD edges and corners) work too.

### The planes submap (`Mod+p`)

| Key (in the submap) | Action |
|---|---|
| `l` / `h` | switch to the next / previous plane |
| `n` | create a fresh plane and switch to it |
| `q` | close the active plane (only if it's empty) |
| `Shift+l` / `Shift+h` | move the focused window to the next / previous plane (and follow it) |
| `Escape` / `Return` | leave the submap |

### Your own submaps

Declare a submap and a bind that enters it. Add `oneshot=#true` to make the
submap exit after its first action, which suits a mode for a single command.
Without it, a submap stays active until you leave it.

```kdl
binds {
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "Escape" "submap-exit"
    }
}
```

## A note on azerty

Binds match the physical key that carries a symbol, so the defaults work on
any layout: `Mod+1` is the `&`/`1` key on azerty, unshifted, and punctuation
binds follow the key that types the character. You don't need to rebind
anything, once atlaswm uses your layout: set `input { xkb-layout "fr" }` in
the config, or, nested with no config, start it with `XKB_DEFAULT_LAYOUT=fr`.
Without either, atlaswm reads the keys as US qwerty.
