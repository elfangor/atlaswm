//! Configuration: parsed from `~/.config/atlaswm/config.kdl`. The
//! compiled-in defaults are themselves a KDL document (DEFAULT_CONFIG),
//! so the defaults and the documentation can never drift apart.

use atlas_layout::Dir;
use smithay::input::keyboard::{xkb, Keysym};

use crate::input::KeyAction;
use crate::state::InsertMode;

/// Which physical modifier `Mod` means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKey {
    /// Alt while running nested (the host owns Super), Super on a real session.
    Auto,
    Alt,
    Super,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPattern {
    pub use_mod: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_: bool,
    /// Base keysym, matched against the RAW (unshifted) sym.
    pub sym: Keysym,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bind {
    pub pattern: KeyPattern,
    pub action: KeyAction,
    /// The key and verb as written in the config, for display (`atlasctl
    /// query binds`, the help panels).
    pub key: String,
    pub verb: String,
}

/// A key press as the bind matcher sees it: the physical key and its raw
/// (unshifted) symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub code: xkb::Keycode,
    pub sym: Keysym,
}

/// Which physical key carries each keysym in the configured keymap (FUNC-07,
/// sway's `--to-code`). A bind's symbol resolves to the key that has it on
/// any level, so `"Mod+1"` is "the key with 1 on it": the `&/1` key on
/// azerty, unshifted. Symbols the keymap lacks fall back to keysym matching.
/// Rebuilt when the xkb layout changes.
#[derive(Debug, Clone, Default)]
pub struct KeyTable(std::collections::HashMap<Keysym, xkb::Keycode>);

impl KeyTable {
    /// Build from the keymap `cfg`'s xkb names compile to, which is the same
    /// keymap the seat's keyboard uses. An uncompilable layout gives an empty
    /// table (keysym matching only).
    pub fn for_config(cfg: &Config) -> Self {
        cfg.compile_keymap().map(|keymap| Self::from_keymap(&keymap)).unwrap_or_default()
    }

    /// For every keysym, the key that produces it: lowest layout, then lowest
    /// level, then lowest keycode wins (so `h` and `H` are the `h` key).
    fn from_keymap(keymap: &xkb::Keymap) -> Self {
        let mut best: std::collections::HashMap<Keysym, (u32, u32, u32)> =
            std::collections::HashMap::new();
        keymap.key_for_each(|km, code| {
            for layout in 0..km.num_layouts_for_key(code) {
                for level in 0..km.num_levels_for_key(code, layout) {
                    for &sym in km.key_get_syms_by_level(code, layout, level) {
                        let rank = (layout, level, code.raw());
                        best.entry(sym).and_modify(|r| *r = (*r).min(rank)).or_insert(rank);
                    }
                }
            }
        });
        KeyTable(
            best.into_iter().map(|(sym, (_, _, code))| (sym, xkb::Keycode::new(code))).collect(),
        )
    }

    pub fn code_of(&self, sym: Keysym) -> Option<xkb::Keycode> {
        self.0.get(&sym).copied()
    }

    /// Does `press` hit a bind on `sym`? By physical key when the keymap
    /// has the symbol, else by the raw symbol.
    fn matches(&self, sym: Keysym, press: KeyPress) -> bool {
        match self.code_of(sym) {
            Some(code) => code == press.code,
            None => sym == press.sym,
        }
    }
}

/// One submap: its key→action table + whether it exits after the first bound
/// action (`oneshot`; default sticky).
#[derive(Debug, Clone, PartialEq)]
pub struct Submap {
    pub binds: Vec<Bind>,
    pub oneshot: bool,
}

/// The compiled-in defaults — also the canonical example for the README.
pub const DEFAULT_CONFIG: &str = r##"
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
    "Mod+F1" "help-toggle"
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
    // Discoverability: help-toggle shows or hides help: inside a submap, its
    // keys (F1 in every default submap); at root, every bind (Mod+F1; Escape
    // closes it). Help hides again on each submap switch. A bare mark-set /
    // mark-jump prompt always shows its one-line hint. `atlasctl query binds`
    // prints the bind table as JSON.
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
        "F1" "help-toggle"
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
        "F1" "help-toggle"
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
        "F1" "help-toggle"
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
        "F1" "help-toggle"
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
        "F1" "help-toggle"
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
"##;

/// libinput pointer acceleration profile — config-side mirror, mapped to the
/// libinput enum at the apply site (`backend/drm`) so parsing stays
/// backend-free and unit-testable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelProfile {
    Adaptive,
    Flat,
}

/// Pointer acceleration for one device type (`input { mouse {} touchpad {} }`).
/// Defaults match libinput's own (speed 0.0, adaptive), so applying the
/// compiled-in defaults to a device is a behavioural no-op.
/// The toggles below are `None` unless set, which leaves libinput's own
/// per-device default alone. Tap, for example, defaults off and dwt on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerConfig {
    /// libinput normalized speed: -1.0 (slowest) ..= 1.0 (fastest), 0.0 = default.
    pub accel_speed: f64,
    pub accel_profile: AccelProfile,
    /// Tap-to-click (touchpads).
    pub tap: Option<bool>,
    /// Natural (reversed, "content follows fingers") scrolling.
    pub natural_scroll: Option<bool>,
    /// Disable-while-typing (touchpads).
    pub dwt: Option<bool>,
    /// How a physical click becomes a left/right/middle button (touchpads).
    pub click_method: Option<ClickMethod>,
}

/// libinput click method: `clickfinger` (1/2/3 fingers = left/right/middle)
/// or `button-areas` (the pad's bottom corners are the right/middle buttons).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMethod {
    Clickfinger,
    ButtonAreas,
}

/// One `mouse {}` / `touchpad {}` block's overrides; `None` = not set here,
/// so a later block (the user config over the defaults) only replaces what
/// it names.
#[derive(Debug, Clone, Copy, Default)]
struct PointerOverrides {
    accel_speed: Option<f64>,
    accel_profile: Option<AccelProfile>,
    tap: Option<bool>,
    natural_scroll: Option<bool>,
    dwt: Option<bool>,
    click_method: Option<ClickMethod>,
}

impl PointerOverrides {
    fn merged_with(self, other: Self) -> Self {
        PointerOverrides {
            accel_speed: other.accel_speed.or(self.accel_speed),
            accel_profile: other.accel_profile.or(self.accel_profile),
            tap: other.tap.or(self.tap),
            natural_scroll: other.natural_scroll.or(self.natural_scroll),
            dwt: other.dwt.or(self.dwt),
            click_method: other.click_method.or(self.click_method),
        }
    }

    fn resolve(self) -> PointerConfig {
        PointerConfig {
            accel_speed: self.accel_speed.unwrap_or(0.0),
            accel_profile: self.accel_profile.unwrap_or(AccelProfile::Adaptive),
            tap: self.tap,
            natural_scroll: self.natural_scroll,
            dwt: self.dwt,
            click_method: self.click_method,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub mod_key: ModKey,
    pub xkb_layout: String,
    pub xkb_variant: String,
    pub xkb_options: String,
    pub repeat_delay: i32,
    pub repeat_rate: i32,
    /// Pointer acceleration per device type; DRM (real session) only — nested
    /// winit input arrives pre-accelerated from the host compositor.
    pub mouse: PointerConfig,
    pub touchpad: PointerConfig,
    pub pan_step: i32,
    /// Spacing (px) between tiled windows. 0 = gapless (the default).
    pub gaps: i32,
    pub zoom_steps: Vec<f32>,
    pub resize_step_px: i32,
    /// Smallest row height / column width (px) the layout leaves, `layout {
    /// min-size N }` (default 100, at least 20; BUG-46).
    pub min_size: i32,
    /// Touchpad gesture finger counts (`gestures { … }`; FUNC-09).
    pub gestures: crate::gestures::GestureConfig,
    pub resize_step_share: f32,
    pub debug_trace: bool,
    pub tab_active: [f32; 4],
    pub tab_inactive: [f32; 4],
    /// Window borders (focus indicator). `border_width` 0 = no borders; the
    /// focused window gets `border_focus`, an unfocused floating window
    /// `border_float`, any other unfocused (tiled) window `border_unfocused`.
    pub border_width: i32,
    pub border_focus: [f32; 4],
    pub border_unfocused: [f32; 4],
    pub border_float: [f32; 4],
    /// Border of an unfocused window that wants attention (FUNC-04 urgency).
    pub border_urgent: [f32; 4],
    /// Resize-target highlight: while the resize submap is active, the region a
    /// resize will affect is outlined in `resize_highlight` (width
    /// `resize_highlight_width` px, 0 = off).
    pub resize_highlight: [f32; 4],
    pub resize_highlight_width: i32,
    /// Jump-to-window label overlay. `font` "" = the bundled default, else a
    /// TTF/OTF path. `label_size` is the glyph height (px). `label_keys` is the
    /// alphabet offered to windows, in order (all 26, azerty home row first).
    pub font: String,
    pub label_size: i32,
    pub label_fg: [f32; 4],
    pub label_bg: [f32; 4],
    pub label_keys: String,
    pub binds: Vec<Bind>,
    pub submaps: Vec<(String, Submap)>,
    pub rules: Vec<crate::rules::Rule>,
    pub anchors: Vec<(String, atlas_layout::Point)>,
    /// Commands to spawn once at session start (a bar, wallpaper, …). Each
    /// entry is an argv (`["waybar"]`, `["swaybg","-i","wall.png"]`); the
    /// first element is the program. Run by `main` after backend init; NOT
    /// re-run on live reload.
    pub startup: Vec<Vec<String>>,
    /// Explicit per-output config in the combined screen space (M5 Phase 3),
    /// by output name (e.g. "DP-1"). An output found here is placed at its
    /// position; any output NOT listed is appended left-to-right (the
    /// default). Lets you set which monitor is left/right, and (Phase 3d) the
    /// plane each monitor starts on.
    pub outputs: Vec<OutputCfg>,
    /// Built-in auto-lock: after `idle_timeout` seconds of no input, run
    /// `idle_command` (via `sh -c`, like `spawn:`). `idle_timeout` 0 (the
    /// default) or an empty `idle_command` = disabled. Set by the
    /// `idle { timeout  command }` block.
    pub idle_timeout: i32,
    pub idle_command: String,
    /// Animations. `animations_enable` false (or `animation_duration` 0) =
    /// instant (byte-identical to no animations). `animation_duration` is the
    /// glide length; `animation_easing` the curve. Set by `animations { enable
    /// duration-ms curve }`.
    pub animations_enable: bool,
    pub animation_duration: std::time::Duration,
    pub animation_easing: atlas_layout::Easing,
}

/// Per-output configuration (`outputs { "<name>" x=.. y=.. plane=N transform="90" scale=N }`).
#[derive(Debug, Clone, PartialEq)]
pub struct OutputCfg {
    pub name: String,
    pub pos: atlas_layout::Point,
    /// Startup plane for this output, 1-based like `plane-switch:N` (Phase
    /// 3d). `None` = the default (plane 1 / the active plane).
    pub plane: Option<usize>,
    /// Display rotation for this output (DRM backend). `Normal` (default) /
    /// `_90` / `_180` / `_270`, from `transform="90"` etc. Flipped variants
    /// are out of scope (v1). A 90/270 transform makes the output's *logical*
    /// size H×W.
    pub transform: smithay::utils::Transform,
    /// Integer output scale (HiDPI). 1 = native (default). n means the mode is
    /// n× the logical size; `wl_output.scale = n` is advertised so clients draw
    /// n× buffers. Fractional is out of scope (v1).
    pub scale: i32,
    /// Requested display mode, from `mode="1920x1080@144"` (DRM backend).
    /// `None` (default) = the connector's preferred mode. Selection and the
    /// not-found fallback live in `backend::drm::mode`.
    pub mode: Option<OutputMode>,
    /// Variable refresh rate policy (`vrr="off"|"on-demand"|"always"`, DRM
    /// backend). Default `Off`.
    pub vrr: VrrMode,
}

/// When an output runs with variable refresh rate (adaptive sync).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VrrMode {
    /// Never (default).
    #[default]
    Off,
    /// Only while a fullscreen window is shown on the output (games, video),
    /// so the desktop keeps a fixed refresh (no cursor judder).
    OnDemand,
    /// Whenever the output is lit.
    Always,
}

/// A display mode requested in config: `<width>x<height>@<refresh Hz>`.
/// `refresh` is whole Hz, matched against DRM's rounded `vrefresh`, so `@144`
/// selects a 143.98 Hz mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputMode {
    pub width: u16,
    pub height: u16,
    pub refresh: u32,
}

impl std::fmt::Display for OutputMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}@{}", self.width, self.height, self.refresh)
    }
}

/// Parse an `outputs { … mode="1920x1080@144" }` value. Dimensions must fit a
/// DRM mode (u16) and everything must be non-zero.
fn output_mode_from_str(name: &str, s: &str) -> Result<OutputMode, String> {
    let err = || format!("output {name:?}: mode must look like \"1920x1080@144\", got {s:?}");
    let (size, refresh) = s.split_once('@').ok_or_else(err)?;
    let (width, height) = size.split_once('x').ok_or_else(err)?;
    let width: u16 = width.parse().map_err(|_| err())?;
    let height: u16 = height.parse().map_err(|_| err())?;
    let refresh: u32 = refresh.parse().map_err(|_| err())?;
    if width == 0 || height == 0 || refresh == 0 {
        return Err(err());
    }
    Ok(OutputMode { width, height, refresh })
}

impl Default for Config {
    fn default() -> Self {
        Config::parse(DEFAULT_CONFIG).expect("the built-in default config must parse")
    }
}

/// Scalar values collected from a KDL document before bind resolution.
struct ScalarOverrides {
    mod_key: Option<ModKey>,
    xkb_layout: Option<String>,
    xkb_variant: Option<String>,
    xkb_options: Option<String>,
    repeat_delay: Option<i32>,
    repeat_rate: Option<i32>,
    mouse: PointerOverrides,
    touchpad: PointerOverrides,
    pan_step: Option<i32>,
    gaps: Option<i32>,
    zoom_steps: Option<Vec<f32>>,
    resize_step_px: Option<i32>,
    min_size: Option<i32>,
    gesture_pan: Option<u32>,
    gesture_switch: Option<u32>,
    gesture_zoom: Option<u32>,
    resize_step_share: Option<f32>,
    debug_trace: Option<bool>,
    tab_active: Option<[f32; 4]>,
    tab_inactive: Option<[f32; 4]>,
    border_width: Option<i32>,
    border_focus: Option<[f32; 4]>,
    border_unfocused: Option<[f32; 4]>,
    border_float: Option<[f32; 4]>,
    border_urgent: Option<[f32; 4]>,
    resize_highlight: Option<[f32; 4]>,
    resize_highlight_width: Option<i32>,
    font: Option<String>,
    label_size: Option<i32>,
    label_fg: Option<[f32; 4]>,
    label_bg: Option<[f32; 4]>,
    label_keys: Option<String>,
    startup: Option<Vec<Vec<String>>>,
    outputs: Option<Vec<OutputCfg>>,
    idle_timeout: Option<i32>,
    idle_command: Option<String>,
    animations_enable: Option<bool>,
    animation_duration: Option<std::time::Duration>,
    animation_easing: Option<atlas_layout::Easing>,
}

impl ScalarOverrides {
    fn empty() -> Self {
        Self {
            mod_key: None,
            xkb_layout: None,
            xkb_variant: None,
            xkb_options: None,
            repeat_delay: None,
            repeat_rate: None,
            mouse: PointerOverrides::default(),
            touchpad: PointerOverrides::default(),
            pan_step: None,
            gaps: None,
            zoom_steps: None,
            resize_step_px: None,
            min_size: None,
            gesture_pan: None,
            gesture_switch: None,
            gesture_zoom: None,
            resize_step_share: None,
            debug_trace: None,
            tab_active: None,
            tab_inactive: None,
            border_width: None,
            border_focus: None,
            border_unfocused: None,
            border_float: None,
            border_urgent: None,
            resize_highlight: None,
            resize_highlight_width: None,
            font: None,
            label_size: None,
            label_fg: None,
            label_bg: None,
            label_keys: None,
            startup: None,
            outputs: None,
            idle_timeout: None,
            idle_command: None,
            animations_enable: None,
            animation_duration: None,
            animation_easing: None,
        }
    }

    /// Merge: where `other` has a value, it wins; otherwise keep self.
    fn merged_with(self, other: ScalarOverrides) -> ScalarOverrides {
        ScalarOverrides {
            mod_key: other.mod_key.or(self.mod_key),
            xkb_layout: other.xkb_layout.or(self.xkb_layout),
            xkb_variant: other.xkb_variant.or(self.xkb_variant),
            xkb_options: other.xkb_options.or(self.xkb_options),
            repeat_delay: other.repeat_delay.or(self.repeat_delay),
            repeat_rate: other.repeat_rate.or(self.repeat_rate),
            mouse: self.mouse.merged_with(other.mouse),
            touchpad: self.touchpad.merged_with(other.touchpad),
            pan_step: other.pan_step.or(self.pan_step),
            gaps: other.gaps.or(self.gaps),
            zoom_steps: other.zoom_steps.or(self.zoom_steps),
            resize_step_px: other.resize_step_px.or(self.resize_step_px),
            min_size: other.min_size.or(self.min_size),
            gesture_pan: other.gesture_pan.or(self.gesture_pan),
            gesture_switch: other.gesture_switch.or(self.gesture_switch),
            gesture_zoom: other.gesture_zoom.or(self.gesture_zoom),
            resize_step_share: other.resize_step_share.or(self.resize_step_share),
            debug_trace: other.debug_trace.or(self.debug_trace),
            tab_active: other.tab_active.or(self.tab_active),
            tab_inactive: other.tab_inactive.or(self.tab_inactive),
            border_width: other.border_width.or(self.border_width),
            border_focus: other.border_focus.or(self.border_focus),
            border_unfocused: other.border_unfocused.or(self.border_unfocused),
            border_float: other.border_float.or(self.border_float),
            border_urgent: other.border_urgent.or(self.border_urgent),
            resize_highlight: other.resize_highlight.or(self.resize_highlight),
            resize_highlight_width: other.resize_highlight_width.or(self.resize_highlight_width),
            font: other.font.or(self.font),
            label_size: other.label_size.or(self.label_size),
            label_fg: other.label_fg.or(self.label_fg),
            label_bg: other.label_bg.or(self.label_bg),
            label_keys: other.label_keys.or(self.label_keys),
            startup: other.startup.or(self.startup),
            outputs: other.outputs.or(self.outputs),
            idle_timeout: other.idle_timeout.or(self.idle_timeout),
            idle_command: other.idle_command.or(self.idle_command),
            animations_enable: other.animations_enable.or(self.animations_enable),
            animation_duration: other.animation_duration.or(self.animation_duration),
            animation_easing: other.animation_easing.or(self.animation_easing),
        }
    }

