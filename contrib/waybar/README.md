# waybar integration for atlaswm

waybar works on atlaswm via wlr-layer-shell. Its built-in modules (clock,
network, pulseaudio, tray, battery, …) work as-is; the **Hyprland-specific**
modules (`hyprland/workspaces`, `hyprland/submap`, `hyprland/window`) do not —
they need Hyprland's IPC. These scripts replace the useful ones using
atlaswm's own IPC (`atlasctl`).

## `atlas-submap` — active submap indicator

Shows which modal submap is active (resize / planes / pan / …) so you never
get stuck in one unaware (Escape always exits). Blank when no submap is
active. Event-driven via `atlasctl subscribe` (no polling); reconnects if
atlaswm restarts.

**Requirements:** `atlasctl` on `PATH` (add the atlaswm package to your NixOS
`environment.systemPackages`) and `jq`. `atlasctl` locates the compositor via
`$ATLASWM_SOCKET`, which atlaswm exports to everything it spawns.

**Install:** copy `atlas-submap` somewhere (e.g. `~/.config/waybar/`), make it
executable, and add a custom module (note: **no `interval`** — it streams):

```jsonc
"custom/atlas-submap": {
    "exec": "/home/you/.config/waybar/atlas-submap",
    "return-type": "json"
}
```

Then put `"custom/atlas-submap"` in a `modules-*` list (e.g. `modules-left`,
where `hyprland/submap` used to be). Optional `style.css`:

```css
#custom-atlas-submap.active {
    color: @peach;
    font-weight: bold;
}
```

## `atlas-plane` — active plane indicator

Shows the active plane (which plane the focused monitor displays). Same
mechanism: event-driven via `atlasctl subscribe` (snapshot `active_plane`,
then `plane` switch events). The number is the raw plane id (0-based, matches
`atlasctl query planes`).

**Install** (same requirements: `atlasctl` on PATH + `jq`):

```jsonc
"custom/atlas-plane": {
    "exec": "/home/you/.config/waybar/atlas-plane",
    "return-type": "json",
    "format": "<span foreground='#a6e3a1'>󰍹 </span>{}"
}
```

Add `"custom/atlas-plane"` to a `modules-*` list (e.g. the left, where
`hyprland/workspaces` was). With per-output planes (Phase 3d) every monitor's
bar shows the active monitor's plane until per-output plane state is exposed
over IPC — a later refinement.

---

These are the visual half of the interaction-feedback UX (the diagnostic half
is `debug { trace #true }`). More indicators (focused window, resolved mod)
can follow the same `atlasctl subscribe` snapshot fields
(`focused`, `mod`, `gather`, `summon`, `overview`).
