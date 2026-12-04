# Configuration reference

atlaswm reads `$XDG_CONFIG_HOME/atlaswm/config.kdl` (i.e.
`~/.config/atlaswm/config.kdl`). The file is [KDL](https://kdl.dev); it is
**live-reloaded** within a second of saving, and a parse error never takes
the session down — the last good config keeps running, and the error shows
for 10 s in a red banner at the top of the screen (plus the log and an IPC
`config`/`error` event). A misspelled `xkb-layout`/`xkb-variant` counts as an
error. Check a file without applying it: `atlaswm --check-config [path]`.

Your file only needs the keys you want to change; everything else falls back
to the compiled-in defaults.

The block below **is** the compiled-in default (`DEFAULT_CONFIG`), reproduced
verbatim. A unit test (`config_reference_doc_matches_default_config`) asserts
this block stays byte-identical to the source constant, so this reference
cannot silently drift from the code. To start from a documented baseline:

```sh
atlasctl default-config > ~/.config/atlaswm/config.kdl
```

## Defaults

```kdl
// atlaswm configuration. Every value here is the compiled-in default —
// your file only needs the lines you want to change.

// The modifier all binds reference. "auto" = Alt while running nested
// (the host owns Super), Super on a real session (the DRM backend).
// Set "alt" or "super" to override the backend default.
mod "auto"

input {
    // Empty = fall back to the XKB_DEFAULT_* environment variables.
    xkb-layout ""
    xkb-variant ""
    xkb-options ""
    repeat-delay 200
    repeat-rate 25
    // Pointer acceleration, per device type (a touchpad is a pointer device
    // that supports tap-to-click; everything else counts as a mouse).
    // accel-speed is libinput's normalized -1.0 (slowest) .. 1.0 (fastest),
    // 0.0 = default. accel-profile is "adaptive" (speed-dependent, libinput's
    // default) or "flat" (constant — no acceleration curve). Real (DRM)
    // session only: nested input arrives pre-accelerated from the host.
    // Also (unset = the device's own default): tap #true/#false (tap-to-click),
    // natural-scroll #true/#false, dwt #true/#false (disable-while-typing),
    // click-method "clickfinger" (1/2/3 fingers = left/right/middle) or
    // "button-areas" (bottom corners). e.g. for a laptop:
    //   touchpad { tap #true; natural-scroll #true; click-method "clickfinger" }
    mouse {
        accel-speed 0.0
        accel-profile "adaptive"
    }
    touchpad {
        accel-speed 0.0
        accel-profile "adaptive"
    }
}

pan-step 200

// Spacing (px) between tiled windows. 0 = gapless (the sheet's default look).
// Set e.g. `gaps 8` to put space between windows (the focus border then sits
// in the gap).
gaps 0

// Zoom ladder factors: descending, each in (0, 1]. Mod+z / view-zoom:out
// steps down the list; fit-plane is always the last rung after these.
zoom-steps 1.0 0.5

// Keyboard resize steps: px for absolute targets (column width, row
// height, floats), share fraction for weighted ones (splits, cells).
// step-px must be > 0; step-share strictly between 0 and 0.5.
resize {
    step-px 50
    step-share 0.05
}

// Animations. enable #false (or duration-ms 0) = instant. curve is one of
// linear, ease-out-cubic, ease-in-out-cubic.
animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}

// Orientation on the infinite plane: a small corner minimap (windows + your
// view) appears for a second whenever the view moves ("off" disables it;
// minimap-toggle pins it), and edge hints count windows off-screen in each
// direction ("< 3"). Neither shows over a fullscreen window.
orientation {
    minimap "transient"
    edge-hints #true
}

// Touchpad gestures (DRM session): finger counts, 0 disables one. A swipe
// with pan-fingers pans the canvas (content follows the fingers); with
// switch-fingers, left/right switches plane and up/down opens/closes the
// overview; a pinch with zoom-fingers zooms around the pointer. Two-finger
// scroll and pinch always go to the app. Mod + two-finger scroll zooms too.
gestures {
    pan-fingers 3
    switch-fingers 4
    zoom-fingers 3
}

// Layout: the smallest row height / column width (px) that resizing and the
// ratio verbs (column-width-set, row-height-set, …) will leave. At least 20.
layout {
    min-size 100
}

// Diagnostics: when on, every action and its resolved target is
// appended to $XDG_STATE_HOME/atlaswm/trace.log (fresh per session). It is
// action-rate (per-frame lines need RUST_LOG=atlaswm::render=trace), so it is
// fine to leave on. Either way the last 256 lines are kept in memory and
// written to session.log if atlaswm crashes.
debug {
    trace #false
}

appearance {
    tab-active "#7aa1f7"
    tab-inactive "#545c75"
    // Window borders. border-width 0 turns borders off. The focused window
    // gets border-focus; an unfocused floating window border-float; any other
    // unfocused (tiled) window border-unfocused.
    // A window that asks for attention (bell, link opened elsewhere) gets
    // border-urgent until it is focused.
    border-width 2
    border-focus "#7aa1f7"
    border-unfocused "#33354a"
    border-float "#545c75"
    border-urgent "#f7768e"
    // Resize-target highlight: while the resize submap is active, the region a
    // resize will affect is outlined in this colour (resize-highlight-width 0
    // turns it off; it is drawn thicker than the focus border on purpose).
    resize-highlight "#e0af68"
    resize-highlight-width 4
    // Jump-to-window label overlay (the "window-jump" bind). font "" = the
    // bundled default; a path loads a TTF/OTF. label-keys = the alphabet
    // offered to on-screen windows, in order (all 26, azerty home row first).
    font ""
    label-size 24
    label-fg "#1a1b26"
    label-bg "#7aa1f7"
    label-keys "qsdfghjklmazertyuiopwxcvbn"
}

binds {
    // Bind a key to "none" to UNBIND it: the default (or an earlier) bind for
    // that key is dropped and the key does nothing (works in submaps too).
    // Layers (2026-12-04): Mod = navigate, Mod+Shift = move the thing,
    // Mod+Ctrl = camera; rarer structural verbs live in submaps, whose keys
    // are listed on screen while they are active. Binds match the PHYSICAL
    // key, so Mod+1 is the key with 1 on it on any layout (azerty: &).
    //
    // --- Mod: navigate ---
    "Mod+Return" "terminal-spawn"
    "Mod+h" "window-focus:left"
    "Mod+j" "window-focus:down"
    "Mod+k" "window-focus:up"
    "Mod+l" "window-focus:right"
    // Jump focus to the first / last column of the row (no default bind):
    // "Mod+Home" "window-focus:row-first"
    // "Mod+End" "window-focus:row-last"
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
    "Mod+3" "plane-switch:3"
    "Mod+4" "plane-switch:4"
    "Mod+5" "plane-switch:5"
    "Mod+6" "plane-switch:6"
    "Mod+7" "plane-switch:7"
    "Mod+8" "plane-switch:8"
    "Mod+9" "plane-switch:9"
    "Mod+0" "plane-switch:10"
    "Mod+semicolon" "plane-next"
    "Mod+comma" "plane-prev"
    "Mod+Tab" "window-jump-recent"
    "Mod+n" "tab-next"
    "Mod+Shift+n" "tab-prev"
    "Mod+o" "overview-toggle"
    "Mod+m" "mark-set"
    "Mod+Shift+m" "mark-jump"
    "Mod+F1" "cheatsheet-toggle"
    //
    // --- Mod+Shift: move the thing ---
    "Mod+Shift+Return" "terminal-spawn:below"
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+j" "window-move:down"
    "Mod+Shift+k" "window-move:up"
    "Mod+Shift+l" "window-move:right"
    "Mod+Shift+1" "window-to-plane:1"
    "Mod+Shift+2" "window-to-plane:2"
    "Mod+Shift+3" "window-to-plane:3"
    "Mod+Shift+4" "window-to-plane:4"
    "Mod+Shift+5" "window-to-plane:5"
    "Mod+Shift+6" "window-to-plane:6"
    "Mod+Shift+7" "window-to-plane:7"
    "Mod+Shift+8" "window-to-plane:8"
    "Mod+Shift+9" "window-to-plane:9"
    "Mod+Shift+0" "window-to-plane:10"
    //
    // --- Mod+Ctrl: camera ---
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+j" "view-pan:down"
    "Mod+Ctrl+k" "view-pan:up"
    "Mod+Ctrl+l" "view-pan:right"
    "Mod+Ctrl+plus" "view-zoom:in"
    "Mod+Ctrl+minus" "view-zoom:out"
    "Mod+Ctrl+0" "view-zoom:reset"
    "Mod+Ctrl+f" "view-fit-toggle"
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
    //
    // --- the focused window ---
    "Mod+s" "column-width-cycle"
    "Mod+Shift+s" "column-width-cycle-back"
    "Mod+t" "tabs-toggle"
    "Mod+space" "window-float-toggle"
    "Mod+f" "window-fullscreen-toggle"
    "Mod+q" "window-close"
    "Mod+Shift+e" "session-quit"
    // Switch virtual terminals (DRM session only; no-op nested).
    "Ctrl+Alt+F1" "vt-switch:1"
    "Ctrl+Alt+F2" "vt-switch:2"
    "Ctrl+Alt+F3" "vt-switch:3"
    "Ctrl+Alt+F4" "vt-switch:4"
    "Ctrl+Alt+F5" "vt-switch:5"
    "Ctrl+Alt+F6" "vt-switch:6"
    //
    // --- submaps ---
    "Mod+w" "submap-enter:pan"
    "Mod+r" "submap-enter:resize"
    "Mod+p" "submap-enter:planes"
    "Mod+e" "submap-enter:structure"
    "Mod+g" "submap-enter:groups"
    // Launch an arbitrary command with "spawn:<command>" (run via sh -c, so
    // args/quoting/pipes work). App launcher, screenshot, lock, etc. — e.g.:
    //   "Mod+d" "spawn:wofi --show drun"
    //   "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    // Force-release a game's pointer lock (focus-change also frees it):
    //   "Mod+Escape" "pointer-unlock"
    // Snap the focused window to a fraction of the screen. column-width-set sizes the
    // column, row-height-set the row; "1" = full (still tiled, not the Mod+f
    // overlay). column-width-cycle/row-height-cycle step a sequence (nearest -> next):
    //   "Mod+u" "column-width-set:1/3"
    //   "Mod+i" "column-width-set:2/3"
    //   "Mod+y" "column-width-set:1"
    //   "Mod+c" "column-width-cycle:1/3,2/3,1"
    //   "Mod+Shift+c" "column-width-cycle:1/4,2/4,3/4,1"
    //   "Mod+Shift+y" "row-height-cycle:1/2,1"
    // Tags are free-form labels on windows. Bind whatever you use, e.g.:
    //   "Mod+F4" "window-tag-toggle:work"
    // (atlasctl action window-tag-toggle:work works too.)
    // Gather all windows with a tag into a temporary tiled view, e.g.:
    //   "Mod+F2" "gather-toggle:work"
    // Summon a tag's windows as a floating overlay, e.g.:
    //   "Mod+F3" "summon-toggle:comms"
    // Global overview (all planes as a grid). Also reachable by zooming out
    // past fit-plane (Mod+z). e.g.:
    //   (default: Mod+o "overview-toggle")
    // Per-plane overview: fit the whole current plane to the screen, one key to
    // flip standard <-> fit (or the one-shot "view-zoom:fit" / "view-zoom:reset"), e.g.:
    //   (default: Mod+Ctrl+f "view-fit-toggle")
    // Go back: window-focus-back jumps to the previously focused window (across
    // planes; press again to return), plane-back to the previous plane, e.g.:
    //   "Mod+BackSpace"       "window-focus-back"
    //   "Mod+Shift+BackSpace" "plane-back"
    // A window that asks for attention (bell, a link opened from another app
    // that isn't a hand-off) gets border-urgent; window-focus-urgent goes to the
    // oldest one, across planes and monitors, e.g.:
    //   "Mod+u" "window-focus-urgent"
    // Select a screen/monitor (the cursor is NOT moved — only the active
    // context, so focus/spawn/pan/zoom act on that screen). The target is a
    // number counted left to right (then top to bottom), a direction
    // (left/right/up/down) or a connector name (DP-1), e.g.:
    //   "Mod+Shift+1" "output-focus:1"   // NB on azerty the digit row needs the
    //                                    // symbol name, e.g. "Mod+Shift+ampersand"
    //   "Mod+Ctrl+l"  "output-focus:right"
    // Send the focused window to the plane another screen shows (and follow
    // it), or to plane N:
    //   "Mod+Ctrl+Shift+l" "window-to-output:right"
    //   "Mod+Shift+F1"     "window-to-plane:1"
    // Window marks (vim-style): a lowercase name is local (per-plane), an
    // UPPERCASE name is global (jumps across planes). Bare mark-set / mark-jump
    // take the name from the NEXT key you press (Shift+letter = global;
    // Escape cancels); mark-set:<name> / mark-jump:<name> name it directly.
    // anchor-set / anchor-jump work the same way. e.g.:
    //   (defaults: Mod+m "mark-set", Mod+Shift+m "mark-jump")
    // (mark-clear:<name> drops a mark.)
    // Discoverability: while a submap (or a bare mark-set / mark-jump prompt)
    // is active, its keys are listed at the bottom of the screen.
    // cheatsheet-toggle lists every bind (Escape closes it); `atlasctl query
    // binds` prints the same table as JSON. e.g.:
    //   (default: Mod+F1 "cheatsheet-toggle")
    // Jump-to-window: badge every on-screen window, press the letter to focus.
    //   "Mod+slash" "window-jump"
    // Disconnected groups: terminal-spawn:group starts a fresh tiled cluster at the
    // viewport top-left; group-next/group-prev switch between clusters. Move the
    // whole focused group to another plane with group-to-plane-next /
    // group-to-plane-prev / group-to-plane:<n> (follows it), or tag every window
    // in the group at once with group-tag-toggle:<name> / group-tag-add:<name> /
    // group-tag-remove:<name> / group-tag-clear. The default Mod+g "groups"
    // submap (below) binds the common ones; add e.g. "t" "group-tag-toggle:work"
    // to it in your own submaps { groups { … } } (user binds merge in).
}

