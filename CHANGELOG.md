# Changelog

All notable changes to atlaswm are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and atlaswm uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, a minor
release (0.x.0) may change the config format or the action names; its entry
then says what to update.

The development log from before the first release is in
[`docs/history.md`](docs/history.md).

## [Unreleased]

## [0.2.2] - 2026-12-06

### Changed
- Touchscreens now work like the touchpad. One or two fingers go to the app,
  so scrolling and pinch-to-zoom work in a browser, a map or a PDF reader
  (before, a second finger was always taken by atlaswm). atlaswm's touch
  gestures use the `gestures { }` finger counts: by default, three fingers
  pan and zoom the plane, and four fingers swipe to switch plane or open the
  overview.
- `atlasctl action` answers an error (exit code 1) when the session refuses
  the action: while it is locked, while no monitor is connected, or in the
  overview for an action other than navigation. Before, it answered ok and
  nothing happened.
- `atlasctl action` and `atlasctl query` give up after 5 seconds without an
  answer (exit code 2). Before, a frozen compositor hung every script and bar
  that called them. `atlasctl subscribe` still waits as long as it takes.

### Fixed
- The experimental session scripts in `contrib/session/` (now labelled as
  such). `save-session.sh` no longer replaces the last good snapshot with a
  failed or unexpected answer. `restore-session.sh` puts each app back on the
  plane at the same position, even after planes were closed (before, a closed
  plane shifted windows onto the wrong one). It opens each plane's apps in
  screen order rather than opening order, stops if a plane switch is refused,
  and ends with a summary instead of always printing "done". The snapshot
  format changed: a file saved by the old script is refused (the next save
  writes the new one).
- A status bar or script reading `atlasctl subscribe` that fell behind now
  gets the events it missed as soon as it reads again. Before, the last ones
  waited for the next event, which on an idle desktop could be a long time.
- A launcher such as fuzzel keeps the keyboard while it is open. Before, any
  layout change (a window opening or resizing, a config reload) gave the
  keyboard back to the window behind it, and the keys typed next went there.
- Zooming in at 100 % (`Mod+Shift+z`, `Mod+Ctrl+plus`, or `Mod` with the
  wheel up) now does nothing. Before, it wrapped around to the overview of the
  plane, so rolling the wheel up kept cycling 100 %, overview, 50 %.
- With only a few windows on the plane, `Mod+z` goes from 100 % straight to
  the overview of the plane when that overview is closer than 50 %. Before, it
  went to 50 %, then zoomed back in for the overview.
- Stopping atlaswm with a signal now ends it cleanly, as `session-quit` does:
  `kill`, Ctrl+C in the terminal running a nested atlaswm, closing that
  terminal, or logind at logout or shutdown. The programs it started are
  stopped, its IPC socket is removed and `atlaswm-session.target` is stopped.
  Before, it ended on the spot, and the socket left behind made `atlasctl`
  outside the session stop with "multiple atlaswm sockets". A second signal
  still ends it at once.

## [0.2.1] - 2026-12-05

### Changed
- atlaswm no longer opens a terminal when it starts. To keep one, add
  `spawn-at-startup "kitty"` (or your terminal) to the config.
- `session-quit` asks every window to close and waits up to 5 seconds for
  them before ending the session, so applications can save their state. If
  some are still open then (an app asking whether to save), the quit is
  cancelled and a banner names them; quit again while it shows to end the
  session anyway. The programs atlaswm started get SIGTERM, and a second to
  exit before SIGKILL.
- `contrib/session/start-atlaswm-debian` appends `~/.nix-profile/bin` to `PATH`
  instead of prepending it, so a Nix build left in the profile no longer
  shadows the native `atlaswm` and `atlasctl`.
- Windows resized with the mouse (`Mod`+right-drag, or their own border) are
  told so with the xdg-shell `resizing` state until the button is released,
  as the protocol expects.

### Fixed
- X11 windows (Steam, games) respect the gaps again: with `gaps` above 0 they
  were sized to the full slot, so they covered their border and their menus
  opened a few pixels off.
- Resizing a floating window, with the mouse or the keyboard, no longer snaps
  back to an earlier size, and dragging its left or top edge keeps the
  opposite edge in place after the release.
- A floating window now hides the borders and tab strips of the windows under
  it, and a window stacked above a float hides the float's border.
- Nested (in a window): reloading the config no longer turns the output upside
  down.
- `submap-exit` (a key or `atlasctl action submap-exit`) now leaves every key
  mode: besides a submap, it cancels the window-jump letters and a mark or
  anchor prompt waiting for its name.
- Resizing a floating window from its own border now highlights the edges
  being dragged and pauses the window animations until the release, as a
  `Mod`+right-drag does.
- Clicking on empty canvas no longer takes the keyboard away from the focused
  window. Before, keys went nowhere while its border still showed it focused.
