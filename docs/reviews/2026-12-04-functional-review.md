# Functional & product review — 2026-12-04 (master @ ad6e680)

One reviewer agent, read-only, with no builds. Scope: what atlaswm does for
its daily user and what it should do better or additionally: UX, protocol
coverage, prior art. **Not** a bug hunt. Companion to
[`2026-12-04-technical-review.md`](2026-12-04-technical-review.md). IDs: new
prefix `FUNC-`.

**Spot-checked by hand (2026-12-04):** FUNC-01 is ✅. `drm/mod.rs:806` takes the
preferred mode. `session.log` shows `1920x1080@60` on both HDMI-A-1 and DP-1.
Each connector lists 8 × 1920x1080 modes. The panels are AOC 24G2W1G4
(144 Hz). The claim that the system portal is xdpw **0.9.0**, not the 0.8.2
`CLAUDE.md` states (FUNC-10), is **not yet re-checked**: the portal wasn't
running.

## Owner decisions (2026-12-04)

These answer the reviewer's "Questions for the owner" section.

- **Plane mirroring is intentional; keep it.** Switching to a plane already
  shown on the other monitor keeps mirroring it. FUNC-05 is rescoped to output
  addressing and window moves only. FUNC-29 ("make mirroring a feature") gains
  weight.
- **Output addressing (FUNC-05): spatial numbering.** `focus-output:N` counts
  left to right, then top to bottom. It also accepts a connector name
  (`DP-1`) and a direction (`left|right|up|down`). The owner's config
  workaround binds get updated at the same time.
- **Refresh rate (FUNC-01): 60 Hz is not deliberate. Add mode selection**
  (`outputs { mode=… }`), validated on a TTY via `scripts/test-drm.sh` before
  relogin. Second in line, after TECH-01.
- **VRR (FUNC-11): wanted, on DP-1** (the gaming monitor), after FUNC-01.
- **Laptop: used daily.** Touchpad basics and gestures (FUNC-09) move up. The
  panel resolution is unknown, so whether fractional scaling is needed stays
  open; check it with `head -1 /sys/class/drm/card*-eDP-1/modes`.
- **Usage style: a mix** of workspace-like planes and pannable canvases. Both
  plane/monitor ergonomics (FUNC-05, FUNC-12) and orientation (FUNC-06) matter.
- **Protocols wanted:**
  - night light (FUNC-24, `wlr-gamma-control`; no smithay helper, so we hand-roll it);
  - keyboard-shortcuts-inhibit for VMs and remote desktop (**FUNC-33**, new);
  - drawing tablet (**FUNC-34**, new, `tablet-v2`).

  A clipboard manager already works via `wlr-data-control`; `ext-data-control`
  is an optional cheap add.
- **`comms` tag:** the owner's live config binds `summon-toggle:comms`, but
  nothing tags windows. Add a window rule in the owner's config (not the repo)
  for Discord, Signal, Slack, Element, Telegram, WhatsApp and kChat. Verify the
  real app-ids first.

## Owner decisions, round 2 (2026-12-04)

- **Keys (FUNC-07).** Binds match the **physical key** by default (sway
  `--to-code`). A keysym resolves to the keycode that carries it on any level
  of the active layout; keysyms not on the keyboard fall back to keysym
  matching. Fix BUG-36/37 in the same pass.
- **Bind shape (FUNC-08).** The proposed layers:
  - `Mod` = navigate (focus hjkl, planes 1..0, recent windows on Tab);
  - `Mod+Shift` = move the thing;
  - `Mod+Ctrl` = camera (pan, zoom);
  - structural and rare operations (eject, splits, groups, marks) go in
    submaps with which-key.
- **Verb names.** Rename to one `noun-verb[:arg]` scheme, **no aliases**: a
  clean break. Migrate the owner's config **and every in-repo caller** in the
  same change (contrib bar scripts send verbs over IPC).
- **Bind extras, all wanted:**
  - prompt verbs (`mark-set`/`mark-jump`/anchors with no argument capture the
    next key);
  - a which-key panel for submaps;
  - `atlasctl query binds`;
  - a `cheatsheet-toggle` overlay.
- **No app defaults.** Launcher, lock and screenshot binds stay in user
  config.
- **Lock.** The owner's `Mod+Shift+x` pointed at a missing `swaylock`. It now
  points at `hyprlock`, applied live. Auto-lock stays off (owner's choice).
- **Mod+Tab (FUNC-12).** A **labels overlay** on recent windows: press a letter
  to jump. Not hold-to-cycle.
- **Orientation (FUNC-06).** The **transient minimap** and **edge hints**.
  **No plane names.** Built, then **removed 2026-12-04 after the TTY test**:
  the owner found both ugly and prefers the zoomed-out overview.
- **Gestures (FUNC-09).** The proposed mapping:
  - 3-finger swipe pans 1:1, with momentum;
  - 4-finger left/right = plane prev/next;
  - 4-finger up/down = overview;
  - 3-finger pinch = zoom around the cursor;
  - 2-finger pinch is forwarded to clients;
  - Mod+scroll becomes a smooth zoom (BUG-33);
  - finger counts are configurable.
- **Activation (FUNC-04).** Hand-off + urgency, as proposed.
- **Tablet (FUNC-34).** Drawing apps with pressure; the tablet maps to the
  **active** monitor (follows focus).
- **BUG-46.** A **configurable** minimum (`layout { min-size 100 }`) that the
  ratio and preset verbs honour like interactive resize. Cells stay ≥ 1 px and
  tab strips never go negative.
- **Night light (FUNC-24).** Later.
- **Order.** FUNC-04 next, on a branch held (unmerged) until the TTY test of
  the current batch passes.

## Status

| ID | Title | Effort | Status |
|---|---|---|---|
| FUNC-01 | Run outputs at their real refresh rate (mode selection) | S | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) |
| FUNC-02 | Visible config errors; validate before applying (closes BUG-20's root) | S–M | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) |
| FUNC-03 | Dialogs, transients, fixed-size windows float | S | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) |
| FUNC-04 | Honour xdg-activation (token-validated) + urgency model | M | ◐ on HELD branch feat/activation-urgency (08699fe, gate green), merge after the batch TTY test; X11 urgency hint + overview tint todo |
| FUNC-05 | Output addressing + window-to-output/plane | S–M | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) (mirroring kept) |
| FUNC-06 | Orientation: minimap OSD, plane names, edge hints | M | ✗ dropped 2026-12-04: built (transient minimap + edge hints), removed after the TTY test, owner prefers the overview |
| FUNC-07 | Physical-key (keycode) binds — before the keybind redesign | S–M | ◐ on local master 2026-12-04, awaiting TTY batch test (physical keys; BUG-36/37 fixed in the same pass) |
| FUNC-08 | Keybind redesign approach + discoverability (which-key, `query binds`) | M | ◐ on local master 2026-12-04, awaiting TTY batch test: verb rename (clean break), prompt verbs, query binds, which-key, cheatsheet, layered defaults; owner config migrated to config-next.kdl |
| FUNC-09 | Touchpad: libinput options, gestures, pointer-gestures | S + M | ◐ on local master 2026-12-04, awaiting TTY batch test (toggles + gestures + client pointer-gestures; pan momentum not done) |
| FUNC-10 | Per-window screen share (portal side likely ready) | M–L | ☐ todo |
| FUNC-11 | VRR (adaptive sync), on demand | M | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) (DP-1, opt-in) |
| FUNC-12 | Focus history: back-and-forth + recent-windows switcher | S / M | ◐ on local master 2026-12-04, awaiting TTY batch test: focus-back/plane-back + window-jump-recent (Mod+Tab labels) |
| FUNC-13 | Idle & power: monitors off, lock before sleep | S / M | ☐ todo |
| FUNC-14 | Mouse direct manipulation: grab-pan, zoom at cursor | S / L | ☐ todo |
| FUNC-15 | Window rules v2 + verb parity (includes spawn-at-anchor) | S each | ☐ todo |
| FUNC-16 | Mental-model coherence: overlapping vocabulary | S | ☐ todo |
| FUNC-17 | *(bold)* "Carry" mode: pick up, travel, drop | M | ☐ idea |
| FUNC-18 | IPC / atlasctl completeness | S each | ☐ todo |
| FUNC-19 | Scratchpad ergonomics: summon-or-spawn | S | ☐ todo |
| FUNC-20 | cursor-shape-v1 + named cursors | S–M | ☐ todo |
| FUNC-21 | Frame pacing: presentation-time, fifo, commit-timing | M | ☐ todo |
| FUNC-22 | Session persistence | M / L | ☐ todo |
| FUNC-23 | Onboarding for a public release | S–M | ☐ todo (docs milestone) |
| FUNC-24 | Night light (`wlr-gamma-control`) | M | ⏸ later (owner decision 2026-12-04); needs a TTY gamma experiment first — smithay has no gamma API |
| FUNC-25 | `wlr-output-management` (kanshi, wdisplays) — laptop docking | M | ☐ todo — revisit (laptop daily) |
| FUNC-26 | `ext-workspace-v1`: planes for generic bars | M | ☐ todo |
| FUNC-27 | Roadmap animations: reflow before close | S–M / M | ☐ todo |
| FUNC-28 | Resize content-lag (roadmap) | ? | ☐ awaiting kitty `resize_debounce_time 0` test |
| FUNC-29 | *(bold)* Mirroring as a feature: second monitor as a live map | S | ☐ idea — more relevant now mirroring is kept |
| FUNC-30 | *(bold)* Semantic zoom labels | S–M | ☐ idea |
| FUNC-31 | *(bold)* Viewport-pinned windows (PiP that follows you) | M | ☐ idea |
| FUNC-32 | *(bold)* Virtual "stage" output for presenting a canvas region | M–L | ☐ idea |
| FUNC-33 | `keyboard-shortcuts-inhibit` (VMs, remote desktop) — added from owner answers | S–M | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) |
| FUNC-34 | `tablet-v2` (drawing tablet) — added from owner answers | M | ◐ on local master 2026-12-04, awaiting TTY batch test (tablet-v2, follows the active output; needs a real tablet) |