    /// Resolve to final values, using hardcoded fallbacks as the last resort.
    fn resolve(self) -> Config {
        Config {
            mod_key: self.mod_key.unwrap_or(ModKey::Auto),
            xkb_layout: self.xkb_layout.unwrap_or_default(),
            xkb_variant: self.xkb_variant.unwrap_or_default(),
            xkb_options: self.xkb_options.unwrap_or_default(),
            repeat_delay: self.repeat_delay.unwrap_or(200),
            repeat_rate: self.repeat_rate.unwrap_or(25),
            mouse: self.mouse.resolve(),
            touchpad: self.touchpad.resolve(),
            pan_step: self.pan_step.unwrap_or(200),
            gaps: self.gaps.unwrap_or(0),
            zoom_steps: self.zoom_steps.unwrap_or_else(|| vec![1.0, 0.5]),
            resize_step_px: self.resize_step_px.unwrap_or(50),
            min_size: self.min_size.unwrap_or(100),
            gestures: {
                let d = crate::gestures::GestureConfig::default();
                crate::gestures::GestureConfig {
                    pan_fingers: self.gesture_pan.unwrap_or(d.pan_fingers),
                    switch_fingers: self.gesture_switch.unwrap_or(d.switch_fingers),
                    zoom_fingers: self.gesture_zoom.unwrap_or(d.zoom_fingers),
                }
            },
            resize_step_share: self.resize_step_share.unwrap_or(0.05),
            debug_trace: self.debug_trace.unwrap_or(false),
            tab_active: self.tab_active.unwrap_or([0.48, 0.63, 0.97, 1.0]),
            tab_inactive: self.tab_inactive.unwrap_or([0.33, 0.35, 0.46, 1.0]),
            border_width: self.border_width.unwrap_or(2),
            border_focus: self.border_focus.unwrap_or([0.48, 0.63, 0.97, 1.0]),
            border_unfocused: self.border_unfocused.unwrap_or([0.20, 0.21, 0.27, 1.0]),
            border_float: self.border_float.unwrap_or([0.33, 0.35, 0.46, 1.0]),
            border_urgent: self.border_urgent.unwrap_or([0.97, 0.46, 0.56, 1.0]),
            resize_highlight: self
                .resize_highlight
                .unwrap_or(parse_color("#e0af68").expect("valid default color")),
            resize_highlight_width: self.resize_highlight_width.unwrap_or(4),
            font: self.font.unwrap_or_default(),
            label_size: self.label_size.unwrap_or(24),
            // dark glyph (#1a1b26) on an accent chip (#7aa1f7).
            label_fg: self.label_fg.unwrap_or([0.10, 0.11, 0.15, 1.0]),
            label_bg: self.label_bg.unwrap_or([0.48, 0.63, 0.97, 1.0]),
            label_keys: self.label_keys.unwrap_or_else(|| "qsdfghjklmazertyuiopwxcvbn".to_string()),
            binds: Vec::new(),
            submaps: Vec::new(),
            rules: Vec::new(),
            anchors: Vec::new(),
            startup: self.startup.unwrap_or_default(),
            outputs: self.outputs.unwrap_or_default(),
            idle_timeout: self.idle_timeout.unwrap_or(0),
            idle_command: self.idle_command.unwrap_or_default(),
            animations_enable: self.animations_enable.unwrap_or(true),
            animation_duration: self
                .animation_duration
                .unwrap_or(std::time::Duration::from_millis(150)),
            animation_easing: self.animation_easing.unwrap_or(atlas_layout::Easing::EaseOutCubic),
        }
    }
}

/// Parse a single integer entry value into i32 with a clear error message.
fn parse_i32_entry(node_name: &str, val: &kdl::KdlValue) -> Result<i32, String> {
    let i =
        val.as_integer().ok_or_else(|| format!("{node_name}: expected an integer, got {val:?}"))?;
    i32::try_from(i).map_err(|_| format!("{node_name}: value {i} is out of i32 range"))
}

/// Parse an `outputs { … transform="90" }` value into a Smithay `Transform`.
/// Accepts `normal`/`90`/`180`/`270` (Flipped variants are out of scope v1).
fn transform_from_str(name: &str, s: &str) -> Result<smithay::utils::Transform, String> {
    use smithay::utils::Transform;
    match s {
        "normal" => Ok(Transform::Normal),
        "90" => Ok(Transform::_90),
        "180" => Ok(Transform::_180),
        "270" => Ok(Transform::_270),
        other => Err(format!(
            "output {name:?}: unknown transform {other:?} (expected normal/90/180/270)"
        )),
    }
}

/// Like [`parse_i32_entry`] but rejects negatives — repeat delay/rate go
/// out over wl_keyboard.repeat_info where negative values are nonsense.
fn parse_non_negative(node_name: &str, val: &kdl::KdlValue) -> Result<i32, String> {
    let i = parse_i32_entry(node_name, val)?;
    if i < 0 {
        return Err(format!("{node_name}: must not be negative, got {i}"));
    }
    Ok(i)
}

/// Read the *single* value of a scalar node, rejecting both "no value" and
/// "extra tokens". KDL 2.0 happily parses `pan-step 300 999` as a node with
/// two arguments, and the old `node.get(0)` would silently keep just the
/// first — a one-character typo (`step-px 80 step-share 0.1` on one line)
/// could drop a whole setting with no warning. This surfaces any extra
/// argument or property on a scalar node as a config error instead (scalar
/// nodes never take more than one value), so a bad line falls back to the
/// last-good config and gets logged rather than silently half-applying.
fn single_arg<'a>(node: &'a kdl::KdlNode, label: &str) -> Result<&'a kdl::KdlValue, String> {
    let entries = node.entries();
    let first = entries
        .iter()
        .find(|e| e.name().is_none())
        .ok_or_else(|| format!("{label}: expected a value"))?;
    if entries.len() > 1 {
        return Err(format!(
            "{label}: expected a single value but found {} tokens on the line — KDL reads \
             the extras as arguments and they would be silently ignored; remove them \
             (or quote the value if it has spaces)",
            entries.len()
        ));
    }
    Ok(first.value())
}

/// Read exactly *two* positional values from a node (e.g. `size 480 270`),
/// rejecting any extra argument or property — the two-value counterpart to
/// [`single_arg`], so `size 480 270 999` errors instead of dropping the extra.
fn two_args<'a>(
    node: &'a kdl::KdlNode,
    label: &str,
) -> Result<(&'a kdl::KdlValue, &'a kdl::KdlValue), String> {
    let entries = node.entries();
    let positional: Vec<&kdl::KdlValue> =
        entries.iter().filter(|e| e.name().is_none()).map(|e| e.value()).collect();
    if entries.len() != 2 || positional.len() != 2 {
        return Err(format!(
            "{label}: expected exactly two values but found {} token(s); remove the extras",
            entries.len()
        ));
    }
    Ok((positional[0], positional[1]))
}

/// A section node (`input { … }`, `rules { … }`, …) carries only a children
/// block, never a value or property on the node itself. Reject `input typo=1 {
/// … }` so a stray token is a config error (last-good kept + logged) rather
/// than silently dropped — the section counterpart to [`single_arg`].
fn no_entries(node: &kdl::KdlNode, label: &str) -> Result<(), String> {
    if !node.entries().is_empty() {
        return Err(format!(
            "{label}: this section takes no value or property on the node itself \
             (only a {{ … }} block); remove the extra token(s)"
        ));
    }
    Ok(())
}

/// Parse a `mouse { … }` / `touchpad { … }` pointer section inside `input`.
/// Returns the overrides present in the block; keys absent from the block
/// stay `None` so merge keeps earlier values. Every key is accepted in both
/// sections: libinput ignores what a device can't do (tap on a mouse), and
/// `apply_pointer_config` checks availability per device.
fn parse_pointer_section(node: &kdl::KdlNode, label: &str) -> Result<PointerOverrides, String> {
    no_entries(node, label)?;
    let children = node.children().ok_or_else(|| format!("{label}: expected a children block"))?;
    let mut speed = None;
    let mut profile = None;
    let mut out = PointerOverrides::default();
    let flag = |child: &kdl::KdlNode, key: &str| -> Result<Option<bool>, String> {
        let key = format!("{label} {key}");
        single_arg(child, &key)?
            .as_bool()
            .map(Some)
            .ok_or_else(|| format!("{key}: expected #true or #false"))
    };
    for child in children.nodes() {
        match child.name().value() {
            "accel-speed" => {
                let key = format!("{label} accel-speed");
                let val = single_arg(child, &key)?;
                let s = val
                    .as_float()
                    // Integers fall back so "accel-speed 1" is the valid
                    // speed 1.0, not a type error.
                    .or_else(|| val.as_integer().map(|i| i as f64))
                    .ok_or_else(|| format!("{key}: expected a number, got {val:?}"))?;
                if !(-1.0..=1.0).contains(&s) {
                    return Err(format!("{key}: must be between -1.0 and 1.0 inclusive, got {s}"));
                }
                speed = Some(s);
            }
            "accel-profile" => {
                let key = format!("{label} accel-profile");
                let v = single_arg(child, &key)?
                    .as_string()
                    .ok_or_else(|| format!("{key}: expected a string value"))?;
                profile = Some(match v {
                    "adaptive" => AccelProfile::Adaptive,
                    "flat" => AccelProfile::Flat,
                    other => {
                        return Err(format!(
                            "{key}: unknown value {other:?}, expected adaptive/flat"
                        ))
                    }
                });
            }
            "tap" => out.tap = flag(child, "tap")?,
            "natural-scroll" => out.natural_scroll = flag(child, "natural-scroll")?,
            "dwt" => out.dwt = flag(child, "dwt")?,
            "click-method" => {
                let key = format!("{label} click-method");
                out.click_method = Some(match single_arg(child, &key)?.as_string() {
                    Some("clickfinger") => ClickMethod::Clickfinger,
                    Some("button-areas") => ClickMethod::ButtonAreas,
                    _ => {
                        return Err(format!("{key}: expected \"clickfinger\" or \"button-areas\""))
                    }
                });
            }
            other => return Err(format!("{label}: unknown key {other:?}")),
        }
    }
    out.accel_speed = speed;
    out.accel_profile = profile;
    Ok(out)
}

/// Raw (pattern, action) string pairs collected from one KDL document.
type RawPairs = Vec<(String, String)>;
/// Collected output from one KDL document: scalars, root bind pairs, submap pairs, rules, anchors.
type CollectResult = (
    ScalarOverrides,
    RawPairs,
    Vec<(String, RawPairs, bool)>,
    Vec<crate::rules::Rule>,
    Vec<(String, atlas_layout::Point)>,
);

