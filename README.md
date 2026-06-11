# atlaswm

A Wayland compositor built around an **infinite 2D plane**.

Windows are not confined to a screen-sized workspace: they live anywhere on an
unbounded canvas, and your monitor is a viewport you **pan** across it — in both
X and Y. In the same spirit as [niri](https://github.com/niri-wm/niri)'s
scrollable strip, but in two dimensions.

## Status

Runs **nested** in a window under your existing compositor: tiling on one
infinite plane (columns, rows, tabs, recursive splits), floating,
fullscreen, panning in X/Y — all configurable. Default keybinds (`Mod` is
Alt while nested; every bind below is rebindable in the config):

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

## Configuration

`~/.config/atlaswm/config.kdl`, live-reloaded within a second of saving.
A missing or empty file means the defaults below; a broken file keeps the
previous config running and logs the parse error — the session never goes
down over a typo. Your file only needs the lines you want to change:
sections override, binds merge (same key pattern = override, new pattern =
added).

Notes:
- Binds follow the **letter**, not the physical key: `Mod+q` on azerty is
  the key that types `q`. Caps Lock and Num Lock never affect binds.
- `xkb-layout "fr"` is how azerty works without `XKB_DEFAULT_*` env vars.
- The full default config (kept in sync with `DEFAULT_CONFIG` in
  `atlaswm/src/config.rs`):

```kdl
mod "auto"

input {
    xkb-layout ""
    xkb-variant ""
    xkb-options ""
    repeat-delay 200
    repeat-rate 25
}

pan-step 200

appearance {
    tab-active "#7aa1f7"
    tab-inactive "#545c75"
}

binds {
    "Mod+Return" "spawn-column"
    "Mod+Shift+Return" "spawn-below"
    "Mod+Ctrl+Return" "spawn-split-h"
    "Mod+Ctrl+Shift+Return" "spawn-split-v"
    "Mod+h" "focus-left"
    "Mod+j" "focus-down"
    "Mod+k" "focus-up"
    "Mod+l" "focus-right"
    "Mod+Shift+h" "move-left"
    "Mod+Shift+j" "move-down"
    "Mod+Shift+k" "move-up"
    "Mod+Shift+l" "move-right"
    "Mod+Ctrl+h" "pan-left"
    "Mod+Ctrl+j" "pan-down"
    "Mod+Ctrl+k" "pan-up"
    "Mod+Ctrl+l" "pan-right"
    "Mod+Ctrl+Shift+h" "eject-left"
    "Mod+Ctrl+Shift+j" "eject-down"
    "Mod+Ctrl+Shift+k" "eject-up"
    "Mod+Ctrl+Shift+l" "eject-right"
    "Mod+s" "cycle-width"
    "Mod+Shift+s" "cycle-width-back"
    "Mod+t" "toggle-tabs"
    "Mod+Tab" "tab-next"
    "Mod+Shift+Tab" "tab-prev"
    "Mod+space" "toggle-float"
    "Mod+f" "fullscreen"
    "Mod+q" "close"
    "Mod+Shift+e" "quit"
    "Mod+w" "submap:pan"
}

submaps {
    pan {
        "h" "pan-left"
        "j" "pan-down"
        "k" "pan-up"
        "l" "pan-right"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
}
```

### Submaps

Modal bind tables (Hyprland submaps / i3 modes). A bind with the
`"submap:<name>"` action enters the mode; while it's active its table
replaces the normal binds (typically bare keys — no chords), unbound keys
are swallowed instead of reaching the focused app, and **Escape always
exits — it cannot be rebound into a trap**. Try the default: `Mod+w`,
then pan around with bare `h/j/k/l`, `Escape` to leave.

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
