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

## `atlas-plane` — plane indicator (all planes, active highlighted)

Renders the whole plane pool (e.g. `0 1 2 3`) and **highlights the plane the
monitor is currently showing** in a colour — so you see which planes exist and
where you are, the way a workspace indicator does. Event-driven via `atlasctl
subscribe` (snapshot `planes` + `outputs`, then live `plane`
created/closed/switch and `output-plane` events). Numbers are raw plane ids
(0-based, match `atlasctl query planes`).

The text is pango markup (waybar renders it by default), so **don't** wrap it
in a `format` with more markup — point `exec` straight at the script. Colours
are overridable via the `ATLAS_PLANE_ACTIVE_COLOR` / `ATLAS_PLANE_IDLE_COLOR`
env vars.

**Install** (same requirements: `atlasctl` on PATH + `jq`):

```jsonc
"custom/atlas-plane": {
    "exec": "/home/you/.config/waybar/atlas-plane",
    "return-type": "json"
}
```

Add `"custom/atlas-plane"` to a `modules-*` list (e.g. the left, where
`hyprland/workspaces` was). With no argument it highlights the **active**
monitor's plane (the one your mouse is on) — the right choice for a single
shared bar.

### Per-monitor indicator (Phase 3d)

To make each monitor's bar highlight **its own** plane, pass the connector
name as an argument and run one bar per output. Find the names with `atlasctl
query planes`/your config (`DP-1`, `HDMI-A-1`, …), then in `config.jsonc` give
each bar an `"output"` and its own module instance:

```jsonc
[
  {
    "output": "DP-1",
    "modules-left": ["custom/atlas-plane"],
    "custom/atlas-plane": {
      "exec": "/home/you/.config/waybar/atlas-plane DP-1",
      "return-type": "json"
    }
    // … the rest of your bar config …
  },
  {
    "output": "HDMI-A-1",
    "modules-left": ["custom/atlas-plane"],
    "custom/atlas-plane": {
      "exec": "/home/you/.config/waybar/atlas-plane HDMI-A-1",
      "return-type": "json"
    }
    // … the rest of your bar config …
  }
]
```

Each script filters the `output-plane` events to its own connector, so the two
bars track their monitors independently as you switch planes on each.

---

These are the visual half of the interaction-feedback UX (the diagnostic half
is `debug { trace #true }`). More indicators (focused window, resolved mod)
can follow the same `atlasctl subscribe` snapshot fields
(`focused`, `mod`, `gather`, `summon`, `overview`).
