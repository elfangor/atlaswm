+++
title = "Recette : moyeu spatial et satellites"
description = "Un moyeu central avec des satellites dispersés sur un grand plan ; sautez entre eux par ancre nommée ou marque de fenêtre. Le flux que seul un plan infini rend possible."
weight = 130
+++

<!-- TODO: translate to fr (currently mirrors the English copy) -->

This is the one a strip can't do. Lay a **central hub** of windows in the middle
of a plane, scatter **satellite** working sets around it — mail to the right, a
reference stack below, chat off to one corner — and travel between them by
**name**, not by paging. [Anchors](@/docs/concepts.md#anchors) are viewport
bookmarks; [marks](@/docs/concepts.md#marks) bookmark windows. Together they turn
the canvas into a map you navigate spatially.

## What it feels like

You don't switch workspaces; you *go somewhere*. `Mod+a` snaps the viewport back
to the hub. `Mod+e` flies to the mail satellite. A window mark jumps straight to a
specific terminal wherever it sits. The plane has a stable geography — the same
things are always in the same place — so navigation becomes muscle memory pointed
at *places*, like rooms in a house, rather than indexed tabs.

## The atlaswm primitives it uses

- **Anchors** — named viewport positions, seeded from config and jumped to by
  bind (`anchor-set` / `anchor-jump`).
- **Marks** — vim-style bookmarks on windows; lowercase = per-plane, UPPERCASE =
  global across planes.
- **One big plane** (optionally a few) as the stable geography.
- **Pan and zoom** to move between and survey the layout.

## Config

Seed the hub and its satellites as anchors on plane 1, then bind jumps:

```kdl
mod "super"

anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
    "ref"  x=0    y=2500
    "chat" x=-3500 y=0
}

binds {
    // Fly to a place by name.
    "Mod+a" "anchor-jump:hub"
    "Mod+e" "anchor-jump:mail"
    "Mod+x" "anchor-jump:ref"
    "Mod+c" "anchor-jump:chat"

    // Drop a new anchor at the current view, or clear one.
    "Mod+Shift+a" "anchor-set:hub"

    // Window marks: a mark submap to set, a jump submap to jump.
    "Mod+m" "submap:mark"
    "Mod+apostrophe" "submap:jump"

    // Zoom out to survey the whole map, back in to land.
    "Mod+z" "zoom-out"
    "Mod+Shift+z" "zoom-in"
}

submaps {
    mark oneshot=#true {
        "h" "mark-set:h"
        "m" "mark-set:m"
        "Escape" "submap-exit"
    }
    jump oneshot=#true {
        "h" "mark-jump:h"
        "m" "mark-jump:m"
        "Escape" "submap-exit"
    }
}
```

`Mod+a`/`Mod+e`/`Mod+x`/`Mod+c` re-center the viewport on each anchor (anchors
store a plane coordinate, so the jump is zoom-independent). `Mod+m h` marks the
focused window as `h`; `Mod+' h` jumps back to it later. Use an UPPERCASE mark
name (`mark-set:H`) if you want the jump to follow that window even across planes.

> **Not yet:** there's no "this app always *opens* at anchor Y" (spawn-at-anchor
> is deferred). The closest today is a [window rule](@/docs/concepts.md#window-rules)
> sending an app to a fixed plane plus an `anchor-jump` bind to reach it.

<figure class="viewport-frame" style="margin:1.5rem 0">
  <figcaption class="viewport-frame__tab">GIF</figcaption>
  <div class="viewport-frame__inner">
    <div class="media-slot" role="img" aria-label="Spatial hub-and-satellite: a central hub on the plane with satellite working sets around it, jumping between them by named anchor and zooming out to survey the whole map.">
      <span><b>GIF</b>spatial hub-and-satellite — jumping between a hub and its satellites by anchor.</span>
    </div>
  </div>
</figure>

## When to use it

- You have a fixed set of contexts you return to constantly and want them in
  fixed *places*.
- You think in geography, not in lists — "mail is to the right of the hub."
- You want the one workflow a 1D scrollable strip fundamentally can't offer.

## Mix it up

Pair anchors with [groups](@/docs/concepts.md#groups) so each satellite is a
relocatable cluster; [tag](@/docs/concepts.md#tags) the satellites and
gather/summon a working set into the hub on demand; spread satellites across a few
[planes](@/docs/concepts.md#planes) if one canvas isn't enough. See also
[niri-like](@/docs/recipe-niri-like.md),
[driftwm-like](@/docs/recipe-driftwm-like.md) and
[i3/sway-like](@/docs/recipe-i3-sway-like.md).