---

## Reviewer's report


Scope: what atlaswm does for its one daily user, and what it should do better
or additionally. This is not a bug review. Bug IDs from
`docs/reviews/2026-10-21-repo-review.md` are cited only where a bug is the main
blocker for a UX area. Nothing in the repo was modified and nothing was built
or run. Evidence comes from reading code, the docs, the owner's live config
(`~/.config/atlaswm/config.kdl`), the current `session.log` and `trace.log`,
read-only sysfs/EDID, the smithay checkout at the pinned rev (`840be4e`), the
installed portal binary, and public pages for prior art.

Confidence labels:
- **High**: verified in code, logs or binaries.
- **Med**: verified in code, but the user impact is inferred.
- **Low**: inferred, or the design choice is open.
- **Unverified**: an absence I did not grep for, or a third-party behaviour I did not test.

---

## Executive summary

atlaswm's core is strong and coherent: the plane/viewport model, the
`sync_layout` choke point, and live borrows (gather/summon) work. The largest
remaining gaps are in four other places:

1. **The hardware is under-driven.** Both monitors are 144 Hz panels: the EDID
   range is 48–144 Hz and the kernel exposes 8 distinct 1920x1080 modes per
   connector. atlaswm always picks the EDID *preferred* mode, and `session.log`
   shows `1920x1080@60` on both outputs. Every pan, zoom and animation, and
   every PoE2 frame, runs at 60 Hz. This is the cheapest, highest-impact fix in
   the report.
2. **The compositor is silent when things go wrong or need attention.**
   - A config typo keeps the last-good config without any visible notice (log only).
   - `xdg-activation` is advertised but every request is dropped. Clicking a
     Discord link does not bring Firefox forward, even when Firefox is on
     another plane, and nothing is marked urgent.
   - Dialogs and file pickers tile as new columns and reflow your layout.
3. **Orientation and multi-monitor addressing are weak for the way the owner
   actually works.** The owner navigates mostly by plane number (the trace
   shows `plane-switch:N` dominating). Several sharp edges follow:
   - Switching to a plane already shown on the other monitor *mirrors* it.
   - `focus-output:N` numbers monitors by bring-up order. The owner's config
     works around this with swapped numbers, which will break on replug.
   - Planes cannot be named. The `Plane.name` field exists but nothing sets it.
   - Nothing shows where you are on a plane.
4. **The keyboard layer is azerty-hostile at the root.** Binds match keysyms,
   so the digit row is `ampersand`/`eacute`/… The owner's config carries 12
   azerty-specific keysym binds and 44 lines of mark-submap boilerplate.
   Physical-key (keycode) binds and prompt-style mark verbs should come
   *before* the roadmap keybind redesign, otherwise the redesign has to work
   around them.

**Correction to `CLAUDE.md` (high confidence).** Per-window screen share no
longer waits on the portal. The installed portal is xdg-desktop-portal-wlr
**0.9.0**, not 0.8.2, and its binary links the
`ext_image_copy_capture`, `ext_foreign_toplevel_list` and
`ext_foreign_toplevel_image_capture_source` interfaces. smithay master (the
current pin) ships server-side helpers for all three. The remaining work is
compositor-only.

### Top 5 to do next

| # | ID | What | Effort |
|---|---|---|---|
| 1 | FUNC-01 | Output `mode` config (run the 144 Hz panels at 144 Hz); TTY-test first | S |
| 2 | FUNC-02 | Visible config-error feedback: on-screen banner, IPC `config error` event, `atlasctl check-config`, and xkb validation at reload (closes the BUG-20 root cause) | S–M |
| 3 | FUNC-03 | Float dialogs, transients and fixed-size windows by default (Wayland parent / xdg-dialog / X11 window type) | S |
| 4 | FUNC-05 | Dual-monitor plane semantics: a policy for switching to a plane that is visible elsewhere, spatial or named `focus-output`, `window-to-output` | S–M |
| 5 | FUNC-04 | Honour `xdg-activation` for valid tokens (switch plane or output, then scroll into view); otherwise mark the window urgent (border colour, IPC event, `focus-urgent`) | M |

Next tier: FUNC-07 (keycode binds), FUNC-06 (minimap OSD and plane names),
FUNC-09 (touchpad basics and gestures for the laptop), FUNC-10 (per-window
share, now unblocked), FUNC-11 (VRR, after FUNC-01).

---

## Ranked findings

### FUNC-01: Run outputs at their real refresh rate (mode selection)

- **Problem.** Both monitors run at 60 Hz although they are 144 Hz gaming
  panels. Everything the user sees is affected: pan/zoom easing, the 150 ms
  animations, cursor motion, and PoE2. This compositor's identity is smooth
  spatial motion, so 60 Hz undercuts it.
- **Evidence (high):**
  - `backend/drm/mod.rs:805-812` picks `ModeTypeFlags::PREFERRED`, else the
    first listed mode. There is no override.
  - The config `outputs` node accepts only `x`, `y`, `plane`, `transform` and
    `scale` (`config.rs:1248-1321`).
  - `session.log` shows `HDMI-A-1 … mode=1920x1080@60` and
    `DP-1 … mode=1920x1080@60`.
  - The EDID of both connectors is an AOC 24G2W1G4. Its range-limits
    descriptor (tag `0xFD`) gives 48–144 Hz vertical. The preferred DTD is
    1080p60 (148.5 MHz pixel clock).
  - `/sys/class/drm/card1-{DP-1,HDMI-A-1}/modes` lists 8 distinct
    `1920x1080` entries each.
- **Approach (simplest first):**
  1. Add `outputs { "DP-1" mode="1920x1080@144" }`. Match on size plus the
     rounded `vrefresh`. If nothing matches, fall back to preferred and log a
     warning (surface the warning through the FUNC-02 banner).
  2. Report the active mode and refresh in a new `atlasctl query outputs`
     (FUNC-18).
  3. Optional, and only after daily use: a keyword `mode="max-refresh"`
     (preferred resolution at the highest refresh), and possibly make it the
     default. Ask first. Some panels misbehave at their top mode.

  Frame pacing already derives from the mode refresh (`drm/mod.rs:1454`), so
  nothing else needs to change. Apply the mode at bring-up and replug only; a
  live-reload modeset can come later.
- **Effort** S. **Impact** high. **Confidence** high (code, log and EDID), but
  I have not tested that NVIDIA modesets cleanly at 144 Hz on both connectors.
- **Dependencies:** none in code.
  - Validate on a TTY via `scripts/test-drm.sh` (GPU-path rule).
  - HDMI 1080p144 needs about 330 MHz; the EDID max pixel clock is 330 MHz,
    so it should fit. If HDMI misbehaves, keep that monitor at 120 Hz.

### FUNC-02: Make config errors visible, and validate before applying

- **Problem.**
  - A typo in `config.kdl` silently keeps the previous config. The user thinks
    their new bind or rule is live, and it is not.
  - The parser is strict (good: unknown keys, verbs and keys are errors), but
    a single bad line rejects the whole file.
  - Worse, a *bad XKB layout parses fine*, survives reload, and panics at the
    next login (BUG-20).
