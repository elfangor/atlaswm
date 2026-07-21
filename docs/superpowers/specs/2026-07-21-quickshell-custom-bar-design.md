# Custom Quickshell bar for atlaswm — design

**Date:** 2026-07-21
**Status:** approved (design), pending implementation plan
**Scope:** the Debian laptop deployment (Intel/eDP-1 under GDM). Desktop (RTX
3080) keeps waybar unless/until this is promoted.

## Goal

Replace waybar on the laptop with a purpose-built **Quickshell** bar that gives
richer, *interactive* widgets (click-to-open popups, sliders, live media/tray)
than waybar's static-text modules, while reusing the existing `AtlasIpc`
glue and matching atlaswm's plane/submap model exactly. Full design control, no
noctalia (a prior noctalia trial was reverted — high-opacity widget blanking, no
native plane widget without `ext-workspace-v1`, less crisp).

## Non-goals / deferred

- **Focused-window title widget** — deferred to Phase 2. `AtlasIpc` exposes the
  focused window *id* only; a title needs an IPC extension (pull titles from
  `atlasctl query windows` on focus-change). Out of the first cut to keep scope
  to the chosen widget groups. Left group ships as planes + submap.
- **Notifications** — stay with `mako` for now. A Quickshell notification
  daemon (`Quickshell.Services.Notifications`) is a later, separate effort.
- **Replacing waybar on the RTX 3080 desktop** — laptop first; promote later.
- **`ext-workspace-v1` in the compositor** — not needed; the custom bar reads
  planes from `AtlasIpc`, not a generic protocol.

## Success criteria

Validated by daily use + grim screenshots (the project's accepted acceptance
model): bar renders on every connected monitor with correct per-monitor plane
highlight; volume/brightness/network/battery/media/tray/clock/power all work and
are interactive; Tokyo Night skin, crisp and high-contrast; one-line rollback to
waybar available throughout.

## Architecture (approach A — modular multi-file config)

Source lives in the repo (version-controlled), run directly:

```
qs -p <repo>/contrib/quickshell/shell.qml
```

File layout under `contrib/quickshell/`:

```
shell.qml            # ShellRoot; Variants over Quickshell.screens → one Bar per monitor
Bar.qml              # PanelWindow (wlr-layer-shell, top anchor); left/center/right layout
Theme.qml            # SINGLETON — Tokyo Night design tokens (color/size/font/spacing)
AtlasIpc.qml         # SINGLETON — existing glue, reused as-is (tails `atlasctl subscribe`)
qmldir               # registers singletons (AtlasIpc, Theme)
services/
  Net.qml            # SINGLETON — nmcli wrapper (state + scan/connect) via Quickshell.Io.Process
  Brightness.qml     # SINGLETON — brightnessctl wrapper
widgets/
  PlaneIndicator.qml Submap.qml
  Clock.qml          MediaPlayer.qml
  AudioControl.qml   NetControl.qml  BatteryControl.qml  BrightnessControl.qml
  Tray.qml           PowerMenu.qml
  Popup.qml          # shared PopupWindow chrome (positioning + Tokyo-Night styling)
```

Each widget is a self-contained component with one responsibility, bindable and
smoke-testable alone (`qs -p` in a harness). Singletons are the only shared
state. Runs on the installed `noctalia-qs 0.0.12` (a full Quickshell fork), so
built-in service modules are available.

## Components & data sources

| Widget | Source | Interaction |
|---|---|---|
| PlaneIndicator | `AtlasIpc.planeFor(screen.name)` | per-monitor highlight of the plane pool |
| Submap | `AtlasIpc.submap` | visible only while a modal submap is active |
| Clock + calendar | Qt `SystemClock` / `Date` | click → month-calendar popup |
| MediaPlayer | `Quickshell.Services.Mpris` (built-in) | track title + play/pause/next/prev |
| AudioControl | `Quickshell.Services.Pipewire` (built-in) | icon + %; click → volume slider popup; scroll to adjust |
| BrightnessControl | `services/Brightness` (brightnessctl) | click → slider popup; scroll to adjust |
| NetControl | `services/Net` (nmcli) | icon; click → wifi-list popup, click a network to connect |
| BatteryControl | `Quickshell.Services.UPower` (built-in) | %; click → detail popup (time-to-empty, rate) |
| Tray | `Quickshell.Services.SystemTray` (built-in) | left-click activate / right-click menu; **primary monitor only** |
| PowerMenu | `Process` | button → popup: lock (`swaylock`) / logout (`loginctl terminate-session`) / suspend (`systemctl suspend`) / reboot (`systemctl reboot`) / poweroff (`systemctl poweroff`) |

