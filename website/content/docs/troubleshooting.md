+++
title = "Troubleshooting"
description = "NVIDIA EGL and dmabuf, the cursor theme, quirks when nested under Hyprland, screen sharing and the portal environment, and slow client spawns: the first problems you are likely to hit."
weight = 200

[extra]
family = "resolve"
+++

This page collects fixes for problems that come up in practice. When in doubt,
read the session log first: a real session redirects stderr to
`$XDG_STATE_HOME/atlaswm/session.log` (`~/.local/state/atlaswm/session.log`,
plus `.old` for the previous run). Turn on `debug { trace #true }` for an action
trace when a keybind misbehaves.

## NVIDIA

atlaswm's DRM backend is developed and used daily on a GeForce RTX 3080
(Ampere) with the `nvidia-open` open kernel modules, so that setup is known to
work on that card. A few things to know:

**EGL is provided by the system driver.** NVIDIA's EGL comes from
`/run/opengl-driver` (the NixOS driver path) via GLVND; the session needs no
`nixGL` wrapping. `nvidia-drm.modeset=1` must be set. It already is if you run
any Wayland compositor today.

**dmabuf and explicit sync go together.** atlaswm advertises
`zwp_linux_dmabuf_v1` *together with* `wp_linux_drm_syncobj_manager_v1`
(explicit sync). On NVIDIA the two work as a pair: NVIDIA's egl-wayland reads
its render device from the dmabuf global and then takes the dmabuf +
explicit-sync path. If dmabuf is advertised *without* explicit sync, EGL
initialization in NVIDIA clients fails with `EGL_BAD_ALLOC` / "failed to
allocate resources", and GL clients (kitty, …) won't start. atlaswm ships both,
so this case is handled. It is listed here because, if you ever see those EGL
allocation errors in `session.log`, this is the area to look at.

**Benign warnings.** `MESA-LOADER` / `libEGL … fd -1` warnings come from Mesa's
loader probing and failing before NVIDIA's EGL succeeds. They are noise and
don't indicate a failure. The `Unable to become drm master` warning under
logind is also benign (it only gates VT-switch master handoff; a modern kernel
grants modeset).

**A hard GPU freeze is usually not atlaswm.** On the development machine (an
NVIDIA RTX 3080), the freezes that needed a reboot came with NVIDIA Xid errors
in the kernel log (`journalctl -k`). Tests ruled out the driver version, the
open kernel module and the GSP firmware; the remaining suspects are platform
settings (IOMMU, PCIe power management, CPU C-states). atlaswm handles GPU hangs:
after a sustained render failure it drops you cleanly back to your greeter
within about 5 s, with a clear error in `session.log`, instead of keeping a
frozen session that is silently broken. It can't recover the GPU itself (that
needs a reboot), but you won't be left looking at a black screen without
knowing why.

## Cursor looks like a plain X arrow

The DRM backend draws its own cursor and loads the XCursor theme from
`XCURSOR_THEME` / `XCURSOR_SIZE`. If you get the default arrow, set those env
vars to your theme (e.g. a catppuccin cursor) in your session environment. (The
nested backend lets the host draw the cursor, so this only affects the real
session.)

## Nested under Hyprland (and other hosts)

Running nested is mainly for development, and it has a few quirks:

- **`Mod` is Alt nested.** `mod "auto"` resolves to Alt while nested, so it
  never conflicts with the host's Super binds. If a bind seems dead, check
  whether the host compositor grabbed that chord first.
- **Some host binds win.** A chord the host compositor has bound globally may
  never reach atlaswm. Pick binds the host doesn't use, or test the conflicting
  ones in a real session.
- **Keyboard layout.** Nested follows `XKB_DEFAULT_LAYOUT` until you set
  `input { xkb-layout "fr" }` in the config. When you test azerty binds, don't
  assume a qwerty layout.

## Screen sharing

atlaswm captures the screen via **wlr-screencopy** (shm and zero-copy dmabuf
paths; cursor exclusion is honored). For the desktop-portal flow (Google Meet,
Discord, OBS PipeWire capture), it relies on **xdg-desktop-portal-wlr (xdpw)**,
which provides the D-Bus portal, the picker and the PipeWire stream.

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

**The activation environment.** xdg-desktop-portal is started by D-Bus or
systemd with its own environment. To route ScreenCast to the wlr backend, the
portal must see `XDG_CURRENT_DESKTOP=atlaswm` in that environment. On a real
session atlaswm puts it there (`dbus-update-activation-environment`), as sway
and Hyprland sessions do. If a share still fails with **"must be authorized to
share your screen"** even after you allow it, the ScreenCast interface was
probably not exposed because that variable wasn't set. Make sure you are on a
freshly rebuilt session: a compositor still running from before a rebuild is
the usual cause. Reboot after rebuilding: with greetd, logging out and back in
still starts the old build.

**If the portal doesn't start at all**, check that the session target is up:
`systemctl --user status atlaswm-session.target`. Recent xdg-desktop-portal
versions only start inside an active `graphical-session.target`, which atlaswm
brings up through `atlaswm-session.target`. The unit ships with the atlaswm
package, so it must be installed where systemd finds it. On NixOS, add the
package to `environment.systemPackages` (see
[Installation](@/docs/installation.md)). After updating atlaswm, reboot rather
than logging out and in: greetd keeps starting the old build until a reboot.

**Two monitors.** Full-monitor capture works; the portal picker (a `slurp` or
dmenu chooser run by xdpw) selects the monitor.

**If xdpw won't start** with `Compositor supports neither ext_image_copy_capture
or wlr_screencopy!`, it needs both `zwlr_screencopy_manager_v1` *and*
`zwp_linux_dmabuf_v1`. atlaswm advertises both, so the message points to an old
binary. Clear the systemd failure with `systemctl --user reset-failed
xdg-desktop-portal-wlr` and log in again to the current build.

Tools that capture directly, without the portal, confirm the path on their own:
`grim` (full-output and `-g "x,y wxh"` region), `grim -o DP-1` (one monitor),
and `wf-recorder` all capture correctly oriented frames.

## GL clients are slow to spawn

On NVIDIA, a noticeable delay when each GL client opens (a terminal, a browser)
comes from the Mesa EGL probe failing before NVIDIA's EGL succeeds (about
300 ms per client). The delay is cosmetic: the client does start. (A glvnd pin
that skips the Mesa probe was tried and then reverted, because it broke EGL
after a bundled rebuild. This is a known trade-off, and nothing in the config
can fix it.)

## A config change didn't apply

Config is live-reloaded within a second of saving, *if it parses*. A typo, an
unknown verb, a broken regex or a keyboard layout that doesn't exist makes the
whole reload fail: the error shows for ten seconds in a red banner at the top of
the screen and goes to `session.log`, and the **previous config keeps running**.
Fix the file and save to apply it again.

To check a file before it goes live, or from a script or an editor hook:

```sh
atlaswm --check-config ~/.config/atlaswm/config.kdl
```

It prints `ok`, or the error, and exits non-zero on an error. `atlasctl
default-config` prints the full default config, to copy exact syntax from.

## XWayland app issues

atlaswm runs X11 apps (Steam, Discord, older toolkits) through XWayland, with
no extra setup. `echo $DISPLAY` in a terminal should print `:N`. Tiled X11
windows ignore client-side move/resize (the layout owns tiled geometry, as it
does for Wayland windows); float them (`Mod+space` or a `float #true` rule) to
drag and resize them freely. Override-redirect surfaces (some menus and
tooltips) are positioned on a best-effort basis when the plane is panned or
zoomed.
