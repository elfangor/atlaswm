+++
title = "Installation"
description = "Run atlaswm nested in a window to try it, then install it as a login session: with the flake on NixOS, or with a cargo build on Debian and other distributions."
weight = 20

[extra]
family = "start"
+++

Keep your current session available while you try atlaswm: run it nested
first, test the login session once from a text console, and keep your previous
session at the login screen. [Going back](#going-back) says how to return to
it.

atlaswm runs in two ways. **Nested**, it opens as a window under your current
compositor, which is the quickest way to try it and the usual way to develop
it. As a **login session**, it runs directly on the GPU (DRM/KMS) and you pick
it at your login screen. It is the same binary with the same config; the
backend is chosen at launch.

## Nested (dev path)

atlaswm opens as a window under your current Wayland compositor (Hyprland,
sway, GNOME, …) and runs everything inside it: tiling, planes, zoom and the
rest. While nested, `Mod` is **Alt**, because the host compositor keeps Super,
so atlaswm's binds don't collide with the host's.

On NixOS, without cloning anything (the first run builds it from source; on
another distribution, see the note below):

```sh
nix run github:elfangor/atlaswm/v0.2.2
```

From a clone, with Nix flakes:

```sh
nix develop -c cargo run -p atlaswm        # opens the nested compositor window
nix develop -c cargo test --workspace      # the test gate
```

`nix develop` provides the Rust toolchain and the system libraries Smithay
needs (libinput, libxkbcommon, udev, EGL/GBM, …). The Nix route is tested on
NixOS. On another distribution, build with cargo instead (see
[Debian and other distributions](#debian-and-other-distributions)) and run
`target/release/atlaswm` from your desktop.

The keyboard layout follows the standard XKB environment variables until you
set one in the config:

```sh
XKB_DEFAULT_LAYOUT=fr nix develop -c cargo run -p atlaswm   # azerty
```

`Alt+Return` opens `$ATLASWM_TERM`, or else the first of foot, alacritty,
kitty and weston-terminal that is installed.

> Try a change nested before using it as your session. Rendering, real
> clients and how input feels can't be unit-tested, and a nested run can't
> break your current session.

## Quick TTY session test

Before installing it as a login session, check that the DRM backend works on
your hardware. Save your work first: `scripts/test-drm.sh` (on NixOS, from a
clone of the repository, with sudo) stops your login manager, which ends the desktop session it started, runs
atlaswm on the GPU, and starts the login manager again when atlaswm exits. Its
log goes to `/tmp/atlas-drm.log`:

```sh
scripts/test-drm.sh          # 120s; pass a number for longer, e.g. 300
```

Run it from a **separate VT** (`Ctrl+Alt+F3`), not from inside your desktop.
Leave with `Mod+Shift+e`, `Ctrl+C` or a VT switch. The script also stops
atlaswm when the time runs out, so you can't get stuck. On another
distribution, or to run it by hand, log in on a bare TTY and start
`atlaswm --session`.

Hardware other than the machines on the
[Compatibility](@/docs/compatibility.md) page is untested: keep your current
session at the login screen as a fallback ([going back](#going-back)).

## Install as a greeter session (NixOS flake)

The flake's package installs:

- `atlaswm`, wrapped so that it finds the libraries Smithay loads at run time;
- `start-atlaswm`, the session launcher: it sets the session identity
  (`XDG_CURRENT_DESKTOP=atlaswm` and related variables) and a default cursor
  theme, then runs `atlaswm --session`;
- `atlasctl`;
- `share/wayland-sessions/atlaswm.desktop`, whose `Exec` is `start-atlaswm`;
- `share/systemd/user/atlaswm-session.target`.

Add it as a flake input and list it in `sessionPackages`:

```nix
# flake inputs:
inputs.atlaswm.url = "github:elfangor/atlaswm/v0.2.2"; # remove the version tag to follow master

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

Rebuild, then pick **atlaswm** at your greeter. To build the binary without
installing a session:

```sh
nix build .#atlaswm      # → ./result/bin/atlaswm
```

In a login session, `mod "auto"` makes `Mod` the **Super** key: `Super+Return`
opens a terminal, `Super+h/j/k/l` move focus, and `Super+Shift+e` quits.

### The session wrapper

The session identity set by `start-atlaswm` matters for portals: it is what
routes screen sharing to the right backend (see
[Troubleshooting](@/docs/troubleshooting.md)). With `--session`, atlaswm also
writes its errors to `$XDG_STATE_HOME/atlaswm/session.log` (the previous
session's log is kept as `session.log.old`), so there is a log to read when
something goes wrong.

### NVIDIA notes

atlaswm is developed and used daily on an NVIDIA RTX 3080 (Ampere) with the
`nvidia-open` kernel modules, and the DRM backend works on that card. On
NixOS, NVIDIA's EGL comes from the system driver through `/run/opengl-driver`,
so the session needs no `nixGL` wrapper. `nvidia-drm.modeset=1` is required, as
for any Wayland compositor. If GL clients fail to start with EGL allocation
errors, see the [NVIDIA section of
Troubleshooting](@/docs/troubleshooting.md#nvidia).

### Cursor theme tip

In a login session, atlaswm draws the cursor itself (nested, the host draws
it) from the XCursor theme named by `XCURSOR_THEME` and `XCURSOR_SIZE`.
`start-atlaswm` defaults to Adwaita at size 24. If the cursor looks like a
plain X arrow, set those variables to your theme (a catppuccin cursor, for
example) in your session environment.

## Debian and other distributions

atlaswm runs as a GDM session on an Intel laptop under Debian testing
(forky/sid), built with cargo against the distribution's own libraries. No Nix
is involved. On that machine the current release builds with Debian's own
`rustc` (1.98) and the packages below.

Install the toolchain and the build dependencies:

```sh
sudo apt install rustc cargo pkg-config git \
  libxkbcommon-dev libinput-dev libudev-dev libseat-dev libgbm-dev \
  libegl-dev libgles-dev libdrm-dev libwayland-dev libpixman-1-dev \
  libdisplay-info-dev
```

On an older release whose `rustc` is too old for the dependencies, install the
current toolchain with [rustup](https://rustup.rs) instead of the `rustc` and
`cargo` packages.

At runtime, atlaswm needs Xwayland for X11 apps and a terminal: it opens
`$ATLASWM_TERM`, or else the first of foot, alacritty, kitty and
weston-terminal that is installed.

```sh
sudo apt install xwayland foot
```

Build and install:

```sh
git clone https://github.com/elfangor/atlaswm && cd atlaswm
git checkout v0.2.2   # the release; skip this line to build master
ATLASWM_GIT_REV=$(git rev-parse --short HEAD) cargo build --release
sudo install -m755 target/release/atlaswm target/release/atlasctl /usr/local/bin/
```

`ATLASWM_GIT_REV` records the commit in `atlaswm --version` and in the first
line of `session.log`; without it, both say `dev`. If Nix is also installed,
build outside `nix develop`, so that the binary links the system libraries. If
`target/` holds an earlier Nix build, run `cargo clean` first: mixing the two
toolchains fails with `E0460 found possibly newer crate`.

Then install the session launcher, the session entry and the systemd target
that lets xdg-desktop-portal start (needed for screen sharing):

```sh
sudo install -m755 contrib/session/start-atlaswm-debian /usr/local/bin/
sudo mkdir -p /usr/local/share/wayland-sessions
sed 's|^Exec=.*|Exec=/usr/local/bin/start-atlaswm-debian|' \
  wayland-sessions/atlaswm.desktop \
  | sudo tee /usr/local/share/wayland-sessions/atlaswm.desktop > /dev/null
sudo install -Dm644 systemd/atlaswm-session.target \
  /usr/local/lib/systemd/user/atlaswm-session.target
```

Log out and pick **atlaswm** at the login screen. `start-atlaswm-debian` sets
the same session identity and cursor defaults as `start-atlaswm`. Delete any
older `atlaswm.desktop` left in `/usr/share/wayland-sessions`: the new entry
hides it, but a stale copy is easy to edit by mistake. After logging in,
`atlaswm --version` shows the commit, and
`systemctl --user is-active atlaswm-session.target` says `active`.

The default config starts nothing besides atlaswm. The usual companions are all
packaged in Debian: a bar, notifications, a wallpaper, a launcher, screenshots
and a screen locker.

```sh
sudo apt install waybar mako-notifier swaybg fuzzel grim slurp swaylock
```

Start them with `spawn-at-startup` or bind them with `spawn:` (see
[Configuration](@/docs/configuration.md)). For screen sharing, Debian also
needs `xdg-desktop-portal-wlr` and a small portal config file; see
[Troubleshooting](@/docs/troubleshooting.md#screen-sharing).

A Nix-built atlaswm doesn't work as a login session outside NixOS: it looks
for the GPU's GBM backend under `/run/opengl-driver`, which exists only on
NixOS, so the login screen comes straight back.

## Going back to your previous session {#going-back}

Installing atlaswm removes nothing: your previous session stays installed.

- **At the login screen**, pick your previous session instead of atlaswm.
- **If the atlaswm session doesn't start**, the login screen comes back: pick
  your previous session, then read `~/.local/state/atlaswm/session.log` (see
  [Troubleshooting](@/docs/troubleshooting.md#logs-and-reporting)).
- **If the screen stays black or frozen**, switch to a text console
  (`Ctrl+Alt+F3`), log in, and bring the login screen back with
  `sudo systemctl restart display-manager`. If nothing responds (that key
  is atlaswm's own), reboot: your previous session is still at the login
  screen.
- **To remove the session entry**, on NixOS, take the package out of
  `services.displayManager.sessionPackages` and `environment.systemPackages`,
  then rebuild. On Debian and other distributions, delete
  `/usr/local/share/wayland-sessions/atlaswm.desktop`.

## What you get either way

Tiling on a pool of infinite planes (columns, rows, tabs, recursive splits),
floating and fullscreen windows, panning in X and Y, keyboard and mouse
resize, zoom steps that end in a view of the whole plane, **wlr-layer-shell**
for bars and launchers (waybar, eww, fuzzel), XWayland and screen sharing.
All of it is configurable and reloads live.

Next: the [first run](@/docs/first-run.md), then
[configuration](@/docs/configuration.md).
