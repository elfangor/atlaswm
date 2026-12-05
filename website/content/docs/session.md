+++
title = "Locking and the session"
description = "What atlaswm does when it starts and stops, locking the screen by key or after idle time, switching to a text console, and where the logs are."
weight = 160

[extra]
family = "reference"
+++

This page is about atlaswm as your login session, started from a display
manager such as greetd or GDM. [Installation](@/docs/installation.md) covers
setting that up.

## Starting and stopping

When the session starts, atlaswm:

- writes its log to `~/.local/state/atlaswm/session.log`, keeping the previous
  session's log as `session.log.old`;
- passes `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` and related variables to
  D-Bus and systemd, so the services they start find the session;
- starts `atlaswm-session.target`, which brings up `graphical-session.target`.
  Services that need a graphical session wait for it; xdg-desktop-portal, and
  so screen sharing, is one of them;
- starts XWayland, a terminal, and the programs listed with
  `spawn-at-startup`.

The terminal is `$ATLASWM_TERM` if you set it, otherwise the first of foot,
alacritty, kitty and weston-terminal found on your `PATH`. `Mod+Return` opens
the same one.

`Mod+Shift+e` (`session-quit`) ends the session without asking. atlaswm first
asks every window to close and waits up to 5 seconds for them, so applications
can save their state. If some are still open then (an app asking whether to
save, for example), the quit is cancelled and a banner names them; quit again
while it shows to end the session anyway. Quitting again during the wait also
ends it at once. The programs atlaswm started get SIGTERM, then SIGKILL a second
later. atlaswm stops `atlaswm-session.target` on the way out, which stops the
services tied to the graphical session.

## Locking the screen

atlaswm doesn't include a lock screen. It runs one through the ext-session-lock
protocol, which swaylock and hyprlock speak. Bind it like any command:

```kdl
binds {
    "Mod+Ctrl+Escape" "spawn:swaylock -f"
}
```

While the screen is locked:

- only the locker receives input, and no other app can unlock the session;
- `Ctrl+Alt+F1`…`F6` still switch to a text console, which asks for its own
  login;
- if the locker crashes, the screen stays locked. Start a locker again, for
  instance from a text console with `WAYLAND_DISPLAY` set to atlaswm's
  socket, and it takes over.

## Locking automatically

The `idle` block locks the screen after a period without input:

```kdl
idle {
    timeout 300
    command "swaylock -f"
}
```

After `timeout` seconds without any input, atlaswm runs `command`. While an
app inhibits idling (a video playing, a game), it waits; the full timeout
starts again when the app stops. Leave the block out, or set `timeout 0`, to
disable it.

Tools such as swayidle work too, through ext-idle-notify. Turning monitors off
when idle isn't supported yet.

## Text consoles

`Ctrl+Alt+F1` to `Ctrl+Alt+F6` switch to another virtual terminal. Switch back
the same way, with the key of the console atlaswm runs on. atlaswm pauses
while you're away and redraws when you return.

## Logs

- `~/.local/state/atlaswm/session.log` is the session's log. Its first line
  names the version, the commit, the kernel and, on NVIDIA, the driver.
- `debug { trace #true }` also writes `trace.log` next to it: one line per
  action, with what it did. It's light enough to leave on.
- If atlaswm crashes, the last 256 trace lines are added to `session.log`,
  whether `trace` is on or not.

See [Troubleshooting](@/docs/troubleshooting.md) for what to look for.
