+++
title = "Keybindings"
description = "The default binds, how to rebind them, the resize / planes submaps, and how mod \"auto\" picks Alt or Super."
weight = 50
+++

Every bind is a line in the `binds` block: `"<key pattern>" "<action>"`. Every
bind below is rebindable; nothing here is hard-wired except **Escape always
exits a submap** (it can't be rebound into a trap).

## The mod key

```kdl
mod "auto"
```

`Mod` is the modifier every bind references. `auto` (the default) resolves to
**Alt when running nested** (the host compositor owns Super) and **Super on a
real session** (the DRM backend) — so you don't need a different config for
nested vs session. Override it explicitly with `mod "alt"` or `mod "super"`; an
explicit value always wins. Throughout the docs, `Mod` means whatever this
resolves to.

Key patterns combine modifiers with `+`: `Mod`, `Shift`, `Ctrl`, `Alt`, `Super`,
then the key (`Return`, `space`, `Tab`, `period`, a letter, …). Binds follow the
**physical key that carries the symbol** (on any level of your layout) —
`Mod+q` on azerty is the key that types `q`, and `Mod+1` is the `&`/`1` key,
unshifted. A single uppercase letter means Shift (`"Mod+L"` = `Mod+Shift+l`).

## Default binds

Three layers: `Mod` navigates, `Mod+Shift` moves the thing, `Mod+Ctrl` moves
the camera. Rarer structural verbs live in submaps; inside one, `F1` lists its keys at
the bottom of the screen (press it again to hide them). `Mod+F1` shows every
bind.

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
| `Mod+scroll` | the same ladder by mouse wheel (down = out, up = in) |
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

Drop the lines you want into your `binds` block. Same pattern as a default =
override; new pattern = added. You don't re-list the rest.

```kdl
binds {
    // override a default: make Mod+Return spawn your launcher instead
    "Mod+Return" "spawn:wofi --show drun"
    // add new ones (these have no default — the action exists, the bind doesn't)
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    "Mod+slash" "window-jump"
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
}
```

The action string is the same vocabulary `atlasctl action` accepts — anything
bindable is invocable from a script too. Actions that take an argument use a
colon: `spawn:<cmd>`, `window-tag-toggle:<name>`, `plane-switch:<n>`,
`column-width-set:<ratio>`, `mark-jump:<name>`. See
[Configuration](@/docs/configuration.md) and the config reference for the full
list.

## Submaps

A submap is a modal bind table (Hyprland submaps / i3 modes). A bind with the
`"submap-enter:<name>"` action enters the mode; while it's active **its table replaces
the normal binds** (typically bare keys — no chords), unbound keys are swallowed
instead of reaching the focused app, and **Escape always exits**. The shortcut
that *entered* a submap also exits it (toggle), on top of Escape.

Try the default `pan` submap: `Mod+w`, then pan around with bare `h/j/k/l`,
`Escape` to leave.

> No on-screen indicator ships in the compositor, but the `atlas-submap` waybar
> module (see [Integration](@/docs/integration.md)) shows the active submap so
> you never get stuck in one unaware.

### The resize submap (`Mod+r`)

Resize verbs target **innermost-first**: they resize the closest thing around the
focused window that flexes on that axis, falling outward when there isn't one.

| Key (in the submap) | Action |
|---|---|
| `h` / `l` | shrink / grow horizontally (nearest split share, else the column width) |
| `j` / `k` | shrink / grow vertically (nearest split share, else the cell share, else the row height) |
| `Shift+j` / `Shift+k` | shrink / grow the whole row |
| `s` | cycle column-width presets |
| `Escape` / `Return` | leave the submap |

While the resize submap is active, the region a resize will affect is **outlined
on screen** (the `resize-highlight` colour), so the innermost-first target is
never a surprise. Steps come from `resize { step-px step-share }`.

### The planes submap (`Mod+p`)

| Key (in the submap) | Action |
|---|---|
| `l` / `h` | switch to the next / previous plane |
| `n` | create a fresh plane and switch to it |
| `q` | close the active plane (only if it's empty) |
| `Shift+l` / `Shift+h` | move the focused window to the next / previous plane (and follow it) |
| `Escape` / `Return` | leave the submap |

### Your own submaps

Declare a submap and an enter-bind for it. Add `oneshot=#true` to make it exit
after its first action (handy for a "do one thing then get out of the way"
mode); the default is sticky.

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
binds follow the key that types the character. Nothing to rebind.
