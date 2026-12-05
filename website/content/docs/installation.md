+++
title = "Installation"
description = "Run atlaswm nested in a window to try it, then install it as a login session: with the flake on NixOS, or with a cargo build on Debian and other distributions."
weight = 20
+++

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

With Nix, without cloning anything (the first run builds it from source):

```sh
nix run github:elfangor/atlaswm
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
your hardware. `scripts/test-drm.sh` (it needs Nix) stops your display manager,
runs atlaswm on the GPU, and starts the display manager again when atlaswm
exits:

```sh
scripts/test-drm.sh          # 120s; pass a number for longer, e.g. 300
```

Run it from a **separate VT** (`Ctrl+Alt+F3`), not from inside your desktop.
Leave with `Mod+Shift+e`, `Ctrl+C` or a VT switch. The script also stops
atlaswm when the time runs out, so you can't get stuck.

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
inputs.atlaswm.url = "github:elfangor/atlaswm";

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

atlaswm also runs as a GDM session on an Intel laptop under Debian (forky/sid),
built with cargo against the distribution's own libraries. A Nix-built atlaswm
doesn't work as a login session there: it looks for the GPU's GBM backend
under `/run/opengl-driver`, which exists only on NixOS, so the login screen
comes straight back.

The package names below are Debian's. They come from the flake's dependency
list. Install the build dependencies, a terminal, and Xwayland for X11 apps:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libinput-dev \
  libudev-dev libseat-dev libgbm-dev libegl-dev libgles-dev libdrm-dev \
  libwayland-dev libpixman-1-dev libdisplay-info-dev xwayland foot
```

You also need a recent stable Rust. If the distribution's `rustc` is too old
for the dependencies, install the current one with [rustup](https://rustup.rs).
Build outside `nix develop`, so that the binary links the system libraries:

```sh
cargo build --release
sudo install -m755 target/release/atlaswm target/release/atlasctl /usr/local/bin/
```

If `target/` holds an earlier Nix build, run `cargo clean` first: mixing the
two toolchains fails with `E0460 found possibly newer crate`.

Then install the session launcher, the session entry and the systemd target
that lets xdg-desktop-portal start (needed for screen sharing):

```sh
sudo install -m755 contrib/session/start-atlaswm-debian /usr/local/bin/
sed 's|^Exec=.*|Exec=/usr/local/bin/start-atlaswm-debian|' \
  wayland-sessions/atlaswm.desktop \
  | sudo tee /usr/share/wayland-sessions/atlaswm.desktop > /dev/null
sudo install -Dm644 systemd/atlaswm-session.target \
  /usr/local/lib/systemd/user/atlaswm-session.target
```

Log out and pick **atlaswm** at the login screen. `start-atlaswm-debian` sets
the same session identity and cursor defaults as `start-atlaswm`, and adds
`~/.nix-profile/bin` to `PATH`. On the laptop, Nix only provides helper
programs (waybar, mako, swaybg) that the config starts with
`spawn-at-startup`, while atlaswm itself is the cargo build.

For screen sharing, install `xdg-desktop-portal-wlr` as well; see
[Troubleshooting](@/docs/troubleshooting.md#screen-sharing).

## What you get either way

Tiling on a pool of infinite planes (columns, rows, tabs, recursive splits),
floating and fullscreen windows, panning in X and Y, keyboard and mouse
resize, zoom steps that end in a view of the whole plane, **wlr-layer-shell**
for bars and launchers (waybar, eww, fuzzel), XWayland and screen sharing.
All of it is configurable and reloads live.

Next: the [first run](@/docs/first-run.md), then
[configuration](@/docs/configuration.md).
