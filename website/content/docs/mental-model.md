+++
title = "Mental model"
description = "Plane, viewport, rows, columns, cells, tabs, splits and floats: the terms the keybinds are built on."
weight = 40

[extra]
family = "learn"
+++

atlaswm is a tiling Wayland compositor built around an **infinite 2D plane**.
This page defines the terms it uses. Once you know them, the keybinds are easy
to predict.

## Plane and viewport

A **plane** is an unbounded 2D canvas. Windows live at coordinates on it, and it
extends in every direction: there is no "screen edge" where the layout stops.

Your monitor is a **viewport**: a rectangle that looks onto part of the plane.
You pan it in both X *and* Y, unlike a 1D scrollable strip, and you zoom it out
to see more at once. The viewport belongs to the *monitor*, not the plane, so
with two monitors each one can look at a different spot.

```text
        the plane (unbounded)
   ┌───────────────────────────────────────────┐
   │   ┌──────┐                                 │
   │   │ mail │     ┌─────────────────┐         │
   │   └──────┘     │                 │  ← your viewport (the monitor)
   │                │  [term][editor] │         │
   │   ┌────────┐   │                 │         │
   │   │ chat   │   └─────────────────┘         │
   │   └────────┘                ┌────────┐     │
   │                             │ browser│     │
   │                             └────────┘     │
   └───────────────────────────────────────────┘
```

Pan with `Mod+Ctrl+h/j/k/l`; zoom out and in with `Mod+z` / `Mod+Shift+z`. The
viewport follows focus: moving focus to an off-screen window scrolls it into
view.

{{ shot(name="plane-fit", alt="Zoomed out until the whole plane fits on screen: two groups of terminals far apart.", caption="Zoomed out to fit the whole plane. The two groups of windows are far apart on the same plane.") }}

## Rows, columns, cells

Within a plane, tiled windows are organised in a hierarchy:

- A plane is a vertical stack of **rows**.
- A row is a horizontal run of **columns**.
- A column is a vertical stack of **cells**.

```text
 row 0:  [ col0 ][ col1 ][ col2 ]
 row 1:  [ col0 ][ col1 ]
            │
            └ a column is cells stacked top-to-bottom:
                 ┌──────┐
                 │ cell │
                 ├──────┤
                 │ cell │
                 └──────┘
```

`Mod+Return` opens a new window in a new column, and `Mod+Shift+Return` opens
one stacked below, in the same column. Move focus with `Mod+h/j/k/l`; move the
*window* with `Mod+Shift+h/j/k/l` (pushing it past the top or bottom edge
creates a new row).

## Cells, splits and tabs

A cell can hold more than one window. It can contain a tree of any depth:

- **Splits**: a cell can split horizontally or vertically into more panes, and
  each pane can split again. This is where i3/sway-style nesting happens.
- **Tabs**: a column's stack can collapse into a single **tabbed** cell. Only
  the active tab is shown, and you cycle through them. Hidden tabs are
  unmapped, so they cost nothing.

## Floats and fullscreen

- A **floating** window is lifted out of the tiling and positioned freely; drag
  it with `Mod` + left-drag, resize with `Mod` + right-drag.
- **Fullscreen** gives one window the whole output, above bars and everything
  else. Toggling it off puts the window back in its tiled slot.

## Beyond one plane

atlaswm has more than a single plane. It gives you a **pool of planes** (like
workspaces, but each one is its own infinite canvas), free-form **tags** on
windows, **gather/summon** scratchpads that bring tagged windows together
temporarily, disconnected **groups** (clusters of tiles you can move and tag as
a unit), **anchors** (named viewport bookmarks), and a global **overview** that
shows every plane as a live mini-canvas. You combine these primitives into your
own workflow.

Next, [install atlaswm](@/docs/installation.md) and go through the
[first run](@/docs/first-run.md). [Concepts](@/docs/concepts.md) covers
planes, tags, scratchpads, anchors, marks and groups in more depth, and the
[workflow recipes](@/docs/recipe-niri-like.md) combine these primitives into
ready-to-use configs.