- **Evidence (high):**
  - `maybe_reload_config` (`state.rs:3383-3409`) only calls
    `tracing::error!` and writes to the trace.
  - The IPC `Config` event carries only `change: "reloaded"`
    (`atlas-ipc/src/lib.rs:84-87`).
  - `atlasctl` has no validate verb (`atlasctl/src/main.rs`).
- **Approach:**
  - (a) On a parse error, show a small banner on the active output for about
    8 s, or until the next good reload: "config error: line N: …". Reuse the
    fontdue `text.rs` and label-badge pipeline (`render.rs:83-170`), which
    already draws text badges.
  - (b) Emit `{"event":"config","change":"error","message":…}` so the bar can
    show a persistent red dot.
  - (c) Add `atlasctl check-config [path]`, which runs `Config::parse`
    locally. The parser is pure, so no IPC is needed. This lets an editor hook
    or `pre-commit` validate before the save is picked up.
  - (d) In `parse`/`apply_config`, compile the xkb keymap (`xkb::Keymap::new_from_names`)
    and reject on failure. This closes BUG-20 at the root instead of at login.
  - Niri has the same banner and `niri validate`; driftwm has
    `--check-config`; halley has `config verify`.
- **Effort** S–M. **Impact** high. **Confidence** high.
- **Dependencies:** none. BUG-57 (reload edge cases) is adjacent.

### FUNC-03: Dialogs, transients and fixed-size windows should float

- **Problem.** File pickers, "Save as…", GTK and Qt dialogs, Steam and launcher
  popups, and X11 splash screens all tile as a *new column*. That shifts the
  layout and scrolls the view. When the dialog closes, everything reflows back.
  This happens many times a day.
- **Evidence (high).** There are no `parent()`, `window_type` or `transient`
  checks anywhere in `handlers/` or `state.rs`.
  - Wayland: `new_toplevel` parks the window with `next_insert`
    (`xdg_shell.rs:27-38`).
  - X11: `map_window_request` always passes `InsertMode::Column`
    (`xwayland.rs:183-198`).
  - smithay at the pin offers `ToplevelSurface::parent()`, `xdg_dialog_v1`
    (`shell/xdg/dialog.rs`), and on X11 `window_type()`,
    `is_transient_for()`, `min_size()` and `max_size()`
    (`xwm/surface.rs:1129-1460`).
- **Approach.** In `map_window`, before the rules, compute an implicit
  `float = true` when any of these hold:
  - the xdg toplevel has a parent, or xdg-dialog marks it modal;
  - `min_size == max_size` (non-zero);
  - X11: window type is Dialog, Splash, Utility or Toolbar, or the window is
    `transient_for`.

  Center the float over its parent if the parent is visible, else in the
  viewport. Window rules still override, either way: `float #false`. Expose a
  matcher `is-dialog` for rules (FUNC-15). Niri and sway both do this
  (sway: `for_window [window_role="dialog"]`; niri floats dialogs by default
  since 25.01).
- **Effort** S. **Impact** high. **Confidence** high on absence; medium on how
  much each app actually sets a parent (most GTK/Qt dialogs do).
- **Dependencies:** none. Adding the `xdg_dialog_v1` global is a one-liner with
  `delegate_dispatch2`.

### FUNC-04: Honour xdg-activation (with token validation) and add an urgency model

- **Problem.**
  - On an infinite canvas with several planes, "the app I just asked for is
    somewhere else" is the norm. Clicking a link in Discord, kitty or Element
    opens a Firefox tab, but the Firefox window stays wherever it lives,
    possibly on another plane.
  - Notification actions from dunst can't raise their app.
  - Nothing tells you a window wants attention: the kitty bell, a Discord
    mention, a finished build.
- **Evidence (high).** `handlers/activation.rs:19-26` is a no-op that logs
  "focus stealing is disabled". `system_bell.rs:9` says an urgent mark "can
  hang off later". There is no urgency state, border colour or IPC event.
- **Approach.** Don't conflate two cases:
  - **Valid hand-off.** The token was created by the client that held keyboard
    focus, carries its latest input serial (smithay `XdgActivationTokenData`
    has `serial` and `surface`), and is younger than about 10 s. In that case
    activate:
    - If the window is on a plane shown by some output, focus that output.
    - Otherwise `switch_plane` on the active output.
    - Then `focus_window` and `scroll_to_focus`.

    Niri, sway and KWin all use this policy. It is not focus stealing; the
    user initiated it.
  - **Anything else** (an invalid or stale token, a bell, X11
    `WM_HINTS.UrgencyHint`): mark the window *urgent*.
    - Add `appearance { border-urgent "#f7768e" }`.
    - Emit an IPC `window urgent-on/off` event so the bar can badge the plane.
    - Tint the cell in the overview.
    - Add a verb `focus-urgent` (jump to the oldest urgent window, across planes).
    - Clear the mark on focus.
  - Bonus: give `spawn:` children an `XDG_ACTIVATION_TOKEN` so slow-starting
    apps launched from binds open focused even if the user switched planes in
    between. Today `unmapped` already captures the spawn plane, so this is
    optional.
- **Effort** M. **Impact** high. **Confidence** high on the gap; medium on the
  exact token-validity rules (check smithay's token data fields when
  implementing).
- **Dependencies:** BUG-43 (windows leaving the Space keep `Activated`) should
  be fixed alongside, so activation state stays truthful.

### FUNC-05: Dual-monitor plane semantics and output addressing

- **Problem.** The owner works workspace-style. The trace for the current
  session is mostly `PlaneSwitch(N)`, plus `Maximize` and `WidthSet`, with no
  pans (one short session, so a low-confidence sample). Three dual-monitor
  sharp edges follow:
  1. **Switching to a plane already visible on the other monitor mirrors it.**
     `switch_plane` (`state.rs:1488-1514`) just sets
     `outputs[active].attached = id`. With DP-1 on plane 1 and HDMI on plane 2,
     pressing `plane-switch:2` on DP-1 makes both monitors show plane 2: two
     cameras, one focus. Sway/i3 would focus the other monitor; xmonad
     `greedyView` and Hyprland would swap.
  2. **`focus-output:N` numbers outputs by `self.outputs` vector order**, which
     is bring-up and hotplug order (`state.rs:1538-1545`), not position.
     `session.log` brings up HDMI-A-1 first, so "screen 1" is the right-hand
     monitor. The owner's config works around this:
     `"Mod+Shift+ampersand" "focus-output:2"  // Shift+& (1) -> screen 2`.
     After a replug the vector order can change and these binds silently swap.
  3. There is no keyboard way to send a window to the other monitor.
     `window-to-plane-next/prev` follows pool order, not monitors, and
     `window-to-plane:<n>` doesn't exist (`group-to-plane:<n>` does;
     `config.rs:1739-1755`).
- **Approach:**
  - Number outputs spatially: sort by global x, then y. Also accept
    `focus-output:DP-1` and `focus-output:left|right|up|down`.
  - Add `plane-switch-visible "focus" | "swap" | "mirror"`. Default `focus`
    is the least surprising for workspace muscle memory. **Ask the owner** —
    mirroring may be intended (see FUNC-29, which makes mirroring useful).
  - Add `window-to-output:<dir|name|n>`, which moves the window to the plane
    shown on that output and inserts it in that output's view, and the missing
    `window-to-plane:<n>`.
  - Optionally add `warp-pointer-on-output-focus #true`. Unverified whether the
    next tiny mouse nudge flips `active_output` back today; if it does, warping
    fixes that.
- **Effort** S–M. **Impact** high (daily). **Confidence:**
  - high on (2) and (3);
  - medium-high on (1) from code reading. I did not watch it happen, but the
    code comments acknowledge "a non-active output mirroring the closed plane"
    (`state.rs:89`).
- **Dependencies:** SMELL-D (the active-plane transition is open-coded in 5
  places). Do the `activate_output`/`set_active_plane` refactor first, or this
  adds a sixth place. BUG-26 (summon not dismissed on unplug) sits on the same
  path.

### FUNC-06: Orientation — a transient minimap OSD, plane names and edge hints

- **Problem.** "Where am I, and where are my windows?" is *the* infinite-canvas
  UX problem. Today the aids are:
  - zooming out (the ladder, fit, the overview);
  - the jump-to-window labels;
  - the bar's plane number.

  Nothing tells you, during normal work, that there are three windows off to
  the right or that you are on "comms". Planes are anonymous numbers. The
  owner's usage pattern (plane numbers, rare pans) may partly be a
  *consequence* of this. That is an inference, low confidence.
- **Evidence (high):**
  - `Plane.name: Option<String>` (`state.rs:150`) is never assigned. Every
    `query planes` returns `name: null`, and no verb or config sets it.
  - No minimap, off-screen indicator or position OSD exists in `render.rs` or
    the DRM render path.
  - The overview cells are unlabelled.
