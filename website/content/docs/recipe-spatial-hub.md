+++
title = "Recipe: spatial hub-and-satellite"
description = "A central hub with satellites spread across one big plane, reached by named anchor or window mark. This workflow depends on the plane being infinite."
weight = 50

[extra]
family = "learn"
+++

A scrollable strip can't support this workflow. You lay out a **central hub** of
windows in the middle of a plane and spread **satellite** working sets around
it (mail to the right, a reference stack below, chat in one corner), then move
between them by name instead of paging.
[Anchors](@/docs/concepts.md#anchors) are viewport bookmarks, and
[marks](@/docs/concepts.md#marks) bookmark windows. Together they let you
navigate the canvas like a map.

## What it feels like

Instead of switching workspaces, you go to a place. `Mod+a` brings the viewport
back to the hub. `Mod+i` moves it to the mail satellite. A window mark jumps
straight to a specific terminal wherever it sits. The plane has a stable
layout, with the same things always in the same place, so your muscle memory
points at *places*, like rooms in a house, rather than at numbered tabs.

## The atlaswm primitives it uses

- **Anchors**: named viewport positions, seeded from config and jumped to by
  bind (`anchor-set` / `anchor-jump`).
- **Marks**: vim-style bookmarks on windows; lowercase = per-plane, UPPERCASE =
  global across planes.
- **One big plane** (optionally a few) as the fixed map.
- **Pan and zoom** to move around and see the whole layout.

## Config

Seed the hub and its satellites as anchors on plane 1, then bind jumps:

```kdl
anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
    "ref"  x=0    y=2500
    "chat" x=-3500 y=0
}

binds {
    // Fly to a place by name.
    "Mod+a" "anchor-jump:hub"
    "Mod+i" "anchor-jump:mail"
    "Mod+x" "anchor-jump:ref"
    "Mod+c" "anchor-jump:chat"

    // Move the hub anchor to the current view.
    "Mod+Shift+a" "anchor-set:hub"

    // Zoom out to survey the whole map, back in to land.
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
}
```

`Mod+a`/`Mod+i`/`Mod+x`/`Mod+c` re-center the viewport on each anchor (anchors
store a plane coordinate, so the jump doesn't depend on zoom). Window marks
use the default binds: `Mod+m h` marks the focused window as `h`, and
`Mod+Shift+m h` jumps back to it later. Press `Shift+h` instead of `h` for a
global mark (`H`), which the jump follows even across planes.

> **Not yet:** there's no "this app always *opens* at anchor Y" (spawn-at-anchor
> is deferred). The closest today is a [window rule](@/docs/concepts.md#window-rules)
> sending an app to a fixed plane plus an `anchor-jump` bind to reach it.

{{ clip(name="recipe-spatial", alt="The view jumps between three anchored areas, zooms out to show them all, and returns to the hub.") }}

## When to use it

- You have a fixed set of contexts you return to constantly and want them in
  fixed *places*.
- You think in terms of places rather than lists: "mail is to the right of the
  hub."
- You want a workflow that a 1D scrollable strip can't offer.

## Mix it up

Pair anchors with [groups](@/docs/concepts.md#groups) so that each satellite is
its own cluster of windows. [Tag](@/docs/concepts.md#tags) the satellites and
gather or summon a working set into the hub on demand. Spread satellites across
a few [planes](@/docs/concepts.md#planes) if one canvas isn't enough. See also
[niri-like](@/docs/recipe-niri-like.md),
[driftwm-like](@/docs/recipe-driftwm-like.md) and
[i3/sway-like](@/docs/recipe-i3-sway-like.md).
