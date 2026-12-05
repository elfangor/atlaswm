+++
title = "Look and animations"
description = "Gaps, borders and colours, the tab strip, wallpaper, and the animations for panning, zooming, moving and opening windows."
weight = 140

[extra]
family = "reference"
+++

atlaswm draws no title bars: a window is its content plus a border. The look
comes from a handful of settings in the `appearance` block, `gaps`, and the
`animations` block.

## Gaps and borders

```kdl
gaps 8

appearance {
    border-width 2
    border-focus "#7aa1f7"
    border-unfocused "#33354a"
    border-float "#545c75"
    border-urgent "#f7768e"
}
```

- `gaps` is the space between tiled windows, in pixels. The default, 0, tiles
  them edge to edge; with gaps, the border sits in the space.
- `border-width 0` turns borders off.
- The focused window gets `border-focus`. An unfocused floating window gets
  `border-float`, and any other unfocused window `border-unfocused`.
- `border-urgent` marks a window that asks for your attention, for instance by
  ringing the bell, until you focus it. `window-focus-urgent` jumps to the
  oldest one. See [Apps and games](@/docs/apps-and-games.md#focus-and-attention).

Colours are written `"#rrggbb"`.

## Tabs, highlights and labels

```kdl
appearance {
    tab-active "#7aa1f7"
    tab-inactive "#545c75"
    resize-highlight "#e0af68"
    resize-highlight-width 4
    label-size 24
    label-fg "#1a1b26"
    label-bg "#7aa1f7"
}
```

- `tab-active` and `tab-inactive` colour the tab strip of a tabbed column.
- In the resize submap (`Mod+r`), the part of the layout a resize will change
  is outlined in `resize-highlight`. Set `resize-highlight-width 0` to hide it.
- The letters that `window-jump` and recent windows (`Mod+Tab`) show over
  windows use `label-size`, `label-fg` and `label-bg`. `font` takes the path of
  a TTF or OTF file (empty means the bundled font), and `label-keys` is the
  alphabet the letters are taken from, in order.

## Wallpaper

atlaswm doesn't draw a wallpaper itself. Start a wallpaper tool with the
session, and it shows behind your windows and behind the planes in the
overview:

```kdl
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"
```

Any tool that draws on the layer-shell background layer works, such as swaybg
or swww.

## Animations

```kdl
animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}
```

These glide instead of jumping:

- panning and zooming the view, including following focus;
- windows moving to a new place and changing size;
- a new window appearing, with a short fade and scale.

`curve` is `"linear"`, `"ease-out-cubic"` (fast start, gentle stop, the
default) or `"ease-in-out-cubic"`. `enable #false`, or `duration-ms 0`, makes
everything instant. Closing windows doesn't animate yet.

## Cursor

The cursor theme comes from the usual `XCURSOR_THEME` and `XCURSOR_SIZE`
environment variables. If the cursor looks like a plain X arrow, see
[Troubleshooting](@/docs/troubleshooting.md#cursor-looks-like-a-plain-x-arrow).
