# atlaswm — project context

## What this is

A Wayland compositor in Rust built around an **infinite 2D plane**: windows are
placed anywhere on an unbounded canvas, and the monitor is a viewport you pan
across it in both X and Y. Same spirit as niri's scrollable strip, but
two-dimensional. One name everywhere: project, repo, and binary are all
`atlaswm` ("atlas" informally; bare `atlas` was rejected because the MongoDB
Atlas CLI ships an `atlas` binary, which exists in nixpkgs).

Prior art in the same niche — check these before reinventing:
[driftwm](https://github.com/malbiruk/driftwm) (trackpad-first infinite canvas,
windows snap into implicit groups), [halley](https://github.com/saltnpepper97/halley)
(one infinite canvas per monitor), [vxwm](https://codeberg.org/wh1tepearl/vxwm) (X11).

## Decisions made

- **Stack:** Rust + [Smithay](https://github.com/Smithay/smithay)
- **License:** MIT (user wanted the most permissive option)
- **Git:** default branch is `master` (user preference — never `main`),
  remote is private repo `github.com/elfangor/atlaswm`
- **Environment:** NixOS; dev via `nix develop` (flake provides Rust toolchain
  + Smithay system deps). Build/check with `nix develop -c cargo check`.
- Commit early and often.

## Current state (2026-06-11)

M1 complete and **user-accepted** (full 10-point manual checklist passed
nested under Hyprland on 2026-06-11): cargo workspace with
`atlas-layout` (pure layout core: columns, cells, focus, viewport —
unit-tested, zero Smithay deps) and `atlaswm` (Smithay 0.7 winit compositor,
ported from smallvil). Runs nested: terminals tile into columns, Alt keybinds
for spawn (Return), focus (h/j/k/l), pan (Shift+h/j/k/l), close (q), quit
(Shift+e). Design spec: `docs/superpowers/specs/2026-06-11-core-model-design.md`
(the authority on the full model — planes/tags/scratchpads/viewports/zoom).
M1 plan: `docs/superpowers/plans/2026-06-11-m1-nested-compositor.md`.

## Next step

**Window position slide SHIPPED (2026-06-16), feel-test-pending** — animation
sub-project **3a** (the user chose "all position changes" + "also animate size";
that combined feature was split: 3a = position slide, **3b = size scale is the
remaining follow-on**). Tiled windows now **slide** to their new position on
move/swap/eject AND reflow (a window closes / a column resizes → neighbours
slide to repack) instead of jumping. Pure `atlas_layout::PointAnim` (a
self-contained from→to point glide; the viewport's `ViewAnim` reads its target
off the Viewport, a window has none, so PointAnim stores both ends; +1 test).
Shell: `AtlasState.window_anims: HashMap<WindowId, PointAnim>`; `sync_layout`
detects a tiled window whose position changed (from = its currently-displayed
Space position via `space.element_location`, captured BEFORE the remap so a
mid-slide re-trigger continues smoothly) and records a glide; the render driver's
new `apply_window_anims(now)` re-maps each animating window at the eased position
**at the top of the render, before the Space is read** (winit Redraw start; DRM
`render_surface` after `out_state`'s last use, before `output_elements`) — so
render AND pointer hit-testing track the sliding window; the existing
`is_animating`/`advance_animations` loop (extended to cover `window_anims`) drives
+ stops it. Cleanup on close (`remove_managed_window`), hidden-tab unmap, and the
fullscreen-skip. **Excluded:** floats (drag = direct manipulation, via the
`floating` set) and the fullscreen window; and — a review-caught fix — glide
capture is gated on `self.drag_resize.is_none()` so a `Mod+RightClick` seam drag
(which calls `sync_layout` per motion event) doesn't rubber-band the resized
neighbours (they track the seam instantly). Active-output Space path only (a
non-active divergent plane renders raw, no slide — consistent with pan/zoom
scope). `enable #false` / `duration-ms 0` = byte-identical instant. Built
subagent-driven (2 tasks — pure PointAnim, then integration — two-stage review
each incl. an opus integration pass that caught the seam-drag rubber-band + a
final whole-feature pass; READY TO MERGE; workspace 349, clippy clean). **Feel
display-gated** — the user judges the slide look + that drags/fast-moves stay
smooth. Spec/plan: `…/2026-06-16-window-move-slide*`.

**Window size scale (3b) SHIPPED (2026-06-17), feel-test-pending** — the size
half of the window-move animation, completing the set. A tiled window whose slot
SIZE changes (resize ratio verbs, column resize, reflow) now scales its content
smoothly old→new, composing with 3a's position slide. Pure `atlas_layout::SizeAnim`
(sibling of `PointAnim`, clamps dims ≥1, +3 tests); `AtlasState.window_size_anims`
captured in `sync_layout` (old size via `element_geometry` BEFORE configure, same
gate + float/fullscreen exclusions as 3a); `window_size_scales(now)`. Render: new
`AtlasRenderElement::ScaledWindow` variant; `output_elements` is **byte-identical
(the original flat Space batch) when no window is size-animating** (the safety
property) and only switches to a per-window path (z-order via
`space.elements().rev()`, matching the flat path) during a size-anim burst;
`output_elements_for_plane` applies it too. **Robustness over the spec:** scale =
eased / **current** `element_geometry` (not the fixed target) ⇒ displayed size =
`geometry × (eased/geometry) = eased` ALWAYS, immune to the client's resize-ack
timing (no buffer-timing transient). Built subagent-driven (one implementer +
my full hunk-by-hunk review + gate); atlas-layout 182, atlaswm 156, clippy clean;
byte-identical when no resize / animations disabled. **Feel display-gated** — the
user judges the scale look + composition with the slide. Spec:
`…/2026-06-17-window-size-scale-3b-design.md`. **The window-move animation set
(3a position + 3b size) is now complete;** remaining animation sub-projects:
window open/close, move/swap/eject reflow (rides the enabler).

**Zoom easing SHIPPED (2026-06-16), feel-test-pending** — the SECOND animation
sub-project, completing the viewport pan/zoom easing pair. The zoom ladder / fit
/ reset (`Mod+z`, `Mod+scroll`, `zoom-fit`, `zoom-reset`) now **glide** instead
of snapping, with the pan that moves with the zoom gliding in lockstep. Design
crux: the shipped pan glide was **unified into one `ViewAnim` covering pan + zoom
under a single `AnimClock`** (so they're always perfectly synchronized) rather
than two parallel anims — `PanAnim`→`ViewAnim{from_pan, from_zoom}`,
`start_pan_anim`→`start_view_anim`, `is_pan_animating`→`is_view_animating`,
`advance_pan`→`advance_view`, plus a new `animated_zoom(now)` + `lerp_f32`
(atlas-layout, pure, +2 tests). `scroll_to_focus` split into
`settle_pan_to_focus` (no anim) + `animate_view_from` (starts the glide iff
enabled AND the view moved) + the thin `scroll_to_focus`; the three zoom verbs
capture the **displayed** (pan, zoom) via `animated_*(now)` before the op, apply
it, settle focus (ladder/reset; fit centers on the bbox), then start ONE combined
glide; both backends render `animated_zoom(now)`. The ladder logic still reads the
**settled** `zoom`/`at_fit` (the glide is purely visual), so spamming `Mod+z`
steps the settled rung and re-eases from the current displayed view — smooth +
convergent. Reuses the `animations { enable duration-ms curve }` config (one set
of knobs for all viewport animations); `enable #false`/`duration-ms 0` =
byte-identical instant snapping (the `animate_view_from` enable+no-move guard +
instant `AnimClock`). Overview entry/exit unaffected (the ZoomLadder overview
early-returns fire before the glide capture). Built subagent-driven (2 tasks —
pure ViewAnim unify, then shell+verbs+render — two-stage review each incl. an opus
integration pass that cleared the borrow, the no-op guard, the ~15 non-zoom
`scroll_to_focus` callers' byte-identity, settle-before-animate ordering, and the
ladder/glide convergence; + a final whole-feature pass — READY TO MERGE;
workspace 348, clippy clean). **Feel display-gated** — the user judges the glide
look + that fast re-triggers stay smooth. **Next animation sub-projects:** window
open/close, window move/swap/eject reflow (each rides the enabler). Spec/plan:
`…/2026-06-16-zoom-easing*`.

**Animation enabler + viewport pan easing SHIPPED (2026-06-16),
feel-test-pending** — the FIRST animation milestone sub-project, built on render
scheduling (which made rendering on-demand; this adds the opposite — driving
renders for an animation's duration, then idling). A pure
`atlas-layout::anim` core (`Easing` {Linear, EaseOutCubic (default),
EaseInOutCubic} + `AnimClock{start,duration}` giving eased 0..1 progress +
`lerp_point`, 8 unit tests, time-based/stateless — each frame computes from the
absolute `now = start_time.elapsed()`, no per-frame dt). `Viewport` gains a pan
glide (4 tests): the settled `pan` stays the target + logic/hit-test value
(`pan_point()`), while an optional view glide eases the **displayed** pan
(`animated_pan(now)`). (The glide type was `PanAnim`/`is_pan_animating`; the
zoom-easing sub-project below renamed it to `ViewAnim`/`is_view_animating`/
`advance_view` to also cover zoom.) First visible animation
= **scroll-to-focus pan easing**: `scroll_to_focus` captures the currently-
displayed pan (`animated_pan(now)`, so a mid-glide re-trigger continues smoothly,
no jump) and starts a glide to the new focus; both backends render
`animated_pan(now)` and, after each frame, `advance_animations` + (if
`is_animating`) `schedule_render` again → a self-sustaining vblank-paced loop
(DRM: present→WaitingForVblank, schedule sets `pending`, vblank re-renders) that
renders the final settled frame then idles. Config `animations { enable
duration-ms curve }` (default ON / 150ms / ease-out-cubic; `enable #false` or
`duration-ms 0` = instant, **byte-identical** to before — the safety argument;
DEFAULT_CONFIG + config-reference, drift test green). Built subagent-driven (4
tasks, two-stage review each + an opus integration pass that traced the loop has
no stall/busy-loop/skipped-final-frame and a final whole-feature pass — READY TO
MERGE; workspace 346, clippy clean). **The FEEL is display-gated** — the user
judges: does the view glide (not jump) to focus at 150ms ease-out; do
`duration-ms`/`curve`/`enable` tune it; is a fast Tab-through-windows re-trigger
smooth; and after a glide ends does the idle-wakeup rate drop (a second exercise
of the render-scheduling idle path — still pending its own kill-Claude wakeups
test, `~/atlas-idle-wakeups.sh`).
**Out of scope (next sub-projects):** window open/close, move/swap/eject reflow,
zoom easing — each rides this enabler. Spec/plan:
`…/2026-06-16-animation-enabler*`.

**GPU-hang resilience SHIPPED (2026-06-16), session-test-pending** — when the
GPU stops rendering (sustained `render_frame`/`queue_frame` failure, as after an
nvidia Xid firmware fault), atlaswm now **exits cleanly to greetd** instead of
holding a silently-broken frozen session (the user's 2026-06-16 freeze sat opaque
for ~1.5 h before a hard reboot; see the `gpu-xid62-freeze` memory). A pure,
unit-tested **global** `GpuHealth` failure-streak tracker
(`backend/drm/gpu_health.rs`, 8 tests): `render_surface` feeds it success (an
empty/no-damage OR presented frame) or failure (`render_frame`/`queue_frame`
error); after **>5 s** (`GPU_GIVE_UP`) of continuous failure with NO successful
present on ANY output (a GPU-wide wedge), it logs the cause and calls the existing
`shutdown()` (the `Mod+Shift+E` clean-exit path — releases DRM master, points at
`journalctl -k`). Global so a single failing connector never trips it (any
output's success clears the streak); resets on VT-resume. **Honest scope:** does
NOT un-wedge the GPU (an Xid 62 still needs a reboot) — recovery, not prevention;
the durable *prevention* is driver-level (the `gpu-xid62-freeze` memory: the open
module can't disable GSP). The `presented` value still drives the render-state
machine unchanged; the disabled/winit paths are untouched (winit never feeds the
tracker). Built subagent-driven (pure tracker unit-tested; two-stage review incl.
an opus integration pass that cleared borrow-safety, the multi-surface
shutdown-idempotency, and the global no-false-exit semantics); workspace 333
tests, clippy clean. **Session-gated** only in the sense that a real GPU hang
can't be simulated — the next Xid fault should drop to greetd within ~5 s with a
clear `session.log` error instead of an opaque freeze. Spec/plan:
`…/2026-06-16-gpu-hang-resilience*`.

**Render scheduling (#22 + #23) SHIPPED (2026-06-16), session-test-pending** —
render only when on-screen pixels change. A single `AtlasState::schedule_render`
("the screen may have changed; ensure a render happens") replaces BOTH the DRM
backend's ~60 Hz idle-poll Timer (#22) and winit's unconditional per-frame
`request_redraw` (#23). DRM gets a pure per-crtc `RenderState{Idle, Queued,
WaitingForVblank{pending}}` machine (`backend/drm/render_state.rs`, 11 unit
tests): `schedule_render` arms an immediate calloop timer when `Idle`, records
`pending` while a flip is in flight (never a `render_frame` mid-flip), and empty
frames go `Idle` (the poll is deleted); a vblank re-renders only if a schedule
arrived mid-flight. winit's `schedule_render` is just `request_redraw` (winit
coalesces), with one initial schedule so the first frame paints (+ a `Focus(true)`
repaint). The correctness crux is the TRIGGER AUDIT — pixels change iff a client
commits (`commit`), the layout/decoration changes (`sync_layout`), input has an
effect (`process_input_event` / `handle_action` / `cursor_image`), or a capture
is requested (screencopy `copy` — which now keeps a screen-share live on a static
desktop). VT-resume resets each surface to `Idle` and reschedules. The startup
`insert_idle` kick + the orphaned `DrmBackend.loop_handle`/`connector_connected`/
`scan_connectors` plumbing are gone. Out of scope: damage-region / `age`-0 partial
repaint, and per-output precision (v1 schedules all outputs). Also the foundation
a future animation milestone needs (a real frame clock). Built subagent-driven
(pure state machine unit-tested, two-stage review per task incl. an opus pass that
cleared the double-queue invariant, re-entrancy, stuck-state, and trigger
completeness); workspace 325 tests, clippy clean. "Everything still updates AND
idle wakeups drop" is **display/session-gated** — the user verifies in-session
(type/move/resize/close, cursor follows, planes/overview/gather/summon/fullscreen,
jump-to-window labels, an animated locker, a live screen-share on a static desktop,
config live-reload) AND that an idle session no longer wakes ~60×/s per monitor
(`powertop`/wakeups). Spec/plan: `…/2026-06-16-render-scheduling*`.

**🎉 GREETER SESSION LIVE — M5 END GOAL HIT (2026-06-14):** atlaswm runs as
the user's real **greetd-selected Wayland session** on the RTX 3080 (pick it
via tuigreet F3; `start-atlaswm` launcher → DRM backend). HARDWARE-CONFIRMED
in-session: **waybar anchors** (layer-shell ✓), **cursor moves + click**
(libinput + cursor ✓), **dunst notifications** ✓. NixOS wiring (the user's
`/etc/nixos`, flake-based): atlaswm added as a `git+file://` input,
`services.displayManager.sessionPackages += atlaswm`, tuigreet switched to
`--sessions` (keeps `--cmd start-hyprland` as the Enter-default). The flake
package ships `start-atlaswm` (makeWrapper: sets XDG session identity, execs
the lib-wrapped `atlaswm --session`; **no nixGL** — libglvnd reaches the
system NVIDIA driver) + `passthru.providedSessions=["atlaswm"]` (required by
sessionPackages) + an absolute-path Exec in the .desktop.

**FULL DUAL-MONITOR SESSION HARDWARE-CONFIRMED (2026-06-14):** the user
daily-drives atlaswm as their greeter session — cursor on one screen,
pan/zoom/focus follow the mouse's monitor, swapped monitor order, waybar +
submap indicator, swaybg wallpaper, dunst, live bar updates — all working on
the real dual-monitor RTX 3080 box. The findings that got there:
- **Multi-output gap → Phase 3a shipped (239bf1c), HARDWARE-CONFIRMED:** both
  monitors had mirrored the same plane with a ghost cursor on both, and only
  output 0 responded to pan/focus. Phase 3a adds a **combined screen space**
  (`OutputState.global_pos`, laid left-to-right), a pointer that **roams the
  union** and makes the output it lands on **active** (pan/zoom/focus follow
  the mouse's monitor), and a cursor drawn **only on the output it's over**.
  winit behavior-neutral. **3c (d4ec2cb) shipped + confirmed:** `outputs {
  "<name>" x=.. y=.. }` config positions monitors by name (the user swapped
  DP-1↔HDMI-A-1). Zoom verbs follow the mouse (inherent to shared-plane) →
  added a `zoom-reset` bind as the escape hatch. 3b per-output keyboard focus
  is N/A in shared-plane (pointer is the only unambiguous signal). **3d
  per-output plane attachment SHIPPED (2a9c58f groundwork + 52400b6 render),
  FEEL-TEST-PENDING:** each monitor can show its own plane (or share one).
  `OutputState.attached`; config `outputs { "<name>" … plane=N }` (1-based)
  sets the startup plane per monitor; `plane-switch`/next/etc. act on the
  active (mouse) output via `switch_plane`; a pointer cross to a monitor on a
  different plane makes that plane active + re-maps. Render: active output via
  the Space (unchanged); a divergent output renders its plane DIRECTLY
  (`winit::output_elements_for_plane`, overview-style) + frame callbacks to
  all windows. **Common case (both on one plane / winit) behaviour-neutral**
  — the divergent path only fires on a real plane mismatch. Specs:
  `docs/superpowers/specs/2026-06-14-m5-phase3-multi-output.md` +
  `…-m5-phase3d-per-output-planes.md`.
  **3d-3 per-output plane over IPC SHIPPED + HARDWARE-CONFIRMED (e99d850 +
  90ea1dd, 2026-06-14):** per-monitor plane indicators light up correctly —
  each monitor's waybar bar shows the full pool and highlights its own plane.
  The `Snapshot` now carries `planes: Vec<u64>` (the whole
  pool, raw ids in order) + `outputs: Vec<OutputPlaneInfo>` (each monitor's
  connector name + attached plane + active flag), and a new `OutputPlane {
  output, plane }` event fires from `switch_plane` for the active output (the
  only runtime mutator of `OutputState.attached`). The `contrib/waybar/
  atlas-plane` script was rewritten on the user's request — it renders the
  **whole pool** (e.g. `0 1 2 3`) and **highlights the plane its monitor shows**
  in colour (idle planes dim), kept fresh by `plane` created/closed/switch +
  `output-plane`; it takes an optional connector-name arg to track a specific
  monitor (falls back to the active monitor with none). **A correct per-monitor
  indicator needs one waybar bar per output** (`"output"` key + the script's
  arg) — the user's `~/.config/waybar/config.jsonc` was restructured into a
  two-bar array (DP-1 → `atlas-plane DP-1`, HDMI-A-1 → `atlas-plane HDMI-A-1`;
  original saved `config.jsonc.bak`). Needs rebuild + relogin (new compositor)
  to light up. Remaining 3d polish: spawn-at-anchor, hotplug.
- **Fullscreen fix SHIPPED (2026-06-14, d0f392d), VISUAL-TEST-PENDING:** the
  user reported (a) fullscreen video (YouTube/Firefox) didn't cover the bar +
  the window bottom was truncated, and (b) it reverted to its tiled slot when
  the pointer moved to the other monitor. One root cause — fullscreen was
  drawn through the content path, entangled with the active output + the
  layer-shell `content_offset`. Fixed with a dedicated per-output path:
  `winit::fullscreen_elements` (window at the output origin, full mode size,
  SCREEN-space — no pan/zoom, no `content_offset`, above top/bottom/background
  but below overlay) chosen via `AtlasState::fullscreen_for_plane(plane)` for
  whichever output SHOWS the fullscreen window's plane (by `attached`, not
  active) — so it stays fullscreen on its own monitor. `sync_layout` sizes it
  to its HOME output and, on the active plane, keeps it Space-mapped at the
  viewport origin/full size for pointer hit-testing ONLY (rendered by the
  dedicated path, never `output_elements`). `output_elements` lost its unused
  `fullscreen` flag. Common cases (no fullscreen / non-fullscreen single or
  multi output) take the same paths as before. Build+clippy+231 tests; render
  is display-gated → **needs the user's visual confirmation**.
- **Close-edge empty-space bug FIXED (2026-06-15), feel-test-pending:**
  closing the left/right-most window left a big empty band on screen. Root
  cause was NOT repacking (the layout already collapses emptied columns and
  re-accumulates from x=0) — it was the **viewport**: `remove_managed_window`
  removed + `sync_layout`'d but never re-settled the view, and `scroll_to`
  only cares whether focus is visible, not whether the view trails into dead
  plane. Fix: new pure `Viewport::settle_to_content(bbox)` (minimal-move clamp
  of the pan onto the content bbox on both axes — already-visible content never
  jumps) + shell `settle_viewport_to_content()` called from
  `remove_managed_window` ONLY when the closing window was in the active view
  (a cross-plane/scratchpad close never yanks the active view), before
  `sync_layout`. 6 new viewport unit tests; atlas-layout 131→137, workspace
  240. Display-gated → **user confirms the refill feel in daily use.**
- **OPEN: Discord freeze (2026-06-14), under investigation.** User launched
  Discord → small window stuck loading, then the whole session went
  unresponsive in ~10s freeze/catch-up cycles (input too), and `Super+Shift+E`
  "errored and didn't go back to greetd" (the loop was stalled; it did exit
  ~12s later). Discord's GPU process SIGSEGV'd (coredump); atlaswm did NOT dump
  core and its trace shows Discord's windows closing then a clean `Quit` — so
  the event loop was STALLED (classic GPU/EGL hang), not panicked. Root cause
  unconfirmed because **the session's stderr was discarded by greetd** — now
  FIXED: `--session` redirects stderr to
  `$XDG_STATE_HOME/atlaswm/session.log` (+ `.old`; RUST_BACKTRACE=1 via the
  launcher), commit 2412f99. atlaswm has **no XWayland**, so Discord runs
  native-Wayland on nvidia (the fragile path); the leading suspects are a
  dmabuf import / EGL stall on a buffer Discord submits. **Next: user rebuilds,
  reproduces, sends `session.log`.** Likely points to XWayland (the durable fix
  for Discord/Steam) and/or a render-path guard against a blocking GL call.
- **XWayland Phase 3 SHIPPED (2026-06-15), gated / HARDWARE-PENDING:** clipboard
  + primary selection bridged BOTH ways (the anvil pattern). **X→Wayland:** the
  `XwmHandler` selection methods mirror an X selection onto the seat
  (`set_/clear_data_device_selection` + primary, compositor-backed,
  `SelectionUserData=()`), `allow_selection_access` is gated on an X window
  holding keyboard focus (no background snooping), `send_selection` reads the
  Wayland selection back for an X paste. **Wayland→X:** `SelectionHandler`
  (handlers/mod.rs) forwards seat selection changes to `X11Wm::new_selection`
  and pumps a Wayland paste of an X selection via `X11Wm::send_selection` —
  which needed a `loop_handle` field on `AtlasState` (`AtlasState::new` now
  takes `&mut EventLoop<'static, …>`). Composes with wlr-data-control (managers
  see X copies). Build+clippy+240 tests; **needs the user's hardware run** (copy
  in an X app → paste in a Wayland app and vice versa, middle-click primary
  across the boundary). **XWayland is now feature-complete (Phases 0–3).**
- **XWayland Phase 2 SHIPPED (2026-06-15), gated / HARDWARE-PENDING:** X11
  window-op polish. Most of it was already there — focus/activation is Phase 0
  (`update_focus` surface-kind-aware), and window rules already match X11
  app-id/title at map time (Phase 1). Phase 2 adds: **fullscreen/unfullscreen
  requests** routed through the shared `set_fullscreen`, now surface-kind-aware
  (`X11Surface::set_fullscreen(true/false)` tells the X client; the dedicated
  fullscreen render path sizes it) — the high-value piece for **Steam games /
  Discord video**; **move/resize requests** → pointer grabs for FLOATING X11
  windows only (tiled ignore client move/resize like Wayland; grab built from
  the current pointer, no client serial — the Mod+drag pattern); **best-effort
  X-server stacking** (`X11Wm::raise_window` on the focused X11 window in
  `update_focus`); **live X11 titles** (`toplevel_meta` reads
  `X11Surface::title()`/`class()`, class = app-id; `query windows` shows them).
  **maximize/minimize are intentionally trait-default no-ops** — a tiled window
  already fills its slot, so that's the correct deny (and smithay has no
  `set_minimized`). No `property_notify` title event (Wayland emits none either
  — titles are polled, kept at parity). Shared `x11_window_id` helper dedups id
  resolution. Build+clippy+240 tests green; **needs the user's hardware run**
  (Discord/Steam display + move/resize/fullscreen + `query windows` titles).
  Phase 3 (clipboard/primary selection bridging X11↔Wayland) is the remainder.
- **XWayland Phase 0+1 SHIPPED + NESTED-CONFIRMED (2ad481b + 2cd1e31 +
  14e4839, 2026-06-14):** `echo $DISPLAY` → `:0` and **xterm tiles + takes
  input** nested under Hyprland — the full pipeline works (spawn → X11Wm →
  map_window_request → tile). A startup panic was fixed first (14e4839): the
  XWayland client carries `XWaylandClientData`, so `client_compositor_state`'s
  `get_data::<ClientState>().unwrap()` hit None when XWayland bound wl_output —
  now checks XWaylandClientData first (the new session.log capture surfaced it
  instantly). NOTE: xterm renders with a broken font ("cannot load font
  -misc-fixed-…") — that's missing X bitmap fonts, NOT atlaswm; real apps
  (Discord/Steam/Electron) bring their own rendering. The
  durable fix for Discord/Steam (X11 apps). Done the DRM way: spec
  `docs/superpowers/specs/2026-06-14-xwayland-design.md` + phased plan
  `…/plans/2026-06-14-xwayland.md`. **Phase 0** (behaviour-neutral): window
  lookup + focus are surface-kind-agnostic (`Window::wl_surface()` via
  WaylandFocus, not the xdg toplevel). **Phase 1** (subagent-built, opus-
  reviewed Wayland-neutral): smithay `xwayland` feature; xwayland-shell-v1
  advertised; `start_xwayland` (main, backend-agnostic — **works nested winit
  AND a DRM session**) spawns the server, on Ready starts `X11Wm` + exports
  `DISPLAY=:N` for children. X11 windows become `Window::new_x11_window` and
  flow through map_window / windows / Space / render / atlas-layout. Trait
  placement: loop is over `CalloopData` but the shell global dispatches through
  the Display (`AtlasState`), so `XwmHandler`+`XWaylandShellHandler` impl on
  BOTH — real logic once in a private `XwmHandlerImpl` on AtlasState, a macro
  forwards from both. `.toplevel()`-assuming paths made surface-kind-aware;
  shared `state::remove_managed_window` (old toplevel_destroyed body) handles
  both close paths. Override-redirect → `state.x11_unmanaged` (best-effort,
  panned — Phase-1 compromise). **Stubbed:** resize/move/maximize/fullscreen/
  minimize requests (Phase 2), clipboard X11↔Wayland (Phase 3), X11 IPC titles.
  Native Wayland path byte-identical (build+clippy+231 tests). **Next: user
  tests, easiest NESTED** (winit under Hyprland): `echo $DISPLAY`, xterm/
  Discord/Steam display+tile+input — then Phase 2/3.
- **Border/gaps consistency fix SHIPPED (b515017):** gaps + borders were only
  applied to the active plane (sync_layout); a monitor showing a non-active
  plane (divergent render) used raw placements → windows shifted up-left and
  lost borders when the pointer crossed to it. Factored into a shared
  `state::decorate(layout, …)` used by BOTH sync_layout and the DRM divergent
  render. Also added **borders on unfocused windows** (user request): unfocused
  tiled → new `border-unfocused` colour (focused→border-focus,
  unfocused-float→border-float). DEFAULT_CONFIG + config-reference updated.
- **Wallpaper → swaybg (CONFIRMED):** hyprpaper + the Hyprland
  `set-wallpaper.sh` need `hyprctl monitors` (Hyprland IPC, absent here);
  swaybg (`spawn-at-startup "swaybg" "-i" <wall> "-m" "fill"`) is the clean
  compositor-agnostic fix — user installed it, works.
- **waybar sound icon:** the module IS live (waybar is a pipewire client; sink
  fine/unmuted). Missing icon was a **glyph** thing — the FontAwesome speaker
  glyphs weren't rendering while the Material-Design network glyph did; fixed
  the user's `~/.config/waybar/config.jsonc` pulseaudio `format-icons` to
  Material-Design speakers (restart waybar to see). Not an atlaswm issue.
- **REAL atlaswm bug found + fixed (4ae546e): no frame callbacks to layer
  surfaces.** The render paths called `send_frame` on windows but never on
  layer surfaces, so a GTK bar (waybar) painted once on map and never redrew
  — any async module (a custom-script module, the clock) froze at its first
  value. The user's `custom/claude-usage` module showed blank: diagnosed by
  tee-ing waybar's child stdout (valid JSON received) → so script/config were
  fine (and worked under Hyprland); the missing frame callbacks were the
  cause. Both backends now `send_frame` to every `layer_map_for_output(..)
  .layers()` surface. Needs a rebuild + re-login to take effect.

**Resize ratios + cycles SHIPPED (2026-06-15), feel-test-pending** — bind
verbs to snap the focused window to a screen fraction: `width-set:<r>` (column
width), `height-set:<r>` (row height, H1 = whole row), `width-cycle:<r1>,<r2>,…`
/ `height-cycle:…` (nearest-rung → next, wrapping). Ratios are fractions
(`1/3`), decimals (`0.5`), or `1` = full (tiled-100%, neighbours pushed — NOT
the Mod+f overlay). Pure `Layout::{set_column_width_ratio, set_row_height_ratio,
cycle_column_width_ratios, cycle_row_height_ratios}`; `parse_ratio`/`_list` +
4 `KeyAction`s. Legacy `cycle-width` untouched. Commented DEFAULT_CONFIG +
config-reference examples. Spec/plan: `…/2026-06-15-resize-ratios*`.

**Text rendering + jump-to-window label overlay SHIPPED (2026-06-15),
feel-test-pending (Spec B of the window-navigation pair)** — atlaswm now has
TEXT RENDERING (it had none — only solid rects). `atlaswm/src/text.rs`
`FontRenderer` rasterizes a label string via **fontdue** (pure-Rust dep) into a
`MemoryRenderBuffer`, from a configurable font (`appearance { font "<path>" }`,
else a bundled DejaVu Sans Mono at `atlaswm/assets/`, its license kept
alongside); cached, dims returned for centring; rebuilt on live reload when the
path changes. Rendered via a single `AtlasRenderElement::Mem` variant (covers
the cursor sprite AND labels — render_elements! derives one `From` per inner
type, so two same-type variants conflict). **Jump-to-window** (`jump-to-window`
bind): label every window VISIBLE IN THE VIEWPORT with a letter badge (centred,
spatial y,x order), press the letter → `focus_window` (Spec A) it; Escape/any
other key cancels (input guard before binds, using the same `raw` keysym).
`atlaswm/src/labels.rs` pure (`assign_labels`/`label_hit`, char→keysym via
`xkb::utf32_to_keysym`); `AtlasState.labels: Option<LabelMode>`; badges
rasterized BEFORE the renderer borrow (so `&mut font` never overlaps it) and
prepended topmost below the cursor, in BOTH backends' normal path. Configurable
`appearance { font label-size label-fg label-bg label-keys }` (label-keys
default azerty home row `qsdfghjklm`). **SCOPED to normal view** — overview
already has click-to-jump and renders via a separate path (DRM has NO overview
render wired), so `enter_labels` no-ops in overview; **overview keyboard labels
are a documented follow-up**. Built inline-executed (6 tasks, gated each;
fontdue+MemoryRenderBuffer+render-element APIs verified live). 263 tests, clippy
clean; render is display-gated → **needs the user's eyes** (badges appear/centre,
letter jumps, font/colours/keys, azerty match). Spec/plan:
`…/2026-06-15-jump-to-window*`. **The window-navigation pair (marks + jump) is
now complete** (modulo overview-keyboard-labels). The text-rendering capability
also unblocks the interaction-feedback bar / window titles / submap indicator.

**Window marks SHIPPED (2026-06-15), feel-test-pending (Spec A of the
window-navigation pair)** — vim-style marks on WINDOWS: `mark-set:<name>` /
`mark-jump:<name>` / `mark-clear:<name>`, where the name's case picks scope —
lowercase = LOCAL (per-plane: same name = a different window on each plane),
all-uppercase = GLOBAL (one session table; jump follows the window across
planes). The shared `AtlasState::focus_window(id)` primitive (leave
overview/scratchpads → switch to the window's home plane → focus → center the
viewport) is the jump action, also exposed as a `focus-window:<id>` bind/IPC
verb (and the piece **Spec B's label overlay will reuse**). Pure
`atlaswm/src/marks.rs` (`mark_is_global` scope rule, `marks_vec` aggregation);
per-plane `Plane.marks` + `AtlasState.global_marks`; auto-clear on window close;
runtime-only (no config seeding — window identity isn't stable). IPC: `query
marks` + `Mark` set/cleared events; `WindowId::from_raw` added. mark-jump works
from overview (exits it); mark-set/clear inert there. Mirrors plane-anchors.
Built subagent-driven (6 tasks, two-stage review each + a final opus pass —
READY TO SHIP, 257 tests, clippy clean). Spec/plan:
`…/2026-06-15-window-marks*`. **Spec B (text rendering + jump-to-window label
overlay) is the remaining half** — the user chose "build both"; B is next and
reuses `focus_window`. NOTE: atlaswm has NO text rendering yet — Spec B must add
a minimal glyph renderer first (also unlocks the interaction-feedback bar,
window titles, submap indicator).

**wlr-layer-shell shipped (2026-06-14), feel-test-pending** — bars /
panels / launchers (waybar, eww, fuzzel) can anchor to a monitor edge.
`zwlr_layer_shell_v1` advertised via `WlrLayerShellState` on `AtlasState` +
a `WlrLayerShellHandler` (`atlaswm/src/handlers/layer_shell.rs`);
`delegate_layer_shell!`. Surfaces live in **per-output** Smithay layer maps
(`layer_map_for_output`, keyed by `Output`) — they belong to the
output/screen, NOT the infinite plane (so they are never panned/zoomed).
Built across 4 gated+committed stages: (1) protocol+state+handler
(advertise/accept; commit handler arranges + sends the initial configure);
(2) **render** — `output_elements` now returns
`Vec<LayerElement>` (`= RelocateRenderElement<ZoomedElement>`) and takes
`output: &Output` + a screen-space `content_offset`; content (windows +
tab strips) is the zoomed sheet wrapped in `Relocate(content_offset,
Relative)`, layer surfaces render screen-space (zoom 1.0, identity
Relocate) at the layer map's geometry, **z-ordered front→back: cursor,
overlay, top, [content], bottom, background**; both backends + the DRM
cursor path updated; (3) **exclusive zones** — per-output `OutputState.usable:
Rectangle<i32,Logical>` from `non_exclusive_zone()` drives the viewport
visible size + every plane's `reference_size` (active output) +
`content_offset = usable.loc`, and the pointer transform subtracts it; (4)
**input** — `surface_under(pos, screen)` consults `layer_under`
(overlay/top above windows, bottom/background below) in SCREEN coords,
returns the layer's surface in pos-space; an `Exclusive` layer surface
grabs keyboard focus on commit (self-heals as the launcher redraws),
released back to the focused window via `sync_layout`'s `update_focus` on
destroy. **The new `Relocate` wrapper at offset `(0,0)` is the identity
and `usable` stays the full rect with no layer surfaces, so a plain
session is pixel-identical / behavior-neutral** (verified by reasoning;
228 → still 227 tests, build+clippy clean per stage). **HARDWARE/DISPLAY-
GATED**: does-the-bar-appear / reserve-space / z-order / clickable /
launcher-focus are all **feel-test-pending** (no display in CI). **This
unblocks the interaction-feedback bar** (its IPC half — `atlasctl
subscribe` submap/mod/focus — already exists; now a real bar client can
anchor). Out of scope for now: layer popups beyond basic mapping;
multi-output Phase 3 interaction (one output today, the per-output map
already generalizes); the atlaswm feedback bar client itself. Spec:
`docs/superpowers/specs/2026-06-14-layer-shell-design.md`.

**spawn-at-startup shipped (2026-06-14)** — autostart for a bar/wallpaper/etc.
(the natural companion to layer-shell). A repeatable `spawn-at-startup "cmd"
"arg"...` config node (niri-style; first token = program), collected in
document order into `Config.startup: Vec<Vec<String>>` (via `ScalarOverrides`,
so `..resolved` carries it; user list replaces the empty default).
`main()` spawns each once after backend init through a new
`input::spawn_command`, tracked via `adopt_child` for reap-on-quit; **NOT
re-run on live reload** (the 1 Hz reload only refreshes config values).
Children inherit `WAYLAND_DISPLAY`/`ATLASWM_SOCKET`. Commented example in
DEFAULT_CONFIG + config-reference (drift test stays green); README note.
3 tests; atlaswm 86 tests. The default auto-terminal at startup is
unchanged (still always spawned) — disabling it is a separate future knob.

**`spawn:<command>` bind action shipped (2026-06-14, bdf3978)** — the
bind-side companion to spawn-at-startup, so a keybind can launch an app
launcher / screenshot / lock / anything (`KeyAction::Spawn` only ever
spawned the terminal before). Runs the command line via `sh -c` (args /
quoting / pipes / env work like Hyprland's `exec`), reusing
`spawn_command` (inherits `WAYLAND_DISPLAY`/`ATLASWM_SOCKET`, reaped via
`adopt_child`). Parsed `spawn:<cmd>` via `verb_arg` (trimmed, non-empty),
distinct from the `spawn-*` terminal verbs. Commented DEFAULT_CONFIG
example (wofi + grim) + config-reference (drift test green). **The user
switched their session to `mod "super"` + bound `Mod+r` →
`spawn:wofi --show drun …`** (their Hyprland launcher; wofi is a
wlr-layer-shell client so it gets the keyboard grab atlaswm already
implements). `~/.config/atlaswm/config.kdl` updated; **needs rebuild +
relogin** (the running old binary rejects the whole live-reload because
it can't parse `spawn:` → keeps last-good, so neither Super nor the
launcher apply until the new binary is in).

**Backend-aware `Mod` default SHIPPED (2026-06-14, 62f949f)** — the M3
config must-have is now complete: `mod "auto"` (the default) resolves to
**Super on a real session (DRM), Alt nested (winit)** instead of always
Alt. `Config::resolved_mod_for(session)`; `Backend::is_session()` +
`AtlasState::is_session()/resolved_mod()` thread the live backend into
bind matching (`lookup_in/lookup_bind`) and `ipc::mod_name`. So a session
user no longer needs an explicit `mod "super"` (the user's explicit
override still works and still wins). Headless, 231 tests.

**Protocol-maturity additions SHIPPED (2026-06-14), unit/compile-gated,
behaviour additive** — done in the autonomous "continue the roadmap"
session while the GPU was unavailable:
- **primary-selection** (6d71dc0) — `zwp_primary_selection_v1`, so
  middle-click paste works (smallvil only spoke `wl_data_device`).
  `set_primary_focus` rides `focus_changed` next to the clipboard.
- **wlr-data-control** (9043596) — `zwlr_data_control_v1`, so clipboard
  managers (cliphist/clipman) and **wl-clip-persist** (keep clipboard
  after the app closes) work. No client filter (wlroots-style).
- **wp_viewporter** (2385094) — client surface crop/scale (mpv, video,
  some GTK/SDL); handler-free, Smithay's surface render honours it.
- **relative-pointer** (7cfaa47) — `zwp_relative_pointer_v1`, raw mouse
  deltas for mouse-look. Additive: `pointer_moved` emits `relative_motion`
  alongside the absolute motion (DRM/libinput passes the device delta, winit
  passes None). The SAFE half of the gaming pair; **pointer-constraints
  (pointer-lock) deliberately deferred** — it restructures the live motion
  path and needs a native game + the user's eyes to verify (keyboard
  shortcuts still work under it, so it's recoverable, but not worth doing
  blind). All standard Smithay delegates; the wiring is verified
  (build/clippy/tests) but the two-client clipboard / viewport behaviour
  is only confirmable with real clients (user's session).
- **Appearance: focus border + gaps SHIPPED (f1b0a51 + 4a5a8ad),
  visual-test-pending** — user-picked from a menu. **Focus border**: the
  focused window gets a `border-focus` border, an unfocused float a
  `border-float` border, unfocused tiled none (replaces the old always-accent
  float border); config `appearance { border-width N  border-focus  border-float
  }`, default width 2. **Gaps**: `gaps N` (top-level, default 0 = gapless)
  insets each tiled tile by `gaps/2` in sync_layout (+ tab strips), so the
  border lands in the gap. Floats/fullscreen ignore gaps. Both render via the
  existing solid-rect strip pipeline; DEFAULT_CONFIG + config-reference updated
  (drift test green).
- **Secure lock screen SHIPPED (6a29bad), security-critical + test-pending** —
  ext-session-lock-v1 (swaylock/hyprlock/gtklock). `SessionLockManagerState` +
  `locked` + per-output `lock_surfaces`; handler in
  `handlers/session_lock.rs`. Render: `winit::lock_elements` draws ONLY the
  lock surface (or black) per output, chosen FIRST in both backends' render
  selection (before fullscreen/divergent/normal) → no content leaks while
  locked. Input (all `locked`-guarded): key filter forwards every key (no
  binds) to the focused lock surface, pointer motion/buttons go only to it,
  Mod+scroll zoom disabled, `handle_action` no-ops (IPC defence). Relies on the
  continuous render loop (no explicit redraw trigger). **VT switch is the
  last-resort recovery** (a crashed locker leaves a black locked screen by
  design). Needs careful interactive testing with a real locker.
- **idle-notify deliberately NOT done:** `IdleNotifierState<D>` needs
  `LoopHandle<'static, AtlasState>`, but atlaswm's loop is over
  `CalloopData` (a wrapper) — an architectural impedance, not a clean
  drop-in. Left for a dedicated session (auto-lock via swayidle would
  build on it; manual lock already works via `spawn:swaylock`). The other
  big roadmap items (gaming relative-pointer/constraints — input-path,
  XWayland, screen-share, eye-candy, interaction-feedback visual) need
  display/hardware/design and were intentionally not attempted blind.

**M5 Phase 1+2 Part A (backend abstraction) shipped (2026-06-13),
verified nested** — the structural groundwork for the DRM backend, built
subagent-driven (2 tasks, each reviewed, behavior-neutral nested, gated
green at 218 tests): per-output `OutputState { output, viewport }` held in
`AtlasState.outputs: Vec<OutputState>` + `active_output: usize` (winit =
1 output, `active_output` always 0) replacing the flat `viewport`/`output`
fields, with `viewport()`/`viewport_mut()`/`active_output_state()`
accessors; and a `Backend` enum (`atlaswm/src/backend/mod.rs`, currently
just `Winit(WinitGraphicsBackend)`, `winit()`/`winit_mut()` accessors)
replacing the concrete `backend` field so the DRM variant can coexist.
**Part B Tasks 3–7 DONE (code-complete); 3–5 HARDWARE-VERIFIED (2026-06-14):**
DRM session opens (libseat/udev/primary-GPU/GBM/EGL/GlesRenderer — Task 4),
and **modeset + per-crtc DrmCompositor render WORKS on the real RTX 3080 /
nvidia-open** (Task 5): both monitors (HDMI-A-1 + DP-1, 1080p60) light up
from a TTY via `scripts/test-drm.sh`. The "RTX 3080 DRM wildcard" is now
EMPIRICALLY DEAD — the KMS→GBM→EGL→GLES→present path runs on this card.
The `Unable to become drm master` warning is BENIGN under logind (only
gates VT-switch master drop/acquire, confirmed from Smithay source; modern
kernel grants modeset). Render-loop liveness needed a fix (empty-frame
timer re-arm) — done. **Tasks 6 (libinput keyboard, commit 98b8085), 6b
(pointer motion + cursor sprite, 712bd1d + e997661), and 7 (VT switch,
bafdd66) all shipped + pushed (2026-06-14), reviewed (APIs verified vs
smithay 0.7.0; 220 tests green; clippy clean) but NOT yet hardware-gated**
— the user runs the TTY gate via `scripts/test-drm.sh`.
  - **Task 6 (keyboard):** udev-seat `Libinput` context + `LibinputInputBackend`
    into calloop → the already-generic `AtlasState::process_input_event<I:
    InputBackend>` (winit untouched); context kept on `DrmBackend.libinput`.
  - **Task 6b (pointer):** relative motion (`InputEvent::PointerMotion`, was a
    no-op) now accumulates `event.delta()` onto `last_pointer_screen`, clamps
    to the output, and delegates to a shared `AtlasState::pointer_moved(raw,
    time)` (extracted from the absolute/winit arm — winit behavior-identical).
    **Cursor sprite** is DRM-only (winit's host draws it): `atlaswm/src/cursor.rs`
    loads the xcursor theme (default/left_ptr, `XCURSOR_THEME`/`_SIZE` env)
    into a `MemoryRenderBuffer` (Abgr8888 from `pixels_rgba`) with a
    synthesized-square fallback; `cursor_image` SeatHandler stores the
    `CursorImageStatus`; `render_surface` prepends the cursor topmost wrapped
    in an identity `RescaleRenderElement` (screen-space, zoom-independent),
    handling Hidden/Surface(client)/Named(themed). New `AtlasRenderElement::
    Cursor` variant (+`ImportMem` bound). dep: `xcursor`.
  - **Task 7 (VT switch):** the session notifier handles `SessionEvent`:
    PauseSession → `libinput.suspend()` + `device.drm.pause()` each; Activate
    → `libinput.resume()` + `device.drm.activate(false)` + per-compositor
    `reset_state()` + `render_surface` redraw to restart the vblank loop.
  **Remaining Part B for a polished session:** in-session quit bind on DRM
  (the only exit today is the script timeout / Ctrl+C / VT-away); per-output
  pointer + multi-output plane attach is Phase 3.
**Hardware finding:** a GL client (kitty) RENDERS fine under the DRM
backend even though it does NOT advertise a linux-dmabuf global yet — the
`libEGL … fd -1`/`MESA-LOADER` warnings are Mesa's loader probing+failing,
but NVIDIA's EGL (via GLVND) succeeds, so kitty drew its prompt on both
monitors. So #8 (explicit dmabuf global + format feedback) stays
worthwhile for broad client compat (pure-Mesa apps) + perf, but is NOT
blocking. `scripts/test-drm.sh` automates the TTY bring-up (stop DM →
run → restore). Remaining Part B is still hands-on hardware-gated. Plan:
`docs/superpowers/plans/2026-06-13-m5-phase12-drm-bringup.md` (Part A =
Tasks 1–2 done; Part B = Tasks 3–6 done, 7 pending; the DRM tasks are
specified as architecture + the anvil v0.7.0 reference + incremental
hardware gates). **Next: the user's TTY hardware gate** (keyboard +
mouse/cursor + VT switch via `scripts/test-drm.sh`), then Phase 3
(multi-output plane attachment + per-output pointer). The DRM in-session
quit already works (`Mod+Shift+e` → `loop_signal.stop()`, backend-agnostic
— NOT a loose end after all).

**M5 Phase 4 (greeter session) shipped + nix-build VERIFIED (2026-06-14,
7e10ff5):** `wayland-sessions/atlaswm.desktop` (Exec=`atlaswm --session`) +
a flake `packages.default` (`buildRustPackage` via `cargoLock.lockFile` — no
cargoHash to maintain; wraps the EGL/GBM/wayland/xkbcommon libs Smithay
dlopens) + a README "Run as a session" section (TTY test + NixOS
`sessionPackages` install). **`nix build .#atlaswm` succeeds** here (full
dep tree compiled): `$out/bin/{atlaswm,atlasctl}` (atlaswm is the wrapper
with LD_LIBRARY_PATH) + `$out/share/wayland-sessions/atlaswm.desktop`
installed. Only the actual greeter pick is left for the user's machine.

**Headless polish session (2026-06-14)** — done while the GPU was
unavailable, all unit-gated (workspace 224 tests, clippy clean).
**Round 1:** (1) M5 Phase 4 above; (2) **config hardening** (`single_arg`
guard, f471104 — see Roadmap, now DONE); (3) **geometric cross-cell focus**
(atlas-layout, 6c5d133 — see Tree backlog, now DONE); (4) **docs pass START**
(`docs/architecture.md`, `docs/mental-model.md`, `CONTRIBUTING.md`,
linked from README — see Documentation milestone).
**Round 2 ("next options"):** (5) **config reference**
(`docs/config-reference.md` = DEFAULT_CONFIG verbatim + a `include_str!`
drift-guard test `config_reference_doc_matches_default_config` so it can't
drift); (6) **xdg-system-bell** (`system_bell.rs` — see Roadmap, now DONE).
**Deliberately NOT done blind** (need feel-test / design): tree backlog
cross-axis eject (#2, UX-judgment) and toggle_tabbed/tabs-hold-subtrees (#3,
milestone-sized) — see Tree backlog for the proposed approaches.

**M5 Phase 0 (viewport extraction) shipped (2026-06-13), pending user
acceptance** (checklist: M5-phase0 plan Task 5 Step 4, 8 items): the
viewport (pan/zoom/at_fit + scroll-to-focus) moved OFF the per-plane
`Layout` onto a pure `atlas_layout::Viewport` type + a single shell-held
`AtlasState.viewport`; `Layout` is now pure content + focus +
`reference_size` (the default-column-width / row-height reference, the
content-only role the old `viewport_size` also played); `zoom.rs`
deleted (its ladder/fit/scroll math is `Viewport`'s now); the M3e zoom
verbs, anchors `center_on`/`viewport_center`, the pointer transform, and
the winit render all read `state.viewport`; scroll-to-focus is now an
explicit shell step (`AtlasState::scroll_to_focus()`) after
focus/geometry-changing ops (the ~24 internal `scroll_to_focus` calls in
`layout.rs`/`resize.rs` were removed). This is the **foundational M5
refactor** (a plane can no longer store a viewport, because one plane
will be shown by several monitors at different pan/zoom in later phases);
verified entirely **nested in winit** (no DRM code). Built green-at-every-
commit (218 tests; an opus correctness pass confirmed the scroll
placement matches the auto-scrollers exactly and single-plane ops are
behavior-neutral). **TWO INTENDED behavior changes** (the output-owned
viewport model arriving early — NOT regressions, this resolves M4a OPEN
flag #1): (1) **plane switch no longer "returns where you left off"
per-plane** — the single output viewport persists across planes and
scrolls to the new plane's focus; (2) **zoom now persists** across plane
switches and into gather (old: gather's throwaway layout was at 100%).
Both are coherent (the view never lands at a nonsense position) and are
the deliberate consequence of viewport-is-output-owned. The Minor
ToggleFloat-lift over-scroll (inert, arguably more correct) was left as-
is. Spec: `docs/superpowers/specs/2026-06-13-m5-drm-backend-design.md`
§2; plan: `docs/superpowers/plans/2026-06-13-m5-phase0-viewport-extraction.md`.
**Next: M5 Phase 1** (backend abstraction — `Backend` enum {Winit, Drm},
state holds `Vec<OutputState>`, the single `AtlasState.viewport` moves
into per-output `OutputState`). Then Phase 2 (DRM plumbing), 3
(multi-output + shared-plane attach), 4 (session/.desktop).

**plane-anchors (named viewport positions) shipped (2026-06-13), pending
user acceptance** (checklist: plane-anchors plan Task 7 Step 4, 8 items):
per-plane named plane points (viewport bookmarks). `anchor-set:<name>`
records the active plane's current viewport center; `anchor-jump:<name>`
**centers** the viewport on it (zoom-independent — the stored value is a
plane coordinate); `anchor-clear:<name>` drops it. Verbs are bindable +
`atlasctl action`, parsed like tags (trimmed, non-empty, via the
generalized `verb_arg`); **no default binds** (commented `marks`/`anchors`
DEFAULT_CONFIG example). Config `anchors { "mail" x=4000 y=0 }` section
**seeds plane 1** at startup and re-seeds (additively — removed entries
linger) on live reload. **Navigation-only** — spawn-at-anchor deferred
(the packed grid makes a tiled column at a free coordinate ill-defined;
revisit from real use). Pure `Layout::center_on`/`viewport_center`
(atlas-layout) + `atlaswm/src/anchors.rs` (`AnchorMap`,
`seed_config_anchors`, `anchors_vec`), unit-tested; the **matcher-free
viewport math is the piece a future spawn-at-anchor reuses**. Per-plane
storage on `Plane.anchors` (a `BTreeMap`); verbs operate on the active
plane (dismissing scratchpads first) and do NOT switch planes. Inert
while in overview (the existing `handle_action` guard). IPC: `query
anchors` (`[{plane,name,x,y}]` across planes) + `anchor` set/cleared
events; no snapshot field (anchors are config-ish, like tags). Trace:
`anchor set/jump/clear …` (plane numbers raw 0-based, consistent with the
rest). Gated green (224 tests, clippy clean) through the full multi-stage
review. **The one piece only the manual nested run validates is the
viewport jump/center feel + per-plane scoping.** Spec:
`docs/superpowers/specs/2026-06-13-plane-anchors-design.md`; plan:
`docs/superpowers/plans/2026-06-13-plane-anchors.md`. **Next: the DRM
backend (M5)** — atlaswm as the user's real login-screen session on the
RTX 3080 — starting with a minimal NVIDIA feasibility spike (boot one
monitor with the existing tiling) before the full backend.

**M4-rules (window rules + auto-tagging) shipped (2026-06-13), pending
user acceptance** (checklist: M4-rules plan Task 7 Step 4, 8 items): match
windows by app-id/title (**regex**) at map time and override **target
plane / tags / float / size / open-as-tab**; multiple matching rules
**cascade** (document order, later wins on a scalar; tags union). Config:
a `rules { rule { match app-id=".." title=".."  plane N; tag ".."; float
#true; size W H; open-as-tab #true } }` section (regex compiled at parse;
a bad pattern is a config error → last-good kept; commented
DEFAULT_CONFIG example). The engine is the **map-on-commit refactor**
(architecture A, the high-risk piece): `new_toplevel` no longer places the
window — it parks `(Window, InsertMode)` in `AtlasState.unmapped`;
`handle_commit` sends the bare initial configure on the first (no-buffer)
commit, then on the buffer commit reads app-id/title (`toplevel_meta`) and
calls `AtlasState.map_window`, which `evaluate`s the rules and places the
window (id minted on the **target** plane's layout; **non-following** — a
rule's plane does NOT switch active), applies tags, emits `window mapped`
+ per-tag `tag added`, syncs. Pure logic in `atlaswm/src/rules.rs`
(`RuleMatcher`/`evaluate`/`Placement`/`placement_for`/`centered_float_rect`,
unit-tested; the **matcher is shared with future plane-anchors**); a thin
`Layout::insert_float` + `focused_is_tabbed` in atlas-layout;
`ensure_plane` (autocreate without switching) in state. Precedence: `float
#true` > explicit per-spawn chord > `open-as-tab` > column. No new IPC
(resolved `plane`/`tags`/`floating` already surface on `query windows`).
Trace: `rule matched <id> ... -> plane=.. tags=.. float=.. tab=..`. Gated
green (209 tests, clippy clean); a multi-stage review incl. an **opus
correctness pass on the map-on-commit timing** (traced Smithay's
transaction-apply order — buffer bookkeeping settles before
`handle_commit`; the new map-on-commit is **strictly safer** than the old
place-at-`new_toplevel`, mapping later after the configure round-trip; all
7 timing/edge questions CORRECT, zero Critical/Important). **The one piece
only the manual nested run validates is the map-on-commit refactor** (the
no-rules regression item is its gate; plus app-id-set-by-buffer-commit
timing for real clients). Spec:
`docs/superpowers/specs/2026-06-13-m4-rules-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4-rules.md`. **M4 is now COMPLETE
pending acceptances** (planes/tags/gather/summon/overview/rules); next:
**plane-anchors** (named plane positions, reuses `RuleMatcher`), then the
**DRM backend (M5)** — the real-session end-goal — starting with a
minimal NVIDIA feasibility spike.

**M4d-2 (overview drag) shipped (2026-06-13), pending user acceptance**
(checklist: M4d-2 plan Task 4 Step 4, 8 items — test together with
M4d-1, the overview render is the shared manual-gated piece): in the
global overview, drag a window from one plane's cell to another to move
it between planes by id (a plain click still jumps; the prospective drop
cell highlights once you pass the move threshold). Press records
`overview_drag` (no immediate action — M4d-1 jumped on press); release
runs the pure `drag_outcome` helper (`atlaswm/src/overview.rs`, tested)
to decide Move / Jump / Cancel; `move_window_to_plane` (state.rs) does
the by-id move (`remove_window` on source, `adopt_window` on target,
`window_plane` update, no follow — you stay in overview), tags ride
along, id unchanged. No dragged-window ghost (drop-cell highlight is the
cue), no plane reorder, no new IPC event (re-query `windows` for the new
`plane`) — all deferred per the spec. Spec:
`docs/superpowers/specs/2026-06-13-m4d2-overview-drag-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4d2-overview-drag.md`. **M4d (global
overview) is now COMPLETE** (render + click-jump + drag between planes);
next per the decomposition: **M4-rules (window rules + auto-tagging)**.

**M4d-1 (global overview) shipped (2026-06-13), pending user
acceptance** (checklist: M4d-1 plan Task 6 Step 4, 9 items) — NOTE the
multi-plane render is compile-verified only; the manual nested run is
the real gate (a review-caught critical scale==1 bug — the rescale
fixed point overflowed to i32::MAX for any plane smaller than its cell,
pinning its windows to the output top-left — was fixed in `0b77ccb`).
A separate `overview: bool` mode renders every plane as a live scaled
mini-canvas in a grid (each plane's windows drawn via
`Window::render_elements`, independent of the Space, wrapped in a
per-cell `RescaleRenderElement`); the active plane gets an accent frame;
click a window to jump to its plane focused, click an empty plane to
jump there, then overview exits. Pure `overview_grid`/`overview_hit`
helpers (`atlaswm/src/overview.rs`) are shared by render + input and
unit-tested, so a positioning bug is render-transform-only, not logic.
Entry: `overview-toggle` verb OR zoom-out past fit (`Mod+z` at the last
rung → overview, so the ladder is `100% → 50% → fit → overview`); exit:
toggle again, zoom-in (`Mod+Shift+z`), Escape, or a jump. Navigation-only
— while in overview the normal binds are inert (cheap guard at the top of
`handle_action`, exit verbs excepted); live frames go to every window so
all mini-canvases keep drawing; entering dismisses any scratchpad. No
default bind (zoom-past-fit is the discoverable path; commented
DEFAULT_CONFIG example). IPC: `query overview`, `overview` in the
subscribe snapshot, `overview` enter/exit events. Spec:
`docs/superpowers/specs/2026-06-13-m4d1-overview-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4d1-overview.md`. **Drag windows
between planes in overview shipped as M4d-2 (above), completing M4d.**

**M4c-2 (summon) shipped (2026-06-13), pending user acceptance**
(checklist: M4c-2 plan Task 5 Step 4, 8 items): `summon-toggle:<tag>`
floats every off-active-plane window carrying a tag as interactive
floats over the current plane (toggle off to hide) — the second
scratchpad verb, an overlay where gather is a replacement. Reuses the
float machinery: a new `Layout::add_float(id, rect)` (foreign id as a
focused float, mirror of `adopt_window`; `remove_window` drops it),
`visible_size()` made pub, and pure `summon::summon_rects` cascade
geometry; state `AtlasState.summon: Option<Summon { tag, ids }>` with
`summon_toggle`/`summon_dismiss`. **Exclusion rule:** only windows whose
home is NOT the active plane are floated (a tagged window already on the
active plane stays tiled — summon complements it). **Mutually exclusive
with gather** (`dismiss_scratchpads` = both; each toggle dismisses the
other). Edge cases mirror gather: close prunes the overlay AND the home
plane with auto-dismiss when the last float closes, any plane verb
dismisses both first, fullscreen cleared on enter/dismiss, empty-set
toggle is a logged no-op, spawn-while-summoned lands tiled as normal. No
default bind (commented DEFAULT_CONFIG example). IPC: `query summon`,
`summon` in the subscribe snapshot, `summon` enter/dismiss events. Spec:
`docs/superpowers/specs/2026-06-13-m4c2-summon-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4c2-summon.md`. The gather/summon
scratchpad pair is now complete; **M4d (global overview) is next.**

**M4c (gather) shipped (2026-06-13), pending user acceptance**
(checklist: M4c plan Task 4 Step 4, 9 items): `gather-toggle:<tag>`
borrows every window carrying a tag — across all planes — into a
transient tiled view (`AtlasState.gather: Option<Gather { tag, layout
}>`, a throwaway `Layout` that `adopt_window`s the ids without moving
them); view-aware `active_layout()/_mut()` route all input/render/sync
into the gather while `active_plane_layout()/_mut()` keep spawn on the
real plane. Fully interactive (focus/resize/move/tab/fullscreen);
`gather-dismiss` (or the same tag again) restores every plane untouched
— it's a live borrow, nothing moves. Edge cases: spawn-while-gathered
lands on the real plane (appears on dismiss), close prunes the view AND
the home plane, any plane verb dismisses first, fullscreen cleared on
enter/dismiss, empty-tag toggle is a logged no-op. No default bind
(commented DEFAULT_CONFIG example). IPC: `query gather`, `gather` in the
subscribe snapshot, `gather` enter/dismiss events. Spec:
`docs/superpowers/specs/2026-06-13-m4c-gather-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4c-gather.md`. **Summon** (the same
borrow-by-tag as a floating overlay) shipped as M4c-2 (above).

**M4b (tags) shipped (2026-06-13), pending user acceptance**
(checklist: M4b plan Task 5 Step 4, 7 items): manual free-form labels on
windows, shell-side only (`AtlasState.window_tags: HashMap<WindowId,
BTreeSet<String>>`; the pure `atlas-layout` crate stays geometric).
Verbs `tag-toggle:<name>` / `tag-add:<name>` / `tag-remove:<name>` /
`tag-clear` on the focused window (bindable + `atlasctl action`), parsed
like `plane-switch:` (trimmed, non-empty); **no default tag binds**
(commented example only — tag names are user-specific). IPC: `query
tags` (`[{name, windows}]`, live aggregation), a `tags` array on `query
windows`, and `tag` added/removed events (one per tag; `tag-clear` emits
one `removed` per dropped tag). Tags ride with the window by id (plane
move / float / fullscreen are no-ops on them); dropped on close (no
per-tag close events — the `window closed` event suffices). Spec:
`docs/superpowers/specs/2026-06-13-m4b-tags-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4b-tags.md`.

**M4a (multiple planes) shipped (2026-06-13), pending user acceptance**
(checklist: M4a plan Task 6 Step 4, 10 items): a pool of planes, one
active per viewport, each keeping its own windows + pan/zoom — switching
restores where you left it. Verbs `plane-next`/`plane-prev`/
`plane-create`/`plane-close` (empty only), `window-to-plane-next`/`-prev`
(re-home + follow), `plane-switch:<n>` (1-based, autocreates the gap);
default `planes` submap on `Mod+o` plus quick `Mod+period`/`Mod+comma`.
Globally-unique ids via disjoint per-plane id-bases (base 0 = today's
sequence, zero layout-crate churn); explicit `window_plane` routing map;
`sync_layout` maps the active plane only. IPC: `query planes`, a `plane`
field on `query windows`, `plane` switch/created/closed events, and
`active_plane` in the subscribe snapshot. Spec:
`docs/superpowers/specs/2026-06-13-m4a-planes-design.md`; plan:
`docs/superpowers/plans/2026-06-13-m4a-planes.md`. **M4 decomposition**
(like M3, split into shippable sub-milestones), refined during M4b, M4c and
M4d: M4a (multiple planes) done; M4b (manual tags) done; M4c (gather)
done; M4c-2 (summon) done — **the gather/summon scratchpad pair is
complete**; M4d split too — **M4d-1 (global overview: all planes as live
mini-canvases past fit-plane, render + click-to-jump, on the M4a pool +
M3e zoom path) done; M4d-2 (drag windows between planes in the overview)
done (above) — M4d (global overview) is now COMPLETE** (render +
click-jump + drag); **next: M4-rules (window rules + auto-tagging)**.
**Decided 2026-06-13:** finish M4c/M4d on nested first, THEN the DRM
backend (M5, the real-session end-goal — see bottom). **Auto-tagging
by app-id/title — originally bundled into M4b — has MOVED to a dedicated
window-rules milestone** (M4-rules), alongside the rest of core-spec §4's
rules (per-app target plane / float / size / open-as-tab); the matcher is
shared with the plane-anchors work. Building a partial rules engine just
for tags now would be thrown away when the full engine lands.

**Two OPEN design choices flagged for the user (M4a):**
1. **Per-plane viewport ownership** — M4a stores pan+zoom per plane and
   restores it on switch (the WM-intuitive "return where you left off");
   the core spec frames the viewport as output-owned, which matters once
   multi-output (M5) lands. Reinterprets §3 of the spec slightly.
2. **Default bind keys** (`Mod+o` submap, `Mod+period`/`Mod+comma`
   quick-switch) — picked azerty-aware (top-row digits are shifted on
   fr, so `Mod+1..9` was avoided). Both are one-line config changes; the
   full keybind redesign is still its own deferred pass.
   **Tested 2026-06-13:** `Mod+comma` (prev) fires on azerty (`,` is
   unshifted) but `Mod+period` (next) does NOT — `.` needs Shift on fr,
   so the bare keysym never matches. Punctuation keysyms are NOT
   layout-normalized the way letters are (`raw_latin_sym` rescues
   letters, not punctuation), so any punctuation default is
   layout-fragile. User chose to **leave defaults as-is** and rebind
   personally, deferring the fix to the keybind-redesign pass (options
   on the table: `Mod+Page_Up/Down`, or drop the quick binds and keep
   only the submap). Also added `q` → `plane-close` to the `planes`
   submap (2026-06-13) — there was no keyboard path to plane-close at
   all (atlasctl-only, and atlasctl from an in-session terminal no-ops
   because that terminal makes the active plane non-empty). And the
   user got **stuck in the `planes` submap unaware** (no on-screen
   indicator a submap is active — trace showed 110s inside it):
   concrete evidence for the interaction-feedback bar (Escape always
   exits, but you can't see you're trapped). plane-close is empty-only
   by design. **Decided 2026-06-13:** closing the last window on the
   active plane **stays** on the now-empty plane (focus null) — user
   chose this over auto-switch/auto-destroy when they hit it; matches
   niri/sway (keep you on the focused workspace when it empties) and
   preserves close-all-then-respawn-here. Still open: whether to support
   destroying a *non-empty* plane (close/relocate its windows); and once
   named/declared planes exist, they should persist (be exempt from any
   future empty-plane cleanup).

**M3e (zoom ladder + fit-plane) shipped (2026-06-12), pending user
acceptance** (checklist: M3e plan Task 4 Step 5, 8 items): fixed-step
zoom ladder (`zoom-steps` config, default 1.0 0.5) ending in fit-plane
— the per-plane overview, stay-zoomed and fully interactive. `Mod+z` /
`Mod+Shift+z` / Mod+scroll step the ladder; `zoom-fit` / `zoom-reset`
actions; pointer transform unzooms before translating; rendering wraps
everything in `RescaleRenderElement` (identity at 100%); `query
viewport` reports `zoom`. Spec:
`docs/superpowers/specs/2026-06-12-m3e-zoom-design.md`; plan:
`docs/superpowers/plans/2026-06-12-m3e-zoom.md`. **M3 is now COMPLETE
pending acceptances**; M4 began with M4a (multiple planes, above) and
continues with M4b/M4c/M4d per the decomposition.

**M3d (IPC + atlasctl) shipped (2026-06-12), pending user acceptance**
(checklist: M3d plan Task 5 Step 4, 9 items): JSON-over-Unix-socket IPC
— `atlasctl action|query|subscribe` (snapshot-first event stream:
submap/focus/window/config), socket exported as `ATLASWM_SOCKET` to
spawned children, bounded subscriber outboxes so no client can stall
the session. Spec: `docs/superpowers/specs/2026-06-12-m3d-ipc-design.md`;
plan: `docs/superpowers/plans/2026-06-12-m3d-ipc.md`. Next in line was
M3e — zoom ladder + fit-plane overview (now shipped, above).

**M3c (resize) shipped and user-accepted (2026-06-12)** ("most things
work" — mechanics accepted; the missing *feedback* layer became the
interaction-feedback UX roadmap item below): weights for cells/split
children with innermost-first grow/shrink verbs in a `Mod+r` resize
submap, fine column width and whole-row height, float resize (keyboard
+ CSD), Mod+RightClick seam/quadrant drags, `resize { step-px
step-share }` config. Spec:
`docs/superpowers/specs/2026-06-12-m3c-resize-design.md`; plan:
`docs/superpowers/plans/2026-06-12-m3c-resize.md`. Next in line per the
M3b plan: M3d — IPC + `atlasctl`, then zoom/overview.

Action trace shipped (2026-06-12): `debug { trace #true }` appends every
bind (with submap context), resize outcome (`ResizeTarget` from the
layout), grab start/end, submap enter/exit, window map/close, and config
reload to `$XDG_STATE_HOME/atlaswm/trace.log` (fresh per session,
self-disabling on IO errors). Spec:
`docs/superpowers/specs/2026-06-12-action-trace-design.md`; plan:
`docs/superpowers/plans/2026-06-12-action-trace.md`.

M3b (submaps) shipped (2026-06-11): modal keysym→Action tables in the
config (`submaps { ... }`), entered by `submap:<name>` binds, Escape
always exits; default `pan` submap on Mod+w. Plan:
`docs/superpowers/plans/2026-06-11-m3b-submaps.md`.

**Submap UX (one-shot + toggle-exit) SHIPPED (2026-06-15), feel-test-pending**
— two general submap improvements (prep for the future groups submap, but
benefit all submaps). **One-shot:** a submap node with `oneshot=#true` exits
after its first bound action (unbound keys still swallow; Escape exits;
action-changes-submap wins) — sticky stays the default. Storage moved from
`Vec<(String, Vec<Bind>)>` to a `Submap { binds, oneshot }` struct
(`Config.submaps: Vec<(String, Submap)>`, `submap()→&Submap`); `oneshot` read
as a KDL property on the submap node, threaded through collect/merge/resolve
(user re-declaration's oneshot wins on merge). **Toggle-exit:** while a submap
is active, a press that resolves (root binds) to `submap:<active>` — the same
shortcut that entered it — exits (input filter, before the swallow); only the
active submap's own enter-bind toggles. Input/config layer only (no
atlas-layout). 264 tests, clippy clean; the feel is display-gated. Spec/plan:
`…/2026-06-15-submap-ux*`.

**Disconnected groups / free placement SHIPPED (2026-06-15), feel-test-pending
(idea #3 — the prerequisite for idea #1)** — a plane can hold multiple
disconnected tiled clusters ("groups"). `spawn-new-group` starts a fresh
cluster at the viewport top-left; `group-next`/`group-prev` switch between them
(restoring each group's focus). The model refactor used a **low-risk strategy**
(NOT the plan's route-every-method approach): the ACTIVE group stays as
`Layout.rows` so all ~50 grid ops are untouched; inactive groups live in
`Layout.others: Vec<Group{origin,rows,focus}>` + `active_origin`.
`layout_geometry` offsets the active grid by `active_origin` and appends each
`others` group (`place_grid` helper) → Phase 1 was byte-identical (the 146
layout tests are the proof). `add_group(origin)` stashes the active group into
others + creates the new active; `remove_window` drops an emptied inactive
group and **promotes** an inactive group when the active one empties;
`group_next(fwd)` rotates active↔others. Shell: `InsertMode::NewGroup{origin}`
→ `Placement::NewGroup` → `add_group`; `KeyAction::{SpawnNewGroup,GroupNext,
GroupPrev}`; verbs `spawn-new-group`/`group-next`/`group-prev` (commented
DEFAULT_CONFIG example pairs them with a `oneshot` groups submap).
**Interactions are free** — overview/settle/gather/summon/jump-to-window/
sync_layout all route through `placements()`, which now spans every group.
Built inline, phased (1 refactor → 2 spawn+lifecycle → 3 nav → 4 docs); 150
atlas-layout + 105 atlaswm tests, clippy clean; the on-screen feel is
display-gated. **OUT OF SCOPE (future):** moving windows BETWEEN groups,
repositioning a group, geometric cross-group focus. Spec/plan:
`…/2026-06-15-disconnected-groups*`.

**Group bulk-move + group tag SHIPPED (2026-06-15), feel-test-pending (idea #1
— the half that sat on disconnected groups)** — a connected group (= one
`Group`) is now a relocatable + taggable unit. **Bulk-move:**
`group-to-plane-next`/`-prev`/`group-to-plane:<n>` detach the focused (active)
group's whole `rows` tree intact and re-attach it to the target plane **just
right of that plane's existing content** (no overlap), then **follow**. Window
ids are unchanged (disjoint id-bases), so tags ride along for free; every moved
id is re-homed in `window_plane`. **Group tag:** `group-tag-toggle:<name>` (group-
aware — all-have → remove-all, else add-all) / `-add:` / `-remove:` /
`group-tag-clear` stamp the whole active group at once, reusing the tag store +
`Event::Tag` (so `query tags`, and **`gather`/`summon` on the tag = the
"temp-show a group" capability, FOR FREE**). New pure atlas-layout API: opaque
`DetachedGroup` + `Layout::{detach_active_group, attach_group,
active_group_window_ids}` (5 layout tests); the **detach-promotes-`others[0]`,
attach-stashes-active-to-`others`** mirror of `add_group`/`remove_window`. Float
focus / only-floats group → no-op; moving the only group off a plane leaves it
empty (close-last-window rule); inert in overview (not in the `handle_action`
allow-list); no new IPC types. Verbs bindable + `atlasctl action`. Built
subagent-driven (4 tasks, two-stage review each + a final whole-feature pass —
READY TO SHIP; atlas-layout 150→155, atlaswm 105→108, workspace 277, clippy
clean). The on-screen move-and-follow feel + group-tag-then-gather flow are
display-gated. Spec/plan: `…/2026-06-15-group-move-tag*`. **OUT OF SCOPE
(future, carried from disconnected groups):** moving windows BETWEEN groups,
repositioning a group, geometric cross-group focus, a group-drag in the global
overview. **The window-navigation / group ideas (#1–#5) are now all shipped.**

**Resize-target highlight SHIPPED (2026-06-15), feel-test-pending (interaction-
feedback — the in-compositor VISUAL half)** — while the resize submap is active,
the region a resize will affect is outlined on screen, fixing the confirmed pain
(growing a row to 2179px because `grow-y` on a solo column fell through to the
whole ROW with no cue). **Reactive:** on entering the resize submap the focused
window is outlined; after each resize press the affected region (column / cell /
row / split / float) is outlined — so the row fall-through shows on the FIRST
press. Driven by the `ResizeTarget` the resize verbs already return. Pure
`Layout::resize_target_windows(target)` (atlas-layout, 4 tests) maps a target to
its windows; the shell unions their rects and draws **4 plane-space
`SolidColorBuffer` edges** via the existing `tab_strips` pipeline (above windows,
zoom/pan with content), **active output only** (the DRM divergent arm is
untouched). State: `AtlasState.resize_highlight: Option<ResizeTarget>` (None
while a resize submap is active = highlight the focused window), gated at render
by `is_resize_submap_active()` (detects a resize verb in the active submap's
binds — robust to renaming, never the pan/planes submaps); reset on submap entry,
set from each resize arm, **no explicit clear needed** (the render gate handles
exit; strips recomputed each frame, never cached). Config `appearance {
resize-highlight "#e0af68"  resize-highlight-width 4 }` (0 width = off). No IPC.
Built subagent-driven (3 tasks, review each + a final whole-feature pass — READY
TO SHIP; atlas-layout 155→159, atlaswm 108→109, workspace 282, clippy clean).
The on-screen look (colour/width, the row-fall-through reveal, plane-space
tracking) is display-gated. Spec/plan: `…/2026-06-15-resize-target-highlight*`.
**The interaction-feedback roadmap item's BAR half already ships** (`contrib/
waybar/atlas-submap` via `atlasctl subscribe`); this is its visual half.

**Seam/quadrant highlight SHIPPED (2026-06-15), feel-test-pending (interaction-
feedback — the POINTER-driven visual half, completing the pair)** — shows the
seam (tiled) or edge/corner (float) a `Mod+RightClick` resize will move:
**predictively** while Mod is held (hover preview of the seam/edge under the
pointer, updates as you move) and **during the drag** (tracks the moving seam),
as plane-space line(s) in the `resize-highlight` colour/width. Reveals the
surprise corner-drag-also-grabs-the-whole-row-height-seam. Pure
`Layout::seam_lines(&SeamGrab)` maps a grab to plane-space segments
(anchor-validated like `drag_seam`; drifted seam skipped); `float_resize_edges`/
`float_edge_segments` give the float quadrant + edge lines and are **shared with
the pointer grab** (the inline quadrant math in input.rs was extracted). Shell:
`grabs::DragResizeViz` (`Seam(SeamGrab)` / `Float{id,edge_x,edge_y}`) stashed on
`AtlasState.drag_resize` at grab start, cleared on grab release;
`active_seam_strips()` sources from the stash during a drag (FIXED seams, live
geometry — no mid-drag jump) else a `mod_held()` hover (`element_under` → id →
`seam_grab`/quadrant), thickens segments into `SolidColorBuffer` rects, concat
into the strips slice at BOTH render call sites (active output only; DRM divergent
arm untouched). `mod_held` made `pub(crate)`. Inert in overview/lock/fullscreen
and for `MoveFloat`. No new config (reuses `resize-highlight`/`-width`; 0 = off),
no IPC. Built subagent-driven (2 tasks, review each + a final whole-feature pass —
READY TO SHIP; atlas-layout 159→164, atlaswm 109, workspace 287, clippy clean).
The on-screen look is display-gated. Spec/plan: `…/2026-06-15-seam-highlight*`.
**The interaction-feedback VISUAL layer is now complete** (keyboard resize-target
+ pointer seam/quadrant); the bar/indicator half ships via `atlas-submap`. Further
interaction-feedback (numeric size readout, etc.) is optional polish.

**Pointer constraints (pointer-lock + confine) SHIPPED (2026-06-15),
game-test-pending (gaming cluster — first sub-project)** — advertises
`zwp_pointer_constraints_v1` so games/3D apps get **mouse-look**: a `Locked`
constraint pins the cursor (no absolute move, no output switch) and delivers
ONLY the raw relative delta to the surface (`pointer_locked()` gates an
early-return in `pointer_moved`, reusing `last_pointer_focus`); a `Confined`
constraint clamps the motion to the window rect (pure `clamp_point`). Activation
is **lazy** — when the keyboard-focused surface carrying a constraint is hovered
(in-region). Pairs with the shipped `relative-pointer` (the delta source) +
XWayland (X11 games speak it too). **Safe escape (verified):** a focus change off
the locked surface deactivates it (`update_focus` hook — the keyboard is never
locked, so any focus keybind frees the mouse) AND an `unlock-pointer` verb
force-releases (commented `Mod+Escape` example; no default bind). The DRM cursor
is hidden while locked (game draws its own); winit untouched. State:
`PointerConstraintsState` + `constrained_pointer_surface` +
`last_pointer_focus`; `handlers/pointer_constraints.rs` (handler + delegate +
clamp). **The unconstrained motion path is byte-for-byte unchanged**
(`with_pointer_constraint` is None for normal surfaces) — the safety argument; no
config knob, no IPC (trace on activate/deactivate). Warp-to-`cursor_position_hint`
on release was deferred (mapping surface-local→global blind is error-prone; the
cursor reappears pinned). Built subagent-driven (3 tasks, review each + a final
whole-feature pass incl. a safety audit of the escape hatch — READY TO SHIP;
atlaswm 109→112, workspace 290, clippy clean). **Game-gated** — the user verifies
mouse-look + the escape with a real game (native Wayland or X11 via XWayland).
Spec/plan: `…/2026-06-15-pointer-constraints*`. **Gaming cluster now has
relative-pointer + XWayland + pointer-lock;** remaining gaming/screen-share
sub-projects (direct scanout, tearing-control, and the big one — screen sharing
via pipewire/xdg-desktop-portal) are still open, each its own spec.

**idle-notify + idle-inhibit SHIPPED (2026-06-15), session-test-pending (gaming
cluster) — AND the CalloopData→AtlasState refactor that unblocked it.** The
deferred blocker (`IdleNotifierState::new` wants `LoopHandle<AtlasState>` but the
loop ran over the `CalloopData` wrapper) is GONE: **`CalloopData` dropped, the
event loop now runs over `AtlasState` directly** (the wrapper was vestigial — the
`Display` lives in a calloop `Generic` source; its `display_handle` duplicated
`AtlasState`'s). `loop_handle` is now `LoopHandle<'static, AtlasState>`, and the
**xwayland `XwmHandler`/`XWaylandShellHandler` double-impl + forwarding macro
collapsed** to the AtlasState impls (`client_for_xwayland` moved onto AtlasState).
That refactor was **behavior-identical** (type/access only; reviewed for
behaviour-identity; the two winit `DisplayHandle` clones are the
Arc-shared-display, semantically equal; 290 tests unchanged). On top:
**ext-idle-notify-v1** via Smithay `IdleNotifierState` (handler in new
`handlers/idle.rs`; `notify_activity(&seat)` at the top of `process_input_event`
on every input — so an external `swayidle`/`hypridle` runs idle timeouts);
**zwp_idle_inhibit** via `IdleInhibitManagerState` + a tracked
`idle_inhibitors: HashSet<WlSurface>` feeding
`idle_notifier.set_is_inhibited(!empty)` (count-based — any live inhibitor pauses
the countdown; Smithay calls `uninhibit` on resource destroy so a crashed client
can't leave it stuck). No new config/IPC; atlaswm ships no built-in idle policy
(the user's daemon drives dim/lock/DPMS; DPMS/output-power-management is a
separate out-of-scope protocol — swayidle can still `spawn:swaylock` on timeout).
Visibility-aware inhibition (only-when-mapped) is a noted future refinement. Built
subagent-driven (3 tasks — the refactor reviewed for behaviour-identity, each idle
task reviewed, + a final whole-feature pass confirming inhibit feeds idle-notify
and the no-stuck-inhibition property — READY TO SHIP; workspace 290, clippy
clean). **Session-gated** — the user verifies the compositor still launches +
XWayland works (the refactor) and `swayidle` idles/resumes + a video suppresses it
(idle). Spec/plan: `…/2026-06-15-idle-notify-inhibit*`. **idle-notify also
unblocked built-in auto-lock** (below).

**Built-in auto-lock SHIPPED (2026-06-16), session-test-pending** — an
in-compositor idle→lock so the user no longer strictly needs an external
`swayidle` just to lock. `ext-session-lock-v1` has no built-in password UI (a
locker *client* must request the lock + own the unlock), so auto-lock **spawns
the configured locker on idle** — the same thing a `spawn:swaylock` bind does,
but on a timer. New top-level config block `idle { timeout <secs>  command
"<cmd>" }` (off by default — absent block / `timeout 0` / empty command =
disabled; `single_arg`+`parse_non_negative` guards; mirrors the `input` block;
commented DEFAULT_CONFIG + config-reference example, drift test green). A general
one-rule idle hook (`command` runs via `sh -c` like `spawn:`), **not** a full
idle daemon (no resume/multi-stage dim→lock — use swayidle for those). Mechanism:
`AtlasState.last_activity: Instant` reset at the single input choke point (top of
`process_input_event`, beside `notify_activity`) + `autolock_fired` re-arm guard;
checked on the **existing 1 Hz reload tick** via `maybe_autolock` (no new timer —
a lock timeout is minutes-scale, 1 s granularity is moot); on fire →
`spawn_command(["sh","-c",cmd])` + `adopt_child`. Idle-inhibit (a playing
video/game) **holds the clock fresh** each tick, so it's suppressed AND you get
the **full timeout again after it ends** (no lock-the-instant-it-stops). Guards:
`!self.locked` (no second locker over a manual/auto lock), `autolock_fired` (no
per-tick re-spawn in the sub-second before the locker grabs the session), reset
on any input + on `unlock` (clean re-arm, no stale `elapsed()` re-fire). Pure
`crate::autolock::should_autolock(elapsed,timeout,locked,fired,no_command)` gate
(6 unit tests); the disabled path is byte-for-byte unchanged (the safety
argument). No IPC. Built subagent-driven (4 tasks, reviewed — incl. an opus
whole-wiring pass tracing the inhibitor full-timeout-after, no-double-spawn,
re-arm, borrow safety, and live-reload; READY TO SHIP; workspace 301, clippy
clean). **Session-gated** — the user sets `idle { timeout 5  command "swaylock"
}`: leave input idle → swaylock appears; move the mouse first → no lock; play a
video → suppressed, full timeout after. Spec/plan: `…/2026-06-16-auto-lock*`.
**This is the auto-lock follow-up idle-notify unblocked.**

**Screen sharing #1 — wlr-screencopy output capture (shm) SHIPPED (2026-06-16),
session-test-pending** — the first of FOUR screen-share sub-projects (Route A:
atlaswm speaks `wlr-screencopy`, the external **xdg-desktop-portal-wlr (xdpw)**
does the D-Bus portal + picker + pipewire). This MVP lets xdpw capture a whole
monitor → Meet/Discord/OBS screen share works (CPU-readback path). Smithay 0.7
has **no screencopy helper**, so the two globals are **hand-wired** in
`atlaswm/src/screencopy.rs` (the `system_bell.rs` pattern) using the
`wayland-protocols-wlr` bindings Smithay already re-exports (`smithay::reexports::
wayland_protocols_wlr` — **no new dep**, version-matched). Flow: `capture_output`
advertises an `Xrgb8888` shm buffer (output mode size, stride w*4) + `buffer_done`;
`copy`/`copy_with_damage` validate the client buffer (format + pure
`shm_dims_ok(w,h,stride,…)`, 5 unit tests) and park a `PendingScreencopy{frame,
output,buffer}` on `AtlasState.screencopy_pending`; the **DRM render path**
(`render_surface`), right after `render_frame` composites an output, calls
`screencopy::service_screencopy` which re-renders that output's SAME composited
`elements` into a **separate offscreen `GlesTexture`** (`Offscreen::create_buffer`
→ `Bind::bind` → `OutputDamageTracker::render_output(age 0)`), reads it back via
**`ExportMem`** (`copy_framebuffer` → `map_texture`) and row-copies (stride/offset
honored, bounds-checked) into the client shm buffer, then sends `flags(YInvert)`
(GLES readback is bottom-up) + `ready`. **`failed()` on every reject** (nested
winit / locked / region / unresolved output / bad buffer / render error) so xdpw
never hangs. **Safety:** the offscreen render is fully independent of scanout — with
no screencast client `service_screencopy` sees an empty Vec and does nothing, so a
plain session is byte-for-byte unchanged; a lock engaged after a copy is parked
captures the **locker** (the render path's `elements` are lock-only when locked),
never the desktop. Cursor follows the composited frame (xdpw embeds it by default);
the `overlay_cursor`-exclusion, region capture, dmabuf zero-copy, and
`copy_with_damage` damage events are the **later sub-projects** (#2 dmabuf, #3
cursor/region/damage, #4 NixOS xdpw wiring). **Known limitations** (deferred): a
parked frame for a hot-unplugged output lingers until the client destroys it
(hotplug gap); `already_used` not enforced for a non-conformant client's
post-service re-`copy`; the synchronous per-frame readback may want a perf pass
(cache the offscreen / cap fps) under sustained 1080p60 capture. Built
subagent-driven (4 tasks, reviewed each + an opus whole-feature pass confirming
disabled-path inertness, the borrow ordering, the age-0 full-render — black-frame
risk LOW, no-double-ready, and the lock-no-leak property; READY TO SHIP; workspace
306, clippy clean). **Session-gated** — the user must install xdpw (NixOS:
`xdg.portal.wlr.enable = true` + `config.atlaswm."org.freedesktop.impl.portal.
ScreenCast" = ["wlr"]`; chooser `dmenu`/wofi picks a WHOLE monitor since #1 is
full-output) and relogin, then share a monitor via OBS "Screen Capture
(PipeWire)" / `wf-recorder` / a Meet "Share screen" → the monitor (bars included)
appears. Spec/plan: `…/2026-06-16-screencast-wlr-screencopy*`.

**Screen sharing #2 — wlr-screencopy dmabuf zero-copy SHIPPED (2026-06-16),
session-test-pending** — the perf upgrade over #1's shm CPU readback (#2 of 4).
`capture_output` now advertises a `linux_dmabuf(Xrgb8888)` frame event ALONGSIDE
the shm `buffer` (both offered; client picks); `copy` branches on
`smithay::backend::renderer::buffer_type` into `CaptureKind::{Shm, Dmabuf}` (pure
`dmabuf_dims_ok(w,h,fourcc,…)` validates a dmabuf, 3 unit tests) and parks the
kind; `copy_one` dispatches → **`copy_one_dmabuf`** binds the CLIENT'S dmabuf as
the render target (`GlesRenderer: Bind<Dmabuf>` via `get_dmabuf`), renders the
output's elements **straight into it** (GPU→GPU, no `glReadPixels`), `Renderer::
wait`s the render `SyncPoint` BEFORE `ready` (so the client never reads a
half-drawn buffer), and sends **NO `y_invert`** — a direct render is upright,
unlike the shm readback's bottom-up flip (THE one display-gated behaviour). The
**shm path is byte-identical** (`copy_one_shm` = the old `copy_one` verbatim,
confirmed by diff) so a shm/non-dmabuf client behaves exactly as #1. **Fallback by
construction:** a dmabuf get/bind/render/wait error → `failed()` → the client
retries with shm (single-GPU box; an unsupported client modifier just falls back).
No config/IPC. Built subagent-driven (4 tasks, reviewed each + an opus
whole-feature pass confirming shm-unchanged, the dmabuf lifetime/borrow/sync —
wait-before-ready, full failed() coverage, no double-ready, and the principled
no-y_invert; READY TO SHIP; workspace 309, clippy clean). **Session-gated** — with
xdpw installed, a screen share (OBS PipeWire / Meet) typically negotiates
**dmabuf** on the GPU; verify the capture is correct (esp. orientation — if a
dmabuf capture is vertically flipped, the fix is a one-line `Flags::YInvert` on the
dmabuf path) and CPU is lower than #1's readback. Spec/plan:
`…/2026-06-16-screencast-dmabuf*`. **Remaining: #3 cursor-exclusion, #4 NixOS
xdpw wiring + docs.**

**Screen sharing #3 — wlr-screencopy cursor-exclusion SHIPPED (2026-06-16),
session-test-pending** — honor `overlay_cursor=false` (the ScreenCast portal's
hidden-cursor mode): exclude the cursor from a capture; `true` keeps it (today's
behaviour). #3 of 4. **Scoped to cursor-exclusion only** — region capture
(`capture_output_region`, still `failed()`) and `copy_with_damage` damage events
were deliberately DROPPED (region isn't requested by the whole-output xdpw chooser;
damage is an optimization clients work without). Mechanism: re-store the
`overlay_cursor` flag on `ScreencopyFrameData`/`PendingScreencopy` (#1 had parsed
+ dropped it); since **`LayerElement` is NOT `Clone`** (`Rescale`/
`RelocateRenderElement` derive only `Debug`) the cursor can't be recombined per
frame — instead exploit that the render path builds the combined list
**cursor-first**, record `cursor_count = cursor_elements.len()`, and
`service_screencopy` **slices**: `overlay_cursor ? elements : &elements[cursor_count..]`
before `copy_one`. So **both shm + dmabuf inherit it for free** (the slice is above
`copy_one`), `render_frame`/scanout is byte-unchanged, `overlay_cursor=true` is
byte-identical to before, and the slice is provably panic-free (`cursor_count <=
elements.len()`; a non-pointed output has `cursor_count==0`). No clone, no config,
no IPC, no new tests (a stored bool + a sub-slice). Built subagent-driven (3 tasks,
reviewed — incl. a whole-feature pass confirming all seven properties; a
review-caught design fix: the original clone-based split was replaced with slicing
when `LayerElement` turned out not to be `Clone`; READY TO SHIP; workspace 309,
clippy clean). **Session-gated** — with a share active, an app/portal requesting
cursor-hidden removes the cursor from the shared frame; embedded keeps it. Spec/plan:
`…/2026-06-16-screencast-cursor-exclusion*`. **Only #4 (NixOS xdpw wiring — config
already applied — + user docs) remains.**

**Screencast #4 — portal activation-environment fix SHIPPED (2026-06-16, commit
934c14d), session-test-pending** — the FIRST real screen-share attempt (Google
Meet in Firefox) failed: **"Meet must be authorized to share your screen" even
after allowing it.** Diagnosed live in-session (Claude has Bash in the running
atlaswm session): the whole wlr-screencopy capture path was already correct — the
break was **session integration**. `xdg-desktop-portal` is started by D-Bus/
systemd activation with its OWN environment, which did **NOT** contain
`XDG_CURRENT_DESKTOP=atlaswm` (`systemctl --user show-environment` lacked it;
`atlaswm-portals.conf` exists + correctly maps `ScreenCast=wlr`, but the portal
keys config-matching on `XDG_CURRENT_DESKTOP`). So the portal never matched the
config, never routed ScreenCast to the wlr backend (`wlr.portal`'s `UseIn` list
also lacks `atlaswm`), and **never even exposed the ScreenCast interface** on
`org.freedesktop.portal.Desktop` → `getDisplayMedia` got nothing. PROVEN: after
`dbus-update-activation-environment --systemd WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
…` + a portal restart, `busctl --user introspect …` showed ScreenCast appear.
**Fix (main.rs `update_activation_environment`):** in a real session (DRM), after
backend init sets `WAYLAND_DISPLAY`, run `dbus-update-activation-environment
--systemd` for `WAYLAND_DISPLAY`/`XDG_CURRENT_DESKTOP`/`XDG_SESSION_TYPE`/
`XDG_SESSION_DESKTOP` — exactly what sway/Hyprland sessions do; nested winit skips
it (must not clobber the host's activation env); best-effort (logged on failure).
Build+clippy+tests green. **The running session was hand-fixed (ephemeral); the
committed fix needs rebuild+relogin.**

**…but the env fix was NECESSARY, not SUFFICIENT — second blocker found + fixed:
the DRM backend never advertised `zwp_linux_dmabuf_v1` (#8).** After the env fix
ScreenCast correctly routed to wlr, but xdpw then died: `Compositor supports
neither ext_image_copy_capture or wlr_screencopy!` (+ systemd `start-limit-hit`
from retries — clear with `systemctl --user reset-failed
xdg-desktop-portal-wlr`). Diagnosed by running `xdg-desktop-portal-wlr -l TRACE`
manually against atlaswm: it binds `zwlr_screencopy_manager_v1 (Version 3)` but
its global list has **no `zwp_linux_dmabuf_v1`**. xdpw 0.8.2 source
(`wlr_screencast.c`) requires BOTH: `else if (ctx->screencopy_manager &&
ctx->linux_dmabuf)`. atlaswm's dmabuf global existed ONLY in `winit.rs` — the M2a
dmabuf was winit-only; the M5 DRM backend never wired it (= roadmap #8, deferred
as "not blocking" — it BLOCKS screen-share). **#8 SHIPPED (commit 365aa9a):**
`create_drm_dmabuf_global` (backend/drm/mod.rs) creates the global from the
primary GPU's `GlesRenderer` at the end of `init_drm` (v4 + default feedback when
the render node is known via `EGLDevice::try_get_render_node`; v3 fallback — xdpw
handles both), and `dmabuf_imported` (handlers/dmabuf.rs) now routes to whichever
backend is active (was winit-only). Additive (non-dmabuf clients unaffected;
per-buffer import failure falls back to shm). Also should quiet the `libEGL fd -1`
warnings + give Mesa clients hardware accel. Build+clippy+tests green.

**🔴 #8 (365aa9a) REVERTED (955a19a) — it BROKE nvidia EGL on the real session.**
After rebuild+reboot, GL clients failed `EGL: Failed to get EGL display: EGL
failed to allocate resources for the requested operation` (session.log) — **kitty
wouldn't spawn**, apps slower; the user had to VT back to Hyprland. The prior run
(no dmabuf global) had only benign MESA-LOADER warnings and WORKED. So advertising
linux-dmabuf flipped nvidia clients onto an EGL path that fails "allocate
resources" on this RTX 3080. Root cause within #8 NOT pinned (feedback
main_device / modifier table / GBM-vs-EGLStream) — needs IN-SESSION iteration. The
**glvnd nvidia-pin (d518538) was ALSO reverted (cd4b3f1)** precautionarily (same
rebuild; removes the Mesa fallback). **KEPT: the env push (934c14d)** — harmless
(apps spawned in the log; doesn't touch EGL). **LESSON: never ship a blind
GPU/EGL change the user can only test via a full rebuild+relogin — a failed one
locks them out. Next time iterate on a TTY with `scripts/test-drm.sh`, ONE change
at a time, reading session.log, before any session rebuild.** #8 is still the
right screen-share fix; it needs an nvidia-correct, in-session-tested
implementation. (The 2-monitor `slurp` chooser is still a later step too.)

**✅ #8 RE-SHIPPED + TTY-VALIDATED (2026-06-17, commit e02e68f): the dmabuf
global was missing its REQUIRED companion — explicit sync.** Dug into WHY the
dmabuf global broke nvidia EGL: NVIDIA's egl-wayland reads its render device from
`zwp_linux_dmabuf_v1` and then uses the dmabuf + **explicit-sync** path;
advertising linux-dmabuf WITHOUT `wp_linux_drm_syncobj_manager_v1` made nvidia
client EGL init fail (`EGL_BAD_ALLOC` / "failed to allocate resources") → kitty
wouldn't spawn. Pinned it by comparing against **Hyprland on this same RTX 3080**
(`wayland-info`): Hyprland advertises `zwp_linux_dmabuf_v1` v5 + **`wp_linux_drm_syncobj_manager_v1`
v1** + `wl_drm` v2 and screen-share works. Fix: re-add the dmabuf global AND add
smithay's explicit sync (`DrmSyncobjState`, created when `supports_syncobj_eventfd`
— a new `handlers/syncobj.rs` + `state.syncobj_state` + `create_drm_syncobj_global`
in init_drm). **VALIDATED on a TTY** via `scripts/test-drm.sh` (the lesson
applied — NOT a blind rebuild): both globals log "created", both monitors modeset,
waybar+clients connect, XWayland ready, **kitty RENDERS**, ZERO EGL
allocate-resources errors. winit path unaffected (syncobj is DRM-only). The glvnd
nvidia-pin stays reverted (separate, re-introducible later, test alone).
**Phase 3 DONE — Meet screen-share CONFIRMED WORKING in-session (2026-06-17)**
after rebuild+relogin (chooser = the user's `wofi --dmenu`, NOT slurp; slurp was
unneeded). The dmabuf global also incidentally **fixed most of the spawn latency**
(it killed the MESA `fd -1` retry; kitty spawn ~0.6s→~0.35s with NO glvnd pin —
the pin is now low-value, stays reverted).

**Phase 2 — explicit-sync acquire-fence blocker SHIPPED (commit 93b3f01),
TTY/daily-test-pending.** Daily use surfaced intermittent **tearing/blinking**
(Slack in Firefox) — the explicit-sync correctness gap: smithay only caches the
acquire/release points and assumes the acquire fence is signalled at commit; Phase
1 skipped the blocker. Fix: a per-surface pre-commit hook
(`handlers/syncobj.rs::register_acquire_blocker`, wired in
`CompositorHandler::new_surface`) that, for an unsignalled acquire fence,
`generate_blocker()` + `compositor::add_blocker` defers the commit until the
fence's eventfd fires (then `blocker_cleared` re-evaluates). Common path (no
syncobj / already-signalled) = zero overhead. Lower risk than Phase 1 (doesn't
touch EGL/spawn → can't lock out; worst case a client window stalls, VT-
recoverable). Build+clippy+tests green; "blinking gone" is daily-use-gated.

**Screencopy version-gating + region capture SHIPPED (2026-06-16),
HARDWARE-FOUND + grim-CONFIRMED** — two real bugs surfaced the FIRST time
the user ran a wlr-screencopy client in-session (WAYLAND_DEBUG traces of `grim` +
`wf-recorder` on the RTX 3080), after a reboot got the new binary live (a stale
pre-screencopy compositor was the long red herring — `nixos-rebuild switch` +
relogin didn't kill the running one; reboot did). (A) **version-gating:**
`begin_screencopy` sent the **v3-only** frame events `linux_dmabuf` (event 5) +
`buffer_done` (event 6) unconditionally → a v1 client (grim binds v1) hit
"zwlr_screencopy_frame_v1 has no event 5" → protocol error/crash. Fixed: gate both
behind `if frame.version() >= 3` (the `buffer` event 0 is all-versions). (B)
**region capture:** `capture_output_region` was `failed()` (#3 wrongly deferred
it on the assumption "region is never requested") — but **wf-recorder uses
`capture_output_region` even for a whole monitor** (full rect, over shm). Fixed:
store a `region: Rectangle` on the frame (`capture_output` = full output via
`region_req=None`; `capture_output_region` = the given rect), advertise+validate
at the **region** size, and `copy_one_shm` reads back the sub-rect via
`copy_framebuffer(region)` from a full-output offscreen. **dmabuf is
full-output-only** — a sub-region dmabuf → `failed()` → client falls back to shm
(decided: nothing the user runs hits dmabuf+sub-region; full-output dmabuf keeps
#2's zero-copy direct render, byte-unchanged). The **full-output `capture_output`
path is provably byte-equivalent** to before (region == whole output →
`copy_framebuffer(full rect)`), so xdpw/OBS/Meet (v3 + `capture_output`) are
unaffected. New pure helpers `region_in_output`/`is_full_output` (5 unit tests).
Built subagent-driven (4 tasks, reviewed — incl. an opus whole-feature pass
confirming the version-gate, the no-regression full-output path, the dmabuf
restriction, bounds-safety, and intact cursor-exclusion; READY TO SHIP; workspace
314, clippy clean). **LESSON: my #3 "region is never requested" YAGNI call was
wrong — only hardware testing caught it.** Spec/plan:
`…/2026-06-16-screencast-region-and-version-gate*`. **CONFIRMED in-session
2026-06-16 (Claude drove `grim` via `nix run nixpkgs#grim` from inside the live
atlaswm session, then visually inspected the PNGs):** full-output `grim`
(v1 + capture_output + **shm readback**) is **correctly oriented** (no
vertical flip — the `YInvert` flag is right; waybar top, wallpaper sky-up,
readable text); `grim -g "200,150 640x400"` (capture_output_region — the
previously-`failed()` path) returns a **clean upright sub-rect**; `grim -o DP-1`
captures that one monitor. Bonus: v1 grim ran with **no `"has no event 5"`
protocol crash** (version-gate works) and **no cursor in any capture** (grim
defaults `overlay_cursor=false` → cursor-exclusion #3 honored). **`wf-recorder`
also confirmed (v3 path):** a 4 s DP-1 recording (`nix run nixpkgs#grim` was
shm; `wf-recorder` exercises `copy_with_damage` + full-output
`capture_output_region`) extracted to an **upright** frame via `nix shell
nixpkgs#ffmpeg` — and `WAYLAND_DEBUG` showed atlaswm correctly **advertises BOTH**
`buffer` (shm) and `linux_dmabuf` frame events while wf-recorder picked **shm**
(software libx264 reads back to CPU). **Still user-gated — the dmabuf zero-copy
path (#2):** every self-drivable client used shm (grim is shm-only; wf-recorder
software→shm; forcing `-c h264_nvenc` failed with `Cannot create hw frames
context` headless), so the dmabuf **direct-render orientation** (no `y_invert`,
unlike shm's `YInvert`) is UNVERIFIED. It's exercised by a real dmabuf-negotiating
client — **xdpw/OBS/Meet** screen-share. If that capture is vertically flipped,
the fix is the one-line `Flags::YInvert` on the dmabuf path.

M3a (KDL config + live reload) shipped (2026-06-11): config at the XDG
path drives binds, xkb input, and colors; bad config never takes the
session down (load errors fall back, live reload via 1 Hz mtime poll
keeps last-good). Plan: `docs/superpowers/plans/2026-06-11-m3a-config.md`.

M2e (floating + fullscreen) shipped, **pending user acceptance**
(checklist: M2e plan Task 5 Step 4): float toggle with accent border,
move grab (Mod+drag), fullscreen incl. client requests.

M2d (recursive splits) shipped, **pending user acceptance** (checklist:
M2d plan Task 9 Step 4): cells hold arbitrary trees of h/v splits and tab
groups (weights/ratios landed later in M3c), spawned in place with
Alt+Ctrl+Return / +Shift. Focus, move, force, and
close all walk the tree. Whole-milestone review passed (71 tests, zero
critical findings); minor notes in the tree backlog below.

Tree backlog (from the M2d review, all minor):
- ~~direction-blind cross-cell focus entry~~ **DONE (2026-06-14, 6c5d133):**
  `focus_dir` now enters a neighbouring cell's tree geometrically via
  `Layout::entry_leaf_for` + `node::visible_leaves` — lands on the visible
  leaf touching the entry edge nearest the departing window's cross-axis
  center (Right from a low window into a top/bottom split → bottom pane).
  Pure atlas-layout, 2 new tests. (Within-cell `tree_neighbor` entry still
  uses first/last — a possible follow-up for full consistency.)
- ~~cross-axis eject placement is coarse~~ **DONE (2026-06-14, 91a07de):**
  user signed off on the semantic (key direction determines spatial result,
  niri/sway-style). `eject_one_level` is now axis-aware: same-axis (press ==
  grandparent split axis) pops one level in as before (all prior tests
  unchanged); cross-axis (perpendicular, or cell-root) makes the leaf LEAVE
  the cell tree — new cell above/below for Up/Down, new column left/right for
  Left/Right. 3 new tests; atlas-layout 128→131. **Feel-test pending** (the
  user validates the eject feel on real pixels when next nested/at a TTY).
- toggle_tabbed flattens split subtrees irreversibly — STILL OPEN, milestone-
  sized: `Node::Tabs { windows: Vec<WindowId> }` is FLAT (tabs hold bare
  windows, not subtrees). Letting a tab hold a whole split/tab subtree is a
  data-model change touching place/focus/resize/remove across node.rs — a
  designed feature ("tabs can hold subtrees"), not a quick fix; not done blind.

M2c (tabs) shipped and user-accepted (2026-06-11): a column's stack collapses into a tabbed cell (Alt+t),
Alt+Tab cycles, hidden tabs are unmapped, and the compositor draws its
first own pixels (solid-color tab strips).

M2b (2D sheet) shipped and user-accepted (2026-06-11): keyboard window movement (Alt+Shift+hjkl) with row
creation at the sheet's edges, column width presets (Alt+s; Alt+r was stolen by the host Hyprland bind), pan rebound
to Alt+Ctrl+hjkl. Next: M2c — recursive container trees + WM-level tabs,
then M2d — floating, fullscreen, pointer move/resize grabs.

M2a (client polish) shipped and user-accepted (2026-06-11): server-side decorations, linux-dmabuf v4 with
render-node feedback (hardware-accelerated clients), clean shutdown that
reaps spawned terminals.

Still relevant: keyboard layout comes from `XKB_DEFAULT_*` env vars until
the M3 config (user's layout is **azerty/fr** — don't test with bare
qwerty assumptions).

## Decision queue (for the user — none blocking, 2026-06-11 evening)

1. **M2d acceptance run** — checklist in the M2d plan (Task 9 Step 4,
   9 items). Everything is shipped, reviewed (one re-flatten polish
   applied post-review), and gated green (74 tests).
2. **M2e acceptance run** — checklist in the M2e plan (Task 5 Step 4,
   8 items, YouTube fullscreen included). Shipped, reviewed (four review
   fixes applied), gated green (80 tests).
3. **Floats + keyboard focus** — M2e makes Alt+hjkl a no-op on floating
   windows (click to leave). Fine as interim, or want a cheap
   keyboard escape hatch in M2e already?
4. **M3d acceptance run** — checklist in the M3d plan (Task 5 Step 4,
   9 items, two-subscriber kill -9 test included). Shipped through a
   multi-stage review with a hardening round applied (EOF flush, buffer
   cap, utf-8 framing, accept-loop errors), gated green (144 tests).
5. **M3e acceptance run** — checklist in the M3e plan (Task 4 Step 5,
   8 items, interact-while-zoomed and pixel-identity-at-100% included).
   Shipped and reviewed (the review caught render culling:
   `space_render_elements` culls to the 1:1 output rect, so zoomed-out
   frames lost every window outside it — fixed by rendering the
   zoom-expanded visible region directly, commit 815e3e4), gated green
   (156 tests).
6. **M4a acceptance run** — checklist in the M4a plan (Task 6 Step 4,
   10 items: spawn-on-active, switch restores per-plane view/zoom,
   move-window-and-follow, `plane-switch:3` autocreate, `query planes |
   jq`, `subscribe` plane events + `active_plane`, close-empty-plane,
   no cross-plane bleed, unique ids, trace lines). Shipped through a
   multi-stage review, gated green (164 tests). Two OPEN design choices
   to confirm (per-plane viewport ownership, the azerty-aware bind keys
   — see Next step).
7. **M4b acceptance run** — checklist in the M4b plan (Task 5 Step 4,
   7 items: `tag-toggle:work` then `query windows | jq '.[].tags'`,
   idempotent `tag-add`, `query tags` aggregation, `tag-remove` +
   `tag-clear`, `subscribe` tag added/removed stream, tag rides a
   plane move and vanishes on close, a config-bound `Mod+F1` toggle +
   trace line). Shipped, gated green (172 tests).
8. **M4c acceptance run** — checklist in the M4c plan (Task 4 Step 4,
   9 items: tag windows on two planes then `gather-toggle:work` tiles
   them all; focus/resize/move work in the gather; dismiss restores
   every plane untouched; spawn-while-gathered lands on the real plane;
   close prunes the view AND the home; a plane switch dismisses;
   empty-tag toggle no-ops with a trace line; `query gather` +
   `subscribe` gather events + snapshot field; a different tag
   re-gathers). Shipped, gated green (175 tests).
9. **M4c-2 acceptance run** — checklist in the M4c-2 plan (Task 5 Step 4,
   8 items: tag windows on another plane then `summon-toggle:comms`
   floats them over the current plane, cascaded; the floats are
   interactive (move/resize); same tag / `summon-dismiss` hides them and
   the plane is untouched; a tagged window ON the current plane stays
   tiled (NOT re-floated); summon then `gather-toggle` the same tag —
   gather takes over (mutually exclusive); close a summoned float (gone
   everywhere, auto-dismiss when last); a plane switch dismisses;
   `query summon` + `subscribe` summon events + snapshot field). Shipped,
   gated green (180 tests).
10. **M4d-1 acceptance run** — checklist in the M4d-1 plan (Task 6 Step 4,
   9 items: 3-4 planes with windows then `overview-toggle` shows them as a
   grid of scaled mini-canvases; the canvases render LIVE (`watch date`
   keeps ticking); the active cell is highlighted; click a window → jump
   to that plane focused, overview exits; click an empty plane → jump
   there; `Mod+z` past fit enters overview, `Mod+Shift+z` and Escape
   leave; normal binds inert while in overview; `query overview` +
   `subscribe` overview events + snapshot field; pixel-unchanged at
   overview-off). Shipped, gated green (185 tests). **The one piece only
   the manual nested run validates is the multi-plane scaled render** —
   it is compile-verified only; a review-caught critical scale==1
   positioning bug was fixed in `0b77ccb` before this gate.
11. **M4d-2 acceptance run** — checklist in the M4d-2 plan (Task 4 Step 4,
   8 items: drag a window from one cell to another plane's cell → it
   moves; the drop-target cell highlights mid-drag; a plain click still
   jumps; drag within a cell / off-grid no-ops; `query windows` shows the
   moved window's `plane` changed, `id` and a tag unchanged; drag to an
   empty plane's cell; drag the only window off a plane → empty cell; the
   trace shows `overview move <id> <from>-><to>`). **Test together with
   M4d-1 — the multi-plane overview render is the shared manual-gated
   piece.** Shipped, gated green (186 tests).
12. **M4-rules acceptance run** — checklist in the M4-rules plan (Task 7
   Step 4, 8 items): (1) **no-rules regression** — with no `rules` block,
   spawn/split/close behave exactly as before (gates the map-on-commit
   refactor); (2) `rule { match app-id="kitty"  tag "term" }` → spawn
   kitty → `query windows | jq '.[]|{app_id,tags}'` shows `term` + a
   `subscribe` `tag added`; (3) `plane 3` rule → window opens on the 3rd
   plane in the background, you STAY put (NOTE the **1-based-config /
   0-based-IPC** quirk: config `plane 3` = `PlaneId(2)`, so `query windows`
   reports `plane: 2` and the trace shows `plane=2` — they AGREE, both use
   the raw ordinal like every other plane number); (4) `float #true  size
   480 270` → floats centered at that size; (5) `open-as-tab #true` → joins
   focused container as a tab, empty plane → new column; (6) two matching
   rules cascade (plane + both tags union), trace `rule matched … ->
   plane=<0-based> tags=[..] …`; (7) a bad regex keeps last-good config alive,
   logged, fixable via live reload; (8) explicit split chord overrides an
   open-as-tab rule (chord wins, rule tags/plane still apply). Plus the
   opus-review manual notes: confirm app-id is populated by the buffer
   commit for real clients (kitty: yes) and no one-frame 0×0→real-size
   resize flash. Shipped through a multi-stage review (incl. an opus
   correctness pass on the map-on-commit timing), gated green (209 tests).
13. **plane-anchors acceptance run** — checklist in the plane-anchors plan
   (Task 7 Step 4, 8 items): (1) `anchor-set:a` after panning, pan away,
   `anchor-jump:a` → viewport re-centers on the saved spot; (2) `query
   anchors | jq` shows `{plane:0,name:"a",x,y}`, `subscribe` shows `anchor
   set` then `anchor cleared` on `anchor-clear:a`; (3) re-set same name at a
   new spot → it moves (overwrite, one `set` event); (4) `anchor-jump:nope`
   (unknown) → no-op, trace `anchor jump nope -> unknown`; (5) set at 100%
   and 50% zoom, jump from a different zoom → lands on the same plane spot
   (zoom-independent); (6) config `anchors { "mail" x=4000 y=0 }` → startup
   jump centers there, live-edit the coord + save → jump uses the new coord
   (additive reload); (7) set an anchor on plane 2, switch to plane 1, jump
   same name → no-op (per-plane), switch back → works; (8) anchor verb inert
   while in overview, works again after exit. Navigation-only
   (spawn-at-anchor deferred). Shipped through the full multi-stage review,
   gated green (224 tests).
14. **M5 Phase 0 (viewport extraction) acceptance run** — checklist in the
   M5-phase0 plan (Task 5 Step 4, 8 items), nested under Hyprland.
   **Behavior must be identical to before for SINGLE-PLANE ops** (it's
   groundwork): (1) tile/move/focus — focus scrolls offscreen windows into
   view; (2) `Mod+Ctrl+hjkl` pan, covers more plane when zoomed out; (3)
   `Mod+z`/`Mod+Shift+z` ladder → 50% → fit, `Mod+scroll`, zoom keeps focus
   visible, reset to 100% pixel-identical; (4) overview (per-plane + global)
   render; (5) `anchor-set`/`anchor-jump` re-centers; (6) gather/summon +
   resize submap + floats; (7) `atlasctl query viewport` right zoom/pan; (8)
   new-window-scrolls-into-view, tab cycle, resize all scroll right. **TWO
   INTENDED changes to ACCEPT (not regressions — output-owned viewport, M4a
   OPEN #1):** plane switch now scrolls to the new plane's focus instead of
   restoring its old per-plane pan/zoom; and zoom persists across plane
   switches + into gather (old: 100%). Shipped through a multi-stage review
   incl. an opus correctness pass, gated green (218 tests). **Only the
   nested run validates** the behavior-neutrality + the two model changes'
   feel on real pixels.

## Roadmap (user-requested, 2026-06-11 — beyond the spec's milestones)

- **Interaction-feedback UX (user request, 2026-06-12, post-M3c)** — the
  user accepted M3c noting the *mechanics* work but the *feedback* layer
  is missing. The **diagnostic half shipped** (action trace,
  2026-06-12 — see Next step); the **visual half remains**; concrete
  wishlist to be refined during daily use:
  a **bar/indicator showing compositor state** (active submap, resolved
  Mod, at least), and **visuals that show which window(s)/seam a pending
  action will target** (e.g. highlight the resize target(s) while the
  resize submap is active, seam/edge highlight for Mod+RightClick).
  The bar is now **UNBLOCKED** — M3d shipped `atlasctl subscribe` with
  submap/mod/focus events, snapshot-first so a bar starts correct;
  during the M3d review two bar-consistency events were added
  (fullscreen-off when the fullscreen window closes, submap-exit on
  config reload). Target highlighting still builds on the
  border/overlay rendering from the eye-candy work. Expect more items
  from daily use.
  First real-world case (trace-diagnosed, 2026-06-12): the user grew a
  row to 2179px without realizing — `k` (grow-y) on solo-column windows
  falls through to ROW height with zero on-screen indication that the
  target was the row (bottom extends past the viewport). Open UX
  question for the visual layer: should the row fall-through stay on
  bare j/k, or should rows require the explicit Shift+j/k (verbs
  exist; one-line default-submap change)?
  Another (M4c, 2026-06-13): window-to-plane-* while gathered dismisses the gather then moves the active PLANE's focused window — not the gathered window you were looking at; a visual gather indicator + a 'you are gathering tag X' affordance would prevent the surprise.
- **Plane anchors (user request, 2026-06-11)** — named positions on a
  plane, vim-marks style: set dynamically (bind, e.g. a future mark
  submap: `$mod+m` then a letter) AND declared in config
  (`anchors { "mail" x=4000 y=0 }`); a bind/`atlasctl` action to jump or
  **center the viewport on an anchor**; spawn-at-anchor (per-spawn bind
  variant and/or window rule "app X opens at anchor Y" — the new window
  starts a column/row there). Enables hub-and-satellite working sets
  ("graph of apps": central hub, satellites around it). Natural home:
  the navigation milestone (zoom/overview) + the window-rules config
  section; anchors should also render as labels in the overview later.
- **XWayland** (raised in priority: required for Steam — most games are X11)
- **Gaming / Steam**: pointer-constraints + relative-pointer protocols
  (mouse-look in games), fullscreen (M2), idle-inhibit, direct scanout on
  the DRM backend for performance; consider tearing-control later.
  **tearing-control INVESTIGATED + DEFERRED (2026-06-17):** smithay 0.7's
  `DrmCompositor` cannot do tearing/async page-flips — its `FrameFlags`
  (the only knob `queue_frame` exposes) has only plane-scanout options, no
  `ALLOW_TEARING`/async-flip, and there is NO `DRM_MODE_PAGE_FLIP_ASYNC`
  anywhere in smithay 0.7's DRM backend (`DrmSurface`/`DrmCompositor`). Also
  smithay 0.7 has no `wp_tearing_control` helper (would be hand-wired). So
  advertising `wp_tearing_control_v1` would be a **cosmetic no-op** (every
  frame still vsync'd → zero latency benefit, but games think tearing is
  available) — worse than not advertising it. Needs upstream smithay async-flip
  support OR a raw-DRM present rework bypassing `DrmCompositor`; its own future
  project, NOT a quick win. Do not advertise it until atlaswm can actually tear.
- **Screen sharing (Meet/Discord)**: pipewire ScreenCast via
  xdg-desktop-portal — either implement wlr-screencopy and ride
  xdg-desktop-portal-wlr, or ship a small portal backend like niri does;
  pairs with the dmabuf work
- **Eye candy, configurable**: animations — pan/zoom easing, window
  open/close, AND window movement (windows sliding when moved/swapped/
  ejected, layout reflow when columns resize) plus focus travel (the
  viewport easing to the newly focused window) — clarified by user
  2026-06-12; window border colors by state (focused/urgent), gaps as an
  option even though the sheet is gapless by default — all through the M3
  config file
- **M3 config must-haves (user request, 2026-06-11)**: a generic `$mod`
  variable all binds reference (Hyprland's $mainMod), with backend-aware
  defaults (Super on DRM sessions, Alt when nested); and **submaps/modes**
  (e.g. `$mod+r` enters a resize mode where h/j/k/l resize and Escape
  exits) — modes are just swappable keysym→Action tables in the input
  layer. Full keybinding redesign happens HERE, once the verb set is
  complete (post M2d/M2e) — the M2 chords (Alt+Ctrl+Shift+… "force" etc.)
  are placeholders accumulated empirically, not the final UX
- ~~**Config hardening (review note, 2026-06-12)**~~ **DONE (2026-06-14,
  f471104):** a `single_arg` helper now rejects any extra argument/property
  on a scalar node (mod / xkb-* / repeat-delay / repeat-rate / pan-step /
  resize step-px / step-share / debug trace / appearance tab-* / binds +
  submap actions), so "pan-step 300 999" and a fat-fingered
  "step-px 80 step-share 0.1" error (last-good config kept + logged) instead
  of silently half-applying. zoom-steps keeps its own multi-value loop.
- ~~**xdg-system-bell protocol**~~ **DONE (2026-06-14, headless):**
  `atlaswm/src/system_bell.rs` hand-wires the `xdg_system_bell_v1` global
  (no Smithay helper) — `GlobalDispatch`/`Dispatch` on `AtlasState`, created
  in `AtlasState::new`. **Policy = swallow-silently** (trace the ring); just
  advertising the global is what makes kitty defer its bell, killing the
  audible double-bell. The policy decision is isolated in `request()` for a
  later visual urgent-mark/sound. Wire verified (build+clippy+224 tests);
  **only a running client confirms kitty actually suppresses its bell** —
  user's TTY/nested gate.
- **Resize "content lag" (M3e acceptance, 2026-06-13)**: user reported
  mouse-resized windows' *content* fills in only after release. Traced:
  the compositor updates geometry every frame (continuous winit redraw,
  full repaint) — window OUTLINES move smoothly mid-drag (user
  confirmed), so it's client content catch-up, not a render bug. Prime
  suspect is kitty's `resize_debounce_time` (default 0.1s): kitty holds
  redraw until configures stop, and atlaswm sends a configure every
  frame so the debounce timer keeps resetting → content snaps on
  release. Pending user test of `resize_debounce_time 0` in kitty.conf.
  Amplified because every Mod+RightClick corner-drag also grabs the
  whole-ROW height seam (single row → resizes every window at once).
  **Config throttling** (don't send a new configure until the client
  acks the last) is good compositor hygiene and on the table regardless,
  but it does NOT fix the kitty-debounce cause (debounce resets per
  configure, not per rate) — only the kitty setting does. Decide after
  the user's test.

User context: runs NixOS + Hyprland + NVIDIA RTX 3080, so test nested
(winit backend) first. Keyboard layout azerty (fr); terminal is kitty.

**NVIDIA driver CONFIRMED (2026-06-13, via `lspci -k` + `modinfo nvidia`
+ `/proc/driver/nvidia/version`):** GeForce RTX 3080 (GA102, Ampere) on
the **`nvidia-open` open kernel modules** (license Dual MIT/GPL; "NVIDIA
UNIX Open Kernel Module"), **driver 595.71.05**, driving **2 monitors**
under Hyprland today. This **substantially de-risks M5 (DRM backend)**:
the historically-painful path (KMS atomic modeset → GBM → EGL/GLES →
**explicit-sync** via `linux-drm-syncobj-v1`) is PROVEN on this exact card
by the working Hyprland session, and 595 + open modules is the
well-supported Wayland config for Ampere. The "RTX 3080 bring-up
wildcard" framing below is **superseded** — M5 is now a normal backend
port whose real design work is **multi-output** (2 monitors forces the
per-plane-viewport vs output-owned-viewport decision flagged in M4a), NOT
NVIDIA bring-up. The feasibility spike should light up BOTH monitors
(not "boot one monitor").

**End goal (clarified 2026-06-13):** the user wants atlaswm as their
real **login-screen Wayland session** (picked from the greeter), not
nested and not a TTY one-off. That is exactly the **DRM backend** (M5):
a standalone compositor driving the GPU directly — login-manager launch
vs TTY launch is the same backend, differing only by a ~5-line
`wayland-sessions/atlaswm.desktop` file. There is no lighter
"through-Wayland" path that skips DRM (nested needs a host compositor,
so it can't be a primary session). The **RTX 3080 is the bring-up
wildcard** (doable on recent NVIDIA drivers + nvidia-drm.modeset=1 +
GBM + explicit-sync, but unpredictable). **Decision (2026-06-13):**
finish M4c/M4d on nested first, THEN the DRM backend — and when we start
DRM, do a minimal NVIDIA **feasibility spike** (boot one monitor with
the existing tiling) before the full backend, to surface NVIDIA issues
cheaply.

## Documentation milestone (end phase, user request 2026-06-11)

Before any public release, a dedicated docs pass — two audiences:

- **User documentation**: getting started (NixOS flake install, nested
  vs DRM session), the mental model (plane/viewport/rows/columns/cells/
  tabs/splits/floats explained with diagrams), full config reference
  (generated from DEFAULT_CONFIG so it can't drift), keybind cheatsheet,
  troubleshooting/FAQ (nested-under-Hyprland quirks, NVIDIA notes).
  Likely a docs/ mdBook or the GitHub wiki.
- **Developer documentation**: architecture overview (the atlas-layout /
  atlaswm boundary, sync_layout as the single choke point, the Action/
  Event flow), `cargo doc` polish for atlas-layout (it's a reusable pure
  engine — document it like a library), how-to-add-a-verb walkthrough,
  testing strategy (TDD in the layout crate, manual acceptance for the
  shell), CONTRIBUTING.md.
- Standing rule until then: every milestone keeps README/CLAUDE.md
  current (already practiced), so the docs pass is consolidation, not
  archaeology.