/// Phase 1: walk the KDL document and collect scalars + raw bind string pairs.
/// Unknown top-level node names are errors (typo safety).
fn collect(text: &str) -> Result<CollectResult, String> {
    let doc: kdl::KdlDocument =
        text.parse().map_err(|e: kdl::KdlError| format!("config is not valid KDL: {e}"))?;

    let mut scalars = ScalarOverrides::empty();
    let mut bind_pairs: RawPairs = Vec::new();
    let mut submap_pairs: Vec<(String, RawPairs, bool)> = Vec::new();
    let mut rules: Vec<crate::rules::Rule> = Vec::new();
    let mut anchors: Vec<(String, atlas_layout::Point)> = Vec::new();

    for node in doc.nodes() {
        let name = node.name().value();
        match name {
            "mod" => {
                let val =
                    single_arg(node, "mod")?.as_string().ok_or("mod: expected a string value")?;
                scalars.mod_key = Some(match val {
                    "auto" => ModKey::Auto,
                    "alt" => ModKey::Alt,
                    "super" => ModKey::Super,
                    other => {
                        return Err(format!(
                            "mod: unknown value {other:?}, expected auto/alt/super"
                        ))
                    }
                });
            }
            "input" => {
                no_entries(node, "input")?;
                let children = node.children().ok_or("input: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "xkb-layout" => {
                            scalars.xkb_layout = Some(
                                single_arg(child, "xkb-layout")?
                                    .as_string()
                                    .ok_or("xkb-layout: expected a string value")?
                                    .to_owned(),
                            );
                        }
                        "xkb-variant" => {
                            scalars.xkb_variant = Some(
                                single_arg(child, "xkb-variant")?
                                    .as_string()
                                    .ok_or("xkb-variant: expected a string value")?
                                    .to_owned(),
                            );
                        }
                        "xkb-options" => {
                            scalars.xkb_options = Some(
                                single_arg(child, "xkb-options")?
                                    .as_string()
                                    .ok_or("xkb-options: expected a string value")?
                                    .to_owned(),
                            );
                        }
                        "repeat-delay" => {
                            let val = single_arg(child, "repeat-delay")?;
                            scalars.repeat_delay = Some(parse_non_negative("repeat-delay", val)?);
                        }
                        "repeat-rate" => {
                            let val = single_arg(child, "repeat-rate")?;
                            scalars.repeat_rate = Some(parse_non_negative("repeat-rate", val)?);
                        }
                        "mouse" => {
                            let block = parse_pointer_section(child, "input mouse")?;
                            scalars.mouse = scalars.mouse.merged_with(block);
                        }
                        "touchpad" => {
                            let block = parse_pointer_section(child, "input touchpad")?;
                            scalars.touchpad = scalars.touchpad.merged_with(block);
                        }
                        other => {
                            return Err(format!("input: unknown key {other:?}"));
                        }
                    }
                }
            }
            "idle" => {
                no_entries(node, "idle")?;
                let children = node.children().ok_or("idle: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "timeout" => {
                            let val = single_arg(child, "timeout")?;
                            scalars.idle_timeout = Some(parse_non_negative("timeout", val)?);
                        }
                        "command" => {
                            scalars.idle_command = Some(
                                single_arg(child, "command")?
                                    .as_string()
                                    .ok_or("command: expected a string value")?
                                    .to_owned(),
                            );
                        }
                        other => {
                            return Err(format!("idle: unknown key {other:?}"));
                        }
                    }
                }
            }
            "animations" => {
                no_entries(node, "animations")?;
                let children = node.children().ok_or("animations: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "enable" => {
                            let val = single_arg(child, "animations enable")?;
                            let b = val
                                .as_bool()
                                .ok_or("animations enable: expected a boolean (#true / #false)")?;
                            scalars.animations_enable = Some(b);
                        }
                        "duration-ms" => {
                            let val = single_arg(child, "animations duration-ms")?;
                            let v = parse_non_negative("animations duration-ms", val)?;
                            scalars.animation_duration =
                                Some(std::time::Duration::from_millis(v as u64));
                        }
                        "curve" => {
                            let s = single_arg(child, "animations curve")?
                                .as_string()
                                .ok_or("animations curve: expected a string value")?;
                            scalars.animation_easing = Some(parse_easing(s)?);
                        }
                        other => {
                            return Err(format!("animations: unknown key {other:?}"));
                        }
                    }
                }
            }
            "pan-step" => {
                let val = single_arg(node, "pan-step")?;
                scalars.pan_step = Some(parse_i32_entry("pan-step", val)?);
            }
            "gaps" => {
                scalars.gaps = Some(parse_non_negative("gaps", single_arg(node, "gaps")?)?);
            }
            "spawn-at-startup" => {
                // Multi-arg like zoom-steps: every token is part of the
                // command (first = program, rest = args). Repeat the node for
                // more commands — they accumulate in document order.
                let mut argv: Vec<String> = Vec::new();
                for entry in node.entries() {
                    if let Some(name) = entry.name() {
                        return Err(format!(
                            "spawn-at-startup: unexpected property {:?}, expected a command and args",
                            name.value()
                        ));
                    }
                    let s = entry
                        .value()
                        .as_string()
                        .ok_or("spawn-at-startup: command and args must be strings")?;
                    argv.push(s.to_owned());
                }
                if argv.is_empty() {
                    return Err(
                        "spawn-at-startup: expected a command, e.g. spawn-at-startup \"waybar\""
                            .into(),
                    );
                }
                scalars.startup.get_or_insert_with(Vec::new).push(argv);
            }
            "zoom-steps" => {
                // The one multi-argument node: every entry on the line is a
                // ladder factor, so unlike the single-value scalars we read
                // (and validate) the whole argument list.
                let mut steps: Vec<f32> = Vec::new();
                for entry in node.entries() {
                    if let Some(name) = entry.name() {
                        return Err(format!(
                            "zoom-steps: unexpected property {:?}, expected bare factors",
                            name.value()
                        ));
                    }
                    let val = entry.value();
                    let f = val
                        .as_float()
                        // Integers fall back so "zoom-steps 1" is the valid
                        // factor 1.0, not a type error.
                        .or_else(|| val.as_integer().map(|i| i as f64))
                        .ok_or_else(|| format!("zoom-steps: expected a number, got {val:?}"))?;
                    if !(0.0 < f && f <= 1.0) {
                        return Err(format!("zoom-steps: factors must be in (0, 1], got {f}"));
                    }
                    let f = f as f32;
                    if let Some(&prev) = steps.last() {
                        if f >= prev {
                            return Err(format!(
                                "zoom-steps: factors must be strictly descending, got {prev} then {f}"
                            ));
                        }
                    }
                    steps.push(f);
                }
                if steps.is_empty() {
                    return Err("zoom-steps: expected at least one factor".into());
                }
                scalars.zoom_steps = Some(steps);
            }
            "gestures" => {
                no_entries(node, "gestures")?;
                let children = node.children().ok_or("gestures: expected a children block")?;
                for child in children.nodes() {
                    let key = child.name().value();
                    let slot = match key {
                        "pan-fingers" => &mut scalars.gesture_pan,
                        "switch-fingers" => &mut scalars.gesture_switch,
                        "zoom-fingers" => &mut scalars.gesture_zoom,
                        other => return Err(format!("gestures: unknown key {other:?}")),
                    };
                    let v = parse_i32_entry(&format!("gestures {key}"), single_arg(child, key)?)?;
                    if v != 0 && !(3..=5).contains(&v) {
                        return Err(format!(
                            "gestures {key}: 3, 4 or 5 fingers (0 disables; two fingers \
                             always go to the app), got {v}"
                        ));
                    }
                    *slot = Some(v as u32);
                }
            }
            "layout" => {
                no_entries(node, "layout")?;
                let children = node.children().ok_or("layout: expected a children block")?;
                for child in children.nodes() {
                    match child.name().value() {
                        "min-size" => {
                            let v =
                                parse_i32_entry("layout min-size", single_arg(child, "min-size")?)?;
                            if v < atlas_layout::MIN_SIZE_FLOOR {
                                return Err(format!(
                                    "layout min-size: must be at least {} px, got {v}",
                                    atlas_layout::MIN_SIZE_FLOOR
                                ));
                            }
                            scalars.min_size = Some(v);
                        }
                        other => return Err(format!("layout: unknown key {other:?}")),
                    }
                }
            }
            "resize" => {
                no_entries(node, "resize")?;
                let children = node.children().ok_or("resize: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "step-px" => {
                            let val = single_arg(child, "resize step-px")?;
                            let v = parse_i32_entry("resize step-px", val)?;
                            if v <= 0 {
                                return Err(format!("resize step-px: must be positive, got {v}"));
                            }
                            scalars.resize_step_px = Some(v);
                        }
                        "step-share" => {
                            let val = single_arg(child, "resize step-share")?;
                            let s = val
                                .as_float()
                                // Integers can never pass the range check, but falling back
                                // here upgrades "step-share 1" from a type error to the
                                // range message.
                                .or_else(|| val.as_integer().map(|i| i as f64))
                                .ok_or_else(|| {
                                    format!("resize step-share: expected a number, got {val:?}")
                                })?;
                            if !(0.0 < s && s < 0.5) {
                                return Err(format!(
                                    "resize step-share: must be between 0 and 0.5 exclusive, got {s}"
                                ));
                            }
                            scalars.resize_step_share = Some(s as f32);
                        }
                        other => {
                            return Err(format!("resize: unknown key {other:?}"));
                        }
                    }
                }
            }
            "debug" => {
                no_entries(node, "debug")?;
                let children = node.children().ok_or("debug: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "trace" => {
                            let val = single_arg(child, "debug trace")?;
                            let b = val
                                .as_bool()
                                .ok_or("debug trace: expected a boolean (#true / #false)")?;
                            scalars.debug_trace = Some(b);
                        }
                        other => {
                            return Err(format!("debug: unknown key {other:?}"));
                        }
                    }
                }
            }
            "appearance" => {
                no_entries(node, "appearance")?;
                let children = node.children().ok_or("appearance: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "tab-active" => {
                            let s = single_arg(child, "tab-active")?
                                .as_string()
                                .ok_or("tab-active: expected a color string")?;
                            scalars.tab_active = Some(parse_color(s)?);
                        }
                        "tab-inactive" => {
                            let s = single_arg(child, "tab-inactive")?
                                .as_string()
                                .ok_or("tab-inactive: expected a color string")?;
                            scalars.tab_inactive = Some(parse_color(s)?);
                        }
                        "border-width" => {
                            scalars.border_width = Some(parse_non_negative(
                                "border-width",
                                single_arg(child, "border-width")?,
                            )?);
                        }
                        "border-focus" => {
                            let s = single_arg(child, "border-focus")?
                                .as_string()
                                .ok_or("border-focus: expected a color string")?;
                            scalars.border_focus = Some(parse_color(s)?);
                        }
                        "border-unfocused" => {
                            let s = single_arg(child, "border-unfocused")?
                                .as_string()
                                .ok_or("border-unfocused: expected a color string")?;
                            scalars.border_unfocused = Some(parse_color(s)?);
                        }
                        "border-float" => {
                            let s = single_arg(child, "border-float")?
                                .as_string()
                                .ok_or("border-float: expected a color string")?;
                            scalars.border_float = Some(parse_color(s)?);
                        }
                        "border-urgent" => {
                            let s = single_arg(child, "border-urgent")?
                                .as_string()
                                .ok_or("border-urgent: expected a color string")?;
                            scalars.border_urgent = Some(parse_color(s)?);
                        }
                        "resize-highlight" => {
                            let s = single_arg(child, "resize-highlight")?
                                .as_string()
                                .ok_or("resize-highlight: expected a color string")?;
                            scalars.resize_highlight = Some(parse_color(s)?);
                        }
                        "resize-highlight-width" => {
                            scalars.resize_highlight_width = Some(parse_non_negative(
                                "resize-highlight-width",
                                single_arg(child, "resize-highlight-width")?,
                            )?);
                        }
                        "font" => {
                            scalars.font = Some(
                                single_arg(child, "font")?
                                    .as_string()
                                    .ok_or("font: expected a path string")?
                                    .to_owned(),
                            );
                        }
                        "label-size" => {
                            scalars.label_size = Some(parse_non_negative(
                                "label-size",
                                single_arg(child, "label-size")?,
                            )?);
                        }
                        "label-fg" => {
                            let s = single_arg(child, "label-fg")?
                                .as_string()
                                .ok_or("label-fg: expected a color string")?;
                            scalars.label_fg = Some(parse_color(s)?);
                        }
                        "label-bg" => {
                            let s = single_arg(child, "label-bg")?
                                .as_string()
                                .ok_or("label-bg: expected a color string")?;
                            scalars.label_bg = Some(parse_color(s)?);
                        }
                        "label-keys" => {
                            scalars.label_keys = Some(
                                single_arg(child, "label-keys")?
                                    .as_string()
                                    .ok_or("label-keys: expected a string")?
                                    .to_owned(),
                            );
                        }
                        other => {
                            return Err(format!("appearance: unknown key {other:?}"));
                        }
                    }
                }
            }
            "binds" => {
                no_entries(node, "binds")?;
                let children = node.children().ok_or("binds: expected a children block")?;
                for child in children.nodes() {
                    let pattern = child.name().value().to_owned();
                    let action = single_arg(child, &format!("bind {pattern:?}"))?
                        .as_string()
                        .ok_or_else(|| {
                            format!(
                                "bind {pattern:?}: expected an action string as the first argument"
                            )
                        })?
                        .to_owned();
                    bind_pairs.push((pattern, action));
                }
            }
            "submaps" => {
                no_entries(node, "submaps")?;
                let children = node.children().ok_or("submaps: expected a children block")?;
                for submap_node in children.nodes() {
                    let submap_name = submap_node.name().value().to_owned();
                    let submap_children = submap_node.children().ok_or_else(|| {
                        format!("submap {submap_name:?}: expected a children block")
                    })?;
                    let mut pairs: RawPairs = Vec::new();
                    for child in submap_children.nodes() {
                        let pattern = child.name().value().to_owned();
                        let action =
                            single_arg(child, &format!("submap {submap_name:?} bind {pattern:?}"))?
                                .as_string()
                                .ok_or_else(|| {
                                    format!(
                                        "submap {submap_name:?} bind {pattern:?}: expected an action string"
                                    )
                                })?
                                .to_owned();
                        pairs.push((pattern, action));
                    }
                    let oneshot =
                        submap_node.get("oneshot").and_then(|v| v.as_bool()).unwrap_or(false);
                    submap_pairs.push((submap_name, pairs, oneshot));
                }
            }
            "rules" => {
                no_entries(node, "rules")?;
                let children = node.children().ok_or("rules: expected a children block")?;
                for rule_node in children.nodes() {
                    if rule_node.name().value() != "rule" {
                        return Err(format!(
                            "rules: expected `rule` nodes, found {:?}",
                            rule_node.name().value()
                        ));
                    }
                    rules.push(parse_rule(rule_node)?);
                }
            }
            "anchors" => {
                no_entries(node, "anchors")?;
                let children = node.children().ok_or("anchors: expected a children block")?;
                for anchor_node in children.nodes() {
                    // Trim for parity with `verb_arg`: an anchor created in
                    // config and one created via `anchor-set:<name>` (which
                    // trims) must resolve to the same name.
                    let name = anchor_node.name().value().trim().to_string();
                    if name.is_empty() {
                        return Err("anchors: anchor name must not be empty".into());
                    }
                    if anchors.iter().any(|(n, _)| n == &name) {
                        return Err(format!("anchors: duplicate anchor {name:?}"));
                    }
                    let mut x: Option<i32> = None;
                    let mut y: Option<i32> = None;
                    for entry in anchor_node.entries() {
                        let Some(key) = entry.name() else {
                            return Err(format!(
                                "anchor {name:?}: expected x=/y= properties, not a bare argument"
                            ));
                        };
                        let v = parse_i32_entry(
                            &format!("anchor {name} {}", key.value()),
                            entry.value(),
                        )?;
                        match key.value() {
                            "x" => x = Some(v),
                            "y" => y = Some(v),
                            other => return Err(format!("anchor {name:?}: unknown key {other:?}")),
                        }
                    }
                    let x = x.ok_or_else(|| format!("anchor {name:?}: missing x"))?;
                    let y = y.ok_or_else(|| format!("anchor {name:?}: missing y"))?;
                    anchors.push((name, atlas_layout::Point { x, y }));
                }
            }
            "outputs" => {
                // Explicit monitor positions in the combined screen space, by
                // output name: `outputs { "DP-1" x=0 y=0 "HDMI-A-1" x=1920 y=0 }`.
                // An unlisted output is appended left-to-right (the default).
                no_entries(node, "outputs")?;
                let children = node.children().ok_or("outputs: expected a children block")?;
                let mut out: Vec<OutputCfg> = Vec::new();
                for out_node in children.nodes() {
                    let name = out_node.name().value().trim().to_string();
                    if name.is_empty() {
                        return Err("outputs: output name must not be empty".into());
                    }
                    if out.iter().any(|o| o.name == name) {
                        return Err(format!("outputs: duplicate output {name:?}"));
                    }
                    let mut x: Option<i32> = None;
                    let mut y: Option<i32> = None;
                    let mut plane: Option<usize> = None;
                    let mut transform = smithay::utils::Transform::Normal;
                    let mut scale: i32 = 1;
                    let mut mode: Option<OutputMode> = None;
                    let mut vrr = VrrMode::Off;
                    for entry in out_node.entries() {
                        let Some(key) = entry.name() else {
                            return Err(format!(
                                "output {name:?}: expected x=/y=/plane=/transform=/scale=/mode=/vrr= properties, not a bare argument"
                            ));
                        };
                        match key.value() {
                            "x" => {
                                x = Some(parse_i32_entry(
                                    &format!("output {name} x"),
                                    entry.value(),
                                )?)
                            }
                            "y" => {
                                y = Some(parse_i32_entry(
                                    &format!("output {name} y"),
                                    entry.value(),
                                )?)
                            }
                            "plane" => {
                                let v = parse_i32_entry(
                                    &format!("output {name} plane"),
                                    entry.value(),
                                )?;
                                if v < 1 || v as usize > crate::state::MAX_PLANES {
                                    return Err(format!(
                                        "output {name:?}: plane must be 1..={}, got {v}",
                                        crate::state::MAX_PLANES
                                    ));
                                }
                                plane = Some(v as usize);
                            }
                            "transform" => {
                                let s = entry.value().as_string().ok_or_else(|| {
                                    format!(
                                        "output {name:?}: transform must be a quoted string \
                                         (normal/90/180/270)"
                                    )
                                })?;
                                transform = transform_from_str(&name, s)?;
                            }
                            "scale" => {
                                let v = parse_i32_entry(
                                    &format!("output {name} scale"),
                                    entry.value(),
                                )?;
                                if v < 1 {
                                    return Err(format!(
                                        "output {name:?}: scale must be >= 1, got {v}"
                                    ));
                                }
                                scale = v;
                            }
                            "mode" => {
                                let s = entry.value().as_string().ok_or_else(|| {
                                    format!(
                                        "output {name:?}: mode must be a quoted string \
                                         like \"1920x1080@144\""
                                    )
                                })?;
                                mode = Some(output_mode_from_str(&name, s)?);
                            }
                            "vrr" => {
                                vrr = match entry.value().as_string() {
                                    Some("off") => VrrMode::Off,
                                    Some("on-demand") => VrrMode::OnDemand,
                                    Some("always") => VrrMode::Always,
                                    _ => {
                                        return Err(format!(
                                            "output {name:?}: vrr must be \"off\", \"on-demand\" \
                                             or \"always\", got {}",
                                            entry.value()
                                        ))
                                    }
                                };
                            }
                            other => return Err(format!("output {name:?}: unknown key {other:?}")),
                        }
                    }
                    let x = x.ok_or_else(|| format!("output {name:?}: missing x"))?;
                    let y = y.ok_or_else(|| format!("output {name:?}: missing y"))?;
                    out.push(OutputCfg {
                        name,
                        pos: atlas_layout::Point { x, y },
                        plane,
                        transform,
                        scale,
                        mode,
                        vrr,
                    });
                }
                scalars.outputs = Some(out);
            }
            other => {
                return Err(format!("unknown config section {other:?}"));
            }
        }
    }

    Ok((scalars, bind_pairs, submap_pairs, rules, anchors))
}

impl Config {
    /// The standard config location: $XDG_CONFIG_HOME/atlaswm/config.kdl
    /// (~/.config fallback).
    pub fn path() -> std::path::PathBuf {
        Self::path_from(
            std::env::var_os("ATLASWM_CONFIG"),
            std::env::var_os("XDG_CONFIG_HOME"),
            std::env::var_os("HOME"),
        )
    }

