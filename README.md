# atlaswm

A Wayland compositor built around an **infinite 2D plane**.

Windows are not confined to a screen-sized workspace: they live anywhere on an
unbounded canvas, and your monitor is a viewport you **pan** across it — in both
X and Y. In the same spirit as [niri](https://github.com/niri-wm/niri)'s
scrollable strip, but in two dimensions.

Website and documentation: **[atlaswm.elfangor.fr](https://atlaswm.elfangor.fr)**.
What changed in each release: [CHANGELOG.md](CHANGELOG.md).

## Try it in a window first

atlaswm runs **nested**: in a window on your current desktop, so you can try it
without leaving your session or touching your login screen. With Nix (flakes
enabled):

```sh
nix run github:elfangor/atlaswm/v0.2.1
```

Without Nix, build it as the
[installation page](https://atlaswm.elfangor.fr/docs/installation/) explains,
then run `atlaswm`.

While nested, `Mod` is **Alt** (your desktop keeps Super); in a real session
it is Super. Five minutes, no config needed:

1. `Mod+Return` twice: two terminals side by side. atlaswm starts
   `$ATLASWM_TERM`, else the first of foot, alacritty, kitty or
   weston-terminal it finds.
2. `Mod+Ctrl+l` a few times: the camera moves right across the plane and the
   windows leave the screen. They are still there.
3. `Mod+h`: the focus goes to the window on the left, and the camera brings it
   back.
4. `Mod+o`: the overview shows the whole plane. `Mod+o` again to leave.
5. `Mod+F1` shows every bind. `Mod+Shift+e` quits: the windows are asked to
   close first, and a second press quits at once.

<!-- quick-start binds: each row is checked against DEFAULT_CONFIG by a test -->

| Keys | What it does | Verb |
|---|---|---|
| `Mod+Return` | open a terminal | `terminal-spawn` |
| `Mod+h` | focus the window on the left (`j` `k` `l`: down, up, right) | `window-focus:left` |
| `Mod+Ctrl+l` | move the camera right (`h` `j` `k`: left, down, up) | `view-pan:right` |
| `Mod+o` | overview of the plane, on and off | `overview-toggle` |
| `Mod+F1` | show every bind | `help-toggle` |
| `Mod+q` | close the window | `window-close` |
| `Mod+Shift+e` | quit atlaswm | `session-quit` |

The rest of the binds, by layer, are under [Configuration](#configuration);
[`docs/config-reference.md`](docs/config-reference.md) has all of them. To use
atlaswm as your desktop session, see [Run as a session](#run-as-a-session).

## Status

Runs **nested** in a window under your existing compositor (the everyday
dev path), and as a **standalone DRM/KMS session** straight on the GPU
(launch from a TTY or pick it at your greeter — see
[Run as a session](#run-as-a-session)). Either way: tiling on a
pool of infinite planes (columns, rows, tabs, recursive splits), floating,
fullscreen, panning in X/Y, resizing by keyboard and mouse, and a zoom
ladder ending in a fit-plane overview — all configurable.

**Bars / panels:** atlaswm implements **wlr-layer-shell**
(`zwlr_layer_shell_v1`), so bars, panels and launchers (waybar, eww,
fuzzel, …) anchor to a monitor edge, reserve space (exclusive zones shrink
the tiling area), draw in the right z-order, and take pointer/keyboard
input. [`contrib/waybar/`](contrib/waybar/) has an `atlas-submap` module
(active-submap indicator via `atlasctl`) that replaces the Hyprland-only
`hyprland/submap`.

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
- Binds follow the **physical key that carries the symbol** (on any level of
  your layout): `Mod+q` on azerty is the key that types `q`, and `Mod+1` is
  the `&`/`1` key, unshifted. A single uppercase letter means Shift
  (`"Mod+L"` = `Mod+Shift+l`). Caps Lock and Num Lock never affect binds.
- `xkb-layout "fr"` is how azerty works without `XKB_DEFAULT_*` env vars.
- `debug { trace #true }` writes a per-session action trace (every bind,
  resize outcome, grab, and window map/close) to
  `~/.local/state/atlaswm/trace.log` — turn it on when something behaves
  oddly and share the file.
- `spawn-at-startup "waybar"` launches a program once when the session
  starts (a bar, wallpaper, …); repeat the node per command, first word is
  the program. Not re-run on live reload.
- The default binds, by layer. The complete, always-current default config is
  [`docs/config-reference.md`](docs/config-reference.md) (it is
  `DEFAULT_CONFIG` verbatim, test-guarded). `Mod+F1` shows every bind on
  screen, and `atlasctl query binds` prints them as JSON.

  | Layer | Binds |
  |---|---|
  | `Mod`: navigate | `h/j/k/l` focus · `1..0` plane · `;` / `,` next/prev plane · `Tab` recent windows · `n` / `Shift+n` next/prev tab · `o` overview · `m` / `Shift+m` set/jump mark (next key names it) · `F1` cheatsheet · `Return` terminal |
  | `Mod+Shift`: move | `h/j/k/l` move window · `1..0` send window to plane · `Return` terminal below |
  | `Mod+Ctrl`: camera | `h/j/k/l` pan · `+` / `-` / `0` zoom · `f` fit plane · (`Mod+z` / `Mod+Shift+z` zoom ladder) |
  | window | `s` / `Shift+s` cycle width · `t` tabs · `space` float · `f` fullscreen · `q` close · `Shift+e` quit |
  | submaps | `Mod+w` pan · `Mod+r` resize · `Mod+p` planes · `Mod+e` structure (eject, splits, tabs, float, maximize) · `Mod+g` groups. In any submap, `F1` shows or hides its keys. |


### Submaps

Modal bind tables (Hyprland submaps / i3 modes). A bind with the
`"submap-enter:<name>"` action enters the mode; while it's active its table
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
and `atlasctl action`: `view-zoom:fit` (jump straight to fit-plane) and
`view-zoom:reset` (jump to 100%). `atlasctl query viewport` reports the
current factor in its `zoom` field.

## Planes

One infinite plane is rarely enough. A **plane** is a whole independent
canvas — its own windows, its own pan position, its own zoom. The
compositor holds a **pool** of them and shows exactly one at a time: the
**active** plane fills the viewport, the rest sit idle in the background.
Switching planes is instant and lossless — each plane remembers where you
left it, so you return to the same windows at the same pan and zoom. Think
i3/sway workspaces or niri's named workspaces, except each one is a full 2D
atlas rather than a screenful. The pool always holds at least one plane;
closing the last window on a plane leaves it empty, not gone.

Spawns land on the active plane. Window ids stay globally unique across
planes (so the IPC and trace never confuse two windows), and moving a
window between planes keeps its id — same client, same content, new home.

The quickest way is `Mod+1..0` (plane 1..10) and `Mod+Shift+1..0` (send the
focused window there). The **`planes` submap** (`Mod+p`, the same modal
pattern as `pan` and `resize`) covers the rest:

| Key (in the submap) | Action |
|---|---|
| `l` / `h` | switch to the next / previous plane |
| `n` | create a fresh plane and switch to it |
| `q` | close the active plane (only if it's empty) |
| `Shift+l` / `Shift+h` | move the focused window to the next / previous plane (and follow it) |
| `Escape` / `Return` | leave the submap |

Plus two quick binds outside the submap: `Mod+semicolon` / `Mod+comma`
switch next / previous directly.

Beyond the binds, two actions are available to `atlasctl action` (and any
bind):

- `plane-switch:<n>` — jump to the n-th plane in pool order (**1-based**).
  If planes up to *n* don't exist yet, they're created on the way (the
  niri/sway dynamic-workspace feel: `plane-switch:3` from a single plane
  lands you on plane 3, having quietly made 2 and 3).
- `plane-close` (also `q` in the submap) — destroy the active plane, but
  **only if it is empty**; on a non-empty plane it is a no-op (a plane
  with windows is never silently torn down). With more than one plane it
  switches to a neighbor first; it never empties the pool. Note: invoking
  it via `atlasctl` from a terminal that lives on the active plane is a
  no-op (that terminal makes the plane non-empty) — the submap `q` is the
  reliable path: switch to the empty plane, press `q`.

Moving a window to an adjacent plane when there's only one plane creates
the neighbor for you, so `Shift+l` always has somewhere to go.

### Planes over IPC

- `atlasctl query planes` lists the pool in order — each entry carries its
  `id`, optional `name`, whether it's `active`, its `windows` count, and
  its `focused` window id (or null).
- `atlasctl query windows` now reports a `plane` field per window (its
  home plane's id), so a bar or script can group windows by plane.
- The event stream gains a `plane` event —
  `{"event":"plane","change":"switch","id":N}` on every active-plane
  change, plus `"created"` and `"closed"` with the relevant id — and the
  `subscribe` snapshot carries `active_plane` so a bar starts on the right
  plane.

> **Provisional (two design choices pending the user's confirmation):**
> *(1)* viewport ownership — each plane currently remembers its own pan and
> zoom and switching restores them (the WM-intuitive "return where you left
> off"); the core spec frames the viewport as owned by the output, which
> will matter once multiple outputs land. *(2)* the default bind keys
> used to avoid the digit row (shifted on azerty). Since binds match the
> physical key (2026-12-04), `Mod+1..0` works on every layout and is the
> default. Both are one-line config changes.

## Overview

A plane fills the viewport; the **overview** shows them all at once. Toggle
it with `overview-toggle`, or just keep zooming out — one step past
fit-plane (`Mod+z` again at the last rung) opens the overview, so the
ladder runs `100% → 50% → fit → overview`. Every plane in the pool becomes
a **live scaled mini-canvas** laid out in a grid: the windows keep
rendering, so a `watch date` on one plane keeps ticking while you look at
all of them. The **active** plane wears an accent frame so you can tell
where you are.

It's navigation-only: **click any window** to jump to its plane with that
window focused, or **click an empty plane** to jump there — either way the
overview closes and you land on a real plane. Clicking outside every cell
does nothing (you stay in the overview). While the overview is open the
normal binds are inert — spawn, focus, resize and the rest do nothing; only
the exits act. **Leave** with Escape, zoom-in (`Mod+Shift+z`, back to the
active plane at fit), or `overview-toggle` again. Leaving without a jump
changes nothing — the planes are exactly as you left them.

The default bind is `Mod+o`; zooming out past fit-plane (`Mod+z`) gets there
too, and `atlasctl action overview-toggle` works over IPC.

Over IPC: `atlasctl query overview` reports `true`/`false`; the `subscribe`
snapshot carries an `overview` field so a bar starts in the right state;
and an `overview` event — `{"event":"overview","change":"enter"}` (or
`"exit"`) — fires on every toggle.

You can also **drag a window from one plane's cell to another plane's cell
to move it there**: press a window, drag to a different mini-canvas, and
release — the window leaves its source plane and lands on the target. The
prospective **drop-target cell highlights** while you drag, so you can see
where it will go; a plain click (press and release without moving) still
jumps to that plane/window as before. The dragged window doesn't follow the
cursor as a ghost yet — the drop-cell highlight is the cue. The moved window
keeps its id and its tags, and `atlasctl query windows` shows its new
`plane`.

## Tags

A **tag** is a free-form label you stick on a window — `work`, `chat`,
`mail`, whatever names a working set for you. Tags are **independent of
planes** and of layout geometry: tagging a window never moves it, never
changes where it sits, and the same name can ride on windows scattered
across different planes. A window can carry any number of tags (sorted,
deduped); a window with none simply has no tags. Tags ride with the
window by id, so moving it to another plane, floating it, or
fullscreening it leaves its tags untouched; closing the window drops
them.

Four verbs act on the **focused** window, all bindable and all
invocable through `atlasctl action`:

- `window-tag-toggle:<name>` — add `<name>` if absent, remove it if present.
- `window-tag-add:<name>` / `window-tag-remove:<name>` — explicit set / unset (each a
  clean no-op if already in that state).
- `window-tag-clear` — remove every tag from the window at once.

Tag names are everything after the first `:`, trimmed of surrounding
whitespace; an empty name is rejected.

There are **no default tag binds** — tag names are yours, so the default
config can't guess them. Bind your own, or drive them over `atlasctl`.
The default config ships only a commented example:

```kdl
// Tags are free-form labels on windows. Bind whatever you use, e.g.:
//   "Mod+F1" "window-tag-toggle:work"
// (atlasctl action tag-toggle:work works too.)
```

So `"Mod+F1" "window-tag-toggle:work"` in your `binds` toggles `work` from the
keyboard, and `atlasctl action tag-toggle:work` does the same from a
script.

### Tags over IPC

- `atlasctl query tags` lists every tag currently in use, each entry a
  `{name, windows}` with the count of windows carrying it, sorted by
  name. A tag has no existence of its own — it appears while some window
  wears it and vanishes when the last one drops it.
- `atlasctl query windows` reports a `tags` array per window (sorted;
  `[]` for untagged), alongside the existing `plane` field.
- The event stream gains a `tag` event —
  `{"event":"tag","id":N,"tag":"work","change":"added"}` (or
  `"removed"`) on every mutation; `window-tag-clear` emits one `removed` per
  tag it dropped. (Closing a window emits no per-tag events — the
  `window` `closed` event already says the window and its tags are
  gone.)

**Auto-tagging** by app-id or title (a browser always opening tagged
`web`, say) is *not* here — that rides with the rest of the window-rules
work (per-app target plane / float / size / open-as-tab) in a dedicated
future milestone. M4b is the manual tagging mechanism it will build on.

### Gather

A tag names a working set; **gather** lets you see that whole set at
once. `gather-toggle:<tag>` pulls every window carrying `<tag>` —
wherever it lives, across every plane — into a temporary tiled view, and
that view is **fully interactive**: focus, resize, move, tab, fullscreen
all work in it exactly as on a real plane. It's a live borrow, not a
move: nothing leaves its home. Dismiss the gather — the same tag again,
or `gather-dismiss` — and every plane is restored untouched, each window
back where it was, at the size it was. (No window carries the tag? The
toggle is a no-op, logged in the trace; you never land in an empty view.)

Behaviours worth knowing:

- **Spawning while gathered** lands on the real active plane, not in the
  borrowed view — so a terminal you open mid-gather won't vanish on
  dismiss; it's waiting for you on the plane.
- **Closing a gathered window** closes it everywhere: gone from the view
  and gone from its home plane.
- **Any plane switch dismisses the gather** first, then acts — switching
  planes always returns you to a real plane, never to a view that
  disagrees with where you are.
- Toggling a **different** tag while gathered re-gathers the new set;
  toggling the **same** tag dismisses.

There are **no default gather binds** — tag names are yours — only a
commented example in the default config (`// "Mod+F2"
"gather-toggle:work"`); `atlasctl action gather-toggle:work` works too.

Over IPC: `atlasctl query gather` reports the active gather tag (or
`null`); the `subscribe` snapshot carries a `gather` field so a bar
starts in the right state; and a `gather` event —
`{"event":"gather","tag":"work","change":"enter"}` (or `"dismiss"`) —
fires on every enter and dismiss.

### Summon

Where gather *replaces* your view with the whole tag tiled, **summon**
*overlays* it. `summon-toggle:<tag>` floats every window carrying `<tag>`
that lives **on another plane** over your current plane — a peek at the
working set without leaving where you are. Toggle the same tag again (or
`summon-dismiss`) to hide them; your plane is exactly as it was. It's the
same live borrow as gather: nothing leaves its home plane.

A tagged window that's **already on the current plane** stays put — tiled,
where it lives. Summon doesn't re-float it; it *complements* it, floating
in only the remote ones, so together the overlay plus your tiled windows
show you the whole tag at once.

The summoned windows are ordinary, fully interactive floats: focus them,
`Mod+LeftClick`-drag to move, `Mod+RightClick`-drag to resize — just like
any float on the plane. They cascade in from the centre of the visible
region so a stack of them stays reachable.

Behaviours worth knowing:

- **Mutually exclusive with gather** — only one scratchpad view at a time:
  summoning dismisses any active gather, and gathering dismisses any active
  summon.
- **Closing a summoned window** closes it everywhere (the float and its
  home plane); when the last one closes, the summon auto-dismisses (no
  empty overlay).
- **Any plane switch dismisses the summon** first — the floats live on the
  plane you summoned them onto, so switching away never strands them.
- No window carries the tag off the current plane? The toggle is a no-op,
  logged in the trace.

There are **no default summon binds** — tag names are yours — only a
commented example in the default config (`// "Mod+F3"
"summon-toggle:comms"`); `atlasctl action summon-toggle:comms` works too.

Over IPC: `atlasctl query summon` reports the active summon tag (or
`null`); the `subscribe` snapshot carries a `summon` field so a bar starts
in the right state; and a `summon` event —
`{"event":"summon","tag":"comms","change":"enter"}` (or `"dismiss"`) —
fires on every enter and dismiss.

## IPC (`atlasctl`)

The compositor listens on a Unix socket at
`$XDG_RUNTIME_DIR/atlaswm/<wayland-socket>.sock` (newline-delimited
JSON, one object per line) and exports the full path as
**`ATLASWM_SOCKET`** to everything it spawns — so `atlasctl` just works
from any terminal inside the session, and from outside it after
`export ATLASWM_SOCKET=…`. Three verbs:

```sh
atlasctl action submap-enter:resize   # dispatch any bindable action string
atlasctl query windows | jq     # windows|focused|viewport|submap|mod|planes|tags|gather|summon|overview|version
atlasctl subscribe              # stream events, one JSON object per line
```

`action` takes the same vocabulary as config binds — anything bindable
is invocable. `subscribe`'s first line is always a **snapshot** of the
current state (`{"event":"snapshot","submap":null,"mod":"alt","focused":3,"active_plane":0}`),
so a bar needs no query-then-subscribe dance; after that, events stream
as they happen:

| event | payload |
|---|---|
| `submap` | `{"state":"enter","name":"resize"}` / `{"state":"exit"}` |
| `focus` | `{"id":3}` / `{"id":null}` |
| `window` | `{"id":3,"change":…}` — `mapped`, `closed`, `float-on`, `float-off`, `fullscreen-on`, `fullscreen-off` |
| `plane` | `{"change":…,"id":N}` — `switch`, `created`, `closed` |
| `tag` | `{"id":N,"tag":"work","change":…}` — `added`, `removed` |
| `gather` | `{"tag":"work","change":…}` — `enter`, `dismiss` |
| `summon` | `{"tag":"comms","change":…}` — `enter`, `dismiss` |
| `overview` | `{"change":…}` — `enter`, `exit` |
| `config` | `{"change":"reloaded"}` |

(The snapshot's `active_plane` and a per-window `plane` field round out the
plane data — see [Planes](#planes).)

Exit codes: 0 ok, 1 error response from the compositor, 2 usage or
connection error, or no reply within 5 s (a frozen compositor no longer hangs
the scripts that call `atlasctl`; `subscribe` waits as long as it takes). An action the session refuses gets an error, not ok:
while the session is locked, while no monitor is connected, or one the
overview doesn't run (it runs only navigation). `atlasctl default-config` prints the annotated
default config (the text of
[`docs/config-reference.md`](docs/config-reference.md)) — pipe it into
`~/.config/atlaswm/config.kdl` to start from a documented baseline. It asks
the running session; before your first session, copy the block from that
page instead.
No client can hurt the session: a subscriber that stops reading is
disconnected, a garbage line gets an `{"error":…}` reply on a
still-open connection, and the compositor never blocks on IPC.

## Run as a session

atlaswm can drive the GPU directly as a standalone Wayland session (its own
DRM/KMS backend — keyboard, mouse + cursor, and VT switching all work).
Run it with `--session` from a bare TTY, or install it so a display manager
can launch it.

It is the author's daily session on an NVIDIA RTX 3080 (NixOS, two monitors)
and has run on an Intel laptop (Debian). Other hardware is untested: keep your
current session at the login screen as a fallback.

**Quick TTY test** (stops your display-manager, runs atlaswm, restores it):

```sh
scripts/test-drm.sh          # 120s; pass a number for longer, e.g. 300
```

Run it from a separate VT (`Ctrl+Alt+F3`), not from inside your desktop.
Exit with `Mod+Shift+e` (quit), `Ctrl+C`, or a VT switch; it also auto-exits
after the timeout so you can't get stuck.

**Measure direct scanout.** To check whether a fullscreen window is handed
straight to a KMS plane (direct scan-out) instead of being GPU-composited, run
from a bare TTY:

```sh
scripts/test-scanout.sh        # 45s; runs atlaswm + an mpv test pattern, forced fullscreen
```

It enables the scanout trace, launches a client, waits for its window and
**fullscreens it via `atlasctl`** (clients don't reliably self-fullscreen here),
then prints whether the primary plane scanned out — plus GPU-utilisation samples.
Override the client with `SCANOUT_CLIENT="<cmd>" SCANOUT_CLIENT_APPID="<app-id>"
scripts/test-scanout.sh`.

**Install as a greeter session (NixOS flake).** The flake exposes a package
that installs the binary plus a `share/wayland-sessions/atlaswm.desktop`
entry, with the runtime libraries wrapped in:

```nix
# flake inputs:
inputs.atlaswm.url = "github:elfangor/atlaswm/v0.2.1"; # remove /v0.2.1 to follow master

# in your NixOS configuration:
services.displayManager.sessionPackages = [
  inputs.atlaswm.packages.${pkgs.system}.default
];
# also needed: puts atlasctl on PATH and links the package's
# atlaswm-session.target into the user unit path. Without that unit,
# xdg-desktop-portal won't start, and screen-sharing fails.
environment.systemPackages = [
  inputs.atlaswm.packages.${pkgs.system}.default
];
```

Rebuild, then pick **atlaswm** at the greeter. The session entry runs
`atlaswm --session`. (NVIDIA's EGL is provided by the system driver via
`/run/opengl-driver`; `nvidia-drm.modeset=1` should already be set if you
run any Wayland compositor.)

To just build it: `nix build .#atlaswm` → `./result/bin/atlaswm`.

## Documentation

- **[atlaswm.elfangor.fr](https://atlaswm.elfangor.fr)** — the website: a feature
  tour, installation, configuration, workflow recipes, in English, French and
  Spanish.
- [Changelog](CHANGELOG.md) — what changed in each release.
- [The mental model](docs/mental-model.md) — plane, viewport, rows/columns/
  cells, splits/tabs, floats, planes, tags/gather/summon/overview, anchors.
- [Architecture](docs/architecture.md) — the crate boundary, `sync_layout` as
  the single choke point, the Action/Event flow, the backends, and how to add
  a verb (for contributors).
- [Configuration reference](docs/config-reference.md) — every key with its
  default, reproduced from `DEFAULT_CONFIG` (a test keeps it from drifting).
- [Contributing](CONTRIBUTING.md) — dev environment, the test gate, and the
  testing strategy (TDD in the pure crates, manual acceptance for the shell).
- [Development history](docs/history.md) — the detailed log of milestones and
  features, each pointing at its design spec/plan.
- Design specs and implementation plans: [`docs/superpowers/`](docs/superpowers/).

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

The keyboard layout comes from `xkb-layout` in the config (see
[Configuration](#configuration)), else the `XKB_DEFAULT_*` environment
variables.

The terminal spawned by `Mod+Return` is `$ATLASWM_TERM`, falling back to
foot/alacritty/kitty/weston-terminal.

The dev shell provides the Rust toolchain and the system libraries Smithay
needs (libinput, libxkbcommon, udev, EGL/GBM, …).