## Layout (per monitor)

```
[▦ planes 0 1 2] [⌨ submap] … [media] [audio][bright][net][battery] [clock] [tray][⏻]
 left group                                     right group
```

Left = atlaswm state. Right = media → system cluster → clock → tray → power.
Tray renders on the primary output only (avoids StatusNotifierItem duplication).

## Per-monitor

`Variants { model: Quickshell.screens }` spawns one `Bar` per connected output.
Each bar highlights its own plane via `AtlasIpc.planeFor(screen.name)` (falls
back to the global active plane until that output's snapshot arrives). Handles
hotplug of the dock's second output (DP-7) since `Quickshell.screens` is
reactive.

## Data flow & error handling

- **AtlasIpc** — event-driven (snapshot then live events), auto-reconnects if
  atlaswm restarts (already validated in daily use). Widgets bind its reactive
  properties.
- **Built-in services** (Mpris / Pipewire / UPower / SystemTray) are reactive
  Quickshell objects — no polling.
- **Shell-out services** (`Net`, `Brightness`) wrap `Process`, parse stdout into
  properties, refresh on their own event stream (`nmcli monitor`) with a
  low-frequency `Timer` fallback. On command failure the widget degrades
  gracefully (last-known value or a muted "—") and never blocks the bar.
- **Opacity:** solid background at full opacity is correct — the noctalia
  blanking was noctalia-internal; a plain Quickshell `PanelWindow` composites
  opaque content correctly on atlaswm (proven earlier by the opaque-waybar A/B
  test). No low-opacity workaround needed.

## Theming

`Theme.qml` singleton holds Tokyo Night tokens — `bg #1a1b26`, `bgHighlight
#292e42`, `fg #c0caf5`, `dim #565f89`, `blue #7aa2f7`, `cyan #7dcfff`, `green
#9ece6a`, `magenta #bb9af7`, `red #f7768e`, `yellow #e0af68`, `orange #ff9e64` —
plus size/spacing/font tokens. Every widget references `Theme.*`; re-theming is a
one-file edit. (Bonus: Quickshell's clock uses Qt locale formatting, sidestepping
the glibc C-locale facet bug that disabled waybar's clock on this box.)

## Deploy & rollback

- `config.kdl`: comment out `spawn-at-startup "waybar"`; add
  `spawn-at-startup "qs" "-p" "<repo>/contrib/quickshell/shell.qml"`.
- Rollback = uncomment the waybar line (same one-line pattern used for the
  noctalia trial). waybar stays installed as the fallback throughout.
- Iterate live via grim screenshots (this session's proven loop).

## Testing

QML, so no `atlas-layout`-style unit TDD:
1. Each widget runs standalone via `qs -p <harness>` for a smoke-check.
2. Full-bar validation by grim screenshot + daily use.
3. `AtlasIpc` is already validated live.
4. Pure formatting logic (if any) kept trivial and inline.

## Phasing (for the implementation plan)

1. **Skeleton** — `shell.qml` + `Bar.qml` + `Theme.qml`; one bar per monitor,
   solid Tokyo Night, empty. Screenshot.
2. **Left group** — PlaneIndicator (per-monitor) + Submap on `AtlasIpc`.
3. **Clock + calendar**, then **Battery** (built-in UPower). Cheap wins.
4. **Audio** + **Brightness** (slider popups; `Popup.qml` shared chrome).
5. **Network** (`Net` service + wifi-list popup).
6. **Media** (Mpris) + **Tray** (SystemTray, primary only).
7. **PowerMenu**.
8. Swap `config.kdl` autostart; daily-use validation; keep waybar fallback.

Each phase ends in a grim screenshot; the bar is usable from phase 2 on.