// Modal keybind tables. Enter with the "submap-enter:<name>" action; Escape
// always exits, even when unbound. While a submap is active, its binds
// replace the normal ones and unbound keys are swallowed. The shortcut that
// ENTERS a submap also exits it (toggle), on top of Escape. Add `oneshot=#true`
// to a submap node to make it exit after its first action (e.g. `groups
// oneshot=#true { ... }`); the default is sticky.
submaps {
    pan {
        "h" "view-pan:left"
        "j" "view-pan:down"
        "k" "view-pan:up"
        "l" "view-pan:right"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
    resize {
        "h" "window-width:shrink"
        "l" "window-width:grow"
        "j" "window-height:shrink"
        "k" "window-height:grow"
        "Shift+j" "row-height:shrink"
        "Shift+k" "row-height:grow"
        "s" "column-width-cycle"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
    planes {
        "l" "plane-next"
        "h" "plane-prev"
        "n" "plane-create"
        "q" "plane-close"
        "Shift+l" "window-to-plane-next"
        "Shift+h" "window-to-plane-prev"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
    // Structure (Mod+e, one-shot): eject the focused window out of its
    // column, spawn into a split, toggle tabs / float / maximize.
    structure oneshot=#true {
        "h" "window-eject:left"
        "j" "window-eject:down"
        "k" "window-eject:up"
        "l" "window-eject:right"
        "b" "terminal-spawn:below"
        "s" "terminal-spawn:split-h"
        "v" "terminal-spawn:split-v"
        "t" "tabs-toggle"
        "f" "window-float-toggle"
        "m" "window-maximize"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
    // Groups (Mod+g, one-shot): disconnected tiled clusters on one plane.
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "Shift+l" "group-to-plane-next"
        "Shift+h" "group-to-plane-prev"
        "Escape" "submap-exit"
        "Return" "submap-exit"
    }
}

// Window rules: match a window by app-id and/or title (regex) and
// override where/how it opens. Every matching rule cascades in order
// (later wins on conflicts; tags from all matches union). Rules apply to
// windows opened AFTER a (re)load. Dialogs, transient windows, splash screens
// and fixed-size windows float at their own size by default; a rule with
// `float #false` keeps one tiled. Uncomment and edit:
//
// rules {
//     rule {
//         match app-id="^(firefox|chromium)$"
//         plane 2
//         tag "web"
//     }
//     rule {
//         match title=".*Picture-in-Picture.*"
//         float #true
//         size 480 270
//     }
//     rule {
//         match app-id="Slack"
//         open-as-tab #true
//         tag "comms"
//     }
// }

// Plane anchors: named viewport positions, per plane. anchor-set:<name>
// records the current view center; anchor-jump:<name> re-centers on it;
// anchor-clear:<name> drops it (bindable + `atlasctl action`, like tags;
// no default binds). The anchors below seed plane 1. Uncomment and edit:
//
// anchors {
//     "mail" x=4000 y=0
//     "code" x=0    y=0
// }

// Programs to launch once when the session starts (a bar, wallpaper, …).
// Repeat the node per command; the first word is the program, the rest args.
// Runs after the compositor is up; NOT re-run on live config reload.
//
// spawn-at-startup "waybar"
// spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"

// Multi-output layout: place monitors in the combined screen space by name
// (x grows right). An unlisted output is appended left-to-right. Use this to
// set which monitor is left/right. Names match your connectors (DP-1, …).
// Optional plane=N (1-based) sets the plane that monitor starts on (Phase
// 3d: each monitor can show its own plane; omit = the shared active plane).
// Optional transform="90"/"180"/"270" rotates that monitor (portrait); a
// 90/270 monitor's logical size becomes H×W. (DRM session only.)
// Optional scale=N (integer, default 1) sets HiDPI output scale; the mode is
// N× the logical size, so a scale-2 4K (3840x2160) monitor occupies 1920x1080
// logical — a neighbour to its right sits at x=1920, not x=3840.
// Optional mode="WxH@Hz" picks a display mode, e.g. a 144 Hz panel that
// advertises 60 Hz as preferred (omit = the preferred mode). An unknown mode
// logs the available ones and falls back to preferred. Applies live on
// reload (a modeset). (DRM session only.)
// Optional vrr="off"/"on-demand"/"always" (default off) sets variable refresh
// rate (adaptive sync): "on-demand" only while a fullscreen window is shown
// on that monitor (games/video), "always" whenever it is lit. On NVIDIA,
// DisplayPort only. (DRM session only.)
//
// outputs {
//     "DP-1"     x=0    y=0    plane=1  mode="1920x1080@144" vrr="on-demand"
//     "HDMI-A-1" x=1080 y=0    plane=2  transform="90"
//     "DP-2"     x=1920 y=0    scale=2  // HiDPI: mode is 2× the logical size
// }

// Built-in auto-lock: after `timeout` seconds with no input, run `command`
// (via sh -c, like spawn:). Point it at your locker (swaylock/hyprlock); it
// drives the ext-session-lock screen. Omit the block or timeout 0 = disabled.
// A playing video (idle-inhibit) suppresses it; the full timeout applies
// again after it ends.
//
// idle {
//     timeout 300
//     command "swaylock"
// }
```
