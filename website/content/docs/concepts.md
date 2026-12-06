+++
title = "Concepts"
description = "Planes, tags, gather/summon scratchpads, the overview, anchors, marks, window rules and groups: the primitives you combine into a workflow."
weight = 180

[extra]
family = "reference"
+++

The [mental model](@/docs/mental-model.md) covers a single plane: rows, columns,
cells, splits, tabs and floats. This page covers the primitives built *on top*
of it. None of them is a mode you are locked into, and they can be combined.

## Planes

A **plane** is an independent canvas with its own windows. atlaswm holds a
**pool** of planes and shows exactly one at a time: the active plane fills the
viewport, and the others stay idle in the background. Switching is instant and
loses nothing. The pan and zoom belong to the monitor, not to the plane: a
switch keeps the monitor's pan and zoom, then scrolls to bring the new plane's
focused window into view. Planes play the part of i3/sway workspaces or niri's
named workspaces, except that each one is a full 2D canvas rather than a single
screen. The pool always holds at least one plane, and closing the last window
on a plane leaves it empty, not gone.

`Mod+1`…`Mod+0` switch to plane 1…10, `Mod+Shift+1`…`0` send the focused window
there, and `Mod+semicolon` / `Mod+comma` go to the next / previous plane. The
**`planes` submap** (`Mod+p`) has the rest: `l`/`h` switch, `n` creates, `q`
closes an empty plane, and `Shift+l`/`Shift+h` move the focused window to the
next/previous plane and follow it. With a single plane, `Shift+l`/`Shift+h`
create the neighbouring plane first.

Two more actions are available for binds or `atlasctl action`:

- `plane-switch:<n>` jumps to the n-th plane (**1-based**) and creates any
  missing planes on the way, like dynamic workspaces in niri or sway. From a
  single plane, `plane-switch:3` creates planes 2 and 3 and lands you on
  plane 3.
- `plane-close` destroys the active plane, **only if it's empty**. On a plane
  that still has windows it does nothing, so such a plane is never torn down
  silently. It switches to a neighbouring plane first, and it never empties the
  pool. Run through `atlasctl` from a terminal on that plane, it does nothing,
  because the terminal itself keeps the plane non-empty: switch to the empty
  plane and press `q` in the planes submap instead.

Window ids are unique across all planes, and a window keeps its id when it moves
to another plane: it is the same client with the same content. Over IPC,
`atlasctl query planes` lists the pool, and each window's `plane` field tells
you which plane it lives on.

## Tags

A **tag** is a free-form label you put on a window, such as `work`, `chat` or
`mail`: any name for a working set. Tags are independent of planes and of the
layout geometry. Tagging never moves a window, and windows on different planes
can carry the same tag. A window can carry any number of tags, kept sorted and
without duplicates. They follow the window by id (moving, floating or
fullscreening it leaves them untouched) and are dropped when it closes.

Four verbs act on the **focused** window:

- `window-tag-toggle:<name>` adds the tag if it is absent and removes it if it
  is present.
- `window-tag-add:<name>` / `window-tag-remove:<name>` set or unset it
  explicitly, and do nothing when the tag is already in that state.
- `window-tag-clear` removes every tag at once.

The tag name is everything after the first `:`, with surrounding spaces
trimmed. An empty name is rejected.

There are **no default tag binds**: tag names are your own, so the default
config can't guess them. Bind your own (`"Mod+F4" "window-tag-toggle:work"`) or
use `atlasctl`. Tags are also what `gather` and `summon` act on, and window
rules can add them when a window opens.

## Scratchpads: gather and summon

A tag names a working set. **Gather** and **summon** show that whole set at
once, temporarily and without moving anything. Both are a *live borrow*:
nothing leaves its home plane, and dismissing restores everything exactly as it
was.

### Gather

`gather-toggle:<tag>` pulls every window carrying `<tag>`, wherever it lives,
into a temporary tiled view that **replaces** your current view. If no window
carries the tag, the toggle does nothing (the trace logs it). The view is
fully interactive: focus, resize, move, tab and fullscreen all work in it.
Dismiss it (toggle the same tag again, or run `gather-dismiss`) and every plane
is restored, with each window back where it was. A window spawned during a
gather opens on the real active plane, so a terminal you open meanwhile isn't
lost on dismiss. Closing a gathered window closes it everywhere, and any plane
switch dismisses the gather first. Toggling a different tag while gathered
gathers the new set instead.

