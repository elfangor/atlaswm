+++
title = "Integration"
description = "Bars and panels via wlr-layer-shell, the atlas-submap / atlas-plane waybar modules, and scripting atlaswm over IPC with atlasctl."
weight = 170

[extra]
family = "reference"
+++

atlaswm works with the standard Wayland tools. Bars, panels and launchers
anchor to the screen through wlr-layer-shell. All compositor state can be
queried and streamed over a JSON IPC socket, so a bar or script can always know
what the compositor is doing.

## Bars and panels (wlr-layer-shell)

atlaswm implements **wlr-layer-shell** (`zwlr_layer_shell_v1`). Bars, panels
and launchers such as waybar, eww, fuzzel and wofi anchor to a monitor edge,
reserve space (exclusive zones shrink the tiling area so windows don't sit
under the bar), draw in the right z-order, and take pointer and keyboard input.
Layer surfaces belong to the *output*, not the plane, so a bar never pans or
zooms with the canvas.

Launch your bar and wallpaper at session start with `spawn-at-startup`:

```kdl
spawn-at-startup "waybar"
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"
```

> **Wallpaper:** use `swaybg` (or any layer-shell wallpaper tool). `hyprpaper`
> needs Hyprland's IPC and won't work here.

## waybar

waybar's built-in modules (clock, network, pulseaudio, tray, battery, …) work
as they are. The **Hyprland-specific** modules (`hyprland/workspaces`,
`hyprland/submap`, `hyprland/window`) don't, because they need Hyprland's IPC.
The repo ships replacements in [`contrib/waybar/`](https://github.com/elfangor/atlaswm/tree/master/contrib/waybar)
that use atlaswm's own IPC.

### Active submap indicator (`atlas-submap`)

This module shows which modal submap is active (resize, planes, pan, …), so you
can't get stuck in one without knowing. It takes the place of the disabled
`hyprland/submap` module, and it is blank when no submap is active. It is
**event-driven** through `atlasctl subscribe`: it doesn't poll, and it
reconnects if atlaswm restarts.

It needs `atlasctl` on your `PATH`, and `jq`. Copy the script somewhere
executable and add a continuous custom module with **no `interval`**, because
the script streams its output:

```jsonc
"custom/atlas-submap": {
    "exec": "/home/you/.config/waybar/atlas-submap",
    "return-type": "json"
}
```

Put `"custom/atlas-submap"` in a `modules-*` list (e.g. `modules-left`, where
`hyprland/submap` used to be). An optional `style.css` rule:

```css
#custom-atlas-submap.active { color: @peach; font-weight: bold; }
```

### Plane indicator (`atlas-plane`)

This module shows the whole plane pool (e.g. `0 1 2 3`) and highlights the
plane the monitor is currently showing, like a workspace indicator for planes.
It is event-driven too. With no argument it follows the active monitor's plane,
which suits a single shared bar. For per-monitor indicators, pass a connector
name (`atlas-plane DP-1`) and run one bar per output.

The numbers are plane ids. They count from 0 and don't change when another
plane closes, so they can differ from the 1-based position that
`plane-switch:<n>` and `Mod+1`…`Mod+0` use.

```jsonc
"custom/atlas-plane": {
    "exec": "/home/you/.config/waybar/atlas-plane",
    "return-type": "json"
}
```

Both scripts have full setup notes in
[`contrib/waybar/README.md`](https://github.com/elfangor/atlaswm/blob/master/contrib/waybar/README.md).

## IPC: `atlasctl`

The compositor listens on a Unix socket at
`$XDG_RUNTIME_DIR/atlaswm/<wayland-socket>.sock` (newline-delimited JSON, one
object per line) and exports its full path as **`ATLASWM_SOCKET`** to everything it
spawns. `atlasctl` uses that variable when it is set, and otherwise the only
socket in `$XDG_RUNTIME_DIR/atlaswm/`. So it works from any terminal inside the
session, and from outside it while a single atlaswm runs. With two (a nested
atlaswm next to your session, or the socket left by one that crashed), it stops
with `multiple atlaswm sockets in …`: set `ATLASWM_SOCKET` to the one you want.
It has three verbs:

```sh
atlasctl action submap-enter:resize   # dispatch any bindable action string
atlasctl query windows | jq     # one-shot query
atlasctl subscribe              # stream events, one JSON object per line
```

### `action`

`action` takes the same vocabulary as config binds: **anything you can bind,
you can invoke**. For example `atlasctl action window-tag-toggle:work`,
`atlasctl action plane-switch:3` or `atlasctl action overview-toggle`. Use it
to script the compositor or to connect it to external tools.

### `query`

`query` returns the current state once. The available queries:

```text
windows  focused  viewport  submap  mod  planes  tags
gather   summon   overview  anchors marks binds  version
```

`atlasctl query windows | jq` gives you each window with its `id`, `app_id`,
`title`, `plane`, `tags`, and float/fullscreen flags. That is enough to group,
count or target windows from a script. Some other result shapes:

- `planes`: the pool in order, each plane with its `id`, `name` (or null),
  `active`, `windows` (a count) and `focused` (a window id or null).
- `tags`: `{name, windows}` rows sorted by name. A tag exists only while some
  window carries it.
- `viewport`: `x`, `y`, `w`, `h` and the current `zoom` factor.
- `overview` returns `true` or `false`; `gather` and `summon` return the active
  tag, or `null`.
- `binds`: the resolved bind table (`mod`, `binds`, `submaps`) as JSON.

### `subscribe`

`subscribe` opens a live event stream. Its **first line is always a snapshot**
of the current state
(`{"event":"snapshot","submap":null,"mod":"super","focused":3,"active_plane":0,…}`),
so a bar starts with the right state and doesn't need a query before
subscribing. The snapshot also carries `gather`, `summon` and `overview` (the
same values as the queries), `planes` (the pool's ids) and `outputs` (each
monitor's plane). After that, events arrive as they happen:

| event | payload | `change` values |
|---|---|---|
| `submap` | `{"state":"enter","name":"resize"}` / `{"state":"exit"}` | |
| `focus` | `{"id":3}` / `{"id":null}` | |
| `window` | `{"id":3,"change":…}` | `mapped`, `closed`, `float-on`/`-off`, `fullscreen-on`/`-off`, `urgent-on`/`-off` |
| `plane` | `{"change":…,"id":N}` | `switch`, `created`, `closed` |
| `output-plane` | `{"output":"DP-1","plane":N}` | |
| `tag` | `{"id":N,"tag":"work","change":…}` | `added`, `removed` |
| `gather` | `{"tag":"work","change":…}` | `enter`, `dismiss` |
| `summon` | `{"tag":"comms","change":…}` | `enter`, `dismiss` |
| `overview` | `{"change":…}` | `enter`, `exit` |
| `anchor` | `{"change":…,"plane":N,"name":"hub","x":0,"y":0}` | `set`, `cleared` |
| `mark` | `{"change":…,"scope":"local","name":"a"}` | `set`, `cleared` |
| `config` | `{"change":"reloaded"}` / `{"change":"error","message":"…"}` | `reloaded`, `error` |

`window-tag-clear` emits one `removed` event per tag it drops. Closing a window
emits no `tag` events: its `window` `closed` event covers them.

No client can harm the session. A subscriber that stops reading is
disconnected, a garbage line gets an `{"error":…}` reply on a connection that
stays open, and the compositor never blocks on IPC. Exit codes: `0` ok, `1`
error response from the compositor, `2` usage / connection error, or no reply
within 5 s (`subscribe` waits as long as it takes).

An action the session refuses gets an error, not ok: while the session is
locked, while no monitor is connected, or one the overview doesn't run (it runs
only navigation). Scripts can check the exit code.

`atlasctl default-config` prints the annotated default config. Pipe it into
`~/.config/atlaswm/config.kdl` to start from a documented baseline. It asks the
running session; before your first session, copy the text from the [config
reference](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md)
instead.

## Diagnostics: the action trace

When something behaves oddly, turn on the trace and reproduce it:

```kdl
debug { trace #true }
```

Every bind (with its submap context), resize outcome, grab, submap enter/exit,
window map/close and config reload is appended to
`~/.local/state/atlaswm/trace.log` (a fresh file each session). It is the
quickest way to see *which action a key actually fired and what it targeted*.
Attach the file when you report a bug.