    /// The config path: `$ATLASWM_CONFIG` when set (an alternate file, e.g.
    /// `scripts/test-drm.sh` trying a migrated config without touching the
    /// live one, and without redirecting every app's `XDG_CONFIG_HOME`), else
    /// `$XDG_CONFIG_HOME/atlaswm/config.kdl`, else `~/.config/atlaswm/config.kdl`.
    fn path_from(
        atlaswm_config: Option<std::ffi::OsString>,
        xdg_config_home: Option<std::ffi::OsString>,
        home: Option<std::ffi::OsString>,
    ) -> std::path::PathBuf {
        if let Some(p) = atlaswm_config.filter(|p| !p.is_empty()) {
            return std::path::PathBuf::from(p);
        }
        xdg_config_home
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(home.unwrap_or_default()).join(".config"))
            .join("atlaswm/config.kdl")
    }

    /// Resolve `Mod` for the running backend. `session` = a real DRM
    /// session (Super, like any normal desktop); nested under a host
    /// compositor (winit) the host owns Super, so Auto means Alt. An
    /// explicit `mod "alt"`/`"super"` always wins over the backend default.
    pub fn resolved_mod_for(&self, session: bool) -> ModKey {
        match self.mod_key {
            ModKey::Auto if session => ModKey::Super,
            ModKey::Auto => ModKey::Alt,
            other => other,
        }
    }

    pub fn submap(&self, name: &str) -> Option<&Submap> {
        self.submaps.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    /// Look a key up in a specific bind table (same matching rules as the
    /// root table). Used for both root binds and submap binds. The key is
    /// matched physically through `keys` (FUNC-07). **Last match wins**, so a
    /// user bind beats a default that resolves to the same key and modifiers,
    /// e.g. a user `Super+h` over the default `Mod+h` in a session (BUG-36).
    pub fn lookup_in(
        &self,
        binds: &[Bind],
        mods: &smithay::input::keyboard::ModifiersState,
        press: KeyPress,
        keys: &KeyTable,
        session: bool,
    ) -> Option<KeyAction> {
        let m = self.resolved_mod_for(session);
        binds
            .iter()
            .rev()
            .find(|b| {
                let p = &b.pattern;
                let want_alt = p.alt || (p.use_mod && m == ModKey::Alt);
                let want_super = p.super_ || (p.use_mod && m == ModKey::Super);
                keys.matches(p.sym, press)
                    && mods.shift == p.shift
                    && mods.ctrl == p.ctrl
                    && mods.alt == want_alt
                    && mods.logo == want_super
            })
            .map(|b| b.action.clone())
    }

    pub fn lookup_bind(
        &self,
        mods: &smithay::input::keyboard::ModifiersState,
        press: KeyPress,
        keys: &KeyTable,
        session: bool,
    ) -> Option<KeyAction> {
        self.lookup_in(&self.binds, mods, press, keys, session)
    }

    /// The bind that may still fire while the session is locked or a client
    /// inhibits shortcuts: only one allowed while locked (a VT switch), so a
    /// stuck locker or a grabbing VM can always be escaped. Every other key
    /// goes to the client.
    pub fn escape_bind(
        &self,
        mods: &smithay::input::keyboard::ModifiersState,
        press: KeyPress,
        keys: &KeyTable,
        session: bool,
    ) -> Option<KeyAction> {
        self.lookup_bind(mods, press, keys, session).filter(KeyAction::allowed_while_locked)
    }

    /// Compile the configured XKB keymap (BUG-20). A misspelled layout or
    /// variant parses fine as a string, but `add_keyboard` can't build a
    /// keymap from it. Reload runs this so such a config is rejected
    /// (last-good kept) instead of being accepted and then breaking the
    /// keyboard at the next login. Kept out of `parse` because compiling a
    /// keymap costs milliseconds and `parse` runs hundreds of times in tests.
    pub fn check_xkb(&self) -> Result<(), String> {
        self.compile_keymap().map(|_| ()).ok_or_else(|| {
            format!(
                "input: xkb-layout {:?} / xkb-variant {:?} doesn't compile to a keymap",
                self.xkb_layout, self.xkb_variant
            )
        })
    }

    /// The keymap the configured xkb names compile to: the one `check_xkb`
    /// validates and the physical-key table is built from. `None` if the
    /// names don't compile.
    fn compile_keymap(&self) -> Option<xkb::Keymap> {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let options = (!self.xkb_options.is_empty()).then(|| self.xkb_options.clone());
        xkb::Keymap::new_from_names(
            &ctx,
            "",
            "",
            &self.xkb_layout,
            &self.xkb_variant,
            options,
            xkb::COMPILE_NO_FLAGS,
        )
    }

    /// Never fails: a missing file is silently the defaults; a broken
    /// file is the defaults plus the error to log. The session must
    /// always come up.
    pub fn load_from(path: &std::path::Path) -> (Config, Option<String>) {
        match std::fs::read_to_string(path) {
            Err(_) => (Config::default(), None),
            Ok(text) => match Config::parse(&text) {
                Ok(cfg) => (cfg, None),
                Err(e) => (Config::default(), Some(e)),
            },
        }
    }

    /// Parse user KDL as a DELTA over the defaults: scalar sections
    /// override; binds merge by key pattern (same pattern = override).
    pub fn parse(text: &str) -> Result<Config, String> {
        let (default_scalars, default_binds, default_submap_pairs, default_rules, default_anchors) =
            collect(DEFAULT_CONFIG)?;
        let (user_scalars, user_binds, user_submap_pairs, user_rules, user_anchors) =
            collect(text)?;
        let scalars = default_scalars.merged_with(user_scalars);
        let resolved = scalars.resolve();
        let pan_step = resolved.pan_step;

        // Phase 2: resolve bind strings into Bind values with the FINAL pan_step.
        // Default binds first, then user binds override by key pattern or add new.
        let mut binds: Vec<Bind> = Vec::new();
        for (key, action) in default_binds.iter().chain(user_binds.iter()) {
            let pattern = parse_key_pattern(key)?;
            if is_unbind(action) {
                binds.retain(|b| b.pattern != pattern);
                continue;
            }
            let parsed = parse_action(action, pan_step)?;
            if let Some(existing) = binds.iter_mut().find(|b| b.pattern == pattern) {
                existing.action = parsed; // user override
                existing.verb = action.clone();
            } else {
                binds.push(Bind {
                    pattern,
                    action: parsed,
                    key: key.clone(),
                    verb: action.clone(),
                });
            }
        }

        // Phase 2b: resolve submap bind strings.
        // Default submaps first, then user submaps merge (per-submap, by pattern).
        // User submaps not in defaults are added as new.
        let mut submaps: Vec<(String, Submap)> = Vec::new();
        for (name, pairs, oneshot) in &default_submap_pairs {
            let mut submap_binds: Vec<Bind> = Vec::new();
            for (key, action) in pairs {
                let pattern = parse_key_pattern(key)?;
                if is_unbind(action) {
                    submap_binds.retain(|b| b.pattern != pattern);
                    continue;
                }
                let parsed = parse_action(action, pan_step)?;
                submap_binds.push(Bind {
                    pattern,
                    action: parsed,
                    key: key.clone(),
                    verb: action.clone(),
                });
            }
            submaps.push((name.clone(), Submap { binds: submap_binds, oneshot: *oneshot }));
        }
        for (name, pairs, oneshot) in &user_submap_pairs {
            if let Some((_, existing)) = submaps.iter_mut().find(|(n, _)| n == name) {
                // merge into existing submap; a user re-declaration's oneshot wins
                existing.oneshot = *oneshot;
                for (key, action) in pairs {
                    let pattern = parse_key_pattern(key)?;
                    if is_unbind(action) {
                        existing.binds.retain(|b| b.pattern != pattern);
                        continue;
                    }
                    let parsed = parse_action(action, pan_step)?;
                    if let Some(b) = existing.binds.iter_mut().find(|b| b.pattern == pattern) {
                        b.action = parsed;
                        b.verb = action.clone();
                    } else {
                        existing.binds.push(Bind {
                            pattern,
                            action: parsed,
                            key: key.clone(),
                            verb: action.clone(),
                        });
                    }
                }
            } else {
                // new submap not in defaults
                let mut submap_binds: Vec<Bind> = Vec::new();
                for (key, action) in pairs {
                    let pattern = parse_key_pattern(key)?;
                    if is_unbind(action) {
                        submap_binds.retain(|b| b.pattern != pattern);
                        continue;
                    }
                    let parsed = parse_action(action, pan_step)?;
                    submap_binds.push(Bind {
                        pattern,
                        action: parsed,
                        key: key.clone(),
                        verb: action.clone(),
                    });
                }
                submaps.push((name.clone(), Submap { binds: submap_binds, oneshot: *oneshot }));
            }
        }

        // Phase 3: validate — every Submap(name) action must reference a known submap.
        let known_names: Vec<&str> = submaps.iter().map(|(n, _)| n.as_str()).collect();
        let all_binds_iter = binds.iter().chain(submaps.iter().flat_map(|(_, s)| s.binds.iter()));
        for bind in all_binds_iter {
            if let KeyAction::Submap(ref name) = bind.action {
                if !known_names.contains(&name.as_str()) {
                    return Err(format!(
                        "action \"submap-enter:{name}\" references an undefined submap"
                    ));
                }
            }
        }

        let rules: Vec<crate::rules::Rule> = default_rules.into_iter().chain(user_rules).collect();
        let anchors: Vec<(String, atlas_layout::Point)> =
            default_anchors.into_iter().chain(user_anchors).collect();
        Ok(Config { binds, submaps, rules, anchors, ..resolved })
    }
}

/// Parse one `rule { match … ; actions }` node into a compiled `Rule`.
/// A bad regex / missing match / unknown action is a config error (the
/// whole parse fails → load_from keeps last-good).
fn parse_rule(node: &kdl::KdlNode) -> Result<crate::rules::Rule, String> {
    use crate::rules::{Rule, RuleActions, RuleMatcher};
    let children = node.children().ok_or("rule: expected a children block")?;
    let mut matcher: Option<RuleMatcher> = None;
    let mut actions = RuleActions::default();
    for child in children.nodes() {
        match child.name().value() {
            "match" => {
                if matcher.is_some() {
                    return Err("rule: at most one match node".into());
                }
                let mut app_id = None;
                let mut title = None;
                for entry in child.entries() {
                    let Some(name) = entry.name() else {
                        return Err(
                            "rule match: expected app-id=/title= properties, not a bare argument"
                                .into(),
                        );
                    };
                    let pat =
                        entry.value().as_string().ok_or("rule match: pattern must be a string")?;
                    let re = regex::Regex::new(pat).map_err(|e| {
                        format!("rule match {:?}: invalid regex: {e}", name.value())
                    })?;
                    match name.value() {
                        "app-id" => app_id = Some(re),
                        "title" => title = Some(re),
                        other => return Err(format!("rule match: unknown key {other:?}")),
                    }
                }
                if app_id.is_none() && title.is_none() {
                    return Err("rule match: needs app-id and/or title".into());
                }
                matcher = Some(RuleMatcher { app_id, title });
            }
            "plane" => {
                let val = single_arg(child, "rule plane")?;
                let n = parse_i32_entry("rule plane", val)?;
                if n < 1 {
                    return Err(format!("rule plane: must be >= 1, got {n}"));
                }
                if n as usize > crate::state::MAX_PLANES {
                    return Err(format!(
                        "rule plane: max plane is {} (got {n})",
                        crate::state::MAX_PLANES
                    ));
                }
                actions.plane = Some(n);
            }
            "tag" => {
                let s = single_arg(child, "rule tag")?
                    .as_string()
                    .ok_or("rule tag: expected a string")?
                    .trim();
                if s.is_empty() {
                    return Err("rule tag: must be non-empty".into());
                }
                if !actions.tags.iter().any(|t| t == s) {
                    actions.tags.push(s.to_owned());
                }
            }
            "float" => {
                let b = single_arg(child, "rule float")?
                    .as_bool()
                    .ok_or("rule float: expected a boolean (#true / #false)")?;
                actions.float = Some(b);
            }
            "size" => {
                let (wv, hv) = two_args(child, "rule size")?;
                let w = parse_i32_entry("rule size width", wv)?;
                let h = parse_i32_entry("rule size height", hv)?;
                if w <= 0 || h <= 0 {
                    return Err(format!("rule size: width/height must be > 0, got {w} {h}"));
                }
                actions.size = Some((w, h));
            }
            "open-as-tab" => {
                let b = single_arg(child, "rule open-as-tab")?
                    .as_bool()
                    .ok_or("rule open-as-tab: expected a boolean (#true / #false)")?;
                actions.open_as_tab = Some(b);
            }
            other => return Err(format!("rule: unknown action {other:?}")),
        }
    }
    let matcher = matcher.ok_or("rule: needs a match node")?;
    Ok(Rule { matcher, actions })
}

/// Parse an easing-curve name into an `atlas_layout::Easing`.
fn parse_easing(s: &str) -> Result<atlas_layout::Easing, String> {
    match s {
        "linear" => Ok(atlas_layout::Easing::Linear),
        "ease-out-cubic" => Ok(atlas_layout::Easing::EaseOutCubic),
        "ease-in-out-cubic" => Ok(atlas_layout::Easing::EaseInOutCubic),
        other => Err(format!(
            "animations curve: unknown curve {other:?} (expected linear, ease-out-cubic, or ease-in-out-cubic)"
        )),
    }
}

pub(crate) fn parse_color(s: &str) -> Result<[f32; 4], String> {
    let hex =
        s.strip_prefix('#').ok_or_else(|| format!("color must look like #rrggbb, got {s:?}"))?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("color must look like #rrggbb, got {s:?}"));
    }
    let chan =
        |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("validated hex") as f32 / 255.0;
    Ok([chan(0), chan(2), chan(4), 1.0])
}

/// The bare `none` action unbinds a key: at merge time it removes any existing
/// bind for that pattern (a default, or an earlier entry) and adds nothing, so
/// the key is left doing nothing. Only the exact verb unbinds — `none:...` with
/// an argument falls through to `parse_action`, which rejects it as unknown.
fn is_unbind(action: &str) -> bool {
    action.trim() == "none"
}

pub(crate) fn parse_key_pattern(s: &str) -> Result<KeyPattern, String> {
    let mut p = KeyPattern {
        use_mod: false,
        shift: false,
        ctrl: false,
        alt: false,
        super_: false,
        sym: Keysym::NoSymbol,
    };
    let tokens: Vec<&str> = s.split('+').collect();
    let (key, mods) = tokens.split_last().ok_or_else(|| format!("empty key pattern {s:?}"))?;
    for m in mods {
        match m.to_ascii_lowercase().as_str() {
            "mod" => p.use_mod = true,
            "shift" => p.shift = true,
            "ctrl" | "control" => p.ctrl = true,
            "alt" => p.alt = true,
            "super" | "logo" => p.super_ = true,
            other => return Err(format!("unknown modifier {other:?} in {s:?}")),
        }
    }
    if key.is_empty() {
        return Err(format!("missing key in pattern {s:?}"));
    }
    // A single uppercase letter means Shift + that letter (BUG-37: "L" used
    // to collapse silently to "l", shadowing or duplicating its bind).
    let lowered;
    let key = match key.as_bytes() {
        [c] if c.is_ascii_uppercase() => {
            p.shift = true;
            lowered = key.to_ascii_lowercase();
            lowered.as_str()
        }
        _ => key,
    };
    // A modifier name in key position ("Shift+Mod"): checked before the keysym
    // lookup, which would otherwise report a less helpful "unknown key".
    if matches!(
        key.to_ascii_lowercase().as_str(),
        "mod" | "shift" | "ctrl" | "control" | "alt" | "super" | "logo"
    ) {
        return Err(format!("the key must come last in {s:?}"));
    }
    p.sym = xkb::keysym_from_name(key, xkb::KEYSYM_CASE_INSENSITIVE);
    if p.sym == Keysym::NoSymbol {
        return Err(format!("unknown key {key:?} in {s:?}"));
    }
    Ok(p)
}