- **Approach (incremental):**
  1. **Plane names.**
     - Config: `planes { 1 name="web"; 2 name="comms" }`.
     - Verb `plane-name:<text>`, also via IPC.
     - Show the name in `PlaneInfo`, in the overview cell corner, and in a
       brief OSD on plane switch (reusing the FUNC-02 text path).
  2. **Transient minimap.**
     - When the view changes (pan, zoom, anchor/mark jump, group-next, plane
       switch), draw a small corner box for about 1 s:
       - the plane bounding box (`overview::plane_bbox`);
       - every window as a solid rectangle (focused one in accent, urgent ones
         in red);
       - the current viewport outline, plus other outputs' viewports when they
         show the same plane.
     - It uses only `SolidColorBuffer` elements plus the existing overview
       scale math, with no client buffers involved.
     - Add `minimap-toggle` for a pinned mode, and
       `minimap { position size timeout-ms }`.
     - PaperWM shows a similar minimap while switching; driftwm has an
       external "Driftmap".
  3. Optional **edge chips** (halley calls them "Bearings"): small arrows with
     counts at screen edges pointing to off-screen windows or clusters. Later,
     use `xdg-toplevel-icon` app icons in the chips and minimap.
- **Effort** M (S for plane names alone). **Impact** high. **Confidence:**
  high on the gap; medium that the minimap is the right first aid. Plane names
  are a safe bet regardless.
- **Dependencies:** FUNC-02's text-overlay helper (shared). The minimap must
  respect the BUG-25 lesson: one geometry source for render and hit-test.

### FUNC-07: Physical-key (keycode) binds — prerequisite to the keybind redesign

- **Problem.** On azerty the digit row produces `ampersand`, `eacute`, … The
  owner had to write 12 keysym-named binds (`Mod+ampersand` … `Mod+agrave`,
  `Mod+Shift+ampersand`). Every punctuation default (`Mod+semicolon`,
  `Mod+comma`) is layout-fragile; `CLAUDE.md` already notes this. A public
  user on qwertz or dvorak hits the same wall.
- **Evidence (high).** The bind lookup uses
  `raw_latin_sym_or_raw_current_sym()` (`input.rs:646-648`). That fixes
  letters, not digits or punctuation. `parse_key_pattern` resolves names with
  `keysym_from_name` only (`config.rs:1665`). The owner's config has the
  workaround block.
- **Approach.** Use sway's `--to-code` semantics, which is the simplest
  long-lasting fix. At config load, build a `keysym → keycode` table from the
  *active* keymap by scanning every keycode and level. Resolve each bind's
  keysym to the keycode that produces it *on any level*, then match presses by
  keycode. `Mod+1` then means "the key that has 1 on it", which on azerty is
  the `&/1` key.
  - Keep keysym matching as the fallback for keys that aren't in the keymap.
  - Also accept explicit `code:10` for exotic cases.
  - Rebuild the table when the xkb layout changes.
  - This makes `Mod+1..0` plane binds and `Mod+Shift+1..0` window-to-plane
    binds viable as *defaults*.
- **Effort** S–M. **Impact** high (azerty owner, future users).
  **Confidence** high on value; medium on edge cases (a keysym on two keys:
  prefer level 1 over level 2, then the lowest keycode).
- **Dependencies:** none. Do it before FUNC-08. BUG-36 (`Super+h` shadowed by
  `Mod+h`) and BUG-37 (uppercase collapse) live in the same matcher and are
  natural to fix in the same pass.

### FUNC-08: Keybind redesign (roadmap) — how I'd approach it, plus discoverability

- **Problem.**
  - The defaults are coherent-ish but costly: 4-modifier chords
    (`Mod+Ctrl+Shift+hjkl` = eject).
  - `Mod+Tab` = `tab-next`, where most users expect recent windows or the
    overview. The owner rebound both Tab keys.
  - There are no defaults for launcher, lock, screenshot, jump-to-window or
    overview.
  - Submaps are invisible except for a waybar name label.
  - The owner's mark setup is 44 lines of `mark-set:x` / `mark-jump:x`
    boilerplate.
