# atlaswm

A Wayland compositor built around an **infinite 2D plane**.

Windows are not confined to a screen-sized workspace: they live anywhere on an
unbounded canvas, and your monitor is a viewport you **pan** across it — in both
X and Y. In the same spirit as [niri](https://github.com/niri-wm/niri)'s
scrollable strip, but in two dimensions.

## Status

Milestone M1: runs **nested** in a window under your existing compositor.
Terminals tile into columns on one plane, the viewport pans in X/Y, and focus
moves directionally. Keybinds (Alt is the modifier while nested):

| Keys | Action |
|---|---|
| `Alt+Return` | new terminal in a new column |
| `Alt+Shift+Return` | new terminal stacked below |
| `Alt+Ctrl+Return` | split the focused window in place (horizontal) |
| `Alt+Ctrl+Shift+Return` | split in place (vertical) |
| `Alt+h/j/k/l` | move focus |
| `Alt+Shift+h/j/k/l` | move the window (creates a new row at the top/bottom edge) |
| `Alt+Ctrl+h/j/k/l` | pan the viewport |
| `Alt+s` / `Alt+Shift+s` | cycle column width presets |
| `Alt+t` | tab/untab the focused column |
| `Alt+Tab` / `Alt+Shift+Tab` | cycle tabs |
| `Alt+Ctrl+Shift+h/j/k/l` | force: eject a tab out of its group, or push a window into an adjacent group |
| `Alt+space` | float / re-tile the focused window |
| `Alt+f` | fullscreen toggle |
| `Alt+LeftClick drag` | move a floating window |
| `Alt+q` | close window |
| `Alt+Shift+e` | quit |

The full design (planes, tags, scratchpads, free viewports, zoom) lives in
[`docs/superpowers/specs/`](docs/superpowers/specs/).

## Stack

- Rust, built on [Smithay](https://github.com/Smithay/smithay)
- Workspace: `atlas-layout` (pure layout engine, no Wayland deps) +
  `atlaswm` (the compositor)

## Development

With Nix (flakes):

```sh
nix develop -c cargo run -p atlaswm   # opens the nested compositor window
nix develop -c cargo test --workspace
```

Keyboard layout follows the standard XKB environment variables until the
config file lands (M3):

```sh
XKB_DEFAULT_LAYOUT=fr nix develop -c cargo run -p atlaswm   # azerty
```

The terminal spawned by `Alt+Return` is `$ATLASWM_TERM`, falling back to
foot/alacritty/kitty/weston-terminal.

The dev shell provides the Rust toolchain and the system libraries Smithay
needs (libinput, libxkbcommon, udev, EGL/GBM, …).
