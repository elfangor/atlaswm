+++
title = "Recipe: niri-like"
description = "One row of columns that scrolls along X, as in niri, on a 2D plane. The horizontal scrollable strip, with the second dimension there when you want it."
weight = 60

[extra]
family = "learn"
+++

[niri](https://github.com/niri-wm/niri) moved tiling away from a fixed grid of
workspaces: windows live in an endless **horizontal strip** of columns, and you
scroll along it. atlaswm has the same strip, and in atlaswm it is one row of a
2D plane. Use the plane like niri's strip and it behaves like niri; the
vertical axis is there as soon as you want it.

## What it feels like

You spawn windows into columns that extend to the right. Moving focus left or
right scrolls the viewport to keep the focused column in view, and there is no
"screen edge" where the layout stops. New work extends the strip. When a column
gets busy you stack windows in it (the vertical axis), but the default movement
is horizontal: a long, scrollable run of columns.

## The atlaswm primitives it uses

- **One plane**, used as a single row: columns across, panning along X.
- **Focus that scrolls the viewport**: moving focus to an off-screen column
  pans to it (built in; no config needed).
- **Pan in X** for free scrolling without moving focus.
- **Column-width presets** (`column-width-cycle`) for setting column widths the
  way niri does.

## Config

Copy this into `~/.config/atlaswm/config.kdl`. It keeps every default and adds
explicit binds for moving along the horizontal strip:

```kdl
// Spawn into a new column to the right; stack vertically only when you ask.
binds {
    "Mod+Return" "terminal-spawn"
    "Mod+Shift+Return" "terminal-spawn:below"

    // Move focus along the strip (scrolls the viewport to follow).
    "Mod+h" "window-focus:left"
    "Mod+l" "window-focus:right"
    "Mod+k" "window-focus:up"
    "Mod+j" "window-focus:down"

    // Carry the focused window along the strip.
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+l" "window-move:right"

    // Free-scroll the strip without moving focus.
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+l" "view-pan:right"

    // niri-style column width: cycle the presets.
    "Mod+s" "column-width-cycle"
    "Mod+Shift+s" "column-width-cycle-back"

    // Snap a column to a fraction of the screen.
    "Mod+u" "column-width-set:1/3"
    "Mod+i" "column-width-set:2/3"
    "Mod+Shift+f" "column-width-set:1"
}
```

{{ clip(name="recipe-niri", alt="Focus moves right along a row of columns, one column changes width, and a window moves left.") }}

## When to use it

- You already think in niri's scrollable strip and want it on Wayland with a
  Smithay core.
- You prefer *one long workspace* to many small ones, and extend it to the
  right instead of switching.
- You want the option of the second dimension (push a window past the top/bottom
  edge to start a row) without committing to it.

## Mix it up

You can stay one-dimensional or use more of atlaswm: stack windows vertically
when a column fills up, add a few [planes](@/docs/concepts.md#planes) for the
occasional separate context, or zoom out (`Mod+z`) to a fit-plane overview of
the whole strip. See the other recipes
([driftwm-like](@/docs/recipe-driftwm-like.md),
[i3/sway-like](@/docs/recipe-i3-sway-like.md),
[spatial hub](@/docs/recipe-spatial-hub.md)), or
[build your own](@/docs/concepts.md).
