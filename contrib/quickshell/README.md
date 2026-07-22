# atlas-bar — the custom Quickshell bar for atlaswm

A complete, standalone [Quickshell](https://github.com/outfoxxed/quickshell)
status bar built for atlaswm (design:
`docs/superpowers/specs/2026-07-21-quickshell-custom-bar-design.md`). One
Tokyo Night panel per monitor, live atlaswm state over `atlasctl`, and
interactive widgets waybar can't do (slider popups, click-to-connect wifi,
calendar, power menu).

Run it:

```sh
qs -p /path/to/atlaswm/contrib/quickshell/shell.qml
```

Autostart it from `config.kdl` instead of waybar:

```kdl
spawn-at-startup "qs" "-p" "/path/to/atlaswm/contrib/quickshell/shell.qml"
// rollback: comment the line above, uncomment your waybar line
```

## Widgets

Left (atlaswm state, per monitor): **plane indicator** (pool with this
monitor's plane highlighted, via `AtlasIpc.planeFor(connector)`) and
**submap** (visible only inside a modal submap).

Right: **media** (Mpris now-playing; click = play/pause, scroll = next/prev),
**audio** (Pipewire; scroll = volume, middle-click = mute, click = slider),
**brightness** (`brightnessctl`; scroll or slider), **network** (`nmcli`;
strength glyph, click = deduped/sorted wifi list, click a row to connect),
**battery** (UPower; level-tracking glyph, click = detail), **tray**
(StatusNotifierItem, first screen only to avoid duplication; left-click =
activate — context menus not implemented yet), **clock** (click = month
calendar) and a **power menu** (lock / logout / suspend / reboot / poweroff).
Brightness hides itself on machines with no backlight device; wifi connect
failures show under the list (secured networks without a saved profile need
a one-time `nmcli`/`nmtui` connect — the popup can't take keyboard input
until atlaswm honors popup grabs, repo issue #40).

## Files

- `shell.qml` — entry point; one inline `PanelWindow` per screen via
  `Variants` (the panel MUST be an inline delegate: this Quickshell build
  does not inject `modelData` into external components).
- `Theme.qml` — Tokyo Night design tokens (colors/sizes/font). Re-theme here.
  Uses **JetBrainsMono Nerd Font** for text + icon glyphs.
- `AtlasIpc.qml` — singleton tailing `atlasctl subscribe` into reactive
  properties (`planes`, `outputs`, `submap`, `focused`, `gather`, `summon`,
  `overview`, …). Event-driven, auto-reconnects. Reusable from any
  Quickshell config.
- `services/` — `Net.qml` (nmcli poll + wifi scan/connect), `Brightness.qml`
  (brightnessctl). Singletons, registered in `qmldir`.
- `widgets/` — one file per widget; `Popup.qml` is the shared popup chrome
  (clamps its own right edge — see note below), `Slider.qml` the shared
  slider.
- `atlas-bar.qml` — the original minimal IPC demo; kept as a smoke test:
  `qs -p contrib/quickshell/atlas-bar.qml`.

## Requirements

- atlaswm running; `atlasctl` reachable (PATH lookup with `~/.local/bin`
  prepended, override with `$ATLASCTL`; the socket comes from
  `$ATLASWM_SOCKET`, which atlaswm exports to spawned processes).
- Quickshell (`qs`) — developed against the `noctalia-qs` 0.0.12 fork
  (Debian); plain upstream quickshell should work too.
- `nmcli`, `brightnessctl`, `swaylock` (power-menu lock), JetBrainsMono
  Nerd Font.

## Gotchas learned on the way

- **Hot-reload is unreliable** on the noctalia-qs fork (fires once, then
  stops watching) — restart `qs` after edits.
- **Popups near screen edges:** atlaswm < the layer-popup fix
  (`fix(xdg-shell): unconstrain popups parented to layer surfaces`) never
  unconstrained bar popups, so `Popup.qml` clamps its own right edge and the
  wifi list caps at 12 scrollable rows. Both defenses are kept even with the
  compositor fixed.
- **Percentage scale:** `UPower.displayDevice.percentage` is 0..1 on this
  build; multiply by 100.
- **No `SystemClock`** on this fork — the clock is a `Timer` + `new Date()`
  (which also dodges the glibc C-locale bug that kills waybar's clock).
