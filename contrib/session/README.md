# Session save / restore (contrib)

Best-effort "reopen my apps where they were" for atlaswm, built entirely on
`atlasctl` — no compositor code. Three small scripts:

| Script | Role |
| --- | --- |
| `save-session.sh` | snapshot the open windows (`atlasctl query windows` → `~/.atlas-session.json`) |
| `auto-save-session.sh` | re-run the save every 30 s, so a reboot/crash always has a recent snapshot |
| `restore-session.sh` | at startup, relaunch each app onto its saved plane, in order |

## Install

Copy them somewhere executable (e.g. `~/.config/atlaswm/`) or run them straight
from the repo; make sure they're `chmod +x`. `auto-save-session.sh` finds
`save-session.sh` next to itself, so keep the two together.

## Wire it up (`config.kdl`)

```kdl
// keep a fresh snapshot, and restore on startup:
spawn-at-startup "sh" "/path/to/auto-save-session.sh"
spawn-at-startup "sh" "/path/to/restore-session.sh"

// optional: a key to save the exact current state on demand
// (Mod+Shift+s is taken by column-width-cycle-back)
binds {
    "Mod+Ctrl+Shift+s" "spawn:/path/to/save-session.sh"
}
```

The ordering is safe: the auto-saver sleeps first, so restore reads the previous
snapshot before the first new save overwrites it.

Tunables: `$ATLAS_SESSION_FILE` (snapshot path), `$ATLAS_SAVE_INTERVAL` (seconds),
`$ATLAS_SINGLE_INSTANCE` (app-ids launched once — see below).

## What it restores — and the limits

**Works well:** one-process-per-window apps (terminals, most native apps) and
single-window apps come back on the right **plane**, in the right per-plane
tiling order.

**Inherent limits (true of any relaunch-based restore, not just atlaswm):**

- **Terminals come back as a fresh shell** — the cwd / running program are gone.
  Run `tmux`/`zellij` inside them if you want those to survive.
- **App internal state is the app's job** — Firefox restores its own tabs,
  Discord reconnects.
- **Floating / fullscreen / exact float-rect are not restored yet** — plane +
  tiling order only.
- **Multi-window single-instance apps (Chrome, multi-window Firefox, Electron
  apps like Discord/Slack/VS Code)** can't have their individual windows placed.
  Launching the command again doesn't make a controllable new window — it
  messages the one running process, which opens windows wherever it likes (and
  restores its own session). The script launches each such app **once** and
  leaves placement to the app.

### Why Chrome lands on the right desktop in i3 but not here

In **X11**, a window can declare which virtual desktop it belongs to via the
EWMH **`_NET_WM_DESKTOP`** property. Chromium's session restore remembers it and
re-sets it per window; i3 (and X11 WMs in general) honour it — so each Chrome
window returns to the right *workspace* "for free" (the *position within* it
isn't restored, which matches what you see). **Wayland has no equivalent
protocol** — a client cannot tell the compositor which workspace/plane it wants
— so restored windows of a single-instance app all land on the active plane, and
re-associating them would require fragile title-matching + an IPC move. This is
the same reason i3's *live* restart can't be reproduced on Wayland: it relies on
X11 mechanisms (a persistent server, per-window desktop hints) that Wayland
deliberately doesn't have.

## `start-atlaswm-debian` — GDM session launcher (non-NixOS)

`start-atlaswm-debian` is the session-entry launcher for running atlaswm on a
**non-NixOS box** (the Intel laptop, Debian forky/sid, under GDM). Point the
`wayland-sessions/*.desktop` `Exec=` at it.

It assumes atlaswm is **built natively on Debian** (system `rustc` + system `-dev`
libs, so the binary links `/usr/lib/x86_64-linux-gnu`). That's the whole trick: a
native binary uses Debian's own Mesa, which finds its GBM backend at
`/usr/lib/x86_64-linux-gnu/gbm` — no `nixGL` / `GBM_BACKENDS_PATH` bridge. A
*nix*-built atlaswm instead looks for its GBM backend at the NixOS path
`/run/opengl-driver/lib/gbm` (absent on Debian), so GBM init fails and GDM bounces
you back to the greeter.

Native build needs two extra apt packages on a default dev box — `libdrm-dev` and
`libgles-dev` (the only missing pkg-config files) — then:

```sh
env -u IN_NIX_SHELL PATH=/usr/bin:/bin cargo build --release   # NOT `nix develop`
sudo install -m755 target/release/atlaswm /usr/local/bin/atlaswm
sudo install -m755 contrib/session/start-atlaswm-debian /usr/local/bin/start-atlaswm-debian
# lets xdg-desktop-portal (screen-sharing) start; atlaswm starts it at login
sudo install -Dm644 systemd/atlaswm-session.target /usr/local/lib/systemd/user/atlaswm-session.target
```

(If `target/` holds a stale nix build, `cargo clean` first — mixing toolchains gives
`E0460 found possibly newer crate core/std`.)

The launcher sets the XDG session identity, an Adwaita cursor theme, and prepends
`~/.nix-profile/bin` to `PATH` so the bar + helpers (`waybar`, `mako`, `swaybg`,
still nix-profile installs here) resolve for the compositor's `spawn-at-startup`.
