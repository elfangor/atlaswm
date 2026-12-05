+++
title = "First run"
description = "Spawn, focus, move, pan and zoom: the few keys to learn in your first five minutes on the plane."
weight = 30
+++

When the session starts, the screen is empty. What you see is the plane, an
unbounded canvas, and your monitor is a viewport onto it. This page introduces
the basic keys in the order you are likely to learn them. (`Mod` is **Alt**
nested and **Super** on a real session; this page writes `Mod`.)

If the terms used below (*plane*, *column*, *cell*) are new to you, read the
[mental model](@/docs/mental-model.md) first. It is short, and the keys make
more sense after it.

## 1. Spawn a window

```text
Mod+Return            new terminal in a new column
Mod+Shift+Return      new terminal stacked below in the same column
```

Press `Mod+Return` a few times: the terminals tile into columns, left to right.
`Mod+Shift+Return` instead stacks the next one **below** the focused window, in
the same column. These are the two tiling directions: columns across, cells
down.

## 2. Move focus

```text
Mod+h / Mod+j / Mod+k / Mod+l     focus left / down / up / right
```

The keys follow vim's directions. One window has focus at a time, and it wears
a bright border. Moving focus to a window beyond the edge of your monitor
**pans the viewport to bring it into view**, so the focused window is never
hidden past the screen edge.

## 3. Move the window

```text
Mod+Shift+h/j/k/l     move the focused window left / down / up / right
```

The same keys with Shift move the *window* instead of the focus. Push a window
past the **top or bottom** edge of the sheet and it starts a **new row**, which
gives the layout its second dimension. Rows stack vertically, and columns run
horizontally within a row.

## 4. Pan the viewport

```text
Mod+Ctrl+h/j/k/l      pan the viewport left / down / up / right
```

The viewport follows focus automatically, but you can also move it directly.
Panning in any of the four directions shows a different part of the plane
without moving any window. (A `pan` submap on `Mod+w` lets you pan with bare
`h/j/k/l`; press `Escape` to leave it.)

## 5. Zoom out to see everything

```text
Mod+z                 zoom out one step along the ladder
Mod+Shift+z           zoom back in
Mod+scroll            ride the same ladder with the mouse wheel
```

The viewport zooms as well as pans, along a fixed ladder:
`100% → 50% → fit-plane → (overview)`. The **fit-plane** rung shows every window
on the plane at once, centered. It serves as the per-plane overview, but it is
an ordinary zoom level, so you can keep working while zoomed out: click to
focus, spawn, resize, drag. Each step keeps the visible center fixed, so what
you were looking at stays in place.

One step past fit-plane opens the **global overview**, which shows every plane
in the pool as a live mini-canvas. [Concepts](@/docs/concepts.md#overview) has
more on it.

## 6. The rest of the essentials

```text
Mod+t                 tab / untab the focused column
Mod+Tab               recent windows (press a letter)
Mod+space             float / re-tile the focused window
Mod+f                 fullscreen toggle
Mod+s / Mod+Shift+s   cycle column-width presets
Mod+q                 close the focused window
Mod+Shift+e           quit atlaswm
```

Drag a floating window with `Mod`+left-drag; resize a tiled seam (or a float's
corner) with `Mod`+right-drag.

## Where to go next

- **[Keybindings](@/docs/keybindings.md)**: the full default table, how to
  rebind, and the resize and planes submaps.
- **[Configuration](@/docs/configuration.md)**: where the live-reloaded KDL
  config lives and what each block does.
- **[Concepts](@/docs/concepts.md)**: planes, tags, scratchpads, anchors,
  marks and groups, the primitives you combine into a workflow.
- **[Workflow recipes](@/docs/recipe-niri-like.md)**: configs to copy that set
  atlaswm up as a niri-like, driftwm-like, i3/sway-like or spatial setup.
