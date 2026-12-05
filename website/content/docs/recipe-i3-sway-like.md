+++
title = "Recipe: i3 / sway-like"
description = "Planes as numbered workspaces, recursive h/v splits, WM-level tabs and familiar i3 binds: manual tiling on an infinite canvas."
weight = 70

[extra]
family = "learn"
+++

i3 and sway are manual tilers: you split containers horizontally or vertically,
nest them, collapse stacks into tabs, and page between numbered workspaces.
atlaswm has all of those pieces: recursive splits, WM-level tabs, and a pool of
[planes](@/docs/concepts.md#planes) you can use like workspaces. i3 habits
carry over cleanly, with an infinite plane under each workspace instead of a
fixed screen.

## What it feels like

`Mod+1`…`Mod+9` jump between planes used as workspaces. Within a plane you split
the focused cell horizontally or vertically, and the new window lands *in
place*, as in i3; nested splits give you the classic container tree. Collapse a
column into tabs when it gets crowded. Layout control is deliberate and manual,
as in i3. The difference is that each workspace is a 2D plane, so a workspace
never "runs out of room."

## The atlaswm primitives it uses

- **Planes as workspaces** (`plane-switch:<n>`, 1-based, autocreated on demand).
- **Recursive splits in place** (`terminal-spawn:split-h` / `terminal-spawn:split-v`).
- **WM-level tabs** (`tabs-toggle`, `tab-next` / `tab-prev`).
- **Directional focus and move** (`window-focus:*`, `window-move:*`).
- **Move window to workspace** (`window-to-plane-next` / `-prev`).

## Config

```kdl
binds {
    // Workspaces = planes. plane-switch:N is 1-based and autocreates on the way.
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
    "Mod+3" "plane-switch:3"
    "Mod+4" "plane-switch:4"

    // Splits, in place (i3's split-h / split-v + the new window).
    "Mod+Ctrl+Return" "terminal-spawn:split-h"
    "Mod+Ctrl+Shift+Return" "terminal-spawn:split-v"
    "Mod+Return" "terminal-spawn"

    // Tabs (i3 stacking/tabbed layout).
    "Mod+t" "tabs-toggle"
    "Mod+n" "tab-next"
    "Mod+Shift+n" "tab-prev"

    // Directional focus + move, vim keys.
    "Mod+h" "window-focus:left"
    "Mod+j" "window-focus:down"
    "Mod+k" "window-focus:up"
    "Mod+l" "window-focus:right"
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+j" "window-move:down"
    "Mod+Shift+k" "window-move:up"
    "Mod+Shift+l" "window-move:right"

    // Float toggle + fullscreen, i3-style.
    "Mod+space" "window-float-toggle"
    "Mod+f" "window-fullscreen-toggle"
}
```

> **Number keys on azerty.** Binds follow the physical key, so `Mod+1` is the
> key marked 1 on any layout. On azerty that key types `&` without Shift, and
> `Mod+1` still works. See
> [A note on azerty](@/docs/keybindings.md#a-note-on-azerty).

{{ clip(name="recipe-i3", alt="Windows split side by side and stacked, a switch to plane 2 and back, then a column turned into tabs.") }}

## When to use it

- You're coming from i3 or sway and want your bindings and habits to carry over.
- You prefer **manual, deliberate** layout control over automatic tiling.
- You want numbered workspaces, with room to spread out inside each one.

## Mix it up

Add [window rules](@/docs/concepts.md#window-rules) to send apps to a fixed plane
(`plane 2` for the browser), the way i3's `assign` does. Use
[gather/summon](@/docs/concepts.md#scratchpads-gather-and-summon) as a more
capable version of the i3 scratchpad. When one plane gets busy, pan and zoom
within it instead of opening another. See also
[niri-like](@/docs/recipe-niri-like.md),
[driftwm-like](@/docs/recipe-driftwm-like.md) and
[spatial hub](@/docs/recipe-spatial-hub.md).