pub(crate) fn parse_action(s: &str, pan_step: i32) -> Result<KeyAction, String> {
    Ok(match s {
        // Verbs are `noun-verb[:arg]` (2026-12-04 rename, no aliases).
        "terminal-spawn" => KeyAction::Spawn { mode: InsertMode::Column },
        other if other.starts_with("terminal-spawn:") => {
            match verb_arg(other, "terminal-spawn:")?.as_str() {
                "below" => KeyAction::Spawn { mode: InsertMode::Below },
                "split-h" => KeyAction::Spawn { mode: InsertMode::SplitH },
                "split-v" => KeyAction::Spawn { mode: InsertMode::SplitV },
                "group" => KeyAction::SpawnNewGroup,
                arg => {
                    return Err(format!(
                        "terminal-spawn: unknown placement {arg:?} (below/split-h/split-v/group)"
                    ))
                }
            }
        }
        // `spawn:<command>` launches an arbitrary command line (via `sh -c`):
        // app launchers, screenshots, lock screen, etc. Everything after the
        // colon is the command (args and quoting allowed).
        other if other.starts_with("spawn:") => KeyAction::SpawnCmd(verb_arg(other, "spawn:")?),
        other if other.starts_with("window-focus:") => {
            match verb_arg(other, "window-focus:")?.as_str() {
                "row-first" => KeyAction::FocusRowFirst,
                "row-last" => KeyAction::FocusRowLast,
                d => KeyAction::Focus(dir_arg("window-focus", d)?),
            }
        }
        other if other.starts_with("window-move:") => {
            KeyAction::Move(dir_arg("window-move", &verb_arg(other, "window-move:")?)?)
        }
        other if other.starts_with("window-eject:") => {
            KeyAction::Eject(dir_arg("window-eject", &verb_arg(other, "window-eject:")?)?)
        }
        other if other.starts_with("view-pan:") => {
            match dir_arg("view-pan", &verb_arg(other, "view-pan:")?)? {
                Dir::Left => KeyAction::Pan(-pan_step, 0),
                Dir::Right => KeyAction::Pan(pan_step, 0),
                Dir::Up => KeyAction::Pan(0, -pan_step),
                Dir::Down => KeyAction::Pan(0, pan_step),
            }
        }
        other if other.starts_with("view-zoom:") => match verb_arg(other, "view-zoom:")?.as_str() {
            "out" => KeyAction::ZoomLadder(true),
            "in" => KeyAction::ZoomLadder(false),
            "fit" => KeyAction::ZoomFit,
            "reset" => KeyAction::ZoomReset,
            arg => return Err(format!("view-zoom: unknown {arg:?} (in/out/fit/reset)")),
        },
        "view-fit-toggle" => KeyAction::FitToggle,
        "column-width-cycle" => KeyAction::CycleWidth(true),
        "column-width-cycle-back" => KeyAction::CycleWidth(false),
        other if other.starts_with("window-width:") => KeyAction::ResizeX(grow_arg(other)?),
        other if other.starts_with("window-height:") => KeyAction::ResizeY(grow_arg(other)?),
        other if other.starts_with("row-height:") => KeyAction::ResizeRow(grow_arg(other)?),
        "tabs-toggle" => KeyAction::ToggleTabs,
        "tab-next" => KeyAction::TabCycle(true),
        "tab-prev" => KeyAction::TabCycle(false),
        "window-float-toggle" => KeyAction::ToggleFloat,
        "window-fullscreen-toggle" => KeyAction::ToggleFullscreen,
        "window-maximize" => KeyAction::Maximize,
        "window-close" => KeyAction::Close,
        "session-quit" => KeyAction::Quit,
        "submap-exit" => KeyAction::SubmapExit,
        "group-next" => KeyAction::GroupNext,
        "group-prev" => KeyAction::GroupPrev,
        "plane-next" => KeyAction::PlaneNext,
        "plane-back" => KeyAction::PlaneBack,
        "window-focus-back" => KeyAction::FocusBack,
        "window-focus-urgent" => KeyAction::FocusUrgent,
        "plane-prev" => KeyAction::PlanePrev,
        "plane-create" => KeyAction::PlaneCreate,
        "plane-close" => KeyAction::PlaneClose,
        "window-to-plane-next" => KeyAction::WindowToPlaneNext,
        "window-to-plane-prev" => KeyAction::WindowToPlanePrev,
        "group-to-plane-next" => KeyAction::GroupToPlaneNext,
        "group-to-plane-prev" => KeyAction::GroupToPlanePrev,
        other if other.starts_with("group-to-plane:") => {
            KeyAction::GroupToPlane(plane_arg(other, "group-to-plane:")?)
        }
        "group-tag-clear" => KeyAction::GroupTagClear,
        other if other.starts_with("group-tag-toggle:") => {
            KeyAction::GroupTagToggle(verb_arg(other, "group-tag-toggle:")?)
        }
        other if other.starts_with("group-tag-add:") => {
            KeyAction::GroupTagAdd(verb_arg(other, "group-tag-add:")?)
        }
        other if other.starts_with("group-tag-remove:") => {
            KeyAction::GroupTagRemove(verb_arg(other, "group-tag-remove:")?)
        }
        other if other.starts_with("vt-switch:") => {
            let n: i32 = other["vt-switch:".len()..]
                .parse()
                .map_err(|_| format!("vt-switch: expected a VT number, got {other:?}"))?;
            if n < 1 {
                return Err("vt-switch: VTs are 1-based (use vt-switch:1 …)".into());
            }
            KeyAction::VtSwitch(n)
        }
        other if other.starts_with("plane-switch:") => {
            KeyAction::PlaneSwitch(plane_arg(other, "plane-switch:")?)
        }
        // A spatial number, a direction or a connector name. No max or name
        // check: outputs are runtime, so the handler no-ops a miss.
        other if other.starts_with("output-focus:") => KeyAction::FocusOutput(
            crate::output_target::OutputTarget::parse(&other["output-focus:".len()..])
                .map_err(|e| format!("output-focus: {e}"))?,
        ),
        other if other.starts_with("window-to-output:") => KeyAction::WindowToOutput(
            crate::output_target::OutputTarget::parse(&other["window-to-output:".len()..])
                .map_err(|e| format!("window-to-output: {e}"))?,
        ),
        other if other.starts_with("window-to-plane:") => {
            KeyAction::WindowToPlane(plane_arg(other, "window-to-plane:")?)
        }
        other if other.starts_with("submap-enter:") => {
            let name = &other["submap-enter:".len()..];
            if name.is_empty() {
                return Err("submap-enter: missing a name after the colon".into());
            }
            KeyAction::Submap(name.to_owned())
        }
        "window-tag-clear" => KeyAction::TagClear,
        other if other.starts_with("window-tag-toggle:") => {
            KeyAction::TagToggle(verb_arg(other, "window-tag-toggle:")?)
        }
        other if other.starts_with("window-tag-add:") => {
            KeyAction::TagAdd(verb_arg(other, "window-tag-add:")?)
        }
        other if other.starts_with("window-tag-remove:") => {
            KeyAction::TagRemove(verb_arg(other, "window-tag-remove:")?)
        }
        other if other.starts_with("anchor-set:") => {
            KeyAction::AnchorSet(verb_arg(other, "anchor-set:")?)
        }
        other if other.starts_with("anchor-jump:") => {
            KeyAction::AnchorJump(verb_arg(other, "anchor-jump:")?)
        }
        other if other.starts_with("anchor-clear:") => {
            KeyAction::AnchorClear(verb_arg(other, "anchor-clear:")?)
        }
        "gather-dismiss" => KeyAction::GatherDismiss,
        other if other.starts_with("gather-toggle:") => {
            KeyAction::GatherToggle(verb_arg(other, "gather-toggle:")?)
        }
        "summon-dismiss" => KeyAction::SummonDismiss,
        other if other.starts_with("summon-toggle:") => {
            KeyAction::SummonToggle(verb_arg(other, "summon-toggle:")?)
        }
        "overview-toggle" => KeyAction::OverviewToggle,
        "help-toggle" => KeyAction::HelpToggle,
        "window-jump" => KeyAction::JumpToWindow,
        "window-jump-recent" => KeyAction::JumpRecent,
        "pointer-unlock" => KeyAction::UnlockPointer,
        other if other.starts_with("column-width-set:") => {
            KeyAction::WidthSet(parse_ratio(&verb_arg(other, "column-width-set:")?)?)
        }
        other if other.starts_with("row-height-set:") => {
            KeyAction::HeightSet(parse_ratio(&verb_arg(other, "row-height-set:")?)?)
        }
        other if other.starts_with("column-width-cycle:") => {
            KeyAction::WidthCycle(parse_ratio_list(&verb_arg(other, "column-width-cycle:")?)?)
        }
        other if other.starts_with("row-height-cycle:") => {
            KeyAction::HeightCycle(parse_ratio_list(&verb_arg(other, "row-height-cycle:")?)?)
        }
        // Bare mark/anchor verbs take their name from the next key.
        "mark-set" => KeyAction::Prompt(crate::input::PromptVerb::MarkSet),
        "mark-jump" => KeyAction::Prompt(crate::input::PromptVerb::MarkJump),
        "anchor-set" => KeyAction::Prompt(crate::input::PromptVerb::AnchorSet),
        "anchor-jump" => KeyAction::Prompt(crate::input::PromptVerb::AnchorJump),
        other if other.starts_with("mark-set:") => {
            KeyAction::MarkSet(verb_arg(other, "mark-set:")?)
        }
        other if other.starts_with("mark-jump:") => {
            KeyAction::MarkJump(verb_arg(other, "mark-jump:")?)
        }
        other if other.starts_with("mark-clear:") => {
            KeyAction::MarkClear(verb_arg(other, "mark-clear:")?)
        }
        other if other.starts_with("window-focus-id:") => {
            let id: u64 = other["window-focus-id:".len()..]
                .trim()
                .parse()
                .map_err(|_| format!("window-focus-id: expected a window id, got {other:?}"))?;
            KeyAction::FocusWindow(id)
        }
        other => return Err(format!("unknown action {other:?}")),
    })
}

/// The resolved bind table as JSON (`atlasctl query binds`; FUNC-08):
/// `{ "mod": "super"|"alt", "binds": [{key, verb}], "submaps": {name:
/// {oneshot, binds: [{key, verb}]}} }`. Keys and verbs as written in the
/// config, after the user config is merged over the defaults.
pub fn binds_json(cfg: &Config, session: bool) -> serde_json::Value {
    let list = |binds: &[Bind]| {
        binds
            .iter()
            .map(|b| serde_json::json!({ "key": b.key, "verb": b.verb }))
            .collect::<Vec<_>>()
    };
    let submaps: serde_json::Map<String, serde_json::Value> = cfg
        .submaps
        .iter()
        .map(|(name, s)| {
            (name.clone(), serde_json::json!({ "oneshot": s.oneshot, "binds": list(&s.binds) }))
        })
        .collect();
    let m = match cfg.resolved_mod_for(session) {
        ModKey::Super => "super",
        _ => "alt",
    };
    serde_json::json!({ "mod": m, "binds": list(&cfg.binds), "submaps": submaps })
}

/// The 1-based plane number of a `<verb>:<n>` action (plane-switch,
/// window-to-plane, group-to-plane), capped at `MAX_PLANES` so a typo can't
/// make `ensure_plane` create planes without end.
fn plane_arg(action: &str, prefix: &str) -> Result<usize, String> {
    let verb = prefix.trim_end_matches(':');
    let max = crate::state::MAX_PLANES;
    let n: usize = action[prefix.len()..]
        .parse()
        .map_err(|_| format!("{verb}: expected a number, got {action:?}"))?;
    if n == 0 {
        return Err(format!("{verb}: planes are 1-based (use {verb}:1 …)"));
    }
    if n > max {
        return Err(format!("{verb}: max plane is {max} (got {n})"));
    }
    Ok(n)
}

/// The trimmed, non-empty argument from a `<verb>:<name>` action string.
fn verb_arg(action: &str, prefix: &str) -> Result<String, String> {
    let name = action[prefix.len()..].trim();
    if name.is_empty() {
        return Err(format!("{prefix}<name>: name must not be empty"));
    }
    Ok(name.to_string())
}

/// A direction argument (`window-focus:left`, `view-pan:up`, …).
fn dir_arg(verb: &str, arg: &str) -> Result<Dir, String> {
    match arg {
        "left" => Ok(Dir::Left),
        "right" => Ok(Dir::Right),
        "up" => Ok(Dir::Up),
        "down" => Ok(Dir::Down),
        other => Err(format!("{verb}: unknown direction {other:?} (left/right/up/down)")),
    }
}

/// The `grow`/`shrink` argument of `window-width:`, `window-height:` and
/// `row-height:`. Returns true for grow.
fn grow_arg(action: &str) -> Result<bool, String> {
    let (verb, arg) = action.split_once(':').unwrap_or((action, ""));
    match arg {
        "grow" => Ok(true),
        "shrink" => Ok(false),
        other => Err(format!("{verb}: expected grow or shrink, got {other:?}")),
    }
}

/// Parse a size ratio: a fraction `a/b`, a decimal `0.5`, or an integer `1`
/// (full). Must be > 0. Used by the width/height set + cycle verbs.
fn parse_ratio(s: &str) -> Result<f32, String> {
    let s = s.trim();
    let v = if let Some((num, den)) = s.split_once('/') {
        let num: f32 = num.trim().parse().map_err(|_| format!("ratio {s:?}: bad numerator"))?;
        let den: f32 = den.trim().parse().map_err(|_| format!("ratio {s:?}: bad denominator"))?;
        if den == 0.0 {
            return Err(format!("ratio {s:?}: division by zero"));
        }
        num / den
    } else {
        s.parse().map_err(|_| format!("ratio {s:?}: expected a number or an a/b fraction"))?
    };
    // Reject non-finite too: `"NaN"`/`"inf"` parse as valid f32, and `NaN <= 0.0`
    // is false, so a config/IPC `column-width-set:NaN` would otherwise reach layout
    // sizing and poison geometry arithmetic.
    if !v.is_finite() || v <= 0.0 {
        return Err(format!("ratio {s:?}: must be finite and > 0"));
    }
    Ok(v)
}

