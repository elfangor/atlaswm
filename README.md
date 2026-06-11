# atlaswm

A Wayland compositor built around an **infinite 2D plane**.

Windows are not confined to a screen-sized workspace: they live anywhere on an
unbounded canvas, and your monitor is a viewport you **pan** across it — in both
X and Y. In the same spirit as [niri](https://github.com/niri-wm/niri)'s
scrollable strip, but in two dimensions.

## Status

Early scaffolding. Nothing works yet.

## Stack

- Rust, built on [Smithay](https://github.com/Smithay/smithay)

## Development

With Nix (flakes):

```sh
nix develop
cargo check
```

The dev shell provides the Rust toolchain and the system libraries Smithay
needs (libinput, libxkbcommon, udev, EGL/GBM, …).