### Summon

Gather replaces your view; `summon-toggle:<tag>` **overlays** it instead. It
floats every window carrying `<tag>` that lives on another plane over your
current plane, so you can look at the working set without leaving where you
are. A tagged window already on the current plane stays tiled; summon only
brings in the ones from other planes. If there are none, the toggle does
nothing (the trace logs it). The summoned windows are ordinary floating
windows, and you can use them as usual. They cascade from the center of the
visible area. Toggle the same tag again (or run `summon-dismiss`) to hide them.
Closing a summoned window closes it everywhere, closing the last one dismisses
the summon, and any plane switch dismisses it too.

{{ clip(name="recipe-scratchpad", alt="A terminal tagged scratch, which lives on another plane, is summoned over the current view as a float, dismissed, and summoned again from another column.") }}

Gather and summon are **mutually exclusive**: only one scratchpad view can be
open at a time, so summoning dismisses an active gather, and gathering
dismisses an active summon. Neither has a default bind; bind your own or use
`atlasctl`.

## Zoom

The view zooms along a fixed **ladder**: `Mod+z` steps out
(`100% → 50% → fit-plane`) and `Mod+Shift+z` steps back in. The steps come from
the `zoom-steps` config key. Each step keeps the center of the view fixed, then
scrolls if needed to keep the focused window in view. The last rung,
**fit-plane**, frames every window on the plane, floats included, with a small
margin, centered on them. A step that would zoom out farther than fit-plane is
skipped: when a few windows fit at 90 %, `Mod+z` goes from 100% straight to
fit-plane. One more step out opens the overview.

Zoom is a plain level, not a mode. While zoomed you keep working (focus, spawn,
close, resize, drag floats and seams), and none of it snaps the zoom back. Only
the verbs that jump to a given window (marks, `window-jump`, recent windows,
`window-focus-back`) land at 100%, centered on that window. Fit
never zooms *in*: a plane that already fits stays at 100%. It is also a
snapshot, so windows added later don't re-fit until you fit again. The
compositor scales the picture itself: clients keep rendering at their native
size, so a zoom step costs no round-trip to them.

## Overview

A plane fills the viewport; the **overview** shows every plane at once. Toggle
it with `overview-toggle`, or keep zooming out: one step past fit-plane (`Mod+z`
again at the last rung) opens it, so the ladder runs
`100% → 50% → fit → overview`. Each plane becomes a live, scaled mini-canvas in
a grid. Windows keep rendering (a `watch date` keeps ticking), and the active
plane has an accent frame.

{{ shot(name="overview", alt="The overview: three planes shown as scaled, live previews.", caption="The overview with three planes. The active plane has the accent frame. Clicking a window goes to it.") }}

The overview is for navigation only. Click a window to jump to its plane with
that window focused, or click an empty plane to jump there. The overview then
closes and you land on a real plane. A click outside every cell does nothing.
While it is open the normal binds are inert, and only the exits work (Escape,
zoom-in, or `overview-toggle` again). Zooming in leaves the overview for the
active plane at the zoom you had before: fit-plane, if you came down the
ladder. You can also drag a window from one plane's cell to another plane's
cell to move it there. The window doesn't follow the cursor: the highlighted
drop-target cell is the only cue. A plain click still jumps.

`Mod+o` toggles the overview, and zooming out past fit-plane opens it too.

## Anchors

An **anchor** is a named viewport bookmark on a plane: a spot you can jump back
to.

- `anchor-set:<name>` records the active plane's current view center.
- `anchor-jump:<name>` re-centers the viewport on it. The jump doesn't depend
  on zoom, because the stored value is a plane coordinate.
- `anchor-clear:<name>` drops it.

Anchors are per-plane: the same name on plane 2 is a different spot than on
plane 1. You can seed anchors on plane 1 from the config, which is useful for a
fixed layout you always return to:

```kdl
anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
}

binds {
    "Mod+a" "anchor-jump:hub"
    "Mod+i" "anchor-jump:mail"
}
```

Anchors are the basis of a [hub-and-satellite
workflow](@/docs/recipe-spatial-hub.md), where working sets are spread across
one big plane and you jump between them by name.

## Marks

**Marks** work as in vim: you set a mark on a window and jump back to it later.
The case of the name sets the scope:

- **lowercase** = local (per-plane): the same name is a different window on each
  plane.
- **UPPERCASE** = global: one session-wide table; the jump follows the window
  across planes.

```text
mark-set:<name>     mark the focused window
mark-jump:<name>    focus the marked window (switches plane if needed)
mark-clear:<name>   drop the mark
```

By default, `Mod+m` followed by a letter marks the focused window, and
`Mod+Shift+m` followed by the same letter jumps to it. Shift with the letter
gives an UPPERCASE (global) mark, and Escape cancels. A one-line hint shows
while atlaswm waits for the letter. Marks exist only at runtime: window identity isn't stable across
restarts, so marks aren't seeded from config. A mark is cleared automatically
when its window closes.

**Jump-to-window** (`window-jump`) is related. It labels every window currently
on screen with a letter, and pressing the letter focuses that window. It lets
you focus a visible window without having to remember a mark.

{{ shot(name="window-jump", alt="Jump mode: a letter badge on each visible window.", caption="`window-jump` puts a letter on each window in view. Pressing the letter focuses that window.") }}

## Window rules

A rule matches a window by app-id and/or title (regex) when it opens, and
overrides where and how the window lands. When several rules match, they
**cascade** in document order: for a single value the later rule wins, and the
tags from all matching rules are combined. Rules apply to windows opened
*after* a (re)load.

```kdl
rules {
    rule {
        match app-id="^(firefox|chromium)$"
        plane 2
        tag "web"
    }
    rule {
        match title=".*Picture-in-Picture.*"
        float #true
        size 480 270
    }
    rule {
        match app-id="Slack"
        open-as-tab #true
        tag "comms"
    }
}
```

The available overrides are `plane <n>` (the 1-based target plane; the window
opens there in the background and your view stays where it is),
`tag "<name>"` (repeatable; the tags add up), `float #true`, `size <w> <h>`
(for floats) and `open-as-tab #true` (join the focused container as a tab). A
bad regex is a config error: the last good config keeps running, and you fix the
rule and let live reload apply it. Rules also match XWayland (X11) windows, by
their WM_CLASS and title.

> **Not yet:** tags are added only by the `window-tag-*` verbs and by these
> rules. There's no per-app "always open at anchor Y" yet (spawn-at-anchor is
> deferred). The closest equivalent today is a `plane <n>` rule plus an
> `anchor-jump` bind.

## Groups

A **group** is a connected tiled cluster. A plane can hold several disconnected
groups: clusters of tiles that sit apart on the canvas, the way working sets do
in driftwm.

- `terminal-spawn:group` starts a fresh cluster at the viewport top-left.
- `group-next` / `group-prev` switch between the clusters on a plane (restoring
  each group's focus).
- `group-to-plane-next` / `group-to-plane-prev` / `group-to-plane:<n>` move the
  **whole focused group** to another plane intact, and follow it. Window ids
  don't change, so the tags move with the windows.
- `group-tag-toggle:<name>` (and `-add` / `-remove` / `group-tag-clear`) tag
  every window in the group at once. These use the same tags as single windows,
  so `gather` or `summon` on that tag shows the whole group temporarily, with
  nothing else to set up.

A common setup puts these in a one-shot `groups` submap:

```kdl
binds {
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "L" "group-to-plane-next"
        "t" "group-tag-toggle:work"
        "Escape" "submap-exit"
    }
}
```

> **Not yet:** moving individual windows *between* groups, repositioning a
> group, and geometric focus across groups are not implemented. Groups move and
> are tagged as a unit, and windows can't yet be moved from one group to
> another.

## Where to go next

These primitives are kept small so that they can be combined. The
[workflow recipes](@/docs/recipe-niri-like.md) show four ways to combine them,
each with a config you can copy.