/// Parse a comma-separated, non-empty list of ratios (for the cycle verbs).
fn parse_ratio_list(s: &str) -> Result<Vec<f32>, String> {
    let ratios = s.split(',').map(parse_ratio).collect::<Result<Vec<f32>, _>>()?;
    if ratios.is_empty() {
        return Err("cycle: needs at least one ratio".into());
    }
    Ok(ratios)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_layout::Dir;
    use smithay::input::keyboard::Keysym;

    #[test]
    fn colors_parse_from_hex() {
        assert_eq!(parse_color("#ff0000").unwrap(), [1.0, 0.0, 0.0, 1.0]);
        let c = parse_color("#7aa1f7").unwrap();
        assert!((c[0] - 0.478).abs() < 0.01 && c[3] == 1.0);
        assert!(parse_color("red").is_err());
        assert!(parse_color("#12345").is_err());
    }

    #[test]
    fn parse_ratio_accepts_fractions_decimals_ints() {
        assert!((parse_ratio("1/3").unwrap() - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(parse_ratio("0.5").unwrap(), 0.5);
        assert_eq!(parse_ratio("1").unwrap(), 1.0);
        assert!((parse_ratio(" 2/3 ").unwrap() - 2.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn parse_ratio_rejects_bad_values() {
        assert!(parse_ratio("1/0").is_err());
        assert!(parse_ratio("0").is_err());
        assert!(parse_ratio("-1").is_err());
        assert!(parse_ratio("abc").is_err());
        assert!(parse_ratio("").is_err());
        // Non-finite must be rejected (would otherwise slip past `<= 0.0`).
        assert!(parse_ratio("NaN").is_err());
        assert!(parse_ratio("inf").is_err());
        assert!(parse_ratio("-inf").is_err());
        assert!(parse_ratio("1/inf").is_err());
        assert!(parse_ratio("inf/1").is_err());
    }

    #[test]
    fn parse_ratio_list_splits_and_rejects_empty() {
        assert_eq!(parse_ratio_list("1/3,2/3,1").unwrap(), vec![1.0 / 3.0, 2.0 / 3.0, 1.0]);
        assert!(parse_ratio_list(",").is_err()); // all-empty entries
    }

    #[test]
    fn parse_action_jump_to_window() {
        assert_eq!(parse_action("window-jump", 300).unwrap(), KeyAction::JumpToWindow);
    }

    #[test]
    fn parse_action_unlock_pointer() {
        assert_eq!(parse_action("pointer-unlock", 200).unwrap(), KeyAction::UnlockPointer);
    }

    #[test]
    fn parse_action_spawn_new_group() {
        assert_eq!(parse_action("terminal-spawn:group", 300).unwrap(), KeyAction::SpawnNewGroup);
    }

    #[test]
    fn parse_action_group_to_plane() {
        assert_eq!(parse_action("group-to-plane-next", 200).unwrap(), KeyAction::GroupToPlaneNext);
        assert_eq!(parse_action("group-to-plane-prev", 200).unwrap(), KeyAction::GroupToPlanePrev);
        assert_eq!(parse_action("group-to-plane:2", 200).unwrap(), KeyAction::GroupToPlane(2));
        assert!(parse_action("group-to-plane:0", 200).is_err()); // 1-based
        assert!(parse_action("group-to-plane:x", 200).is_err()); // not a number
    }

    #[test]
    fn parse_action_group_tag() {
        assert_eq!(
            parse_action("group-tag-toggle:work", 200).unwrap(),
            KeyAction::GroupTagToggle("work".into())
        );
        assert_eq!(
            parse_action("group-tag-add:work", 200).unwrap(),
            KeyAction::GroupTagAdd("work".into())
        );
        assert_eq!(
            parse_action("group-tag-remove:work", 200).unwrap(),
            KeyAction::GroupTagRemove("work".into())
        );
        assert_eq!(parse_action("group-tag-clear", 200).unwrap(), KeyAction::GroupTagClear);
        assert!(parse_action("group-tag-toggle:", 200).is_err()); // empty arg rejected
    }

    #[test]
    fn appearance_label_keys_parse() {
        // `;` separates the nodes (KDL needs a newline or semicolon between them).
        let c = Config::parse("appearance { label-size 30; label-keys \"abc\"; font \"/x.ttf\" }")
            .unwrap();
        assert_eq!(c.label_size, 30);
        assert_eq!(c.label_keys, "abc");
        assert_eq!(c.font, "/x.ttf");
        // defaults when unset
        assert_eq!(Config::default().label_keys, "qsdfghjklmazertyuiopwxcvbn");
        assert_eq!(Config::default().label_size, 24);
        assert_eq!(Config::default().font, "");
    }

    #[test]
    fn animations_config_parses_overrides_defaults_and_rejects_bad_curve() {
        let c = Config::parse("animations { enable #false; duration-ms 80; curve \"linear\" }")
            .unwrap();
        assert!(!c.animations_enable);
        assert_eq!(c.animation_duration, std::time::Duration::from_millis(80));
        assert_eq!(c.animation_easing, atlas_layout::Easing::Linear);
        // defaults when unset
        let d = Config::default();
        assert!(d.animations_enable);
        assert_eq!(d.animation_duration, std::time::Duration::from_millis(150));
        assert_eq!(d.animation_easing, atlas_layout::Easing::EaseOutCubic);
        // parse_easing maps every curve name; an unknown one is a config error.
        assert_eq!(
            parse_easing("ease-in-out-cubic").unwrap(),
            atlas_layout::Easing::EaseInOutCubic
        );
        assert!(parse_easing("bogus").is_err());
        assert!(Config::parse("animations { curve \"bogus\" }").is_err());
    }

    #[test]
    fn parse_action_ratio_verbs() {
        assert_eq!(parse_action("column-width-set:1/2", 300).unwrap(), KeyAction::WidthSet(0.5));
        assert_eq!(parse_action("row-height-set:1", 300).unwrap(), KeyAction::HeightSet(1.0));
        assert_eq!(
            parse_action("column-width-cycle:1/3,2/3,1", 300).unwrap(),
            KeyAction::WidthCycle(vec![1.0 / 3.0, 2.0 / 3.0, 1.0])
        );
        assert_eq!(
            parse_action("row-height-cycle:1/2,1", 300).unwrap(),
            KeyAction::HeightCycle(vec![0.5, 1.0])
        );
        assert!(parse_action("column-width-set:0", 300).is_err());
        assert!(parse_action("column-width-cycle:", 300).is_err()); // empty arg rejected by verb_arg
        assert!(parse_action("row-height-set:abc", 300).is_err());
    }

    #[test]
    fn parse_action_mark_verbs() {
        assert_eq!(parse_action("mark-set:a", 300).unwrap(), KeyAction::MarkSet("a".into()));
        assert_eq!(parse_action("mark-jump:A", 300).unwrap(), KeyAction::MarkJump("A".into()));
        assert_eq!(
            parse_action("mark-clear:work", 300).unwrap(),
            KeyAction::MarkClear("work".into())
        );
        assert_eq!(parse_action("window-focus-id:42", 300).unwrap(), KeyAction::FocusWindow(42));
        assert!(parse_action("mark-set:", 300).is_err());
        assert!(parse_action("mark-jump:", 300).is_err());
        assert!(parse_action("mark-clear:", 300).is_err());
        assert!(parse_action("window-focus-id:abc", 300).is_err());
    }

    #[test]
    fn key_patterns_parse() {
        let p = parse_key_pattern("Mod+Shift+h").unwrap();
        assert!(p.use_mod && p.shift && !p.ctrl);
        assert_eq!(p.sym, Keysym::h);
        let p = parse_key_pattern("Mod+Tab").unwrap();
        assert_eq!(p.sym, Keysym::Tab);
        let p = parse_key_pattern("Mod+Ctrl+Shift+Return").unwrap();
        assert!(p.use_mod && p.shift && p.ctrl);
        assert!(parse_key_pattern("Mod+").is_err());
        assert!(parse_key_pattern("Mod+NoSuchKey").is_err());
        assert!(parse_key_pattern("h+Mod").is_err()); // key must be last
    }

    #[test]
    fn a_modifier_in_key_position_says_the_key_must_come_last() {
        let err = parse_key_pattern("Shift+Mod").unwrap_err();
        assert!(err.contains("the key must come last"), "{err}");
    }

    #[test]
    fn actions_parse() {
        use crate::input::KeyAction;
        assert_eq!(parse_action("window-focus:left", 200).unwrap(), KeyAction::Focus(Dir::Left));
        assert_eq!(parse_action("window-focus:row-first", 300).unwrap(), KeyAction::FocusRowFirst);
        assert_eq!(parse_action("window-focus:row-last", 300).unwrap(), KeyAction::FocusRowLast);
        assert_eq!(parse_action("view-pan:down", 150).unwrap(), KeyAction::Pan(0, 150));
        assert_eq!(parse_action("session-quit", 200).unwrap(), KeyAction::Quit);
        assert!(parse_action("frobnicate", 200).is_err());
        // spawn:<command> carries the whole command line (args and all),
        // distinct from the terminal-spawning spawn-* verbs.
        assert_eq!(
            parse_action("spawn:wofi --show drun", 200).unwrap(),
            KeyAction::SpawnCmd("wofi --show drun".into())
        );
        assert_eq!(
            parse_action("spawn:fuzzel", 200).unwrap(),
            KeyAction::SpawnCmd("fuzzel".into())
        );
        // Still distinct from the terminal spawn verbs.
        assert_eq!(
            parse_action("terminal-spawn", 200).unwrap(),
            KeyAction::Spawn { mode: InsertMode::Column }
        );
        // An empty command is rejected.
        assert!(parse_action("spawn:", 200).is_err());
        assert!(parse_action("spawn:   ", 200).is_err());
    }

    #[test]
    fn default_config_parses_and_matches_today() {
        let c = Config::default();
        assert_eq!(c.mod_key, ModKey::Auto);
        assert_eq!(c.repeat_delay, 200);
        assert_eq!(c.pan_step, 200);
        assert_eq!(c.binds.len(), 67);
        assert!(c.xkb_layout.is_empty());
    }

    #[test]
    fn user_config_overrides_and_merges() {
        let c = Config::parse(
            r##"
            mod "super"
            input { xkb-layout "fr" }
            pan-step 400
            binds {
                "Mod+d" "window-close"
                "Mod+q" "window-fullscreen-toggle"
            }
            "##,
        )
        .unwrap();
        assert_eq!(c.mod_key, ModKey::Super);
        assert_eq!(c.xkb_layout, "fr");
        assert_eq!(c.pan_step, 400);
        assert_eq!(c.binds.len(), 68); // 67 defaults, Mod+q overridden, Mod+d added
        let q = c
            .binds
            .iter()
            .find(|b| b.pattern.sym == Keysym::q && b.pattern.use_mod && !b.pattern.shift)
            .unwrap();
        assert_eq!(q.action, crate::input::KeyAction::ToggleFullscreen);
        // pan binds picked up the new step
        let pan = c
            .binds
            .iter()
            .find(|b| b.pattern.sym == Keysym::l && b.pattern.ctrl && !b.pattern.shift)
            .unwrap();
        assert_eq!(pan.action, crate::input::KeyAction::Pan(400, 0));
    }

    #[test]
    fn none_unbinds_a_default_bind() {
        // "Mod+q" defaults to `window-close`; binding it to "none" removes it entirely.
        let c = Config::parse(r##"binds { "Mod+q" "none" }"##).unwrap();
        assert_eq!(c.binds.len(), 66, "the Mod+q default is removed, nothing added");
        assert!(
            !c.binds
                .iter()
                .any(|b| b.pattern.sym == Keysym::q && b.pattern.use_mod && !b.pattern.shift),
            "Mod+q must be unbound"
        );
    }

    #[test]
    fn none_unbind_of_an_unbound_key_is_a_noop() {
        // Unbinding a key with no existing bind neither errors nor adds one.
        let c = Config::parse(r##"binds { "Mod+F12" "none" }"##).unwrap();
        assert_eq!(c.binds.len(), 67, "no bind added or removed");
    }

    #[test]
    fn none_unbinds_a_submap_bind() {
        // The pan submap binds h/j/k/l + Escape/Return + F1 (7). "none" drops one.
        let c = Config::parse(r##"submaps { pan { "h" "none" } }"##).unwrap();
        let pan = c.submap("pan").expect("pan submap exists");
        assert_eq!(pan.binds.len(), 6, "one submap bind removed");
        assert!(!pan.binds.iter().any(|b| b.pattern.sym == Keysym::h), "pan `h` must be unbound");
    }

    #[test]
    fn config_reference_doc_matches_default_config() {
        // docs/config-reference.md embeds DEFAULT_CONFIG verbatim in its first
        // ```kdl block. This guard keeps the published reference from drifting
        // away from the source constant: edit DEFAULT_CONFIG and this fails
        // until the doc's block is updated to match.
        let doc = include_str!("../../docs/config-reference.md");
        let block = doc
            .split("```kdl")
            .nth(1)
            .expect("config-reference.md must have a ```kdl block")
            .split("```")
            .next()
            .expect("the ```kdl block must be closed");
        assert_eq!(
            block.trim_matches('\n'),
            DEFAULT_CONFIG.trim_matches('\n'),
            "docs/config-reference.md is out of date — regenerate its ```kdl \
             block from DEFAULT_CONFIG (it must be byte-identical)"
        );
    }

    /// The website's config snippets, as (where, KDL text): every ```kdl block
    /// of the docs pages (all languages), and every `<pre data-lang="kdl">`
    /// block of the landing page (HTML-highlighted, so tags, entities and Zola
    /// `{{ … }}` expressions are stripped).
    fn website_config_snippets() -> Vec<(String, String)> {
        let site = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../website");
        let mut snippets = Vec::new();
        for dir in ["content", "content/docs"] {
            for entry in std::fs::read_dir(site.join(dir)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|e| e != "md") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for (i, block) in text.split("```kdl").skip(1).enumerate() {
                    let body = block.split("```").next().unwrap();
                    snippets.push((format!("{} block {}", path.display(), i + 1), body.into()));
                }
            }
        }
        let landing = site.join("templates/index.html");
        let html = std::fs::read_to_string(&landing).unwrap();
        for (i, block) in html.split(r#"<pre data-lang="kdl"><code>"#).skip(1).enumerate() {
            let mut text = String::new();
            let mut in_tag = false;
            for c in block.split("</code></pre>").next().unwrap().chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    c if !in_tag => text.push(c),
                    _ => {}
                }
            }
            while let Some(start) = text.find("{{") {
                let end = text[start..].find("}}").map_or(text.len(), |e| start + e + 2);
                text.replace_range(start..end, "x");
            }
            let text = text.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">");
            snippets.push((
                format!("{} block {}", landing.display(), i + 1),
                text.replace("&amp;", "&"),
            ));
        }
        snippets
    }

    #[test]
    fn website_config_snippets_parse() {
        // A verb rename once left the live site teaching dead verbs. Every
        // config example on the site must load as-is.
        let snippets = website_config_snippets();
        let landing = snippets.iter().filter(|(at, _)| at.ends_with(".html block 1")).count();
        assert_eq!(landing, 1, "landing page has no <pre data-lang=\"kdl\"> blocks");
        assert!(snippets.len() > 30, "found only {} website snippets", snippets.len());
        let failures: Vec<String> = snippets
            .iter()
            .filter_map(|(at, text)| Config::parse(text).err().map(|e| format!("{at}: {e}")))
            .collect();
        assert!(
            failures.is_empty(),
            "website config snippets fail to parse:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn spawn_at_startup_collects_commands_in_order() {
        let c = Config::parse(
            "spawn-at-startup \"waybar\"\n\
             spawn-at-startup \"swaybg\" \"-i\" \"/wall.png\"",
        )
        .unwrap();
        assert_eq!(
            c.startup,
            vec![
                vec!["waybar".to_string()],
                vec!["swaybg".to_string(), "-i".to_string(), "/wall.png".to_string()],
            ]
        );
    }

    #[test]
    fn spawn_at_startup_defaults_empty() {
        // The built-in default ships only a commented example.
        assert!(Config::default().startup.is_empty());
    }

    #[test]
    fn spawn_at_startup_rejects_empty_and_properties() {
        assert!(Config::parse("spawn-at-startup").is_err());
        assert!(Config::parse("spawn-at-startup foo=1").is_err());
    }

    #[test]
    fn outputs_section_parses_positions() {
        let c =
            Config::parse("outputs {\n  \"DP-1\" x=0 y=0\n  \"HDMI-A-1\" x=1920 y=0 plane=2\n}")
                .unwrap();
        assert_eq!(
            c.outputs,
            vec![
                OutputCfg {
                    name: "DP-1".to_string(),
                    pos: atlas_layout::Point { x: 0, y: 0 },
                    plane: None,
                    transform: smithay::utils::Transform::Normal,
                    scale: 1,
                    mode: None,
                    vrr: VrrMode::Off,
                },
                OutputCfg {
                    name: "HDMI-A-1".to_string(),
                    pos: atlas_layout::Point { x: 1920, y: 0 },
                    plane: Some(2),
                    transform: smithay::utils::Transform::Normal,
                    scale: 1,
                    mode: None,
                    vrr: VrrMode::Off,
                },
            ]
        );
        // default has none
        assert!(Config::default().outputs.is_empty());
        // a bare arg (no x=/y=) and a missing coord are errors
        assert!(Config::parse("outputs { \"DP-1\" 0 0 }").is_err());
        assert!(Config::parse("outputs { \"DP-1\" x=0 }").is_err());
        assert!(Config::parse("outputs { \"DP-1\" x=0 y=0 \"DP-1\" x=1 y=0 }").is_err());
        // plane must be >= 1 and within bounds
        assert!(Config::parse("outputs { \"DP-1\" x=0 y=0 plane=0 }").is_err());
    }

    #[test]
    fn outputs_transform_parses() {
        use smithay::utils::Transform;
        let c = Config::parse(
            "outputs {\n  \"DP-1\" x=0 y=0\n  \"DP-2\" x=1920 y=0 transform=\"90\"\n}",
        )
        .unwrap();
        assert_eq!(c.outputs[0].transform, Transform::Normal);
        assert_eq!(c.outputs[1].transform, Transform::_90);
        // all four accepted spellings
        for (s, want) in [
            ("normal", Transform::Normal),
            ("90", Transform::_90),
            ("180", Transform::_180),
            ("270", Transform::_270),
        ] {
            let cfg =
                Config::parse(&format!("outputs {{ \"X\" x=0 y=0 transform=\"{s}\" }}")).unwrap();
            assert_eq!(cfg.outputs[0].transform, want, "spelling {s:?}");
        }
        // absent → Normal
        let d = Config::parse("outputs { \"X\" x=0 y=0 }").unwrap();
        assert_eq!(d.outputs[0].transform, Transform::Normal);
        // invalid value is a config error (last-good kept upstream)
        assert!(Config::parse("outputs { \"X\" x=0 y=0 transform=\"45\" }").is_err());
        assert!(Config::parse("outputs { \"X\" x=0 y=0 transform=\"flipped\" }").is_err());
        // a non-string transform value is an error (transform=90 bare integer)
        assert!(Config::parse("outputs { \"X\" x=0 y=0 transform=90 }").is_err());
    }

    #[test]
    fn output_scale_parses_and_defaults_to_one() {
        let c = Config::parse(r##"outputs { "DP-1" x=0 y=0 scale=2 }"##).unwrap();
        let o = c.outputs.iter().find(|o| o.name == "DP-1").unwrap();
        assert_eq!(o.scale, 2);
        let c2 = Config::parse(r##"outputs { "DP-1" x=0 y=0 }"##).unwrap();
        assert_eq!(c2.outputs[0].scale, 1); // default
    }

    #[test]
    fn output_scale_rejects_below_one() {
        assert!(Config::parse(r##"outputs { "DP-1" x=0 y=0 scale=0 }"##).is_err());
        assert!(Config::parse(r##"outputs { "DP-1" x=0 y=0 scale=-1 }"##).is_err());
    }

    #[test]
    fn output_mode_parses_and_defaults_to_none() {
        let c = Config::parse(r##"outputs { "DP-1" x=0 y=0 mode="1920x1080@144" }"##).unwrap();
        assert_eq!(c.outputs[0].mode, Some(OutputMode { width: 1920, height: 1080, refresh: 144 }));
        let c2 = Config::parse(r##"outputs { "DP-1" x=0 y=0 }"##).unwrap();
        assert_eq!(c2.outputs[0].mode, None); // default: the connector's preferred mode
    }

    #[test]
    fn output_vrr_parses_and_defaults_to_off() {
        let parse = |v: &str| {
            Config::parse(&format!(r##"outputs {{ "DP-1" x=0 y=0 vrr="{v}" }}"##))
                .map(|c| c.outputs[0].vrr)
        };
        assert_eq!(parse("off"), Ok(VrrMode::Off));
        assert_eq!(parse("on-demand"), Ok(VrrMode::OnDemand));
        assert_eq!(parse("always"), Ok(VrrMode::Always));
        assert!(parse("sometimes").is_err());
        assert!(Config::parse(r##"outputs { "DP-1" x=0 y=0 vrr=#true }"##).is_err());
        let c = Config::parse(r##"outputs { "DP-1" x=0 y=0 }"##).unwrap();
        assert_eq!(c.outputs[0].vrr, VrrMode::Off); // default
    }

    #[test]
    fn output_mode_displays_as_written() {
        let m = OutputMode { width: 2560, height: 1440, refresh: 165 };
        assert_eq!(m.to_string(), "2560x1440@165");
    }

    #[test]
    fn output_mode_rejects_malformed_values() {
        for bad in [
            "1920x1080",       // no refresh
            "1920x1080@",      // empty refresh
            "1920@144",        // no height
            "x1080@144",       // empty width
            "axb@60",          // not numbers
            "0x1080@60",       // zero width
            "1920x0@60",       // zero height
            "1920x1080@0",     // zero refresh
            "1920x1080@59.94", // integer Hz only
            "99999x1080@60",   // width out of range for a DRM mode (u16)
        ] {
            let src = format!(r##"outputs {{ "DP-1" x=0 y=0 mode="{bad}" }}"##);
            assert!(Config::parse(&src).is_err(), "{bad:?} must be rejected");
        }
        // a bare (non-string) value is an error too
        assert!(Config::parse(r##"outputs { "DP-1" x=0 y=0 mode=144 }"##).is_err());
    }

    #[test]
    fn bad_configs_are_errors_not_panics() {
        assert!(Config::parse("mod \"hyper\"").is_err());
        assert!(Config::parse("binds { \"Mod+x\" \"frobnicate\" }").is_err());
        assert!(Config::parse("this is not kdl {{{{").is_err());
        assert!(Config::parse("appearance { tab-active \"blue\" }").is_err());
        assert!(Config::parse("input { repeat-delay -5 }").is_err());
    }

    #[test]
    fn appearance_resize_highlight_parse() {
        let c = Config::parse(
            "appearance {\n  resize-highlight \"#e0af68\"\n  resize-highlight-width 6\n}",
        )
        .unwrap();
        // parse_color uses /255 in f32, so compare channel-wise with a tolerance
        // rather than against rounded literals.
        let want = [0.878, 0.686, 0.408, 1.0];
        for (got, want) in c.resize_highlight.iter().zip(want.iter()) {
            assert!((got - want).abs() < 0.01, "channel {got} not close to {want}");
        }
        assert_eq!(c.resize_highlight_width, 6);
        assert_eq!(Config::default().resize_highlight_width, 4);
    }

    #[test]
    fn scalar_nodes_reject_extra_tokens() {
        // KDL 2.0 parses trailing tokens as extra arguments; the old
        // `node.get(0)` silently kept only the first, so a typo could drop a
        // whole setting. These must now be hard errors (last-good config is
        // kept + the error logged) rather than half-applying.
        assert!(Config::parse("pan-step 300 999").is_err());
        assert!(Config::parse("mod \"alt\" \"super\"").is_err());
        assert!(Config::parse("resize { step-px 80 90 }").is_err());
        assert!(Config::parse("resize { step-share 0.1 0.2 }").is_err());
        assert!(Config::parse("input { repeat-delay 200 300 }").is_err());
        assert!(Config::parse("input { xkb-layout \"fr\" \"us\" }").is_err());
        assert!(Config::parse("debug { trace #true #false }").is_err());
        assert!(Config::parse("appearance { tab-active \"#ffffff\" \"#000000\" }").is_err());
        assert!(Config::parse("binds { \"Mod+x\" \"spawn foo\" \"extra\" }").is_err());
        // A stray property on a scalar node is rejected too.
        assert!(Config::parse("pan-step 300 foo=1").is_err());

        // The valid single-value forms still parse.
        assert!(Config::parse("pan-step 300").is_ok());
        assert!(Config::parse("resize { step-px 80 }").is_ok());
        assert!(Config::parse("mod \"super\"").is_ok());
        // The genuinely multi-value node (zoom-steps) is unaffected.
        assert!(Config::parse("zoom-steps 1.0 0.5 0.25").is_ok());

        // The message points the user at the extra-tokens cause.
        let err = Config::parse("pan-step 300 999").unwrap_err();
        assert!(err.contains("single value"), "got: {err}");
    }

    #[test]
    fn rule_actions_reject_extra_tokens() {
        // Same typo-safety as scalar nodes, extended to rule actions: extra
        // arguments/properties on a rule action must be a hard error (last-good
        // kept), not silently dropped.
        // `;` separates the match node from the action node (KDL needs a
        // newline or semicolon between nodes in a one-line block).
        let extra =
            |action: &str| format!("rules {{ rule {{ match app-id=\"kitty\"; {action} }} }}");
        assert!(Config::parse(&extra("plane 2 3")).is_err());
        assert!(Config::parse(&extra("tag \"a\" \"b\"")).is_err());
        assert!(Config::parse(&extra("float #true #false")).is_err());
        assert!(Config::parse(&extra("float #true typo=1")).is_err());
        assert!(Config::parse(&extra("size 480 270 999")).is_err());
        assert!(Config::parse(&extra("open-as-tab #true #false")).is_err());

        // The valid forms still parse.
        assert!(Config::parse(&extra("plane 2")).is_ok());
        assert!(Config::parse(&extra("tag \"a\"")).is_ok());
        assert!(Config::parse(&extra("float #true")).is_ok());
        assert!(Config::parse(&extra("size 480 270")).is_ok());
        assert!(Config::parse(&extra("open-as-tab #true")).is_ok());
    }

    #[test]
    fn section_nodes_reject_entries() {
        // A section node takes only a children block — a stray value/property on
        // the node itself (e.g. a fat-fingered `input typo=1 { … }`) must error,
        // not silently apply the block while dropping the token.
        assert!(Config::parse("input typo=1 { repeat-delay 200 }").is_err());
        assert!(Config::parse("resize 5 { step-px 80 }").is_err());
        assert!(Config::parse("appearance x=1 { border-width 2 }").is_err());
        assert!(Config::parse("debug 1 { trace #true }").is_err());
        assert!(Config::parse("rules 1 { }").is_err());
        // The valid block forms still parse.
        assert!(Config::parse("input { repeat-delay 200 }").is_ok());
        assert!(Config::parse("appearance { border-width 2 }").is_ok());
    }

    #[test]
    fn idle_block_parses() {
        let cfg = Config::parse("idle { timeout 300; command \"swaylock\" }").unwrap();
        assert_eq!(cfg.idle_timeout, 300);
        assert_eq!(cfg.idle_command, "swaylock");
    }

    #[test]
    fn idle_defaults_disabled() {
        let cfg = Config::parse("").unwrap();
        assert_eq!(cfg.idle_timeout, 0);
        assert_eq!(cfg.idle_command, "");
    }

    #[test]
    fn idle_rejects_negative_timeout() {
        assert!(Config::parse("idle { timeout -5 }").is_err());
    }

    #[test]
    fn idle_rejects_extra_args() {
        assert!(Config::parse("idle { timeout 300 999 }").is_err());
    }

    #[test]
    fn idle_rejects_unknown_key() {
        assert!(Config::parse("idle { nope 1 }").is_err());
    }

    #[test]
    fn pointer_accel_defaults() {
        let c = Config::default();
        assert_eq!(c.mouse.accel_speed, 0.0);
        assert_eq!(c.mouse.accel_profile, AccelProfile::Adaptive);
        assert_eq!(c.touchpad.accel_speed, 0.0);
        assert_eq!(c.touchpad.accel_profile, AccelProfile::Adaptive);
    }

    #[test]
    fn pointer_accel_overrides() {
        let c = Config::parse(
            r#"input {
                mouse {
                    accel-speed -0.5
                    accel-profile "flat"
                }
            }"#,
        )
        .unwrap();
        assert_eq!(c.mouse.accel_speed, -0.5);
        assert_eq!(c.mouse.accel_profile, AccelProfile::Flat);
        // The untouched section keeps its defaults.
        assert_eq!(c.touchpad.accel_speed, 0.0);
        assert_eq!(c.touchpad.accel_profile, AccelProfile::Adaptive);
    }

    #[test]
    fn pointer_accel_speed_integer_is_valid() {
        // "accel-speed 1" is the valid speed 1.0, not a type error (same
        // integer fallback as zoom-steps / step-share).
        let c = Config::parse("input { touchpad { accel-speed 1 } }").unwrap();
        assert_eq!(c.touchpad.accel_speed, 1.0);
        // The inclusive lower bound is accepted too.
        let c = Config::parse("input { mouse { accel-speed -1 } }").unwrap();
        assert_eq!(c.mouse.accel_speed, -1.0);
    }

    #[test]
    fn xkb_check_catches_layouts_that_dont_compile() {
        // BUG-20: these parse fine but would panic add_keyboard at login.
        assert!(Config::default().check_xkb().is_ok());
        let ok = Config::parse(r#"input { xkb-layout "fr"; xkb-variant "azerty" }"#).unwrap();
        assert!(ok.check_xkb().is_ok());
        let bad_layout = Config::parse(r#"input { xkb-layout "frr" }"#).unwrap();
        assert!(bad_layout.check_xkb().is_err());
        let bad_variant =
            Config::parse(r#"input { xkb-layout "fr"; xkb-variant "bogus" }"#).unwrap();
        assert!(bad_variant.check_xkb().is_err());
    }

    #[test]
    fn border_urgent_parses_and_has_a_default() {
        let d = Config::default();
        assert_eq!(d.border_urgent, parse_color("#f7768e").unwrap());
        let c = Config::parse(r##"appearance { border-urgent "#ff0000" }"##).unwrap();
        assert_eq!(c.border_urgent, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(c.border_float, d.border_float); // merge keeps the rest
        assert!(Config::parse("appearance { border-urgent 3 }").is_err());
    }

    fn press(code: u32, sym: Keysym) -> KeyPress {
        KeyPress { code: xkb::Keycode::new(code), sym }
    }

    fn super_down() -> smithay::input::keyboard::ModifiersState {
        smithay::input::keyboard::ModifiersState { logo: true, ..Default::default() }
    }

    #[test]
    fn key_table_finds_the_physical_key_on_any_level() {
        // AE01 is evdev 2 = xkb keycode 10: `&` on level 1 and `1` on level 2 on azerty.
        let fr = KeyTable::for_config(&Config::parse(r#"input { xkb-layout "fr" }"#).unwrap());
        assert_eq!(fr.code_of(Keysym::_1), Some(xkb::Keycode::new(10)));
        assert_eq!(fr.code_of(Keysym::ampersand), Some(xkb::Keycode::new(10)));
        let us = KeyTable::for_config(&Config::parse(r#"input { xkb-layout "us" }"#).unwrap());
        assert_eq!(us.code_of(Keysym::_1), Some(xkb::Keycode::new(10)));
        // level 1 wins over level 2: `h` and `H` are the same key
        assert_eq!(us.code_of(Keysym::h), us.code_of(Keysym::H));
    }

    #[test]
    fn binds_match_the_physical_key_on_azerty() {
        // FUNC-07: "Mod+1" fires on the azerty &/1 key, unshifted.
        let c = Config::parse(
            r#"mod "super"; input { xkb-layout "fr" }; binds { "Mod+1" "plane-switch:1" }"#,
        )
        .unwrap();
        let table = KeyTable::for_config(&c);
        let hit = c.lookup_bind(&super_down(), press(10, Keysym::ampersand), &table, true);
        assert_eq!(hit, Some(KeyAction::PlaneSwitch(1)));
    }

    #[test]
    fn binds_fall_back_to_the_keysym_without_a_table() {
        let c = Config::parse(r#"mod "super"; binds { "Mod+x" "plane-switch:2" }"#).unwrap();
        let empty = KeyTable::default();
        let hit = c.lookup_bind(&super_down(), press(999, Keysym::x), &empty, true);
        assert_eq!(hit, Some(KeyAction::PlaneSwitch(2)));
    }

    #[test]
    fn uppercase_key_names_mean_shift() {
        // BUG-37: "L" used to collapse to "l".
        let p = parse_key_pattern("Mod+L").unwrap();
        assert!(p.shift && p.use_mod);
        assert_eq!(p.sym, Keysym::l);
        assert_eq!(parse_key_pattern("Mod+Shift+L").unwrap(), p);
        assert!(!parse_key_pattern("Mod+l").unwrap().shift);
    }

    #[test]
    fn a_user_super_bind_beats_the_default_mod_bind() {
        // BUG-36: Mod resolves to Super in a session; the user's bind wins.
        let c = Config::parse(r#"binds { "Super+h" "window-focus:right" }"#).unwrap();
        let empty = KeyTable::default();
        let hit = c.lookup_bind(&super_down(), press(43, Keysym::h), &empty, true);
        assert_eq!(hit, Some(KeyAction::Focus(Dir::Right)));
    }

    #[test]
    fn only_a_vt_switch_escapes_a_lock_or_an_inhibitor() {
        let c = Config::parse(r#"binds { "Super+h" "window-focus:right" }"#).unwrap();
        let empty = KeyTable::default();
        let ctrl_alt = smithay::input::keyboard::ModifiersState {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        let vt = c.escape_bind(&ctrl_alt, press(67, Keysym::F1), &empty, true);
        assert_eq!(vt, Some(KeyAction::VtSwitch(1)));
        let focus = c.escape_bind(&super_down(), press(43, Keysym::h), &empty, true);
        assert_eq!(focus, None, "an ordinary bind must not fire while locked");
    }

    #[test]
    fn config_path_prefers_atlaswm_config_then_xdg_then_home() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        let p = Config::path_from(os("/tmp/next.kdl"), os("/x"), os("/h"));
        assert_eq!(p, std::path::PathBuf::from("/tmp/next.kdl"));
        let p = Config::path_from(os(""), os("/x"), os("/h")); // empty = unset
        assert_eq!(p, std::path::PathBuf::from("/x/atlaswm/config.kdl"));
        let p = Config::path_from(None, None, os("/h"));
        assert_eq!(p, std::path::PathBuf::from("/h/.config/atlaswm/config.kdl"));
    }

    #[test]
    fn binds_json_lists_root_and_submap_binds_as_written() {
        let c = Config::parse(
            r#"mod "super"; binds { "Mod+x" "plane-switch:2" }; submaps { demo { "a" "submap-exit" } }"#,
        )
        .unwrap();
        let j = binds_json(&c, true);
        assert_eq!(j["mod"], "super");
        let root = j["binds"].as_array().unwrap();
        assert!(root.iter().any(|b| b["key"] == "Mod+x" && b["verb"] == "plane-switch:2"));
        assert_eq!(j["submaps"]["demo"]["binds"][0]["verb"], "submap-exit");
        assert_eq!(j["submaps"]["demo"]["oneshot"], false);
        // nested, Mod means Alt
        assert_eq!(binds_json(&Config::default(), false)["mod"], "alt");
    }

    #[test]
    fn default_binds_never_share_a_physical_key() {
        // With physical-key matching, two default binds whose symbols sit on
        // the same key (azerty: "-" is on the 6 key) would shadow each other.
        for layout in ["us", "fr"] {
            let c = Config::parse(&format!(r#"input {{ xkb-layout "{layout}" }}"#)).unwrap();
            let table = KeyTable::for_config(&c);
            let mut seen = std::collections::HashMap::new();
            for b in &c.binds {
                let p = &b.pattern;
                let key = table.code_of(p.sym).map(|k| k.raw()).unwrap_or(u32::from(p.sym));
                let slot = (p.use_mod, p.shift, p.ctrl, p.alt, p.super_, key);
                if let Some(other) = seen.insert(slot, b.key.clone()) {
                    panic!("{layout}: {other:?} and {:?} are the same physical key", b.key);
                }
            }
        }
    }

    #[test]
    fn layout_min_size_parses_with_a_floor() {
        assert_eq!(Config::default().min_size, 100);
        assert_eq!(Config::parse("layout { min-size 60 }").unwrap().min_size, 60);
        assert!(Config::parse("layout { min-size 5 }").is_err()); // below 20
        assert!(Config::parse("layout { min-size \"big\" }").is_err());
        assert!(Config::parse("layout { typo 1 }").is_err());
    }

    #[test]
    fn gesture_finger_counts_parse_and_merge() {
        use crate::gestures::GestureConfig;
        assert_eq!(Config::default().gestures, GestureConfig::default());
        let c = Config::parse("gestures { pan-fingers 4; switch-fingers 3 }").unwrap();
        assert_eq!(
            c.gestures,
            GestureConfig { pan_fingers: 4, switch_fingers: 3, zoom_fingers: 3 }
        );
        assert_eq!(Config::parse("gestures { zoom-fingers 0 }").unwrap().gestures.zoom_fingers, 0);
        assert!(Config::parse("gestures { pan-fingers 2 }").is_err()); // two fingers are the client's
        assert!(Config::parse("gestures { pan-fingers 6 }").is_err());
        assert!(Config::parse("gestures { swipe 3 }").is_err());
    }

    #[test]
    fn touchpad_options_parse_and_default_to_device() {
        let c = Config::parse(
            r#"input { touchpad { tap #true; natural-scroll #true; dwt #false; click-method "clickfinger" } }"#,
        )
        .unwrap();
        assert_eq!(c.touchpad.tap, Some(true));
        assert_eq!(c.touchpad.natural_scroll, Some(true));
        assert_eq!(c.touchpad.dwt, Some(false));
        assert_eq!(c.touchpad.click_method, Some(ClickMethod::Clickfinger));
        // untouched keys keep their defaults (merge, not replace)
        assert_eq!(c.touchpad.accel_profile, AccelProfile::Adaptive);
        // unset = leave the libinput device default alone
        let d = Config::default();
        assert_eq!((d.touchpad.tap, d.touchpad.natural_scroll, d.touchpad.dwt), (None, None, None));
        assert_eq!(d.touchpad.click_method, None);
        assert_eq!(d.mouse.natural_scroll, None);
        // natural-scroll is valid on a mouse too
        let m = Config::parse("input { mouse { natural-scroll #true } }").unwrap();
        assert_eq!(m.mouse.natural_scroll, Some(true));
        assert_eq!(
            Config::parse(r#"input { touchpad { click-method "button-areas" } }"#)
                .unwrap()
                .touchpad
                .click_method,
            Some(ClickMethod::ButtonAreas)
        );
    }

    #[test]
    fn touchpad_options_reject_bad_values() {
        assert!(Config::parse(r#"input { touchpad { tap "yes" } }"#).is_err());
        assert!(Config::parse("input { touchpad { natural-scroll 1 } }").is_err());
        assert!(Config::parse(r#"input { touchpad { click-method "magic" } }"#).is_err());
        assert!(Config::parse("input { touchpad { dwt } }").is_err()); // missing value
    }

    #[test]
    fn pointer_accel_rejects_bad_values() {
        // Speed out of libinput's normalized range.
        assert!(Config::parse("input { mouse { accel-speed 1.5 } }").is_err());
        assert!(Config::parse("input { mouse { accel-speed -2 } }").is_err());
        // Non-finite floats are parseable KDL (#nan/#inf) but fail the range check.
        assert!(Config::parse("input { mouse { accel-speed #nan } }").is_err());
        // Unknown profile string.
        assert!(Config::parse(r#"input { mouse { accel-profile "warp" } }"#).is_err());
        // Unknown key inside a pointer section (typo safety).
        assert!(Config::parse("input { mouse { tap-to-click #true } }").is_err());
        // Arity: extra argument.
        assert!(Config::parse("input { touchpad { accel-speed 0.1 0.2 } }").is_err());
        // A pointer section takes no value on the node itself.
        assert!(Config::parse(r#"input { mouse "x" { accel-speed 0.1 } }"#).is_err());
    }

    #[test]
    fn load_missing_file_is_silent_defaults() {
        let (cfg, err) = Config::load_from(std::path::Path::new("/nonexistent/nope.kdl"));
        assert_eq!(cfg, Config::default());
        assert!(err.is_none());
    }

    #[test]
    fn load_broken_file_reports_and_defaults() {
        let dir = std::env::temp_dir().join("atlaswm-test-cfg");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("broken.kdl");
        std::fs::write(&path, "not {{ kdl").unwrap();
        let (cfg, err) = Config::load_from(&path);
        assert_eq!(cfg, Config::default());
        assert!(err.is_some());
    }

    #[test]
    fn submap_oneshot_parses() {
        let c = Config::parse("submaps { g oneshot=#true { \"n\" \"plane-next\" } }").unwrap();
        let g = c.submap("g").unwrap();
        assert!(g.oneshot);
        assert_eq!(g.binds.len(), 1);
        assert!(!c.submap("pan").unwrap().oneshot, "default submaps are sticky");
    }

    #[test]
    fn submaps_parse_and_default_pan_exists() {
        let c = Config::default();
        let pan = c.submap("pan").expect("default pan submap");
        assert_eq!(pan.binds.len(), 7);
        assert!(c.binds.iter().any(|b| b.action == KeyAction::Submap("pan".into())));
    }

    #[test]
    fn user_submaps_merge_like_binds() {
        let c = Config::parse(
            r##"
            submaps {
                pan {
                    "g" "view-pan:left"
                    "Escape" "submap-exit"
                }
                widths {
                    "s" "column-width-cycle"
                    "Escape" "submap-exit"
                }
            }
            "##,
        )
        .unwrap();
        // pan: default 7 binds, Escape overridden (same), g added -> 8
        assert_eq!(c.submap("pan").unwrap().binds.len(), 8);
        assert_eq!(c.submap("widths").unwrap().binds.len(), 2);
        assert!(c.submap("nope").is_none());
    }

    #[test]
    fn resize_defaults_resolve() {
        let c = Config::default();
        assert_eq!(c.resize_step_px, 50);
        assert!((c.resize_step_share - 0.05).abs() < 1e-6);
    }

    #[test]
    fn resize_section_overrides() {
        // KDL 2.0 needs `;` (or a newline) between children on one line —
        // without it, "step-share 0.1" becomes extra ARGUMENTS of step-px.
        let c = Config::parse(r#"resize { step-px 80; step-share 0.1 }"#).unwrap();
        assert_eq!(c.resize_step_px, 80);
        assert!((c.resize_step_share - 0.1).abs() < 1e-6);
    }

    #[test]
    fn resize_rejects_nonpositive_and_oversized() {
        assert!(Config::parse(r#"resize { step-px 0 }"#).is_err());
        assert!(Config::parse(r#"resize { step-share 0.6 }"#).is_err());
        assert!(Config::parse(r#"resize { step-share -0.1 }"#).is_err());
        assert!(Config::parse(r#"resize { step-share 0.5 }"#).is_err());
        assert!(Config::parse(r#"resize { step-share 0.0 }"#).is_err());
        assert!(Config::parse(r#"resize { step-share "x" }"#).is_err());
    }

    #[test]
    fn debug_trace_defaults_off_and_overrides() {
        assert!(!Config::default().debug_trace);
        assert!(Config::parse(r#"debug { trace #true }"#).unwrap().debug_trace);
    }

    #[test]
    fn debug_rejects_non_bool_and_unknown_keys() {
        assert!(Config::parse(r#"debug { trace 1 }"#).is_err());
        assert!(Config::parse(r#"debug { tracee #true }"#).is_err());
    }

    #[test]
    fn resize_actions_parse() {
        assert_eq!(parse_action("window-width:grow", 200).unwrap(), KeyAction::ResizeX(true));
        assert_eq!(parse_action("window-width:shrink", 200).unwrap(), KeyAction::ResizeX(false));
        assert_eq!(parse_action("window-height:grow", 200).unwrap(), KeyAction::ResizeY(true));
        assert_eq!(parse_action("window-height:shrink", 200).unwrap(), KeyAction::ResizeY(false));
        assert_eq!(parse_action("row-height:grow", 200).unwrap(), KeyAction::ResizeRow(true));
        assert_eq!(parse_action("row-height:shrink", 200).unwrap(), KeyAction::ResizeRow(false));
    }

    #[test]
    fn default_has_resize_submap_and_entry_bind() {
        let c = Config::default();
        assert!(c.binds.iter().any(|b| b.action == KeyAction::Submap("resize".into())));
        let binds = &c.submap("resize").expect("resize submap exists").binds;
        let find = |sym: Keysym, shift: bool| {
            binds
                .iter()
                .find(|b| b.pattern.sym == sym && b.pattern.shift == shift && !b.pattern.use_mod)
                .map(|b| b.action.clone())
        };
        assert_eq!(find(Keysym::h, false), Some(KeyAction::ResizeX(false)));
        assert_eq!(find(Keysym::l, false), Some(KeyAction::ResizeX(true)));
        assert_eq!(find(Keysym::j, false), Some(KeyAction::ResizeY(false)));
        assert_eq!(find(Keysym::k, false), Some(KeyAction::ResizeY(true)));
        assert_eq!(find(Keysym::j, true), Some(KeyAction::ResizeRow(false)));
        assert_eq!(find(Keysym::k, true), Some(KeyAction::ResizeRow(true)));
        assert_eq!(find(Keysym::s, false), Some(KeyAction::CycleWidth(true)));
    }

    #[test]
    fn zoom_steps_default_and_override() {
        assert_eq!(Config::default().zoom_steps, vec![1.0, 0.5]);
        let c = Config::parse(r#"zoom-steps 1.0 0.6 0.3"#).unwrap();
        assert_eq!(c.zoom_steps, vec![1.0, 0.6, 0.3]);
    }

    #[test]
    fn zoom_steps_validation() {
        assert!(Config::parse(r#"zoom-steps 0.5 1.0"#).is_err(), "must descend");
        assert!(Config::parse(r#"zoom-steps 1.0 0.0"#).is_err(), "must be > 0");
        assert!(Config::parse(r#"zoom-steps 1.5"#).is_err(), "must be <= 1");
        assert!(Config::parse(r#"zoom-steps"#).is_err(), "needs at least one");
    }

    #[test]
    fn zoom_actions_parse() {
        assert_eq!(parse_action("view-zoom:out", 200).unwrap(), KeyAction::ZoomLadder(true));
        assert_eq!(parse_action("view-zoom:in", 200).unwrap(), KeyAction::ZoomLadder(false));
        assert_eq!(parse_action("view-zoom:fit", 200).unwrap(), KeyAction::ZoomFit);
        assert_eq!(parse_action("view-zoom:reset", 200).unwrap(), KeyAction::ZoomReset);
        assert_eq!(parse_action("view-fit-toggle", 200).unwrap(), KeyAction::FitToggle);
    }

    #[test]
    fn back_verbs_parse() {
        assert_eq!(parse_action("window-focus-back", 200).unwrap(), KeyAction::FocusBack);
        assert_eq!(parse_action("plane-back", 200).unwrap(), KeyAction::PlaneBack);
        assert_eq!(parse_action("window-jump-recent", 200).unwrap(), KeyAction::JumpRecent);
        assert_eq!(parse_action("window-focus-urgent", 200).unwrap(), KeyAction::FocusUrgent);
    }

    #[test]
    fn output_and_plane_targets_parse() {
        use crate::output_target::OutputTarget;
        assert_eq!(
            parse_action("output-focus:2", 200).unwrap(),
            KeyAction::FocusOutput(OutputTarget::Nth(2))
        );
        assert_eq!(
            parse_action("output-focus:left", 200).unwrap(),
            KeyAction::FocusOutput(OutputTarget::Toward(atlas_layout::Dir::Left))
        );
        assert_eq!(
            parse_action("window-to-output:DP-1", 200).unwrap(),
            KeyAction::WindowToOutput(OutputTarget::Name("DP-1".into()))
        );
        assert!(parse_action("output-focus:0", 200).is_err());
        assert!(parse_action("output-focus:", 200).is_err());
        assert!(parse_action("window-to-output:", 200).is_err());
        assert_eq!(parse_action("window-to-plane:3", 200).unwrap(), KeyAction::WindowToPlane(3));
        assert!(parse_action("window-to-plane:0", 200).is_err());
        assert!(parse_action("window-to-plane:x", 200).is_err());
        assert!(parse_action("window-to-plane:999", 200).is_err());
    }

    #[test]
    fn default_binds_zoom() {
        let c = Config::default();
        assert!(c.binds.iter().any(|b| b.action == KeyAction::ZoomLadder(true)
            && b.pattern.use_mod
            && !b.pattern.shift));
        assert!(c.binds.iter().any(|b| b.action == KeyAction::ZoomLadder(false)
            && b.pattern.use_mod
            && b.pattern.shift));
    }

    #[test]
    fn plane_actions_parse() {
        assert_eq!(parse_action("plane-next", 200).unwrap(), KeyAction::PlaneNext);
        assert_eq!(parse_action("plane-prev", 200).unwrap(), KeyAction::PlanePrev);
        assert_eq!(parse_action("plane-create", 200).unwrap(), KeyAction::PlaneCreate);
        assert_eq!(parse_action("plane-close", 200).unwrap(), KeyAction::PlaneClose);
        assert_eq!(
            parse_action("window-to-plane-next", 200).unwrap(),
            KeyAction::WindowToPlaneNext
        );
        assert_eq!(
            parse_action("window-to-plane-prev", 200).unwrap(),
            KeyAction::WindowToPlanePrev
        );
        assert_eq!(parse_action("plane-switch:2", 200).unwrap(), KeyAction::PlaneSwitch(2));
    }

    #[test]
    fn vt_switch_parses_and_rejects_bad() {
        assert_eq!(parse_action("vt-switch:3", 200).unwrap(), KeyAction::VtSwitch(3));
        assert!(parse_action("vt-switch:0", 200).is_err()); // 1-based
        assert!(parse_action("vt-switch:x", 200).is_err());
    }

    #[test]
    fn plane_switch_rejects_bad_index() {
        assert!(parse_action("plane-switch:0", 200).is_err()); // 1-based
        assert!(parse_action("plane-switch:x", 200).is_err());
    }

    #[test]
    fn plane_number_verbs_word_errors_the_same() {
        let max = crate::state::MAX_PLANES;
        for verb in ["plane-switch", "window-to-plane", "group-to-plane"] {
            let zero = parse_action(&format!("{verb}:0"), 200).unwrap_err();
            assert_eq!(zero, format!("{verb}: planes are 1-based (use {verb}:1 …)"));
            let big = parse_action(&format!("{verb}:999"), 200).unwrap_err();
            assert_eq!(big, format!("{verb}: max plane is {max} (got 999)"));
        }
    }

    #[test]
    fn plane_switch_rejects_oversized_index() {
        // A runaway index (typo / fat-fingered atlasctl) must not be
        // accepted — ensure_plane would otherwise loop creating planes (#2).
        assert!(parse_action("plane-switch:5", 200).is_ok());
        let err = parse_action("plane-switch:99999999", 200).unwrap_err();
        assert!(err.contains("max plane"), "got: {err}");
    }

    #[test]
    fn rule_plane_rejects_oversized() {
        let cfg = r#"
            rules {
                rule {
                    match app-id="x"
                    plane 99999999
                }
            }
        "#;
        let err = Config::parse(cfg).unwrap_err();
        assert!(err.contains("max plane"), "got: {err}");
    }

    #[test]
    fn default_has_planes_submap_and_quick_binds() {
        let c = Config::default();
        assert!(c.binds.iter().any(|b| b.action == KeyAction::Submap("planes".into())));
        assert!(c.binds.iter().any(|b| b.action == KeyAction::PlaneNext));
        let binds = &c.submap("planes").expect("planes submap exists").binds;
        assert!(binds.iter().any(|b| b.action == KeyAction::PlaneCreate));
    }

    #[test]
    fn tag_actions_parse() {
        assert_eq!(
            parse_action("window-tag-toggle:work", 200).unwrap(),
            KeyAction::TagToggle("work".into())
        );
        assert_eq!(
            parse_action("window-tag-add:chat", 200).unwrap(),
            KeyAction::TagAdd("chat".into())
        );
        assert_eq!(
            parse_action("window-tag-remove:chat", 200).unwrap(),
            KeyAction::TagRemove("chat".into())
        );
        assert_eq!(parse_action("window-tag-clear", 200).unwrap(), KeyAction::TagClear);
    }

    #[test]
    fn tag_name_is_trimmed_and_nonempty() {
        assert_eq!(
            parse_action("window-tag-toggle:  work  ", 200).unwrap(),
            KeyAction::TagToggle("work".into())
        );
        assert!(parse_action("window-tag-toggle:", 200).is_err());
        assert!(parse_action("window-tag-toggle:   ", 200).is_err());
    }

    #[test]
    fn gather_actions_parse() {
        assert_eq!(
            parse_action("gather-toggle:work", 200).unwrap(),
            KeyAction::GatherToggle("work".into())
        );
        assert_eq!(parse_action("gather-dismiss", 200).unwrap(), KeyAction::GatherDismiss);
        assert_eq!(
            parse_action("gather-toggle:  x ", 200).unwrap(),
            KeyAction::GatherToggle("x".into())
        );
        assert!(parse_action("gather-toggle:", 200).is_err());
    }

    #[test]
    fn summon_actions_parse() {
        assert_eq!(
            parse_action("summon-toggle:comms", 200).unwrap(),
            KeyAction::SummonToggle("comms".into())
        );
        assert_eq!(parse_action("summon-dismiss", 200).unwrap(), KeyAction::SummonDismiss);
        assert!(parse_action("summon-toggle:", 200).is_err());
    }

    #[test]
    fn overview_action_parses() {
        assert_eq!(parse_action("overview-toggle", 200).unwrap(), KeyAction::OverviewToggle);
    }

    #[test]
    fn parse_action_anchor_verbs() {
        assert_eq!(
            parse_action("anchor-set:mail", 200).unwrap(),
            KeyAction::AnchorSet("mail".into())
        );
        assert_eq!(
            parse_action("anchor-jump:  mail ", 200).unwrap(),
            KeyAction::AnchorJump("mail".into())
        );
        assert_eq!(
            parse_action("anchor-clear:mail", 200).unwrap(),
            KeyAction::AnchorClear("mail".into())
        );
        assert!(parse_action("anchor-set:", 200).is_err());
        assert!(parse_action("anchor-jump:   ", 200).is_err());
    }

    #[test]
    fn rules_parse_into_config() {
        let c = Config::parse(
            r#"
            rules {
                rule {
                    match app-id="^firefox$" title="Private"
                    plane 2
                    tag "web"
                    tag "work"
                    float #true
                    size 480 270
                    open-as-tab #false
                }
            }
            "#,
        )
        .unwrap();
        assert_eq!(c.rules.len(), 1);
        let r = &c.rules[0];
        assert_eq!(r.matcher.app_id.as_ref().map(|re| re.as_str()), Some("^firefox$"));
        assert_eq!(r.matcher.title.as_ref().map(|re| re.as_str()), Some("Private"));
        assert_eq!(r.actions.plane, Some(2));
        assert_eq!(r.actions.tags, vec!["web".to_string(), "work".to_string()]);
        assert_eq!(r.actions.float, Some(true));
        assert_eq!(r.actions.size, Some((480, 270)));
        assert_eq!(r.actions.open_as_tab, Some(false));
    }

    #[test]
    fn rule_without_match_is_error() {
        assert!(Config::parse("rules { rule { plane 2 } }").is_err());
    }

    #[test]
    fn rule_match_without_fields_is_error() {
        assert!(Config::parse("rules { rule { match { } plane 2 } }").is_err());
    }

    #[test]
    fn rule_bad_regex_is_error() {
        assert!(Config::parse(r#"rules { rule { match app-id="(" } }"#).is_err());
    }

    #[test]
    fn rule_unknown_action_is_error() {
        let cfg = r#"
            rules {
                rule {
                    match app-id="x"
                    wobble 3
                }
            }
        "#;
        let err = Config::parse(cfg).unwrap_err();
        assert!(err.contains("unknown action"), "got: {err}");
    }

    #[test]
    fn default_config_has_no_active_rules() {
        assert!(Config::default().rules.is_empty());
    }

    #[test]
    fn submap_actions_parse_and_bad_ones_error() {
        assert_eq!(
            parse_action("submap-enter:resize", 200).unwrap(),
            KeyAction::Submap("resize".into())
        );
        assert_eq!(parse_action("submap-exit", 200).unwrap(), KeyAction::SubmapExit);
        assert!(parse_action("submap-enter:", 200).is_err());
        // entering an undefined submap is a config error at parse time
        assert!(Config::parse(r#"binds { "Mod+z" "submap-enter:ghost" }"#).is_err());
    }

    #[test]
    fn rule_size_with_one_arg_is_error() {
        let cfg = r#"
            rules {
                rule {
                    match app-id="x"
                    size 480
                }
            }
        "#;
        let err = Config::parse(cfg).unwrap_err();
        assert!(err.contains("two values"), "got: {err}");
    }

    #[test]
    fn rule_with_two_match_nodes_is_error() {
        let cfg = r#"
            rules {
                rule {
                    match app-id="firefox"
                    match title="Private"
                    plane 2
                }
            }
        "#;
        let err = Config::parse(cfg).unwrap_err();
        assert!(err.contains("at most one match"), "got: {err}");
    }

    #[test]
    fn multiple_rules_in_one_block_all_parse() {
        let cfg = r#"
            rules {
                rule {
                    match app-id="a"
                    plane 2
                }
                rule {
                    match title="b"
                    tag "x"
                }
            }
        "#;
        let c = Config::parse(cfg).unwrap();
        assert_eq!(c.rules.len(), 2);
        assert_eq!(c.rules[0].actions.plane, Some(2));
        assert_eq!(c.rules[1].actions.tags, vec!["x".to_string()]);
    }

    #[test]
    fn anchors_parse_into_config() {
        let c = Config::parse(
            r#"
            anchors {
                "mail" x=4000 y=0
                "code" x=0    y=-12
            }
            "#,
        )
        .unwrap();
        assert_eq!(
            c.anchors,
            vec![
                ("mail".to_string(), atlas_layout::Point { x: 4000, y: 0 }),
                ("code".to_string(), atlas_layout::Point { x: 0, y: -12 }),
            ]
        );
    }

    #[test]
    fn anchor_missing_coord_is_error() {
        let err = Config::parse(r#"anchors { "mail" x=4000 }"#).unwrap_err();
        assert!(err.contains("missing y"), "got: {err}");
    }

    #[test]
    fn anchor_noninteger_coord_is_error() {
        assert!(Config::parse(r#"anchors { "mail" x="nope" y=0 }"#).is_err());
    }

    #[test]
    fn anchor_duplicate_name_is_error() {
        let err = Config::parse(
            r#"
            anchors {
                "mail" x=1 y=2
                "mail" x=3 y=4
            }
            "#,
        )
        .unwrap_err();
        assert!(err.contains("duplicate"), "got: {err}");
    }

    #[test]
    fn anchor_bare_arg_is_error() {
        let err = Config::parse(r#"anchors { "mail" 4000 0 }"#).unwrap_err();
        assert!(err.contains("bare argument"), "got: {err}");
    }

    #[test]
    fn anchor_unknown_key_is_error() {
        let err = Config::parse(r#"anchors { "mail" x=1 y=2 z=3 }"#).unwrap_err();
        assert!(err.contains("unknown key"), "got: {err}");
    }

    #[test]
    fn default_config_has_no_active_anchors() {
        assert!(Config::default().anchors.is_empty());
    }
}
