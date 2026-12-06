+++
title = "Troubleshooting"
description = "Start from what you see: no window outside NixOS, keys that do nothing nested, a plain cursor, screen sharing, NVIDIA, a config that didn't apply, X11 apps. Then where the logs are, and how to report a problem."
weight = 200

[extra]
family = "resolve"
+++

Each section starts from what you see, says what is going on and what to do,
then what you should see once it's fixed. If that doesn't happen, the last
section says where the logs are and how to report the problem.

## `nix run` fails outside NixOS {#nix-run-outside-nixos}

**What's going on.** The Nix package finds the graphics driver the way NixOS
installs it. On another distribution it usually can't find yours: atlaswm stops
with an error in the terminal you started it from, and no window opens.

**Fix.** Build atlaswm from source instead
([Debian and other distributions](@/docs/installation.md#debian-and-other-distributions)),
up to the `cargo build` line, then run `target/release/atlaswm` from your
desktop.

**Once fixed:** a window opens with the empty plane in it, as in
[First run](@/docs/first-run.md).

## Alt does nothing in the nested window {#alt-does-nothing-nested}

**What's going on.** Nested, `Mod` is Alt (with the default `mod "auto"`). The
atlaswm window gets your keyboard only once you click inside it, and your
desktop sees every key first: a shortcut it keeps for itself (KDE opens its
launcher on Alt+F1, for example) never reaches atlaswm.

**Fix.** Click inside the atlaswm window. For a key your desktop keeps, bind
the action to another key, or try it in a session
([Installation](@/docs/installation.md)).
[Keybindings](@/docs/keybindings.md) lists every key and its action.

**Once fixed:** `Mod+Return` opens a terminal.

## Keys do something else nested {#keys-do-something-else-nested}

**What's going on.** Nested, atlaswm doesn't follow your desktop's keyboard
layout. It uses the one named by `XKB_DEFAULT_LAYOUT`, or US qwerty, until the
config sets `input { xkb-layout "…" }`. On azerty, for example, `Mod+z` then
lands on another key, and may open a submap that keeps your keys until you
press `Escape`.

**Fix.** Put your layout in front of the command that starts atlaswm, for
example `XKB_DEFAULT_LAYOUT=fr` before `nix run`, or set
`input { xkb-layout "fr" }` in your config.

**Once fixed:** `Mod+z` zooms out, as in [First run](@/docs/first-run.md).

## The cursor is a plain X arrow, or a white square {#cursor-looks-like-a-plain-x-arrow}

**What's going on.** In a session, atlaswm draws the cursor itself and loads
the XCursor theme named by `XCURSOR_THEME` and `XCURSOR_SIZE`. Without them,
you get the default arrow. If it finds no cursor theme at all, it draws a
white square, and `session.log` says `no xcursor theme found`. (Nested, your
desktop draws the cursor, so this only happens in a session.)

**Fix.** Set those two variables to an installed theme (a catppuccin cursor,
for example) in your session environment.

**Once fixed:** after you log in again, the cursor uses your theme.

## Screen sharing shows nothing, or the portal doesn't start {#screen-sharing}

**What's going on.** Browsers and video-call apps (Google Meet, Discord, OBS's
PipeWire capture) share the screen through xdg-desktop-portal-wlr (xdpw), which
provides the portal, the picker and the PipeWire stream. atlaswm captures the
screen for it through wlr-screencopy. A share fails when xdpw isn't installed,
isn't chosen for atlaswm, or the portal started without the right environment.

**Install and route xdpw (NixOS):**

```nix
xdg.portal.wlr.enable = true;
xdg.portal.config.atlaswm."org.freedesktop.impl.portal.ScreenCast" = [ "wlr" ];
```

**Install and route xdpw (Debian and other distributions):**

```sh
sudo apt install xdg-desktop-portal-wlr xdg-desktop-portal-gtk slurp
mkdir -p ~/.config/xdg-desktop-portal
cat > ~/.config/xdg-desktop-portal/atlaswm-portals.conf <<'EOF'
[preferred]
default=gtk
org.freedesktop.impl.portal.ScreenCast=wlr
EOF
```

The file name matches `XDG_CURRENT_DESKTOP=atlaswm`, which the session
launcher sets. It is the same routing as the NixOS lines above, but it has not
been tested on Debian yet.

**"must be authorized to share your screen", even after you allow it.** The
portal is started by D-Bus or systemd with its own environment, and it routes
ScreenCast to xdpw only if that environment has `XDG_CURRENT_DESKTOP=atlaswm`.
atlaswm puts it there in a session (`dbus-update-activation-environment`), as
sway and Hyprland do. The usual cause is a compositor still running from before
a rebuild: reboot after rebuilding, because with greetd, logging out and back
in still starts the old build.

**The portal doesn't start at all.** Check that the session target is up:
`systemctl --user status atlaswm-session.target`. Recent xdg-desktop-portal
versions only start inside an active `graphical-session.target`, which atlaswm
brings up through `atlaswm-session.target`. The unit ships with the atlaswm
package, so the package must be installed where systemd finds it. On NixOS,
add it to `environment.systemPackages` (see
[Installation](@/docs/installation.md)), then reboot.

**xdpw won't start, with `Compositor supports neither ext_image_copy_capture
or wlr_screencopy!`.** xdpw needs both `zwlr_screencopy_manager_v1` and
`zwp_linux_dmabuf_v1`. atlaswm advertises both, so the message points to an
old binary. Clear the systemd failure with
`systemctl --user reset-failed xdg-desktop-portal-wlr` and log in again to the
current build.

**Once fixed:** when an app asks to share, a picker lets you choose the
monitor, and the share shows it. To check the capture without the portal,
`grim` (the whole output, or a region with `-g "x,y wxh"`), `grim -o DP-1` (one
monitor) and `wf-recorder` capture directly. Sharing a single window isn't
supported yet ([Compatibility](@/docs/compatibility.md)).

## On NVIDIA: GL apps don't start, or the session freezes {#nvidia}

atlaswm's DRM backend is developed and used daily on a GeForce RTX 3080
(Ampere) with the open kernel modules (`nvidia-open`).

**GL apps don't start, with `EGL_BAD_ALLOC` in `session.log`.** On NVIDIA,
dmabuf and explicit sync work as a pair: NVIDIA's egl-wayland reads its render
device from the `zwp_linux_dmabuf_v1` global, then takes the dmabuf and
explicit-sync path (`wp_linux_drm_syncobj_manager_v1`). If dmabuf is advertised
without explicit sync, EGL initialization in NVIDIA clients fails with
`EGL_BAD_ALLOC` / "failed to allocate resources", and GL clients (kitty, …)
don't start. atlaswm advertises both, so these errors in `session.log` are a
bug to report.

**EGL comes from the system driver.** NVIDIA's EGL is loaded from
`/run/opengl-driver` (the NixOS driver path) through GLVND; the session needs
no `nixGL` wrapper. `nvidia-drm.modeset=1` must be set. It already is if you
run any Wayland compositor today.

**The screen froze, then you were back at the login screen.** After a
sustained render failure, atlaswm leaves cleanly within about 5 s, with a clear
error in `session.log`, instead of keeping a frozen session. It can't recover
the GPU itself: that needs a reboot. On the development machine, these freezes
came with NVIDIA Xid errors in the kernel log (`journalctl -k`), and tests
ruled out the driver version, the open kernel module and the GSP firmware; the
remaining suspects are platform settings (IOMMU, PCIe power management, CPU
C-states).

**Warnings you can ignore.** `MESA-LOADER` / `libEGL … fd -1` warnings come
from Mesa's loader probing and failing before NVIDIA's EGL succeeds. The
`Unable to become drm master` warning under logind is benign too: it only
gates handing the GPU over on a VT switch, and a modern kernel grants modeset.

**Once fixed:** GL apps open, and `session.log` has no EGL allocation error.

## New windows take a moment to open, on NVIDIA {#gl-clients-are-slow-to-spawn}

**What's going on.** Each GL client (a terminal, a browser) waits about 300 ms
while Mesa's EGL probe fails before NVIDIA's EGL succeeds. The client does
start. (A glvnd pin that skips the Mesa probe was tried, then reverted, because
it broke EGL after a bundled rebuild.)

**Fix.** None in the config: it is a known trade-off.

## A config change didn't apply {#a-config-change-didn-t-apply}

**What's going on.** The config is live-reloaded within a second of saving,
*if it parses*. A typo, an unknown verb, a broken regex or a keyboard layout
that doesn't exist makes the whole reload fail: the error shows for ten seconds
in a red banner at the top of the screen and goes to `session.log`, and the
**previous config keeps running**.

**Fix.** Fix the file and save it again. To check a file before it goes live,
or from a script or an editor hook:

```sh
atlaswm --check-config ~/.config/atlaswm/config.kdl
```

It prints `ok`, or the error, and exits non-zero on an error. `atlasctl
default-config` prints the full default config, to copy exact syntax from.

**Once fixed:** no red banner, and the change applies within a second of
saving.

## An X11 app won't move or resize, or a menu is out of place {#xwayland-app-issues}

**What's going on.** X11 apps (Steam, Discord, older toolkits) run through
XWayland, which atlaswm starts by itself; `echo $DISPLAY` in a terminal prints
`:N`. A tiled X11 window ignores the moves and resizes it asks for, because the
layout decides its size, as it does for Wayland windows. Override-redirect
surfaces (some menus and tooltips) are placed on a best-effort basis when the
plane is panned or zoomed.

**Fix.** Float the window (`Mod+space`, or a `float #true` rule) to move and
resize it freely. If a menu still lands in the wrong place, report it with the
app's name.

**Once fixed:** the floating window moves and resizes like any floating window.

## Logs and reporting {#logs-and-reporting}

- **Nested:** messages go to the terminal you started atlaswm from.
- **In a session:** stderr goes to `$XDG_STATE_HOME/atlaswm/session.log`
  (`~/.local/state/atlaswm/session.log`), and the previous run's to
  `session.log.old`. Its line with `atlaswm starting` names the build (`rev=`)
  and, on NVIDIA, the driver version.
- **When a key misbehaves:** `debug { trace #true }` in the config writes an
  action trace to `trace.log`, next to `session.log`. It is safe to leave on.
- **When atlaswm stops on an internal error** (a panic, or the GPU watchdog):
  it first writes its last 256 trace lines into `session.log`, even with the
  trace off.

To report a problem, open an issue on
[GitHub](https://github.com/elfangor/atlaswm/issues) with what you did, what
you saw, the `atlaswm starting` line and the end of `session.log` (or the
terminal output, nested).