- **Evidence (high):**
  - `config-reference.md` default binds.
  - The owner's config (Tab rebound to `fit-toggle`/`overview-toggle`, arrows
    rebound for planes, two 20-entry mark submaps).
  - `contrib/waybar/atlas-submap` shows only the name.
  - Verb naming is inconsistent (`config.rs:1680-1840`):
    - `toggle-tabs`/`toggle-float` vs `fit-toggle`/`overview-toggle`/`tag-toggle:`;
    - `cycle-width` (presets) vs `width-cycle:<list>` (custom), two
      near-duplicates;
    - `fullscreen` (no "toggle");
    - `spawn-column` spawns *the terminal* (the name doesn't say so);
    - `eject-*` is documented as "force" in the README.
- **Approach (order matters):**
  1. **Naming pass.** Adopt `noun-verb[:arg]` consistently:
     `window-float-toggle`, `column-width-cycle[:list]`, `view-pan-left`,
     `view-zoom-out`, `plane-switch:N`, `output-focus:left`, `mark-jump`, …
     Accept old names as aliases forever (cheap: two match arms). Optionally
     print a one-time "deprecated name" notice through the FUNC-02 banner.
  2. **Prompt verbs.** `mark-set`, `mark-jump`, `anchor-set` and `anchor-jump`
     *without* an argument capture the next key as the name, vim-style. Reuse
     the label-mode key capture in the key filter (`input.rs:660-700`). The
     owner's 44 lines become 2 binds.
  3. **Discoverability.**
     - Add `atlasctl query binds`: the resolved table, including submaps and
       the resolved Mod. Any bar, rofi or wofi can then render a cheatsheet.
     - Add a **which-key panel**: entering a submap shows its binds as a small
       text panel (same text path as FUNC-02).
     - Add an optional `cheatsheet-toggle` for the root map. Niri shows an
       "Important Hotkeys" overlay on first start; halley has a "basics card".
  4. **Then the redesign.** Suggested shape, with FUNC-07 keycode binds
     making digits usable:
     - **Mod** = navigate (focus hjkl, planes `1..0`, MRU on Tab via FUNC-12).
     - **Mod+Shift** = move the thing (window hjkl, window-to-plane `1..0`).
     - **Mod+Ctrl** = camera (pan hjkl, zoom).
     - Rare or structural operations (eject, splits, groups/clusters, marks)
       go in submaps with which-key.
     - Ship launcher, lock and screenshot defaults with graceful fallbacks
       (`spawn:fuzzel || wofi --show drun`).
- **Effort** M overall (S per step). **Impact** medium-high. **Confidence**
  medium. This is design; the owner should drive the final shape.
- **Dependencies:** FUNC-07 first; FUNC-02's text overlay for which-key;
  FUNC-12 for a Tab meaning.

### FUNC-09: Touchpad — basic libinput options, gestures, and pointer-gestures for clients

- **Problem.** On the laptop, the trackpad is the main pointer:
  - There is **no tap-to-click, natural scroll, or disable-while-typing**
    config. libinput defaults tap to off.
  - Three- and four-finger swipes and pinches do nothing. On an infinite
    canvas that is the most natural navigation (driftwm is built around it).
  - Two-finger scroll with Mod held runs the *whole* zoom ladder per event
    (BUG-33). The touchpad cannot even zoom sensibly.
  - Clients don't get pinch either (Firefox pinch-zoom, image viewers).
- **Evidence (high):**
  - The touchpad config block has only `accel-speed` and `accel-profile`
    (`config.rs:855-874`). A test asserts `tap-to-click` is a parse error
    (`config.rs:2476`).
  - Libinput `GestureSwipe*`/`GesturePinch*` input events fall into
    `_ => {}` (`input.rs:1271`).
  - `grabs.rs:182-231` forwards gesture calls, but no `PointerGesturesState`
    global exists.
  - Touch*screen* two-finger pan and pinch *does* exist
    (`input.rs:346-416`), so the canvas math is there.
- **Approach:**
  1. **Libinput options** (S): `touchpad { tap #true natural-scroll #true dwt
     #true scroll-factor 1.0 click-method "clickfinger" }`, applied in
     `DeviceAdded` next to the existing accel plumbing (`drm/mod.rs:1041-1067`).
  2. **Compositor gestures** (M):
     - 3-finger swipe pans 1:1, with optional momentum.
     - 4-finger horizontal swipe = plane next/prev.
     - 4-finger vertical swipe or pinch = overview/fit.
     - 3-finger pinch = continuous zoom around the cursor (`zoom_set_around`
       exists, `viewport.rs:265`).
     - Make finger counts configurable.
  3. **Client gestures.** Add the `pointer-gestures` global so 2-finger pinch
     reaches clients.
  4. Fix BUG-33 by accumulating finger-source scroll deltas, or by making
     Mod+finger-scroll a continuous zoom.
- **Effort** S (1) + M (2–4). **Impact** high on the laptop, none on the
  desktop. **Confidence** high on the gaps. How much the laptop is used is
  **unknown — ask**.
- **Dependencies:** BUG-33; BUG-59 (touch pan sub-pixel loss) shares the pan
  math.

### FUNC-10: Per-window screen share (roadmap) — the portal side is ready now

- **Problem.**
  - Meet and Discord can share only whole monitors.
  - There is no way to hide sensitive windows (password manager, DMs) from a
    monitor share.
  - Nothing indicates "you are live".
- **Evidence (high).**
  - **Correction:** the installed portal is xdpw **0.9.0** (via
    `/run/current-system/sw/share/xdg-desktop-portal/portals/wlr.portal`). Its
    binary contains the `ext_image_copy_capture_*`,
    `ext_foreign_toplevel_list_v1` and
    `ext_foreign_toplevel_image_capture_source_manager_v1` interfaces.
    Canonical's Mir docs state xdpw ≥ 0.8.2 does toplevel capture. They note a
    bug: resizing the source window can stop the cast (xdpw PR #340).
  - smithay at the pin has `image_capture_source` (output and toplevel
    sources), `image_copy_capture`, and `foreign_toplevel_list`.
  - atlaswm has only the hand-written `zwlr_screencopy` (`screencopy.rs`).
    `CLAUDE.md`'s "xdpw 0.8.2 is wlr-screencopy/output-only" is outdated.
- **Approach:**
  1. Add `ext-foreign-toplevel-list` (S). It also unlocks generic
     window-switcher clients.
  2. Add `ext-image-copy-capture` with output sources (reuse the screencopy
     render path) and toplevel sources. For toplevels, render one window's
     surface tree offscreen into the client buffer.
     - Infinite-canvas bonus: a shared window keeps streaming even when panned
       away or on another plane.
     - That requires sending frame callbacks to *captured* windows regardless
       of visibility, which interacts with render scheduling and PERF-17.
  3. Configure the xdpw chooser to list windows (`chooser_type=dmenu` with
     wofi; slurp picks outputs only).
  4. Add a rule action `block-out-from-screencast #true`, which paints solid
     over matching windows *in capture frames only*. Niri has this.
  5. Add an IPC `screencast {active, target}` event so the bar can show a red
     dot.

  Keep `zwlr_screencopy` for grim and wf-recorder.
- **Effort** M–L. **Impact** medium-high (Meet and Discord are daily).
  **Confidence** high on readiness; medium on effort (offscreen render on the
  NVIDIA path: TTY-test).
- **Dependencies:** PERF-16 (sharing one monitor renders every monitor),
  BUG-53 (capture after unplug), PERF-17 (frame-callback targeting).

### FUNC-11: VRR (adaptive sync), on demand

- **Problem.** PoE2's frame rate fluctuates. With VRR, the panel follows the
  game (48–144 Hz on these monitors) instead of judder or tearing at a fixed
  rate.
- **Evidence:**
  - Smithay has `DrmSurface::vrr_supported` and `use_vrr`
    (`backend/drm/surface/mod.rs:313-338` at the pin). High confidence.
  - atlaswm has no `vrr` symbols. High confidence.
  - EDID range 48–144 Hz. High confidence.
  - NVIDIA VRR via the `VRR_ENABLED` atomic property on Wayland is
    **unverified** on this driver. NVIDIA supports Adaptive-Sync over
    DisplayPort, not FreeSync-over-HDMI, so expect DP-1 only.
- **Approach.** Add `outputs { "DP-1" vrr="on-demand" }`. Enable VRR only while
  a fullscreen window, or a window with rule `vrr #true`, is on that output;
  disable it otherwise. On-demand avoids desktop cursor stutter and flicker.
  Optionally trigger it from the `content-type-v1` "game" hint.
- **Effort** M. **Impact** medium-high for gaming. **Confidence** medium.
- **Dependencies:** FUNC-01 first (VRR at 60 Hz max is pointless). Direct
  scanout (roadmap) compounds the gain. TTY-test (`test-drm.sh`).
  Tearing-control remains blocked: smithay master `840be4e` still has no async
  page-flip (re-verified by grep).

### FUNC-12: Focus history — back-and-forth and a recent-windows switcher

- **Problem.** Workspace-style use means a lot of "go back to where I just
  was". There is no `focus-back`, no previous-plane toggle, and no MRU
  switcher. Driftwm (Alt-Tab, MRU), halley ("Trail", per-monitor history) and
  i3 (`workspace_auto_back_and_forth`) all provide one.
- **Evidence (high).** There are no MRU, "previous" or back-and-forth verbs in
  `parse_action` (`config.rs:1680-1840`).
- **Approach:**
  - Keep a small MRU list of `WindowId` (updated where `Focus` IPC events are
    emitted in `sync_layout`) and of `PlaneId` per output.
  - Verbs:
    - `focus-back`: switches plane or output as needed, via the FUNC-05 helper.
    - `plane-back`.
    - Optionally `plane-switch-back-and-forth #true`, so pressing the current
      plane's number returns to the previous one.
  - Later: a hold-Mod+Tab MRU cycler with the label overlay, committing on
    release.
- **Effort** S for the verbs, M for the switcher. **Impact** medium-high.
  **Confidence** high.
- **Dependencies:** FUNC-05's single plane-activation helper.

### FUNC-13: Idle and power — monitors off, and lock before sleep

- **Problem:**
  - Both monitors stay lit forever when idle or locked. The idle path has a
    single stage (`idle { timeout command }`).
  - The quickshell power menu runs `systemctl suspend` without locking, so a
    resumed laptop is unlocked. Lid-close suspend is the same.
  - `loginctl lock-session` does nothing.
- **Evidence (high):**
  - There are no dpms, power-off or logind/`PrepareForSleep` symbols in
    `atlaswm/src`.
  - `PowerMenu.qml:40-43` uses `systemctl suspend`.
  - smithay has `DrmCompositor::clear()` (`compositor/mod.rs:4090`) for
    blanking.
- **Approach (simplest first):**
  - (a) **Docs and recipe now.** `ext-idle-notify` is implemented, so
    `spawn-at-startup "swayidle" "-w" "before-sleep" "swaylock -f" "lock"
    "swaylock -f"` gives lock-before-suspend and `loginctl lock-session`
    without new compositor code. Make the power menu's Suspend run
    `loginctl lock-session; systemctl suspend`, or rely on before-sleep.
  - (b) Add a `power-off-monitors` verb and `idle { monitors-off-after 600 }`.
    Clear the crtcs; any input re-enables and forces a full render.
  - (c) Optionally implement `wlr-output-power-management` (a small,
    hand-written protocol) so swayidle and wlopm can drive it.
- **Effort** S (a), M (b). **Impact** medium. **Confidence** high on the gaps.
  The DPMS resume path on NVIDIA is **unverified**; TTY-test it given the Xid
  history.
- **Dependencies:** SEC-07 fix (one locker at a time). Make sure swayidle's
  locker and the built-in auto-lock can't race into a second locker.

### FUNC-14: Mouse direct manipulation — grab-pan the canvas, zoom at the cursor

- **Problem.** On the desktop the mouse can't move the canvas:
  - `Mod+LeftDrag` on a tiled window or on empty space does nothing; it is
    float-only.
  - `Mod+scroll` steps a discrete ladder centred on the viewport, not the
    cursor.

  Driftwm's primary mouse navigation is `Mod+LMB` drag to pan plus
  zoom-at-cursor.
- **Evidence (high).** The button handler (`input.rs:~911-960`) only starts
  `MoveFloat`/`ResizeFloat`/`Seam` grabs. Mod+scroll goes to
  `KeyAction::ZoomLadder` (`input.rs:1075-1080`).
- **Approach:**
  - `Mod+LeftDrag` on a tiled window or empty canvas becomes a `PanGrab` that
    moves the viewport 1:1. It reuses `PlaneDragGrab` and is cancelled by
    lock or overview (BUG-38 lesson).
  - Optional `Mod+Ctrl+scroll` gives continuous zoom around the cursor
    (`zoom_set_around`).
  - Later: interactive move of *tiled* windows (drag to a column, row or
    output). That is M–L.
- **Effort** S (pan), L (interactive tiled move). **Impact** medium.
  **Confidence** high.
- **Dependencies:** BUG-23 (pointer focus not re-hit-tested after pan or zoom)
  becomes very visible once dragging pans, so fix it with or before this.

### FUNC-15: Window rules v2 and verb parity (includes the spawn-at-anchor roadmap item)

- **Problem.**
  - Rules can set `plane`, `tag`, `float`, `size` and `open-as-tab`
    (`rules.rs:44-51`). They can't say "open fullscreen", "open in cluster X /
    at anchor Y", "open on DP-1", "inhibit idle", "don't take focus" or "hide
    from screencast".
  - Matchers are only `app-id` and `title`.
  - The owner's config has **no rules at all**, yet binds
    `summon-toggle:comms`, and nothing tags `comms`. That bind is effectively
    dead unless they tag via `atlasctl` (high confidence from the config).
- **Approach.** Add rule actions:
  - `anchor "chat"` / `cluster "comms"`: this *is* the spawn-at-anchor roadmap
    item, generalized;
  - `output "DP-1"`;
  - `fullscreen #true`;
  - `width "1/3"`;
  - `focus #false`;
  - `inhibit-idle "fullscreen"`;
  - `block-out-from-screencast #true`;
  - `vrr #true`.

  Add matchers `is-dialog`, `x11 #true`, `is-floating`. Add verb
  `window-to-plane:<n>`. Ship a commented example block that tags Discord as
  `comms`.
- **Effort** S per action. **Impact** medium. **Confidence** high.
- **Dependencies:** FUNC-03 (`is-dialog`), FUNC-10 (block-out), FUNC-11 (vrr).

### FUNC-16: Mental-model coherence — fix the overlapping vocabulary

- **Problem.** There are about 8 navigation and organization primitives:
  - planes;
  - disconnected groups;
  - anchors;
  - local and global marks;
  - tags with gather and summon;
  - jump-to-window labels;
  - the overview / fit / zoom ladder;
  - `focus-window:<id>`.

  Each is fine on its own, but they overlap without guidance:
  - **"Group" means two things.** Tab group (`mental-model.md:66`) and
    disconnected group (`spawn-new-group`, `group-next`). The README calls
    `eject` "push a window into an adjacent group", meaning the tab kind.
    Driftwm and halley say "cluster" for the canvas kind.
  - **Anchors and local marks overlap.** One bookmarks a place, the other a
    window, both per plane, with separate verbs and no shared jump UI.
  - **`docs/mental-model.md` is incomplete.** It omits disconnected groups,
    marks, jump-to-window and rules (the website's `concepts.md` has them). It
    is the doc a new user reads first.
- **Approach (docs plus aliases, no behaviour change):**
  - Rename disconnected groups to **clusters** (`cluster-new`,
    `cluster-next`, …), keeping `group-*` aliases.
  - Present anchors and marks as one concept, **bookmarks**, with two kinds:
    "place" (anchor) and "window" (mark). Make the prompt-jump (FUNC-08) try
    a window mark first, then an anchor of the same letter.
  - Add a short "when to use which" to the mental model:
    - planes = contexts;
    - clusters = tasks within a context;
    - bookmarks = fixed spots;
    - tags = cross-cutting sets.
  - Document zoom as one "altitude" ladder (100% → 50% → fit → overview).
- **Effort** S. **Impact** medium (and essential before a public release).
  **Confidence** medium; naming is taste.
- **Dependencies:** DOC-01 (README drift).

### FUNC-17 (bold): "Carry" mode — pick up, travel, drop

- **Opportunity.** A spatial WM's natural move gesture is "pick this up, go
  where it belongs, put it down". Today the same thing is spread across about
  8 verbs (`window-to-plane-next/prev`, `group-to-plane-*`, overview drag, and
  the proposed `window-to-output`, `window-to-plane:N`) plus mouse-only
  overview drag. PaperWM's "take window" proves the pattern.
- **Approach.** `carry` toggles:
  - The focused window, or the cluster with Shift, detaches and rides with the
    viewport as a translucent float pinned to view centre.
  - Navigate freely: pan, plane switch, `focus-output`, overview, anchor jump.
  - `carry` again or Return drops it tiled next to the focused window at the
    destination (Space drops it floating). Escape returns it home.
  - It is implemented as a summon-like live borrow, a mechanism that already
    exists. Dropping commits the move.
- **Effort** M. **Impact** medium. **Confidence** low-medium (adoption is a
  taste question).
- **Dependencies:** BUG-27 (summoned windows treated as on their home plane)
  must be fixed first, since carry reuses that machinery.

### FUNC-18: IPC and atlasctl completeness

- **Problem.** Scripts and bars hit walls:
  - `query windows` returns *plane* coordinates (`ipc.rs:529-549`,
    `rect_of`), so the sway-classic "pick a window with slurp" screenshot
    recipe can't work.
  - There is no `query outputs` (mode, refresh, scale, position, viewport)
    and no `query binds`.
  - There are no events for title change, output add/remove or active-output
    change, window plane move, urgency, screencast or config error (also
    noted in the 10-21 review smells).
  - There is no `pick-window` (click to get app-id), which is what you want
    when writing rules.
  - The `atlasctl` usage string still lists only
    `windows|focused|viewport|submap|mod|version` (`atlasctl/src/main.rs:8`).
- **Approach.**
  - Add `screen: {output, x, y, w, h} | null` per visible window (global
    logical coordinates).
  - Add the `outputs` and `binds` queries, the listed events, and
    `atlasctl pick-window` (one-shot pointer grab).
  - Fix the usage string, and generate it from the query list.
- **Effort** S each. **Impact** medium. **Confidence** high.
- **Dependencies:** BUG-51 and BUG-52 (IPC outbox, large requests).

### FUNC-19: Scratchpad ergonomics — summon-or-spawn

- **Problem.** The classic dropdown terminal or "peek at Discord" needs the
  window to exist and be tagged first. Summon is a no-op otherwise.
- **Approach.** `scratchpad "term" { match app-id="^scratch$"; spawn "kitty
  --class scratch" }` plus `scratchpad-toggle:term`:
  - spawns the app if absent (auto-tagging it);
  - otherwise summons or dismisses it.

  It is built on rules (tag) plus summon, so it needs almost no new machinery.
- **Effort** S. **Impact** medium-low. **Confidence** high.
- **Dependencies:** BUG-27.

### FUNC-20: cursor-shape-v1 and named cursors

- **Problem:**
  - Only one cursor image exists: `CursorImageStatus::Named(_)` always draws
    the themed "default" (`drm/mod.rs:1755-1765`, `cursor.rs:59`).
  - Compositor grabs (seam resize, float move) show no resize or move cursor.
  - Without cursor-shape, GTK4, Qt6, Chromium and Firefox load their own
    themes, with inconsistent sizes across apps (common with Electron).
- **Approach.** Cache named xcursor images per (icon, scale). Set the matching
  `CursorIcon` during grabs. Add the `cursor-shape` global (smithay has it).
  Optionally add `cursor { hide-when-typing #true }`.
- **Effort** S–M. **Impact** low-medium. **Confidence** high.

### FUNC-21: Frame-pacing protocols — presentation-time, fifo, commit-timing

- **Problem.** These improve video sync (mpv), Vulkan FIFO pacing for native
  Wayland games (Mesa ≥ 25 uses `fifo-v1`), and browser smoothness. Which of
  the owner's apps benefit is **unverified**: PoE2 goes through
  XWayland/Proton, and whether this Xwayland uses fifo or commit-timing is
  unknown.
- **Approach.** Add the `presentation-time` feedback on the DRM vblank (the
  timestamps are already there for `lockack`). Then add `fifo` and
  `commit-timing` (smithay helpers exist).
- **Effort** M. **Impact** medium. **Confidence** low-medium on the benefit to
  this user.

### FUNC-22: Session persistence

- **Problem.**
  - A restart or crash loses plane structure, clusters, anchors, marks, tags
    and plane names.
  - The contrib scripts relaunch apps onto planes by order, with known limits
    (BUG-44, BUG-45).
  - The README claim "Wayland has no equivalent protocol" is aging:
    `xx-session-management-v1` is implemented in Qt, Firefox (Mozilla bug
    2022183, fixed for Firefox 152) and SDL. It is still experimental, not a
    stable protocol.
- **Approach:**
  - (a) Persist the compositor-owned state that apps can't restore: plane
    names, anchors, global marks, and per-app "last plane / cluster / anchor"
    hints. Use a small JSON snapshot in `$XDG_STATE_HOME`, consulted by
    `map_window` like an implicit rule.
  - (b) Watch `xx-session-management`. Adopt it once smithay grows a helper.
- **Effort** M (a), L (b). **Impact** medium. **Confidence** medium.

### FUNC-23: Onboarding for a public release

- **Problem.** A new user gets:
  - a terminal spawned unconditionally at startup (`main.rs:169`, review smell);
  - no launcher, lock or screenshot binds;
  - punctuation defaults that are layout-fragile;
  - a README embedding an outdated default config (`Mod+period`, no
    gaps/borders, "until the config file lands (M3)");
  - a "Provisional (two design choices pending)" note that is already decided.

  The same drift (`Mod+period`) is in the website's `keybindings.md` and
  `concepts.md`.
- **Approach.**
  - Defaults with fallbacks (FUNC-08).
  - A first-run "basics" card, from the FUNC-08 cheatsheet. It is shown once
    and recorded in `$XDG_STATE_HOME`.
  - Make the startup terminal opt-out (`spawn-terminal-at-startup #false`, or
    drop it).
  - Trim the README to pitch, install, link and a 10-line quickstart, and let
    `config-reference.md` (drift-guarded) and the website carry the rest.
  - Add the website's keybinding table to the drift guard, or generate it from
    `DEFAULT_CONFIG`.
- **Effort** S–M. **Impact** medium (future). **Confidence** high.
- **Dependencies:** DOC-01.

### FUNC-24: Night light (wlr-gamma-control) — ask first

- **Background.** gammastep and wlsunset need `zwlr_gamma_control_v1`. It is
  not in smithay; it would be hand-written and would drive the crtc
  `GAMMA_LUT` via atomic commits.
- **Effort** M. **Impact** low-medium. **Confidence** low: I don't know
  whether the owner uses night light, and NVIDIA `GAMMA_LUT` behaviour on this
  driver is **unverified**. TTY-test before building.

### FUNC-25: wlr-output-management (kanshi, wdisplays) — laptop docking only

- **Background.** Static `outputs {}` config is enough for the fixed desktop.
  The laptop docking case benefits from kanshi profiles. Hand-written (no
  smithay helper). Niri and cosmic have implementations to crib from.
- **Effort** M. **Impact** low-medium. **Confidence** medium.

### FUNC-26: ext-workspace-v1 — expose planes to generic bars

- **Background.** It would let stock waybar and quickshell workspace modules
  show and switch planes without the custom IPC. Driftwm even exports
  bookmarks as ext-workspaces. The owner already has a custom bar plus IPC
  scripts, so value is low for them and medium for public users.
  Hand-written.
- **Effort** M. **Impact** low. **Confidence** medium.

### FUNC-27: Roadmap animations — reflow before close; both after the above

- **Judgement.**
  - **Reflow** (move, swap, eject) is the one that aids *orientation*. Seeing
    where things went matters on a canvas, and it rides the existing
    `PointAnim`.
  - **Close** needs a buffer snapshot for a purely cosmetic payoff.
  - Both rank below every functional item above.
- **Effort** S–M (reflow), M (close). **Impact** low-medium. **Confidence**
  medium.

### FUNC-28: Resize content-lag (roadmap)

- **Judgement.** Keep it as is: test kitty `resize_debounce_time 0` first. If
  kitty is the cause, configure-throttling is hygiene only. Low priority.

### FUNC-29 (bold): Make mirroring a feature — the second monitor as a live map

- **Opportunity.** "Outputs are cameras" already allows two outputs on one
  plane. If that is kept as an *option* (FUNC-05 `mirror`), draw each other
  output's viewport rectangle as an outline on the zoomed-out one. Driftwm
  draws other monitors' viewport outlines. Set one monitor to `fit` on the
  same plane and it becomes a permanent minimap and orientation display for
  the other. Unique to this model.
- **Effort** S (the outline only). **Impact** medium. **Confidence** medium.

### FUNC-30 (bold): Semantic zoom labels

- **Opportunity.** At ≤ 50% zoom and in fit, window content is unreadable.
  Overlay each window's app-id or title, and later its `xdg-toplevel-icon`
  icon, as a large label, so zoomed-out navigation reads like a map. Reuse
  `label_zoomed_elements` (`render.rs:132`).
- **Effort** S–M. **Impact** medium. **Confidence** medium.

### FUNC-31 (bold): Viewport-pinned windows (picture-in-picture that follows you)

- **Opportunity.** A Discord call, a video or a timer stays fixed on the
  screen while you pan and switch planes. Driftwm calls this "pinned to
  screen"; Hyprland calls it `pin`. In this model it is a float whose
  coordinates are in *viewport* space, not plane space. Add a verb
  `pin-toggle` and a rule `pin #true`.
- **Effort** M. **Impact** medium-low. **Confidence** low-medium.

### FUNC-32 (bold): A virtual "stage" output for presenting a canvas region

- **Opportunity.** Screen-share a fixed *region of the plane*, for example a
  2560x1440 "stage" with an editor and a browser side by side, independent of
  monitors. Implement it as a headless camera output that is shareable through
  the existing output capture. Hyprland does `hyprctl output create headless`
  for the same purpose.
- **Caveats.** A real `wl_output` would get bars and layer surfaces, so it
  needs filtering. FUNC-10 (toplevel capture) covers most of the need more
  simply. Only pursue this if presenting multi-window regions matters.
- **Effort** M–L. **Impact** low-medium. **Confidence** low.

---

## Protocol coverage

Status was verified by grepping `atlaswm/src` and `state.rs:588-631`. "smithay"
means a server-side helper exists in the pinned checkout
`smithay-312425d48e59d8c8/840be4e`.

| Protocol | Status | smithay helper | Why it matters here | Ref |
|---|---|---|---|---|
| wl_compositor / subcompositor, wl_shm, xdg-shell (+popup grabs) | ✅ | yes | core | — |
| xdg-decoration | ✅ (always SSD) | yes | consistent borders | — |
| xdg-activation | ⚠️ advertised, **requests dropped** | yes | link/notification hand-off across planes; urgency | FUNC-04 |
| wl_output + xdg-output | ✅ | yes | grim/slurp multi-monitor | — |
| wl_seat (kbd/pointer/touch), wl_data_device + DnD | ✅ | yes | core | — |
| primary-selection, wlr-data-control | ✅ | yes | middle-click paste, cliphist | — |
| ext-data-control-v1 | ❌ | yes | newer standard; cheap to add alongside wlr | low |
| wlr-layer-shell | ✅ | yes | bars/launchers (BUG-22 focus issues) | — |
| xwayland-shell | ✅ | yes | XWayland (PoE2) | — |
| wp-viewporter | ✅ | yes | mpv/video | — |
| relative-pointer, pointer-constraints | ✅ | yes | games (BUG-32 confine) | — |
| ext-session-lock | ✅ | yes | lock (SEC-07 fixed) | — |
| ext-idle-notify, idle-inhibit | ✅ | yes | swayidle/hypridle; video | FUNC-13 |
| xdg-system-bell | ✅ (hand-written) | yes | kitty bell → future urgency | FUNC-04 |
| wlr-screencopy v3 | ✅ (hand-written) | no | grim, wf-recorder, xdpw output share | — |
| linux-dmabuf (+feedback), linux-drm-syncobj | ✅ (DRM) | yes | GL/Vulkan clients, explicit sync | — |
| **ext-image-copy-capture + ext-image-capture-source** | ❌ | **yes** (output + toplevel) | per-window Meet/Discord share; installed xdpw 0.9.0 already speaks it | FUNC-10 |
| **ext-foreign-toplevel-list** | ❌ | **yes** | needed for window share; window switchers | FUNC-10 |
| wlr-foreign-toplevel-management | ❌ | no | taskbars activate/close; IPC already covers the owner | low |
| **pointer-gestures** | ❌ (gestures fall to `_ => {}`) | yes | laptop pinch in Firefox; pairs with compositor gestures | FUNC-09 |
| cursor-shape-v1 | ❌ | yes | consistent cursors; needs a named-cursor cache | FUNC-20 |
| presentation-time | ❌ | yes | mpv A/V sync, frame pacing | FUNC-21 |
| fifo-v1, commit-timing-v1 | ❌ | yes | Vulkan FIFO pacing (Mesa ≥ 25); Xwayland use unverified | FUNC-21 |
| content-type-v1 | ❌ | yes | "game"/"video" hint → on-demand VRR | FUNC-11 |
| tearing-control | ❌ (deliberately) | yes (protocol), **no async flip in DrmCompositor** | blocked upstream; re-verified on `840be4e` | — |
| fractional-scale-v1 | ❌ | yes | only if the laptop needs 1.25/1.5 (**ask**); integer scale exists | low |
| xdg-dialog-v1 | ❌ | yes | modal hint → float dialogs | FUNC-03 |
| xdg-toplevel-icon | ❌ | yes | icons for minimap, edge chips, semantic zoom | FUNC-06/30 |
| xdg-foreign | ❌ | yes | portal dialogs parent to the right window | low |
| single-pixel-buffer, alpha-modifier | ❌ | yes | cheap; helps scanout and some clients | low |
| keyboard-shortcuts-inhibit | ❌ | yes | VMs, remote desktop, game streaming (**ask** if used) | low |
| xwayland-keyboard-grab | ❌ | yes | X11 apps grabbing the keyboard (some games/VMs) | low |
| text-input-v3 + input-method-v2 | ❌ | yes | IME/emoji pickers; French uses xkb dead keys, so low | low |
| virtual-keyboard / virtual-pointer | ❌ | yes | `wtype` (rofimoji, password autotype); gate via security-context | low |
| security-context-v1 | ❌ | yes | Flatpak sandboxing; would let lock/data-control/screencopy be restricted | low |
| tablet-v2, drm-lease | ❌ | yes | drawing tablets / VR: not this user (unverified) | — |
| wlr-output-management | ❌ | no | kanshi/wdisplays (laptop docking) | FUNC-25 |
| wlr-output-power-management | ❌ | no | swayidle/wlopm monitor-off | FUNC-13 |
| wlr-gamma-control | ❌ | no | night light (**ask**) | FUNC-24 |
| ext-workspace-v1 | ❌ | no | stock bar workspace modules | FUNC-26 |
| xx-session-management | ❌ | no | experimental; Firefox 152 / Qt / SDL clients exist | FUNC-22 |

---

## Prior-art comparison: what fits atlaswm's model

Feature lists for driftwm and halley were read from their GitHub READMEs on
2026-12-04. Niri, Hyprland, sway and PaperWM details are from memory; exact
release versions are unverified.

| Feature | Who has it | Fit for atlaswm | Ref |
|---|---|---|---|
| Config error banner, `validate` | niri, driftwm (`--check-config`), halley (`config verify`) | yes, essential | FUNC-02 |
| Hotkey overlay / first-run card | niri, halley ("basics card") | yes, via which-key | FUNC-08/23 |
| xdg-activation honoured + urgency | niri, sway, KWin | yes, more needed on a canvas | FUNC-04 |
| Dialogs float by default | niri, sway, Hyprland | yes | FUNC-03 |
| Output mode/VRR config | niri, Hyprland, sway | yes | FUNC-01/11 |
| Window screencast + block-out | niri | yes | FUNC-10 |
| Touchpad swipe pan / pinch zoom | driftwm (core), niri, PaperWM | yes, laptop | FUNC-09 |
| Mod+drag pans canvas, zoom at cursor, momentum | driftwm | yes | FUNC-14 |
| MRU Alt-Tab / focus trail | driftwm, halley ("Trail"), niri | yes | FUNC-12 |
| Minimap while navigating | PaperWM, driftwm (external Driftmap) | yes, core to the model | FUNC-06 |
| Off-screen edge chips | halley ("Bearings") | yes, later | FUNC-06 |
| Other monitors' viewport outlines | driftwm | yes, makes mirroring useful | FUNC-29 |
| Bookmarks (numbered canvas positions) | driftwm (`Mod+1-4`, exported as ext-workspace) | already have anchors; unify with marks | FUNC-16 |
| Take/carry window | PaperWM | yes, fits spatial model | FUNC-17 |
| Pinned-to-screen windows | driftwm, Hyprland `pin` | yes | FUNC-31 |
| Implicit edge-snapping clusters | driftwm | **no**: atlaswm is tiled-first; explicit clusters are the right call | — |
| Overlapping free-placement field | halley | **no**: conflicts with the tiling core | — |
| "Decay" (auto-collapse off-screen windows into nodes) | halley | **no** for now: hides state, and a single-user daily driver wants predictability | — |
| Dwindle / master layouts | Hyprland, sway | **no**: the column/row/cell model is the point | — |
| Special workspaces / scratchpad | Hyprland, sway | yes, as summon-or-spawn | FUNC-19 |
| Plugins / shaders / blur | Hyprland, niri, driftwm | no (low value per effort; NVIDIA GPU-path risk) | — |
| Session restore with placeholders | driftwm ("window suspend & session restore") | partially | FUNC-22 |

---

## Judgement on the existing roadmap (re-ranked by value to this user)

1. **Keybind redesign.** Right idea, but sequence it: FUNC-07 (keycodes), then
   the naming pass and prompt verbs (FUNC-08 steps 1–2), then which-key, then
   the redesign.
2. **Per-window screen share.** Promote it: the portal is ready (xdpw 0.9.0),
   so it is compositor-only. Add block-out and the live indicator.
3. **Direct scanout.** Finish the pending `test-scanout.sh`. Its value grows
   once FUNC-01 lifts the panels to 144 Hz, because compositing every game
   frame costs more. The current trace shows `primary=composite` throughout,
   and `cursor=composite` in roughly half the samples.
4. **Spawn-at-anchor.** Fold it into rules v2 as `anchor`/`cluster`/`output`
   placement actions (FUNC-15). On its own it is low value given the owner's
   plane-centric usage.
5. **Reflow animation, then close animation.** Do these after the functional
   items.
6. **Resize content-lag.** Run the kitty test first; low priority.

**Missing from the roadmap entirely:**
- **Mode selection (FUNC-01).** It is the biggest everyday win.
- Config-error feedback.
- xdg-activation and urgency.
- Dialog floating.
- Dual-monitor plane semantics.
- Orientation aids.
- Touchpad basics.
- DPMS and lock-before-sleep.

---

## Other observations (not functional gaps, but worth knowing)

- **`CLAUDE.md` says "xdpw 0.8.2 is wlr-screencopy/output-only".** That is
  outdated. The system portal is 0.9.0, with the ext capture and toplevel
  protocols linked in (see FUNC-10).
- **The live config has `debug { trace #true }` permanently on.** `CLAUDE.md`
  says to leave it off unless debugging. The log is fresh per session, so this
  is harmless, but render and scanout lines dominate it (about 29k lines in a
  short session).
- **`summon-toggle:comms` is bound, but nothing tags windows `comms`.** There
  is no rule and no bind (FUNC-15).
- **`plane-switch:N` silently creates every plane up to N.** The current
  session went to 5 planes after one `PlaneSwitch(5)`. Empty planes are never
  garbage-collected unless you `plane-close` them by hand. Consider
  auto-removing empty planes that no output shows (niri and GNOME dynamic
  workspaces). That would be an opt-in, since some users like fixed numbers.
- **Touchscreen two-finger input always pans the canvas** (`input.rs:1167-1176`),
  so apps never see two-finger touch. This is fine for now, but note it if
  FUNC-09 adds client gestures.

## Questions for the owner (uncertainties) — answered 2026-12-04, see "Owner decisions" at the top

1. Is mirroring a plane across both monitors intentional? Pick between
   `focus`, `swap` and `mirror` for FUNC-05.
2. Is 60 Hz deliberate, for example because of an earlier NVIDIA issue at
   144 Hz? Is DP-1 the gaming monitor (VRR is likely DP-only on NVIDIA)?
3. How much is the laptop used with atlaswm, and what is its panel resolution?
   This decides FUNC-09 priority and whether fractional scaling matters.
4. Do you use night light, VMs or remote desktop, or a drawing tablet? These
   decide gamma-control, keyboard-shortcuts-inhibit and tablet support.
5. The trace sample is one short session: plane switching dominates, with no
   pans. Is that typical? It shapes whether orientation (FUNC-06) or
   plane/monitor ergonomics (FUNC-05/12) should come first.

## Sources (web)

- [driftwm README](https://github.com/malbiruk/driftwm)
- [halley README](https://github.com/saltnpepper97/halley)
- [niri README](https://github.com/niri-wm/niri)
- [Mir docs: enable screencasting (xdpw ≥ 0.8.2 toplevel capture, PR #340)](https://canonical.com/mir/docs/2.31/configuring/how-to/enable-screencasting/)
- [xdpw releases](https://www.github.com/emersion/xdg-desktop-portal-wlr/releases)
- [Phoronix: Wayland merges new screen capture protocols](https://phoronix.com/news/Wayland-Merges-Screen-Capture)
- [Mozilla bug 2022183 (xx-session-management, Firefox 152)](https://bugzilla.mozilla.org/show_bug.cgi?id=2022183)
- [wayland-protocols MR 18 (xdg-session-management)](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/18)
- [xx-session-management-v1 on wayland.app](https://wayland.app/protocols/xx-session-management-v1)