- A bar or panel that takes the keyboard on demand now gets it when you click
  it, and keeps it until you click a window or move the focus. A click on a
  bar no longer focuses a window under it.
- Dragging the left edge of the first column, or the top edge of the first
  row, with `Mod`+right-drag now moves that edge with the pointer. Before, the
  edge stayed put and the opposite edge moved the other way.
- A mouse drag that moves or resizes a window now stays on the monitor it
  started on. Crossing to another monitor mid-drag used to stall the drag, or
  make the window jump when both monitors show the same plane.

### Security
- A client that opened many connections could make atlaswm stop working. atlaswm
  now raises its open-file limit at startup and keeps serving after running out
  of file descriptors.
- Programs that atlaswm starts now run in their own session, with no access to
  the virtual terminal atlaswm runs on.
- A background application can no longer take the keyboard by opening a menu.
  Only the application in use, or a bar on the top layers, can open a menu
  that grabs the keyboard.
- A bar or launcher takes the keyboard only once it is visible, and only on
  the top or overlay layer.
- atlaswm now speaks the security-context protocol, which Flatpak uses to mark
  its apps' connections. A sandboxed app no longer sees screen capture,
  clipboard-manager access, layer shell (bars, launchers) or the lock-screen
  protocol, and can't take every key away from atlaswm's shortcuts.
- An application can no longer freeze the session by asking for many screen
  captures at once.
- If XWayland crashes, another user on the same machine can no longer take
  over its X display and receive the X applications you start afterwards.

## [0.2.0] - 2026-12-05

The first tagged release. atlaswm has been its author's everyday session since
June 2026, on an NVIDIA desktop with two monitors. It also runs on an Intel
laptop with one screen, under Debian. Development builds before this release
reported version 0.1.0; there is no 0.1.0 release.

### Layout
- An infinite 2D plane: rows of columns of cells, with recursive splits, tabs,
  floating windows and fullscreen.
- Pan the view in any direction and zoom along a ladder that ends with the
  whole plane on screen.
- Several planes, like workspaces, and an overview of all of them.
- Groups: separate clusters of windows on the same plane.
- Tags, and two scratchpads built on them: gather (tile every window with a
  tag) and summon (float them over the current view).
- Anchors (named places on a plane) and marks (named windows, per plane or
  global).
- Window rules by app id or title: plane, tags, floating, size, open as a tab.
  Dialogs and fixed-size windows float by default.
- Resize with the keyboard or the mouse, with column-width presets and a
  configurable minimum size.

### Multiple monitors
- Place monitors by connector name, rotate them, give each its own plane.
- Choose a display mode (for example 1920x1080 at 144 Hz) and variable refresh
  rate per monitor.
- Hotplug: unplugging a monitor never moves the other one's view, and plugging
  it back restores the view it had.
- Move focus or a window to another monitor by direction, number or name.

### Input
- Keybinds match the physical key, so the defaults work on any keyboard layout.
  Three layers of defaults, plus modal submaps that list their keys on demand.
- Mouse and touchpad settings: acceleration, tap-to-click, natural scroll,
  disable-while-typing, click method.
- Touchpad gestures to pan, zoom, switch planes and open the overview.
- Drawing tablets, with pressure and tilt.
- Apps such as virtual machines can take over the keyboard shortcuts; the
  virtual-terminal switch keys still work.

### Session
- Secure screen locking through ext-session-lock (swaylock, hyprlock), and a
  built-in auto-lock after a period without input. Video and games can keep
  the screen awake.
- XWayland for X11 apps and games, with pointer lock and relative motion.
- Screen sharing of a whole monitor, through xdg-desktop-portal-wlr.
- Focus hand-off: a link clicked in one app brings the browser forward. Other
  requests for attention mark the window urgent instead of stealing focus.
- Starts `atlaswm-session.target`, which brings up `graphical-session.target`
  for the services that need it, such as xdg-desktop-portal.

### Look and feel
- Animated pan, zoom, window moves and resizes, and window opening, with a
  choice of easing curve.
- Gaps, border colours (focused, unfocused, floating, urgent) and tab colours.
- The overview shows your wallpaper behind the planes.

### Tools
- One KDL config file, reloaded as you save. A mistake keeps the last good
  config running and shows the error on screen; `atlaswm --check-config`
  checks a file without applying it.
- On-screen help: `F1` in a submap lists its keys, `Mod+F1` lists every bind.
- `atlasctl`: run any action, query the state, subscribe to events. Ready-made
  waybar modules show the current plane and submap.
- `atlaswm --version` prints the version and the commit it was built from.

[Unreleased]: https://github.com/elfangor/atlaswm/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/elfangor/atlaswm/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/elfangor/atlaswm/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/elfangor/atlaswm/releases/tag/v0.2.0
