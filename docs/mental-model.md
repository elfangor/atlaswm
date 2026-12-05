# The atlaswm mental model

atlaswm is a tiling Wayland compositor built around an **infinite 2D plane**.
Once the vocabulary clicks the rest of the keybinds follow. This page is the
vocabulary. For keybinds and config see the website's
[Keybindings](https://atlaswm.elfangor.fr/docs/keybindings/) and
[Configuration](https://atlaswm.elfangor.fr/docs/configuration/) pages; for
internals see [architecture.md](architecture.md).

## Plane and viewport

A **plane** is an unbounded 2D canvas. Windows live at coordinates on it,
extending in every direction — there is no "screen edge" the layout stops at.

Your monitor is a **viewport**: a rectangle that looks onto part of the plane.
You **pan** it (in X *and* Y — unlike a 1D scrollable strip) and **zoom** it
out to see more at once. The viewport belongs to the *monitor*, not the plane,
so with two monitors each can look at a different spot (and, later, the same
plane from two places).

```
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

Pan with `Mod+Ctrl+h/j/k/l`; zoom out/in with `Mod+z` / `Mod+Shift+z`. Focus
follows you — moving focus to an off-screen window scrolls it into view.

## How windows are arranged: rows, columns, cells

Within a plane, tiled windows are organised hierarchically:

- A plane is a vertical stack of **rows**.
- A row is a horizontal run of **columns**.
- A column is a vertical stack of **cells**.

```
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

New terminal in a new column: `Mod+Return`. Stacked below in the same column:
`Mod+Shift+Return`. Move focus with `Mod+h/j/k/l`; move the *window* with
`Mod+Shift+h/j/k/l` (pushing past the top/bottom edge creates a new row).

## Inside a cell: splits and tabs

A **cell** isn't limited to one window — it holds a small tree:

- a single **window**, or
- a **tab group** (windows stacked into tabs; only one visible, with a strip
  on top), or
- a **split** — horizontal or vertical — of child trees, nested arbitrarily.

```
 a cell containing a vertical split, whose bottom is a tab group:

   ┌─────────────────┐
   │     window A    │
   ├─────────────────┤
   │ [B*][C][D]      │  ← tab strip; B is active
   │     window B    │
   └─────────────────┘
```

Split in place from the structure submap: `Mod+e` then `s` (horizontal) / `v`
(vertical). Tab/untab a column with `Mod+t`, cycle tabs with `Mod+n` /
`Mod+Shift+n`.

When you move focus *into* a split cell from a neighbour, you land on the pane
nearest where you came from — move Right from a low window into a top/bottom
split and you arrive at the bottom pane, not the top.

## Floating and fullscreen

Any window can **float** above the tiling (`Mod+space`) — drag it with
`Mod+LeftClick`, resize with `Mod+RightClick`. **Fullscreen** (`Mod+f`) makes
the focused window cover the viewport.

## Multiple planes

There's a *pool* of planes, one active per viewport. Switch between them
(`Mod+1`…`Mod+0`, the `Mod+p` planes submap, or `plane-switch:N`) to keep separate
working sets — a "work" plane, a "comms" plane, etc. Closing the last window
on a plane leaves you on it (empty), matching how workspaces behave elsewhere.

## Working across planes: tags, gather, summon, overview

- **Tags** — free-form labels on windows (`window-tag-add:work`). Tags travel with
  the window and power the scratchpad verbs.
- **Gather** (`gather-toggle:<tag>`) — temporarily tile *every* window with a
  tag, from all planes, into one view. Dismiss and every plane is exactly as
  you left it — nothing actually moved; it was a live borrow.
- **Summon** (`summon-toggle:<tag>`) — float tagged windows from other planes
  *over* your current plane (an overlay where gather is a replacement view).
- **Overview** — zoom out past "fit" (`Mod+z`) to see *all* planes as live
  mini-canvases in a grid; click a window to jump to it, or drag a window
  between planes.

## Anchors

**Anchors** are named viewport bookmarks per plane: `anchor-set:<name>`
records the current viewport center, `anchor-jump:<name>` centers back on it
(zoom-independent — it stores a plane coordinate). Declare them in config to
seed a plane with fixed positions for a hub-and-satellite working set.

---

That's the whole model: an infinite plane of rows/columns/cells (each a tree
of splits and tabs), looked at through a pannable, zoomable, per-monitor
viewport, across a pool of planes you can tag and gather across.
