+++
title = "Recipe: driftwm-like"
description = "Disconnected clusters spread over the canvas, with pan, zoom and the overview to move between them: the driftwm working-set model on a 2D plane."
weight = 80

[extra]
family = "learn"
+++

[driftwm](https://github.com/malbiruk/driftwm) puts windows on an infinite canvas
where they snap into implicit **groups**: clusters of related work that you move
between by panning and zooming. atlaswm has built-in
[groups](@/docs/concepts.md#groups) (disconnected tiled clusters on one plane),
plus a zoom ladder and an overview for moving between them.

## What it feels like

Instead of switching workspaces, you move around the canvas. A cluster of
terminals sits in one place, a browser-and-notes cluster in another, a chat
cluster off to the side, all on the same canvas. You pan to one, zoom out to see
them all, and zoom back in on another. Each cluster keeps its own focus, so
when you come back you land where you left off.

## The atlaswm primitives it uses

- **Disconnected groups**: several tiled clusters on one plane
  (`terminal-spawn:group`, `group-next` / `group-prev`).
- **Pan in X and Y** to move around the canvas.
- **The zoom ladder** (`100% → 50% → fit-plane`) to pull back and see the whole
  set.
- **The overview** for a bird's-eye grid (here, a grid of planes if you also use
  several).
- **Group tags** so a cluster can be gathered/summoned as a unit.

## Config

```kdl
binds {
    // Roam the canvas.
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+j" "view-pan:down"
    "Mod+Ctrl+k" "view-pan:up"
    "Mod+Ctrl+l" "view-pan:right"

    // Pull back to see everything, then dive back in.
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
    "Mod+o" "overview-toggle"

    // A one-shot groups mode: start a cluster, switch between clusters,
    // tag the whole cluster at once.
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "t" "group-tag-toggle:work"
        "Escape" "submap-exit"
    }
}
```

`Mod+g n` starts a fresh cluster at the viewport top-left; `Mod+g l` / `Mod+g h`
cycle between the clusters on the plane. Pressing `Mod+z` repeatedly zooms out
to fit-plane (every cluster at once), and one more step opens the overview;
`Mod+o` goes straight to the overview.

> `Mod+o` opens the overview by default, which is the closest move to driftwm;
> the planes submap is on `Mod+p`.

{{ clip(name="recipe-driftwm", alt="The view cycles between separate groups of windows, zooms out to fit them all, then zooms back in.") }}

## When to use it

- You think spatially: "the email stuff is over *there*, the code is *here*."
- You want working sets without the rigidity of numbered workspaces.
- You like zoom-to-overview as your primary navigation, the way driftwm does.

## Mix it up

Tag a cluster (`group-tag-toggle:work`) and you can
[gather or summon](@/docs/concepts.md#scratchpads-gather-and-summon) it from
anywhere. Move a whole cluster to a fresh plane with `group-to-plane:<n>` when
one canvas gets crowded. Drop [anchors](@/docs/concepts.md#anchors) on the
clusters you revisit to jump to them by name (that is the
[spatial hub recipe](@/docs/recipe-spatial-hub.md)). See also
[niri-like](@/docs/recipe-niri-like.md) and
[i3/sway-like](@/docs/recipe-i3-sway-like.md).
