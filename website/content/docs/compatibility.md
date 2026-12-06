+++
title = "Compatibility"
description = "What was checked by hand, nested in a window and as a login session, and on which machines."
weight = 15

[extra]
family = "start"
+++

This page lists what was checked by hand, nested in a window under another
desktop and as a login session on DRM/KMS, and on which machines. A feature
nobody has checked yet isn't listed.

## What was checked

A dash means the row doesn't apply nested: there, your desktop drives the
monitors and the hardware.

| Feature | Nested | DRM/KMS | Needs / limits |
|---|---|---|---|
| Tiling, panning, zoom, planes, overview | yes | yes | |
| Several monitors, display modes (144 Hz), rotation | one window, one monitor | yes | [Multiple monitors](@/docs/multi-monitor.md) |
| Monitor hotplug | — | yes | Unplugging one never moves the other screens' view ([details](@/docs/multi-monitor.md#plugging-and-unplugging)) |
| Variable refresh rate | — | yes | `vrr=` on the monitor ([display mode](@/docs/multi-monitor.md#display-mode-and-refresh-rate)) |
| Suspend and resume | — | yes | |
| X11 apps and games (XWayland) | yes | yes | [Apps and games](@/docs/apps-and-games.md#x11-apps) |
| Capture a monitor (grim, wf-recorder) | no | yes | wlr-screencopy tools ([Apps and games](@/docs/apps-and-games.md#screen-sharing-and-screenshots)) |
| Share a screen through the portal (browser, video calls) | no | yes | xdg-desktop-portal-wlr ([setup](@/docs/troubleshooting.md#screen-sharing)) |
| Share one window | no | no | Not supported yet |
| Lock screen, auto-lock | yes | yes | An ext-session-lock locker such as swaylock ([Locking](@/docs/session.md#locking-the-screen)) |
| Direct scan-out (fullscreen apps and games) | — | yes | |

## Tested on

| Machine | Version | System | Graphics | Session | Checked |
|---|---|---|---|---|---|
| Desktop | v0.2.1 | NixOS | NVIDIA RTX 3080, open kernel module | DRM every day, two monitors; nested under Hyprland | Every row above |
| Laptop | v0.2.1 | Debian (forky/sid) | Intel integrated (Mesa) | DRM, started from GDM | Daily use, screen sharing, suspend and resume, lock screen |

## Known limits

- **Sharing one window:** not supported yet. Make the app fullscreen and share
  its monitor ([Apps and games](@/docs/apps-and-games.md#screen-sharing-and-screenshots)).
- **Tearing for games:** not supported yet, so a fullscreen game can't trade
  tearing for lower latency ([Apps and games](@/docs/apps-and-games.md#games)).
- **Nested is one monitor:** the window is a single output. Several monitors,
  hotplug and variable refresh need the login session
  ([Installation](@/docs/installation.md)).
- **Nix outside NixOS:** `nix run` finds the graphics driver the way NixOS
  installs it. On another distribution, build from source
  ([Debian and other distributions](@/docs/installation.md#debian-and-other-distributions)).
