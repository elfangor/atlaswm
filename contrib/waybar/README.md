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

This is the visual half of the interaction-feedback UX (the diagnostic half
is `debug { trace #true }`). More indicators (focused window, resolved mod)
can follow the same `atlasctl subscribe` snapshot fields
(`focused`, `mod`, `active-plane`, `gather`, `summon`, `overview`).
