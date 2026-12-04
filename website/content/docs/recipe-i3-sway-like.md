+++
title = "Recipe: i3 / sway-like"
description = "Planes as numbered workspaces, recursive h/v splits and WM-level tabs, familiar i3 binds — the manual-tiling feel on an infinite canvas."
weight = 120
+++

i3 and sway are manual tilers: you split containers horizontally or vertically,
nest them, collapse stacks into tabs, and page between numbered workspaces.
atlaswm has all of those pieces — recursive splits, WM-level tabs, and a pool of
[planes](@/docs/concepts.md#planes) you can drive like workspaces — so it maps
onto i3 muscle memory cleanly, with an infinite plane underneath each workspace
instead of a fixed screen.

## What it feels like

`Mod+1`…`Mod+9` jump between planes-as-workspaces. Within a plane you split the
focused cell horizontally or vertically and the new window lands *in place*,
i3-style; nested splits give you the classic container tree. Collapse a column
into tabs when it's crowded. It's the deliberate, manual layout control i3 is
loved for — the difference is each workspace is a 2D atlas, so a workspace never
"runs out of room."

## The atlaswm primitives it uses

- **Planes as workspaces** (`plane-switch:<n>`, 1-based, autocreated on demand).
- **Recursive splits in place** (`terminal-spawn:split-h` / `terminal-spawn:split-v`).
- **WM-level tabs** (`tabs-toggle`, `tab-next` / `tab-prev`).
- **Directional focus and move** (`focus-*`, `move-*`).
- **Move window to workspace** (`window-to-plane-next` / `-prev`).

## Config

```kdl
mod "super"

binds {
    // Workspaces = planes. plane-switch:N is 1-based and autocreates on the way.
    "Mod+ampersand"  "plane-switch:1"
    "Mod+eacute"     "plane-switch:2"
    "Mod+quotedbl"   "plane-switch:3"
    "Mod+apostrophe" "plane-switch:4"

    // Splits, in place (i3's split-h / split-v + the new window).
    "Mod+Ctrl+Return" "terminal-spawn:split-h"
    "Mod+Ctrl+Shift+Return" "terminal-spawn:split-v"
    "Mod+Return" "terminal-spawn"

    // Tabs (i3 stacking/tabbed layout).
    "Mod+t" "tabs-toggle"
    "Mod+Tab" "tab-next"
    "Mod+Shift+Tab" "tab-prev"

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

> **The number-row caveat.** i3 binds `Mod+1`…`Mod+9`. Binds follow the *letter
> the key types*, not the physical position — so on **azerty/fr** the top-row keys
> type `&`, `é`, `"`, `'`, … (digits need Shift), which is what the example above
> binds (`ampersand`, `eacute`, `quotedbl`, `apostrophe`). On a **qwerty** layout
> use `"Mod+1" "plane-switch:1"` and so on. Match the keysyms your keyboard
> actually produces — run with `debug { trace #true }` to see what a key reports.

<figure class="viewport-frame" style="margin:1.5rem 0">
  <figcaption class="viewport-frame__tab">GIF</figcaption>
  <div class="viewport-frame__inner">
    <div class="media-slot" role="img" aria-label="i3/sway-like layout: splitting cells horizontally and vertically in place, collapsing a column into tabs, and switching between planes used as numbered workspaces.">
      <span><b>GIF</b>i3/sway-like — in-place splits, tabbed columns, and plane-as-workspace switching.</span>
    </div>
  </div>
</figure>

## When to use it

- You're coming from i3 or sway and want your bindings and habits to carry over.
- You prefer **manual, deliberate** layout control over automatic tiling.
- You want numbered workspaces — but with room to spread out inside each one.

## Mix it up

Add [window rules](@/docs/concepts.md#window-rules) to send apps to a fixed plane
(`plane 2` for the browser) the way i3's `assign` does; use
[gather/summon](@/docs/concepts.md#scratchpads-gather-and-summon) for an i3
scratchpad-on-steroids; or pan/zoom within a workspace when one plane gets busy
instead of opening another. See also
[niri-like](@/docs/recipe-niri-like.md),
[driftwm-like](@/docs/recipe-driftwm-like.md) and
[spatial hub](@/docs/recipe-spatial-hub.md).
