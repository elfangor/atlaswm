# atlaswm

A Wayland compositor built around an **infinite 2D plane**.

Windows are not confined to a screen-sized workspace: they live anywhere on an
unbounded canvas, and your monitor is a viewport you **pan** across it — in both
X and Y. In the same spirit as [niri](https://github.com/niri-wm/niri)'s
scrollable strip, but in two dimensions.

## Status

Runs **nested** in a window under your existing compositor: tiling on one
infinite plane (columns, rows, tabs, recursive splits), floating,
fullscreen, panning in X/Y, resizing by keyboard and mouse, and a zoom
ladder ending in a fit-plane overview — all configurable. Default keybinds (`Mod` is Alt while nested; every bind
below is rebindable in the config):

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
| `Alt+z` / `Alt+Shift+z` | zoom out / in along the ladder (see below) |
| `Alt+scroll` | same ladder by mouse wheel (down = out, up = in) |
| `Alt+t` | tab/untab the focused column |
| `Alt+Tab` / `Alt+Shift+Tab` | cycle tabs |
| `Alt+Ctrl+Shift+h/j/k/l` | force: eject a tab out of its group, or push a window into an adjacent group |
| `Alt+space` | float / re-tile the focused window |
| `Alt+f` | fullscreen toggle |
| `Alt+r` | enter the resize submap (see below) |
| `Alt+LeftClick drag` | move a floating window (left button only) |
| `Alt+RightClick drag` | resize: drag tiled seams, or a float's corner |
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
- `debug { trace #true }` writes a per-session action trace (every bind,
  resize outcome, grab, and window map/close) to
  `~/.local/state/atlaswm/trace.log` — turn it on when something behaves
  oddly and share the file.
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

// Zoom ladder factors: descending, each in (0, 1]. Mod+z / zoom-out
// steps down the list; fit-plane is always the last rung after these.
zoom-steps 1.0 0.5

// Keyboard resize steps: px for absolute targets (column width, row
// height, floats), share fraction for weighted ones (splits, cells).
// step-px must be > 0; step-share strictly between 0 and 0.5.
resize {
    step-px 50
    step-share 0.05
}

// Diagnostics: when on, every action and its resolved target is
// appended to $XDG_STATE_HOME/atlaswm/trace.log (fresh per session).
debug {
    trace #false
}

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
    "Mod+z" "zoom-out"
    "Mod+Shift+z" "zoom-in"
    "Mod+space" "toggle-float"
    "Mod+f" "fullscreen"
    "Mod+q" "close"
    "Mod+Shift+e" "quit"
    "Mod+w" "submap:pan"
    "Mod+r" "submap:resize"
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
    resize {
        "h" "shrink-x"
        "l" "grow-x"
        "j" "shrink-y"
        "k" "grow-y"
        "Shift+j" "shrink-row"
        "Shift+k" "grow-row"
        "s" "cycle-width"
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

### Resizing

`Mod+r` enters the resize submap. Verbs target **innermost-first**: they
resize the closest thing around the focused window that flexes on that
axis, falling outward when there isn't one.

- `h` / `l` — shrink/grow horizontally: the nearest horizontal split's
  share if the window is inside one, otherwise the column's width (later
  columns slide over).
- `j` / `k` — shrink/grow vertically: the nearest vertical split's
  share, else the window's cell share within its column, else (single
  cell) the whole row's height.
- `Shift+j` / `Shift+k` — shrink/grow the whole row (rows below slide).
- `s` — cycle the column width presets, same as `Mod+s` outside.
- `Escape` / `Return` — exit.

Floats resize by the same keys in pixel steps. Steps come from the
`resize { step-px step-share }` config section: `step-px` (absolute
targets — column width, row height, floats; must be > 0) and
`step-share` (weighted targets — splits, cells; strictly between 0
and 0.5).

By mouse: `Mod+RightClick`-drag on a tiled window drags the two seams
nearest the button-down point (grab near a corner region to drag both
axes at once; the sheet-boundary edges of column 0 / row 0 resize the
column/row itself). On a float it resizes from the quadrant under the
pointer; client-side resize handles (CSD edges/corners) work on floats
too. `Mod+LeftClick`-drag stays move-only, floats only.

Cell and split sizes are share **weights**, so they survive structure
changes: spawning into a resized column inserts at an equal share
without disturbing the existing ratios, and closing a split child keeps
the survivors at their on-screen sizes (geometry-preserving flatten).

### Zoom

The viewport doesn't just pan — it zooms, along a fixed **ladder**:
`Mod+z` steps out (`100% → 50% → fit-plane → back to 100%`),
`Mod+Shift+z` steps back in, and `Mod+scroll` rides the same ladder by
wheel (down = out, up = in; the app under the pointer never sees the
scroll). Every step keeps the visible **center** fixed, so what you
were looking at stays put.

The last rung is **fit-plane**: the zoom that shows every window on
the plane (floats included) with a small margin, viewport centered on
them — this *is* the per-plane overview. It's a plain zoom level, not
a mode: while zoomed you keep working — click to focus, spawn, close,
resize, drag floats and seams; nothing jumps the zoom back. Fit never
zooms *in* (a plane that already fits stays at 100%), and it's a
snapshot — windows added later don't re-fit until you trigger it again.

Zoom is a pure viewport transform: clients keep rendering at native
size and the compositor scales the picture, so stepping the ladder
costs no client round-trips.

The rungs come from the `zoom-steps` config node — descending factors,
each in (0, 1], at least one (fit-plane is always appended as the
implicit last rung). Invalid lists are rejected like any config error:
the previous config keeps running. Two more actions exist for binds
and `atlasctl action`: `zoom-fit` (jump straight to fit-plane) and
`zoom-reset` (jump to 100%). `atlasctl query viewport` reports the
current factor in its `zoom` field.

## IPC (`atlasctl`)

The compositor listens on a Unix socket at
`$XDG_RUNTIME_DIR/atlaswm/<wayland-socket>.sock` (newline-delimited
JSON, one object per line) and exports the full path as
**`ATLASWM_SOCKET`** to everything it spawns — so `atlasctl` just works
from any terminal inside the session, and from outside it after
`export ATLASWM_SOCKET=…`. Three verbs:

```sh
atlasctl action submap:resize   # dispatch any bindable action string
atlasctl query windows | jq     # windows|focused|viewport|submap|mod|version
atlasctl subscribe              # stream events, one JSON object per line
```

`action` takes the same vocabulary as config binds — anything bindable
is invocable. `subscribe`'s first line is always a **snapshot** of the
current state (`{"event":"snapshot","submap":null,"mod":"alt","focused":3}`),
so a bar needs no query-then-subscribe dance; after that, events stream
as they happen:

| event | payload |
|---|---|
| `submap` | `{"state":"enter","name":"resize"}` / `{"state":"exit"}` |
| `focus` | `{"id":3}` / `{"id":null}` |
| `window` | `{"id":3,"change":…}` — `mapped`, `closed`, `float-on`, `float-off`, `fullscreen-on`, `fullscreen-off` |
| `config` | `{"change":"reloaded"}` |

Exit codes: 0 ok, 1 error response from the compositor, 2 usage or
connection error. `atlasctl default-config` prints the annotated
default config (the KDL above) — pipe it into
`~/.config/atlaswm/config.kdl` to start from a documented baseline.
No client can hurt the session: a subscriber that stops reading is
disconnected, a garbage line gets an `{"error":…}` reply on a
still-open connection, and the compositor never blocks on IPC.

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
