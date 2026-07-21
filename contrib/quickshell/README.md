# Quickshell / noctalia integration for atlaswm

noctalia (and any [Quickshell](https://github.com/outfoxxed/quickshell) shell)
runs on atlaswm via wlr-layer-shell — its **generic** widgets (clock, tray,
audio, battery, launcher, notifications, wallpaper, lock, OSDs) work as-is.
What does *not* work out of the box are the **compositor-aware** widgets
(workspaces, active window, submap): noctalia wires those to the IPC of its
supported compositors (niri / Hyprland / sway / scroll / …), and atlaswm
speaks its **own** protocol (`atlasctl subscribe`). These files bridge that
gap — the Quickshell analogue of `contrib/waybar/`.

## Files

- **`AtlasIpc.qml`** — a Quickshell **singleton** that tails `atlasctl
  subscribe` and exposes atlaswm's live state as reactive properties
  (`submap`, `activePlane`, `planes`, `outputs`, `focused`, `mod`, `gather`,
  `summon`, `overview`, `connected`). This is the reusable glue — bind it from
  any widget. Event-driven, reconnects if atlaswm restarts.
- **`atlas-bar.qml`** — a minimal standalone bar that uses `AtlasIpc` to show
  a plane indicator + submap. Run it directly to verify the IPC, and use it as
  a copy-paste reference when embedding into noctalia.
- **`qmldir`** — registers `AtlasIpc` as a singleton for relative imports.

## Requirements

- `atlasctl` reachable — defaults to `~/.local/bin/atlasctl`; override with the
  `$ATLASCTL` env var. atlasctl locates the compositor via `$ATLASWM_SOCKET`,
  which atlaswm exports to everything it spawns.
- A running atlaswm and Quickshell (`qs`).

## Quick smoke test (no noctalia needed)

```sh
qs -p contrib/quickshell/atlas-bar.qml
```

You should see `PLANE <n>` track plane switches and the submap name
appear/disappear as you enter/exit a modal submap.

## Embedding in noctalia

`AtlasIpc` is framework-agnostic Quickshell — drop the three files into (or
beside) your noctalia config and `import` the directory, then bind the
properties inside a noctalia bar widget:

```qml
import "/home/you/src/atlaswm/contrib/quickshell" as Atlas

Text { text: "PLANE " + Atlas.AtlasIpc.activePlane }
Text { text: Atlas.AtlasIpc.submap; visible: Atlas.AtlasIpc.submap !== "" }
```

(noctalia's exact bar/widget API is version-specific; see its docs for where
custom widgets plug in. The `AtlasIpc` *bindings* are the portable part.)

## Per-monitor plane

For a per-monitor highlight, use `AtlasIpc.planeFor("DP-1")` instead of
`activePlane` in that monitor's bar — it reads the output's own plane from the
snapshot/`output-plane` events, falling back to the active plane until the
output is up.
