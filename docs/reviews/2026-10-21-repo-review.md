# Repository review — 2026-10-21 (master @ f9911e8)

Full-repository audit run as 9 parallel finders (one per subsystem: layout core,
layout geometry, `state.rs`, input, config/startup, DRM/render, protocol
handlers, IPC/capture/winit, packaging/scripts/docs) → an independent
adversarial verifier per finder that re-opened the code (and the pinned smithay
fork, `c60d6e8e7`) and tried to *refute* every finding, writing throwaway tests
in scratch worktrees where possible → synthesis. The two highest-impact items
(SEC-07, BUG-21) were additionally re-verified by hand.

~70 raw findings; **none fully refuted**, but many were **downgraded or
corrected** at verification (noted per item). This document is the
**actionable tracker**: each item is self-contained (files, what, impact, fix,
verify). IDs continue the global sequence (last were BUG-19, SEC-06, PERF-15,
QS-15). New prefixes: `DOC-` (docs drift), `PROC-` (process/tooling).

**Overall health.** Steady state is solid: the `sync_layout` choke point, the
lock-ack barrier, DRM hotplug/VT lifecycle, config parsing (with drift guard and
keep-last-good) and the animation clock all held up under adversarial reading.
The 07-04 and 07-15 fixes hold. **But there is one critical security defect**
(SEC-07: any client can unlock the session) and one high-severity login-lockout
path (BUG-20). Everything else clusters into five themes:

1. **Two hit-tests, one cached pointer.** Click focus uses a layer-blind,
   windows-only `space.element_under` on a plane coordinate cached at the last
   physical motion, while pointer focus uses `surface_under`. Root of BUG-22,
   BUG-23, and part of BUG-32.
2. **Concepts conflated.** Home plane vs *displayed* plane (BUG-27), physical
   mode vs logical size (BUG-28), usable area vs full output (BUG-25, BUG-41),
   X11 button number vs evdev code (BUG-21), `PlaneId` vs pool index (BUG-44).
3. **Open-coded state transitions.** The active plane is set by hand in 5 places
   with different side effects (BUG-26); mode entry (overview) doesn't end grabs
   (BUG-38); XWayland death has no handler (BUG-31).
4. **Groups and nested tabs were bolted onto the single-grid model.** Every
   `find`-style layout API is silently active-group-only (BUG-24, BUG-40), and
   nested tabs never got the axis-aware treatment (BUG-47, BUG-48).
5. **The explicit-sync release tracker assumes 1 commit = 1 apply** (BUG-34),
   which synchronized subsurfaces violate — this sits *under* the still-
   unvalidated Discord-flicker fix.

Plus a process gap: **nothing enforces the quality gate** (PROC-01).

## Status board

| ID | Sev | Area | Item | Status |
|----|-----|------|------|--------|
| SEC-07 | 🔴 critical | session-lock | **Any Wayland client can unlock a locked session** (smithay missing `return` + atlaswm accepts a second lock) | ✅ fixed 2026-11-30 (smithay half via upstream 8d33fec90 on the master pin; atlaswm: one locker at a time, dead-locker replacement never cancellable, foreign lock surfaces ignored; nested-verified, pending daily use) |
| BUG-20 | 🟠 high | config/startup | Bad `xkb-layout`/`xkb-variant` survives reload, then **panics at next login** | ◐ on local master 2026-12-04, awaiting TTY batch test (testing-checklist §0) (FUNC-02: xkb validated on reload, startup falls back) |
| BUG-21 | 🟡 med | xwayland/grabs | X11 CSD move/resize grab **never ends** (X11 button no. vs evdev code) + no lock/grab guards | ☐ todo |
| BUG-22 | 🟡 med | input/layer-shell | Layer surfaces lose keyboard focus: clicks focus window below; `sync_layout` steals Exclusive focus; OnDemand never focusable | ☐ todo |
| BUG-23 | 🟡 med | input | Pointer focus never re-hit-tested after pan/zoom/plane switch → stationary click hits invisible window | ☐ todo |
| BUG-24 | 🟡 med | layout/groups | Click / `focus-window` on a window in an inactive group doesn't focus it | ✅ fixed 2026-12-04 on local master (set_focus promotes the group; fuzz-guarded), pending daily use |
| BUG-25 | 🟡 med | overview | Overview hit-test grid ≠ drawn grid whenever a bar reserves an exclusive zone | ☐ todo |
| BUG-26 | 🟡 med | drm/hotplug | Unplugging the active monitor changes plane without dismissing summon (BUG-06 third path) | ☐ todo |
| BUG-27 | 🟡 med | state | Summoned/gathered windows treated as on their home plane → broken fullscreen + X11 input | ☐ todo |
| BUG-28 | 🟡 med | state/hidpi | Fullscreen sized from physical mode, ignores scale + rotation | ☐ todo |
| BUG-29 | 🟡 med | config/outputs | Reloading an output `x=`/`y=` drops every output's bar exclusive zone | ☐ todo |
| BUG-30 | 🟡 med | xdg/xwayland | Fullscreen requested before first map is dropped (`mpv --fs` opens tiled) | ☐ todo |
| BUG-31 | 🟡 med | xwayland | XWayland dying leaves ghost windows and a dead `xwm`; no respawn | ☐ todo |
| BUG-32 | 🟡 med | input | Pointer confine clamps to the tiled slot and never confines the visible cursor | ☐ todo |
| BUG-33 | 🟡 med | input | Mod+scroll steps the whole zoom ladder per axis event (touchpad → overview) | ◐ on local master 2026-12-04, awaiting TTY batch test (Mod+touchpad scroll = smooth zoom around the pointer; wheel keeps the ladder) |
| BUG-34 | 🟡 med | explicit-sync | Release FIFO drifts on synchronized subsurfaces → withheld releases, unbounded growth | ☐ todo |
| BUG-35 | 🟡 med | render | Borders/tab strips drawn above every window, incl. popups and floats | ☐ todo |
| BUG-36 | 🟡 med | config/keys | User `Super+h` silently shadowed by default `Mod+h` in a DRM session | ◐ on local master 2026-12-04, awaiting TTY batch test (last-match-wins lookup) |
| BUG-37 | 🟡 low-med | config/keys | Uppercase key names collapse to lowercase (`"L"` == `"l"`) → dead/overriding binds | ◐ on local master 2026-12-04, awaiting TTY batch test (single uppercase letter = Shift) |
| BUG-38 | 🟡 low-med | input/overview | A pointer grab active when overview is entered never ends | ☐ todo |
| BUG-39 | 🟡 low-med | input/multi-mon | Cursor can enter dead zones of the output bounding box; negative positions unreachable | ☐ todo |
| BUG-40 | 🟡 low-med | layout/groups | Float re-tile ignores `active_origin` → lands at end of last row in non-origin groups | ✅ fixed 2026-12-04 on local master (scan seeded with active_origin; fuzz-guarded), pending daily use |
| BUG-41 | 🟡 low-med | xdg popups | Popup unconstrain rect ignores exclusive zone and zoom | ☐ todo |
| BUG-42 | 🟢 low | layout/state | Focus lost / stolen from a float when the last tiled window closes | ✅ fixed 2026-12-04 on local master (all 3 paths incl. detach; fuzz-guarded), pending daily use |
| BUG-43 | 🟢 low | state | Windows leaving the Space keep `Activated` (hidden tabs, other-plane windows) | ☐ todo |
| BUG-44 | 🟢 low | contrib/session | Session restore uses `PlaneId` as pool index; window order is map order | ☐ todo |
| BUG-45 | 🟢 low | contrib/session | Auto-save can overwrite a good snapshot with empty/partial one | ☐ todo |
| BUG-46 | 🟢 low | layout/geometry | 0-px slots: negative tab strip (debug panic), 0-size configures; row ratio floor 1 px | ✅ fixed 2026-12-04 on local master (configurable min-size + distribute_px; strict checker, 80k-seed fuzz clean), pending daily use |
| BUG-47 | 🟢 low | layout/tabs | Move/eject Up/Down out of a nested tab group lands sideways | ☐ todo |
| BUG-48 | 🟢 low | layout/tabs | Open-as-tab from a nested tab group collapses the whole column | ☐ todo |
| BUG-49 | 🟢 low | explicit-sync | Release points never signalled on syncobj-surface-first destroy | ☐ todo |
| BUG-50 | 🟢 low | input/keys | Releases of intercepted presses forwarded to clients; Shift cancels label mode | ☐ todo |
| BUG-51 | 🟢 low | ipc | Subscriber outbox only drains on the next emit | ✅ fixed 2026-12-05 (a write watch while a backlog waits, `watch_backlogs` / `flush_backlog`; nested: a stalled subscriber now gets 401/401 lines after resuming, was 278/401) |
| BUG-52 | 🟢 low | ipc | Pipelined requests >64 KiB cut; `write_all` on nonblocking drops client | ☐ todo |
| BUG-53 | 🟢 low | screencopy | `copy` after unplug parks forever; parked captures matched by connector name | ☐ todo |
| BUG-54 | 🟢 low | winit (dev) | Nested backend renders overview over the lock, then acks `locked` | ☐ todo |
| BUG-55 | 🟢 low | xdg | Null-buffer unmap of a mapped toplevel keeps slot/border/focus | ☐ todo |
| BUG-56 | 🟢 low | config | Numeric config/verb values unbounded (overflow, OOM) | ☐ todo |
| BUG-57 | 🟢 low | config | Reload edges: removed `x/y` not reverted; truncating save applies defaults ~1 s; symlink mtime | ☐ todo |
| BUG-58 | 🟢 low | startup | `set_var("WAYLAND_DISPLAY")` after GPU/EGL init (repo's own rule) | ☐ todo |
| BUG-59 | 🟢 low | input/touch | Touch pan truncates sub-pixel deltas (~30% under-track at zoom 0.7) | ☐ todo |
| SEC-08 | 🟢 low | idle | Idle inhibitors honoured regardless of visibility (extends BUG-12) | ☐ todo |
| PERF-16 | 🟡 med | screencopy | Sharing one monitor renders every monitor; `copy_with_damage` ignores damage; per-frame alloc | ☐ todo |
| PERF-17 | 🟡 med | drm | Frame callbacks sent to every window on every output render | ☐ todo |
| LATENT-01 | ⏸ latent | drm/scanout | Scanned-out buffers released on GL fence while still on screen — **must fix before scanout phase 3** | ☐ todo |
| PROC-01 | 🟡 med | process | Pre-push gate not active in the main clone; no CI; no flake `checks` | ✅ fixed 2026-12-04 (TECH-01: flake `checks`, hook self-enabled from the dev shell; CI declined by owner) |
| DOC-01 | 🟢 low | docs | README/architecture/CLAUDE.md/Cargo.toml drift (stale binds, line refs, fork description) | ☐ todo |
| DOC-02 | 🟢 low | scripts | Script hygiene: test-drm sudo timeout, unchecked DM stop, Debian XCURSOR_PATH | ☐ todo |

**Suggested tackle order:**
1. **SEC-07** now — two-part fix (fork `return` + atlaswm lock policy), worth upstreaming.
2. **BUG-20** — one `unwrap` → fallback; protects the login.
3. **PROC-01** — `git config core.hooksPath .githooks` is one command; flake `checks` next.
4. **BUG-21** — one-line class (button-number mismatch); quick live repro first.
5. **Input cluster BUG-22 / BUG-23 / BUG-32** — do together around a single hit-test
   (see SMELL-C).
6. **BUG-34 (+ BUG-49)** — before declaring the Discord-flicker Task-7 validation done;
   extract the release tracker into a pure, tested module.
7. **State cluster BUG-26 / BUG-27 / BUG-28** — introduce `activate_output()` and
   `displayed_plane()` (SMELL-D).
8. Layout groups **BUG-24 / BUG-40** (SMELL-E), then the rest by severity.

---

# 🔴 Critical

## SEC-07 — Any Wayland client can unlock a locked session

- **Files:** smithay fork `src/wayland/session_lock/lock.rs` (`Request::UnlockAndDestroy`,
  ~line 181); fork `session_lock/mod.rs` (`Request::Lock`, ~150);
  `atlaswm/src/handlers/session_lock.rs:79` (`lock`), `:157` (`unlock`);
  `atlaswm/src/state.rs:625` (`SessionLockManagerState::new(…, |_| true)`).
- **What:** two compounding defects.
  1. smithay: `UnlockAndDestroy` does
     `if !lock_status { lock.post_error(InvalidUnlock, …); }` **with no `return`**,
     then unconditionally calls `state.unlock()`. Present in the fork and in the
     fork's mirror of upstream master (`cb1eb2a3f`, 2026-07-02) — likely upstream.
  2. atlaswm: `lock()` never checks `self.locked` (a second `lock` from any client
     is accepted, takes keyboard focus away from the real locker, and gets acked
     after the next frame); `unlock()` is unconditional and can't tell which lock
     object called it. The global is advertised to every client (`|_| true`).
- **Impact:** with swaylock up, any client that can reach the Wayland socket
  (including a sandboxed flatpak with no IPC access) binds
  `ext_session_lock_manager_v1`, sends `lock` then `unlock_and_destroy`: smithay
  posts a protocol error to *that* client but still calls `AtlasState::unlock()`
  → desktop restored, no password. Path B (no protocol error): the second lock
  gets acked, so its `unlock_and_destroy` is "legal". Benign trigger of path B:
  swayidle `timeout` + `before-sleep` both spawning swaylock.
- **Fix:**
  - Fork: `return` after both `post_error`s (`UnlockAndDestroy` and `Destroy`). Upstream it.
  - atlaswm `lock()`: if already locked and the current locker is alive, drop the
    `SessionLocker` (smithay then sends `finished`). Accept a replacement only if
    the previous locker is dead (sway/niri policy). Keep a clone of the acked
    `ExtSessionLockV1` so `unlock` can be attributed; ignore unlocks from a
    non-current lock.
  - Extract the accept/replace decision as a pure function and unit-test it.
- **Verify:** nested — a tiny client doing `lock` + `unlock_and_destroy` while
  swaylock is up must leave the session locked; double-swaylock must keep the
  first locker focused. Confidence: **high** (finder + hand-verified against the
  fork source).

---

# 🟠 High

## BUG-20 — Bad XKB layout/variant panics the compositor at next login

- **Files:** `atlaswm/src/state.rs:651` (`seat.add_keyboard(xkb, …).unwrap()`);
  fork `input/keyboard/mod.rs:668-675` (`Error::BadKeymap`), `input/mod.rs:568`;
  reload path `state.rs:~3352-3361`; `docs/config-reference.md:5-7`.
- **What:** config parsing doesn't validate XKB names. On live reload a bad keymap
  is only logged and the config is kept as "good"; at startup the same value hits
  `unwrap()`. Verified with xkbcli: a bad layout (`frr`) or variant (`fr(bogus)`)
  fails to compile; bad *options* only warn.
- **Impact:** typo in `xkb-layout` → nothing visible now → next greetd login
  panics immediately; recovery needs a TTY. Contradicts "a config error never
  takes the session down".
- **Fix:** on `Err`, log and retry `add_keyboard` with the default `XkbConfig`.
  Optionally compile the keymap during reload validation so a bad layout is a
  config error (keep last-good).
- **Verify:** nested with `XDG_CONFIG_HOME` → config `input { xkb-layout "nonexistent" }`;
  must start with the default layout and log the error.

---

# 🟡 Medium

## BUG-21 — X11 CSD move/resize grab never ends; no lock/grab guards

- **Files:** `atlaswm/src/handlers/xwayland.rs:360-434` (`resize_request` /
  `move_request`); `atlaswm/src/grabs.rs:161-166`; fork `xwayland/xwm/mod.rs:2443,2445`.
- **What:** the grab stores `button` from `_NET_WM_MOVERESIZE` `data[3]` — an
  **X11 button number** (1/2/3). `PlaneDragGrab::button` ends the grab only when
  `event.button == start_data.button`, and `event.button` is an **evdev code**
  (`BTN_LEFT` = 0x110). They never match. Also: unlike the xdg path
  (`has_grab(serial)`, `xdg_shell.rs:87,145`) there's no `self.locked`,
  `is_grabbed()` or pressed-button check.
- **Impact:** dragging a *floating* X11 window by its own title bar (Steam,
  Electron CSD) leaves it glued to the cursor after release, until something
  else unsets the pointer grab (e.g. locking). A MOVERESIZE arriving while
  locked steals pointer focus from the lock surface.
- **Fix:** ignore the X11 button and use the currently pressed button (or end on
  any release — note the comment at `grabs.rs:155-160` on why `current_pressed()`
  was avoided for the Mod+drag path; the X11 path can just use the first pressed
  button at request time). Refuse when `locked || is_grabbed()` or when no button is pressed.
- **Verify:** nested, float an X11 CSD app, drag its title bar, release.
  Confidence: high from code (hand-verified); **not reproduced live yet**.

## BUG-22 — Layer surfaces lose keyboard focus (launchers, OnDemand panels)

- **Files:** `atlaswm/src/input.rs:916-1052` (click), `:1180-1188` (touch),
  `:1047-1051`; `state.rs:2795-2799` (`surface_under`), `:3744-3796`
  (`update_focus`); `handlers/layer_shell.rs:148-170`.
- **What:** click-to-focus hit-tests with `space.element_under` (windows only),
  while pointer focus uses `surface_under` (Overlay/Top layers first).
  `update_focus` re-sets keyboard focus to the tiled window on **every**
  `sync_layout`; the Exclusive grab is re-applied only on that layer's own next
  commit. The `layer_shell.rs:150` comment ("OnDemand waits for a click, handled
  by the normal pointer-focus path") describes a path that doesn't exist.
- **Impact:** (a) clicking fuzzel/mako over a window focuses the window below
  (Mod-held can start a drag on a hidden float); (b) clicking a layer over empty
  canvas sets focus to `None`; (c) while typing in fuzzel, any `sync_layout`
  (window maps, notification arrives, IPC verb) moves keys to the window behind;
  (d) OnDemand surfaces (e.g. Quickshell `focusable: true`) never get keys —
  **possibly the real blocker behind QS-10/QS-12** (currently attributed to issue #40;
  unverified, worth an experiment).
- **Fix:** derive click focus from `surface_under`; focus a layer on click when
  OnDemand/Exclusive and skip tiling focus. Track `layer_focus: Option<WlSurface>`;
  `update_focus` keeps it while alive+mapped (Exclusive top/overlay always wins);
  clear on `layer_destroyed`.
- **Verify:** nested, fuzzel over kitty, `notify-send` from another terminal while typing.

## BUG-23 — Pointer focus never re-hit-tested after the view changes

- **Files:** `atlaswm/src/input.rs:601` (only `pointer.motion` outside lock),
  `:775,787` (only callers of `pointer_moved`), `:916-918`, `:1059`; `state.rs:1192`.
- **What:** `pointer.current_location()` is the plane coordinate from the last
  physical motion. Nothing in `sync_layout`, pan/zoom, glide ticks or plane
  switches re-sends motion, and smithay's `Space` never re-hit-tests on its own.
- **Impact:** cursor resting over A; `Mod+l` scrolls so B is now under it; click
  without moving → A (off-screen) gets focus and the press. After plane-next the
  press goes to a surface on the *previous* plane. Any 1 px of motion heals it;
  hover/enter state is also stale. The Mod-held seam highlight has the same issue.
- **Fix:** `refresh_pointer_focus()` that re-runs the screen→plane transform from
  `last_pointer_screen` (no relative delta) and calls `pointer.motion` — at the
  end of `sync_layout` and on view-animation frames. Watch re-entrancy:
  `pointer_moved` can itself call `sync_layout` on an output cross.
- **Verify:** nested, park the cursor, run a scroll/plane verb, click; check
  `trace.log` focus and which client got the press.

## BUG-24 — Focusing a window in an inactive group does nothing

- **Files:** `atlas-layout/src/layout.rs:525-540` (`set_focus` → `find`, active
  rows only); callers `atlaswm/src/input.rs:927` (click), `:1190` (touch),
  `state.rs:3610` (`focus_window`: IPC, marks, jump).
- **What / impact:** `set_focus(id)` silently returns for windows in `others`.
  You click a window in the other cluster: it gets the button press but keyboard
  focus stays on the window you left. `focus-window` pans to it (`rect_of`
  covers all groups) but doesn't focus it. The user's config binds
  `spawn-new-group` (`Mod+g` submap), so this is a daily path.
- **Fix:** in `set_focus`, if `id` is in an inactive group, promote that group
  (same mechanics as `group_next`/`load_group`), then focus.
- **Verify:** unit test: `insert a; add_group; set_focus(a)` → group becomes
  active, `focused() == a`, both origins preserved (reproduced failing by two
  independent agents).

## BUG-25 — Overview hit-test grid ≠ drawn grid with a bar

- **Files:** input sites `atlaswm/src/input.rs:829,876,1148,1370`
  (`active_plane_layout().reference_size()`); render sites `drm/mod.rs:1296,1376,1381,1460,1465`,
  `winit.rs:328`, `state.rs:3567` (`output_size`); `state.rs:2348-2353, 2448`;
  `overview.rs:60-93`. Wrong comments `input.rs:825-828`, `winit.rs:326-327`.
- **What:** `reference_size` is the non-exclusive zone (output minus bar), but the
  overview is drawn over the full output.
- **Impact:** the user always runs a bar. 1080p + 30 px bar, 4 planes: rows drawn
  at 540 px, hit-tested at 525 px → clicks near a row boundary pick the wrong
  plane; drop coordinates for cross-plane moves are off everywhere; bottom 30 px dead.
- **Fix:** one `overview_output_size()` helper (logical full size of the active
  output) used at all 4 input sites; fix the comments.
- **Verify:** pure test pinning that hit-test and render use the same size; nested with the bar, 3+ planes.

## BUG-26 — Unplugging the active monitor skips summon dismissal (BUG-06, third path)

- **Files:** `atlaswm/src/backend/drm/mod.rs:2064-2079` (`teardown_camera`; callers
  `:379`, `:2178`), `:950` (replug-from-headless, near-benign); `state.rs:2176`
  (`Summon {tag, ids}`), `:2184-2190` (`summon_dismiss`).
- **What:** teardown sets `state.active = s.attached` without
  `dismiss_scratchpads()` and emits no `Plane{switch}`. `summon_dismiss` removes
  from whatever plane is active *at dismiss time*.
- **Impact:** summon on A, unplug A. (a) Survivor shows a third plane → ghost
  float stays on the old plane (BUG-06 symptom). (b) Survivor shows the summoned
  window's **home** plane → its real home tile is deleted; window ends up as a
  ghost float with no home slot; on close a dead id remains, `decorate` keeps
  drawing its border.
- **Fix:** dismiss before changing `active`. Better: one `activate_output(OutputId)`
  primitive for all 5 hand-rolled sites (SMELL-D). Optionally record the plane a
  summon was opened on.
- **Verify:** nested winit with two outputs, summon, remove an output, run a plane verb.

## BUG-27 — Gathered/summoned windows treated as living on their home plane

- **Files:** `atlaswm/src/state.rs:2633-2640` (`fullscreen_for_plane`),
  `:2468-2487` (`x11_screen_pos`), `:3038-3043`, `:3222-3260` (fullscreen block);
  `input.rs:1504-1509` (ToggleFullscreen, ungated). `window_plane` writers are
  only `:1622,1675,1700,1771` (real moves).
- **Impact:** fullscreen a summoned mpv/browser → configured output-sized but
  drawn at its float position (overlapping, under the bar); if its home plane is
  visible on the other monitor, *that* monitor shows it fullscreen. A
  summoned/gathered X11 window is parked at `(viewport_w, 0)` off the X screen →
  no mouse input (the exact failure the 2026-06-24 XWayland positioning fix solved),
  or offset clicks on dual monitors. Gather only affects windows gathered from other planes.
- **Fix:** `displayed_plane(id)` — `active` if in `gather.layout` or `summon.ids`,
  else `window_plane` — used in all three places. Pure + unit-testable.
- **Verify:** summon a tagged kitty and fullscreen it; summon an X11 xterm and click it.

## BUG-28 — Fullscreen sized from physical mode (ignores scale/rotation)

- **Files:** `atlaswm/src/state.rs:3231-3238` (`current_mode()` → `configure_window`);
  correct helper `output_size(idx)` at `:922-944`; render `render.rs:580-617`.
- **Impact:** latent at the user's scale 1 / Normal. At `scale=2` the client is
  told 3840×2160 *logical* → only its top-left quarter shows; portrait outputs get
  the wrong orientation. Same bug class as BUG-08 (lock surface), whose fix never
  reached the fullscreen path.
- **Fix:** use `self.output_size(idx)`.
- **Verify:** nested `outputs { "winit" scale=2 }`, fullscreen kitty (fits the
  pending HiDPI T7 run).

## BUG-29 — Reloading an output position drops every bar exclusive zone

- **Files:** `atlaswm/src/state.rs:2409-2418` (`apply_output_config`, caller `:3379`);
  `handlers/layer_shell.rs:143-146`; fork `desktop/wayland/layer.rs:248`.
- **What:** on `geometry_changed`, every output's `usable` is reset to the full
  rect; no re-arrange, no `recompute_usable_area_for`. Usable area is only
  recomputed when `arrange()` returns true, i.e. when a layer's geometry changed.
- **Impact:** change only `x=` on monitor B and save → windows on **both** outputs
  tile under the bar until the bar restarts or a layer maps/unmaps. (Scale/rotation
  changes self-heal on the bar's next commit.)
- **Fix:** in that branch, `layer_map_for_output(..).arrange()` + `recompute_usable_area_for` per output.
- **Verify:** with the bar running, edit `x=`; `usable.loc.y` must stay = bar height.

## BUG-30 — Fullscreen requested before first map is dropped

- **Files:** `atlaswm/src/handlers/xdg_shell.rs:115-123` (needs `id_for_surface`;
  pre-map toplevels live in `self.unmapped`, `:28-39`); `state.rs:~1700-1790`
  (`map_window`, no fullscreen replay); `handlers/xwayland.rs:77-81, 180-195, 341-348`.
- **Impact:** `mpv --fullscreen video.mkv` opens tiled — very likely the
  unexplained "mpv won't self-fullscreen" side-finding in the scanout investigation.
- **Fix:** record `want_fullscreen` on the `unmapped` entry; `set_fullscreen(Some(id))`
  at the end of `map_window`. **X11 correction (verifier):** `X11Surface::is_fullscreen()`
  is useless pre-map (smithay's `net_state` starts empty and `update_properties`
  skips `_NET_WM_STATE`, `xwm/surface.rs:193,632`), so read the
  `_NET_WM_STATE` property directly in `map_window_request`.
- **Verify:** nested `mpv --fs`; trace in `fullscreen_request` shows `id = None` today.

## BUG-31 — XWayland death leaves ghost windows and a dead `xwm`

- **Files:** fork `xwayland/xwm/mod.rs:396` (default no-op `disconnected`),
  `:917-919`; `atlaswm/src/handlers/xwayland.rs:557-648` (`impl_xwm_handler!`,
  no override), `:122-141` (source handles Ready/Error only).
- **Impact:** XWayland crashes (a game takes it down) → every X11 window stays as
  an empty bordered slot that can't be closed (`X11Surface::alive()` stays true
  because `xwm` holds the connection); `xdisplay` stays `:N`, new X apps fail; no respawn.
- **Fix:** implement `disconnected`: `remove_managed_window` for every X11 window,
  clear `x11_unmanaged`, set `xwm`/`xdisplay`/`xwayland_client` to `None`;
  optionally respawn.
- **Verify:** nested, open xterm, `kill -9` Xwayland.

## BUG-32 — Pointer confine clamps to the wrong rect and doesn't confine the cursor

- **Files:** `atlaswm/src/input.rs:580-597` (clamp), `:484` (`last_pointer_screen`), `:475`.
- **What:** the clamp rect is `active_layout().rect_of(id)` — the tiled slot,
  wrong for fullscreen (drawn at the output origin, `state.rs:2834-2838`). Worse
  (verifier): for **every** confine, only the client-bound `motion_loc` is
  clamped; `last_pointer_screen` and the `under` hit-test use the unclamped
  position, so the visible cursor leaves, focus changes, smithay deactivates the
  constraint. `c.region()` is ignored for the clamp.
- **Impact:** fullscreen games that confine (Xwayland maps `XGrabPointer confine_to`)
  get garbage coordinates / half-screen reach; on dual monitors the cursor
  crosses to the other output and the confine is lost.
- **Fix:** clamp in screen space (window's on-screen rect, or output rect if
  fullscreen, ∩ region) **before** storing `last_pointer_screen` and hit-testing.
- **Verify:** confining test client fullscreen in a half-width column; then dual-monitor DRM.

## BUG-33 — Mod+scroll steps a full zoom rung per axis event

- **Files:** `atlaswm/src/input.rs:1079-1085`; `:1577-1580` (fit → overview).
- **Impact:** a touchpad two-finger scroll (dozens of events) or a hi-res wheel
  races through every rung into overview in one gesture — matters on the laptop.
- **Fix:** accumulate v120 (step per 120) for Wheel; pixel threshold (or smooth
  zoom) for Finger/Continuous; reset on axis-stop/source change.
- **Verify:** unit-test the accumulator; live on the laptop touchpad.

## BUG-34 — Explicit-sync release FIFO drifts on synchronized subsurfaces

- **Files:** `atlaswm/src/handlers/syncobj.rs:40-43` (hook registration), `:85-90`
  (wrong "1:1 with apply order" comment), `:91-139`, `:129`; fork
  `compositor/handlers.rs:277`, `tree.rs:271,313`, `transaction.rs:118-128,261-271`,
  `cache.rs:120-129`.
- **What:** pre-commit pushes one FIFO entry per `wl_surface.commit`; post-commit
  pops exactly one per *apply*. A synchronized subsurface that commits N times
  before its parent gets N cached states merged into one apply → `current` is set
  to r1 while rN is on screen. The lag never recovers and grows by N−1 per burst.
- **Impact:** releases are *late*, never early (no flicker), but a fixed-pool
  client can stall and the FIFO grows unbounded; on destroy the stale `current`
  is never signalled. **Regression from b31ef97/c60d6e8e7**: upstream's
  `merge_into` signalled superseded buffers on every merge. Triggered by Vulkan
  MAILBOX/IMMEDIATE, swap-interval 0, or batching clients in sync subsurfaces
  (Mesa EGL swap-interval 1 is naturally 1:1).
- **Fix:** on apply, read the real `DrmSyncobjCachedState::current().release_point`,
  pop until it, and treat every popped entry as superseded (signal once the render
  fence is reached). Extract the tracker into a pure module with a
  two-merges-per-apply test. Fold in BUG-49.
- **Verify:** unit test first; then TTY via `scripts/test-drm.sh` with a syncobj
  client in a sync subsurface. Do this **before** closing the Discord-flicker Task-7 validation.

## BUG-35 — Borders and tab strips drawn above every window

- **Files:** `atlaswm/src/render.rs:210-222` ("strips go first"); `state.rs:538-579`
  (`decorate`: one Vec); `drm/mod.rs:1628-1634`.
- **Impact:** a neighbour's 2 px border / tab strip draws across xdg popups
  (popups are inside the window's element batch) and across a float stacked above
  tiles; a lower float's border over a higher float. Plain tiled neighbours are
  fine (borders sit in the gap); X11 OR menus are fine.
- **Fix:** emit each window's border/strip elements next to that window in
  front-to-back order; keep only highlight/seam strips globally on top. Same in
  `output_elements_for_plane`.
- **Verify:** nested — Firefox context menu near a tile edge; float over tiles.

## BUG-36 — User `Super+…` binds silently shadowed by default `Mod+…`

- **Files:** `atlaswm/src/config.rs:1376-1396`.
- **What:** `"Mod+h"` (default) and a user `"Super+h"` are different patterns
  (`use_mod` vs `super_`), so override dedup doesn't fire; both match in a DRM
  session and `find` takes the first (the default). Verified by test: user
  `Super+h → focus-right` resolves to Focus(Left) in session mode, Right nested.
- **Fix:** compare/override on *resolved* modifiers, or reject/warn on the overlap.
- **Verify:** that unit test, both modes.

## PERF-16 — Screen-sharing one monitor drives every monitor

- **Files:** `atlaswm/src/screencopy.rs:360` (`schedule_render()`), `:266`
  (`CopyWithDamage` shares the `Copy` arm), `:492-496` (fresh texture +
  `OutputDamageTracker` per frame); `drm/mod.rs:1098-1117`, `:1123`
  (`schedule_render_for_outputs`, unused here).
- **Impact:** sharing DP-1 on a static desktop keeps both monitors at ~60 fps
  (PERF-01 class, separate call site) plus an extra full render and texture
  alloc per frame on the shm path (grim; xdpw uses dmabuf).
- **Fix:** `schedule_render_for_outputs(&[id])`; hold `copy_with_damage` until the
  output has damage; cache the offscreen texture/tracker per output.

## PERF-17 — Frame callbacks sent to every window on every render

- **Files:** `atlaswm/src/backend/drm/mod.rs:1944-1960` (iterates `state.windows`;
  closure `|_, _| Some(output.clone())` always matches); intent at `state.rs:2939-2943`.
- **Impact:** a video on monitor A makes a browser/game on an undisplayed plane
  render at 60 fps; with two monitors out of phase, visible clients get ~2×
  callbacks. Bounded by visible outputs' render rate (doesn't drive renders itself).
  Relevant to the unmeasured idle-wakeup question.
- **Fix:** use smithay's `update_primary_scanout_output` / `surface_primary_scanout_output`,
  or at least skip windows whose plane isn't this output's `attached`.

## PROC-01 — Quality gate not enforced

- **What:** `git config core.hooksPath` is unset in the main clone, so
  `.githooks/pre-push` (test + clippy `-D warnings` + fmt, CONTRIBUTING.md:28)
  never runs. No CI (`.github/` absent). `flake.nix` has no `checks` output, so
  `nix flake check` only evaluates; `nix build` runs tests but not clippy/fmt.
  (fmt + clippy happen to be clean today.)
- **Fix:** `git config core.hooksPath .githooks` now; add
  `checks.<sys>.{test,clippy,fmt}` (optionally `cargo audit`, already in the dev
  shell) so `nix flake check` is the single gate for the hook, a future CI and
  the NixOS rebuild. Optionally a small GitHub Actions job.

---

# 🟢 Low / low-medium

## BUG-37 — Uppercase key names collapse to lowercase
- `config.rs:1663` (`KEYSYM_CASE_INSENSITIVE`) makes `"L"` ≡ `"l"` (verified
  against libxkbcommon). New user submaps keep both and `find` takes the first
  (`"L"` dead; Shift+l matches neither and is swallowed, `input.rs:660-662`);
  merging into an existing default submap, `"L"` overrides `"l"`; root
  `"Mod+L"` replaces `Mod+l`. The `groups` example (`config.rs:234`) and the
  global-marks example (`:217-222`) are *comments*, but copying them breaks.
- **Fix:** reject names whose case-sensitive lookup differs (suggest `Shift+l`)
  or map to Shift+lowercase; dedup last-wins in all submap paths; fix examples.

## BUG-38 — Grab active at overview entry never ends
- `input.rs:871-913` (overview release returns before `pointer.button`),
  `state.rs:2208-2233` (`overview_set` never `unset_grab`), `grabs.rs:161-166`.
  Mod-drag a float, Mod-scroll into overview, release → float follows the cursor
  after exit; a client ClickGrab also persists and blocks click-to-focus.
  Recovers on the next click of that button.
- **Fix:** `unset_grab` in `overview_set(true)` and `enter_labels` (safe since
  BUG-16), or forward releases while in overview.

## BUG-39 — Pointer dead zones in the output bounding box
- `state.rs:963-982` (`global_bounds` from (0,0)), `input.rs:771-773` (clamp),
  `:452-454` (fallback to active output). Mismatched heights → an uncovered strip
  where the cursor is invisible and clicks hit windows below the viewport;
  negative `x/y` accepted (`config.rs:1263`) but unreachable. Depends on the
  user's monitor geometry.
- **Fix:** clamp to the nearest output rect (sway/niri).

## BUG-40 — Float re-tile ignores `active_origin`
- `layout.rs:175-191`: scan starts at `y = 0`, `x = row.x_offset`. In a group at
  (5000,3000) a re-tiled float always lands at the end of the last row.
  Reachable by `Mod+space` once a second group exists.
- **Fix:** seed with `active_origin`. Test exists only for origin (0,0).

## BUG-41 — Popup unconstrain ignores exclusive zone and zoom
- `xdg_shell.rs:465-479` uses `space.output_geometry(output)` (full output at pan);
  visible region is `pan .. pan + usable.size/zoom` (`state.rs:2346-2352, 3168-3171`).
  Context menus near the bottom are clipped by the bar height; at zoom ≠ 1 they
  run off-screen or flip needlessly. (Untraced: popups on a non-active output may
  use a stale rect.)
- **Fix:** target `Rect(pan, visible_size())` in plane coordinates.

## BUG-42 — Focus lost / stolen from a float when the grid empties
- `layout.rs:676-690`; shell close path `state.rs:1880-1924` doesn't repair.
  (a) `[a]` + float b, remove a → `focused() == None`. (b) focused float, last
  tiled window of the active group closes → `load_group` overwrites focus.
  (c) **found 2026-12-04 by the TECH-02 fuzzer:** `detach_active_group`
  (`layout.rs:298`, group-to-plane) leaves the source plane's floats with no
  focus. Repro: `[Insert, InsertFloat, SetFocus(0), GroupToPlane]`. All three
  paths have `#[ignore]`d regression tests in `atlas-layout/src/fuzz.rs`.
- **Fix:** fall back to the topmost float; only re-point focus on promote if it
  was on the removed window or `None`.

## BUG-43 — Windows leaving the Space stay `Activated`
- `state.rs:3113-3121` (unmap pass before) `:3761-3773` (`update_focus` iterates
  `space.elements()` only); fork `space/mod.rs:151-158`. Hidden tabs and
  other-plane windows keep the focused look; focus-lost hooks (editor autosave,
  terminal focus reporting) never fire. Keyboard focus itself is correct.
- **Fix:** `set_activated(false)` + configure before `unmap_elem`, or iterate `self.windows`.

## BUG-44 — Session restore: `PlaneId` used as pool index; map order ≠ tiling order
- `ipc.rs:171,538` reports `window_plane[id].0` (monotonic, `state.rs:313-315`);
  `plane-switch:N` is a pool index (`state.rs:1579-1595`); `close_active_plane`
  doesn't renumber (`:1961`). `contrib/session/restore-session.sh:67,101,121` uses
  `plane+1` → wrong plane after any close; ≥256 fails silently (errors to
  `/dev/null`). `state.windows` is map order (`state.rs:383`), so
  `save-session.sh:16-18` and `contrib/session/README.md:38-40` ("spatial",
  "right per-plane tiling order") are false. The stale `~/.atlas-session.json`
  (planes `[0, 5]`) shows the id gap in practice.
- **Note:** not in use on the desktop (only waybar/dunst/swaybg spawn); laptop unknown.
- **Fix:** save the pool index from `query planes` (or add switch-by-id); sort by
  plane then (y, x) or expose tiling order over IPC; stop discarding atlasctl errors.

## BUG-45 — Auto-save can overwrite a good snapshot
- `save-session.sh:19` only checks `-s` (`[]` passes); `auto-save-session.sh:25-26`
  has no restore-in-progress guard; restore waits up to 15 s/app
  (`restore-session.sh:113-117`) and drops apps that fail to relaunch (`:87,:95`).
  First auto-save during a slow restore replaces the full snapshot.
- **Fix:** rotation (`.1…N`), a restore lock file, refuse a much smaller save unless manual.

## BUG-46 — 0-px slots: negative tab strip, 0-size configures; row ratio floor 1 px
- `node.rs:128` `TAB_STRIP_H.min(rect.h - 1)` = −1 when `h == 0`; `node.rs:42`
  truncates shares to 0; `layout.rs:965,979` floor row-height ratios at 1 px (not
  `MIN_ROW_PX`), so `height-set:0.05` gives 54 px and a keyboard "shrink" then
  *grows* to 100. Strips aren't inset by gaps (`state.rs:544-547`); the negative
  height reaches `SolidColorBuffer::new` (`state.rs:548`) → smithay
  `debug_assert` panic in debug/nested builds (release: negative buffer, 0-size
  xdg configure = "client chooses"). Not reachable from default binds
  (`height-set` is IPC/config; or MIN_SHARE stacked across nested splits).
- **Fix:** one placement-minimum invariant in `place` (w,h ≥ 1, strips ≥ 0);
  floor ratio verbs at `MIN_ROW_PX`. Add a property test that children tile the
  parent exactly with all sizes ≥ 1.

## BUG-47 — Move/eject Up/Down out of nested tabs lands sideways
- `layout.rs:1095-1106`, `:1340-1367` insert into the parent split regardless of
  axis. `H[Tabs[a,b], c]`, move-down on b → b beside a. By design per
  `docs/superpowers/plans/2026-06-11-m2d-splits.md:818`, but inconsistent with the
  axis-aware `eject_one_level`. **Fix:** wrap in a press-axis split like `split_spawn`.

## BUG-48 — Open-as-tab from a nested tab group collapses the column
- `layout.rs:1616-1621` (`focused_is_tabbed`), `:449-465` (`insert_window_below`)
  only check the cell root; shell sequence `state.rs:1756-1763` → `toggle_tabbed`
  merges the whole column, destroying split structure. Only via a rule with
  `open-as-tab #true` (`rules.rs:132-134`). **Fix:** use `path_to(focus)` like `move_window_dir`.

## BUG-49 — Release points never signalled on syncobj-first destroy
- Fork `drm_syncobj/mod.rs:381-401` (`destroy` removes the destruction hook,
  `:384`); `handlers/syncobj.rs:141-152` (`release_destroy` signals only
  `incoming`; the comment at `:142-143` is wrong for this order). Mesa/Chromium
  destroy the syncobj surface before the `wl_surface`. Upstream has the same hole.
  (The `None`-placeholder case is a delay, not a leak.) **Fix:** signal
  `entry.current` in `release_destroy`; fold into BUG-34.

## BUG-50 — Intercepted-key releases forwarded; Shift cancels label mode
- `input.rs:715` returns Forward for every release; fork `keyboard/mod.rs:1022-1036`
  forwards regardless of whether the press was. Bound keys' releases reach the
  newly focused client unpaired (matters with kitty's keyboard protocol). Label
  check (`:665-672`) runs before `is_modifier_sym`. **Fix:** `intercepted_keys` set; reorder.

## BUG-51 — IPC subscriber outbox only drains on the next emit
- `ipc.rs:342` (READ-only interest), `:93,:96` (`flush` only from `push_line` in
  `emit`). After WouldBlock the tail (maybe a half line) waits for the next event.
  Needs a >~208 KiB stall. **Fix:** WRITE interest while non-empty, or flush from an idle hook.

## BUG-52 — Pipelined IPC >64 KiB cut; `write_all` on nonblocking
- `ipc.rs:347-371` (cap checked on the whole buffer, not the unterminated tail),
  `:409`. Only affects same-uid pipelining clients. **Fix:** cap the tail; stop reading while replies pend.

## BUG-53 — Screencopy after unplug parks forever; matched by connector name
- `screencopy.rs:~215-235, 266-316` never check `out ∈ state.outputs`;
  `:392-395` matches by `name()`; `:486` sizes from the new output on replug.
  CPU readback is bounds-checked (`:510`), so worst case is undefined pixels, not
  an over-read. Narrow window. **Fix:** fail if output gone; match by `Output`;
  re-check region in `copy_one_shm`. Also: `flags`/`damage` events never sent and
  re-copy after `ready` not rejected as `already_used` (spec conformance, info).

## BUG-54 — Nested: overview drawn over the lock, then `locked` acked
- `winit.rs:169,233,309,592-598`; DRM gets it right (`drm/mod.rs:1531-1533`). Dev
  only. **Fix:** check `state.locked` first (optionally leave overview on lock).

## BUG-55 — Null-buffer unmap of a mapped toplevel keeps its slot
- `xdg_shell.rs:309-327`; fork `xdg/mod.rs:1626-1631`. Slot, border, focus, IPC
  state persist around an empty surface. Rare (toolkits usually destroy).

## BUG-56 — Numeric config/verb values unbounded
- `pan-step -2147483648` → debug panic at `config.rs:1700` (release wraps; cf.
  SEC-05); `width-set:1e30` → `i32::MAX` width → `x += col.width` overflow
  (`layout.rs:191,931`); `label-size`/`border-width` overflow/OOM plausible
  (`text.rs:76`, `state.rs:570`, untested); `duration-ms` up to ~24 days.
- **Fix:** sane ranges (pan-step 1..=10000, label-size 1..=512, border ≤ 64, ratio ≤ 16, duration ≤ 10 s).

## BUG-57 — Reload change-detection and revert edges
- Removing an output's `x/y` doesn't revert to auto placement (`state.rs:2401-2407`,
  no `else`; transform/scale do revert); no overlap validation.
- Truncate-then-write saves (nano, vim `backupcopy=yes`) can be read empty →
  defaults applied for ≤1 s (fr → qwerty). The "same mtime tick" variant is
  refuted on kernel 7.2 (multigrain timestamps). **Fix:** debounce one tick.
- Symlinked config (home-manager → `/nix/store`, mtime 1) never reloads
  (`state.rs:3388`). Not the user's setup. **Fix:** fingerprint target/len or hash content.

## BUG-58 — `set_var("WAYLAND_DISPLAY")` after GPU/EGL init
- `drm/mod.rs:496` (after `device_added`), `winit.rs:128`; the repo's own rule
  (`ipc.rs:238-240`, `input.rs:48`). Driver threads at that point unproven.
  **Fix:** set it in `AtlasState::new` (`socket_name` known at `state.rs:659`) or per child.

## BUG-59 — Touch pan loses sub-pixel motion
- `input.rs:380-383,401`, `viewport.rs:87-88`. Touchscreen only. **Fix:** carry an f64 remainder.

## SEC-08 — Idle inhibitors honoured regardless of visibility
- `handlers/idle.rs:21-30`, `state.rs:3439-3442`. A hidden tab, other-plane or
  hostile client defeats auto-lock; the protocol says inhibition applies only
  while visible. Distinct from BUG-12 (dead surfaces). **Fix:** count only
  inhibitors whose root surface is mapped and visible on some output.

## LATENT-01 — Scanned-out buffers released while still on screen
- `drm/mod.rs:877` (all planes), `:1811` (`FrameFlags::DEFAULT`), `:1815-1817,1868-1870`
  (`render_fence` only for a Swapchain primary). On a direct-scanout (or overlay)
  frame, the previous, already-reached fence is reused → release signalled while
  the buffer is on a plane → tearing/flicker (Discord-fix class). Latent: the
  RTX 3080 composites today. **Must be fixed with scanout phase 3** — gate on the
  next flip for plane-assigned elements, or disable plane scanout for syncobj surfaces.

## DOC-01 — Documentation drift
- `README.md:48` (`Alt+period`), `:150,300,338` (`Mod+period`) — default is
  `Mod+semicolon` since BUG-15 (`config.rs:182`). README query list/snapshot
  example incomplete (anchors, marks, outputs, gather, summon, overview, planes).
- `save-session.sh:7` and `contrib/session/README.md:26` suggest `Mod+Shift+s` —
  already the default `cycle-width-back` (`config.rs:163`).
- `docs/architecture.md:90` cites `input.rs:595` (now `:1284`); `:98` puts
  `output_elements` in `winit.rs` (it's `render.rs:173`); gate omits `cargo fmt`.
  **Cite symbols, not line numbers.**
- `CLAUDE.md` says the `KeyAction` variant lives in `config.rs`; the enum is `input.rs:104`.
- `Cargo.toml:10-14` and `CLAUDE.md` describe the fork as "one xwm fix"; since
  b31ef97 it also drops smithay's early syncobj release, which atlaswm depends on —
  "drop the patch when smithay fixes xwm" would silently bring back the Discord
  flicker. List both, with separate drop conditions; tag the rev in the fork.
- Stale comments: `layer_shell.rs:150-152` (OnDemand), `xwayland.rs:204-212` (OR
  geometry is output-local), `input.rs:825-828` + `winit.rs:326-327` (overview),
  `syncobj.rs:85-90,142-143`, `test-drm.sh:18-19` (quit bind exists),
  `contrib/quickshell/widgets/Popup.qml` (layer popups are unconstrained now).
- `atlasctl` USAGE lists 6 of 14+ queries. Rules docs don't say X11 `app-id=`
  matches WM_CLASS class, nor warn regexes are unanchored.
- **Fix direction:** extend the drift-guard idea to the README config block and query list.

## DOC-02 — Script hygiene
- `scripts/test-drm.sh:61,75`, `test-scanout.sh:62,105`: `sudo -v` once; cleanup's
  `systemctl start` can prompt after the timestamp expires (recoverable). Keep it
  alive or print a recovery hint.
- `test-scanout.sh:147`: DM stop result unchecked (test-drm.sh:89-92 does check).
- `contrib/session/start-atlaswm-debian:27`: unset `XCURSOR_PATH` becomes just
  `/usr/share/icons`, dropping `~/.icons`, `~/.local/share/icons`, XDG dirs and
  the nix profile (xcursor 0.3.11 `lib.rs:230-284`).
- `contrib/waybar/atlas-submap:166` builds JSON with `printf` (unverified; use `jq -nc`).

---

# Design smells / tech debt (no failure scenario of their own)

- **SMELL-C — Two hit-tests.** `surface_under` vs `space.element_under` diverge;
  the screen↔plane transform is duplicated (`pointer_moved`, `touch_plane_focus`,
  inline) and the overview grid hit-test is copied 3× (`input.rs:829-863,875-880,1153-1169`).
  One hit-test producing both pointer and click focus would close BUG-22/23/32.
- **SMELL-D — Active-plane transition open-coded in 5 places** (`input.rs:473`,
  `state.rs:1497,1566`, `drm/mod.rs:950,2070`) with different side effects
  (dismiss, sync, IPC event, scroll). The `focus_output` doc (`state.rs:1540-1542`)
  already names an `activate_output` DRY. Also: home vs displayed plane conflated (BUG-27).
- **SMELL-E — The group abstraction leaks.** Active group lives on `Layout`
  (`rows`/`active_origin`), inactive ones in `others`; `find`/`set_focus`/
  `focus_dir`/resize are silently active-only while `placements`/`rect_of` cover
  all. Proposal: `groups: Vec<Group>` + `active` index, `find` → `(group, r, c, i)`.
  `column_center_x/left_x` omit the origin; `active_origin` goes stale when a group empties.
- **SMELL-F — `state.rs` is 3,927 lines with 4 tests.** Proposed split into a
  `state/` dir of `impl AtlasState` blocks: `outputs`, `planes`, `scratch`
  (gather/summon/overview/labels), `nav`, `anim`, `fullscreen`, `sync`; pull pure
  decisions (survivor, displayed plane, fullscreen size, X11 position) into
  testable free fns like `pick_survivor`.
- **SMELL-G — `render_surface` is ~800 lines** (`drm/mod.rs:1236-2042`), mixing
  elements, explicit-sync, lock-ack, screencopy, frame callbacks, pacing,
  watchdog. Early returns (`:1250-1262,1519-1527`) would wedge `Queued` if
  reachable (unchecked ordering invariant). The winit overview render duplicates
  DRM's (root of BUG-25/BUG-54).
- **No vblank-timeout recovery** (`drm/mod.rs:1188-1193`, documented out of
  scope; `DrmEvent::Error` only logged) — cheap hardening on Xid-prone hardware.
  PaceRepaint timer-insert failure leaves `Queued` forever (`:2008-2016`; very
  unlikely; reset to `Idle`; overlaps PERF-15). Lost-device fences never drain
  `deferred_releases` (`:2091`).
- **Minimum-size / rounding / overflow policies are inconsistent** in
  `atlas-layout`: absolute floors (`MIN_COLUMN_PX`, `MIN_ROW_PX`) vs relative
  `MIN_SHARE` vs ad-hoc `max(1)`; round vs truncate; saturating vs plain `+`;
  0.01 zoom floor hard-coded 3× (`viewport.rs:103,126,266`) and the
  `zoom_set_around` doc says "(0, 1]". Replug restore via `zoom_set` clears `at_fit`.
- **Mode policy scattered** (locked/overview allowlists in `handle_action`, label
  mode and submaps in the key filter). Grabs use the live `active_layout()`.
- **IPC/identity:** screencopy identifies outputs by connector name despite
  `OutputId`; IPC actions while locked reply `ok:null` though dropped
  (`ipc.rs:448-449`); no events for active-output change, output removal, title
  change or window-plane move; `discover_socket_from` counts stale sockets;
  `atlasctl` has no read timeout; subscribe treats half-close as disconnect.
- **Startup leftovers:** a terminal is spawned unconditionally at startup
  (`main.rs:169`, bring-up leftover per `drm/mod.rs:493-495`; `ATLASWM_TERM=""`
  can't disable it); startup children and the D-Bus activation env never get
  `DISPLAY`; `update_activation_environment` blocks before the loop; toggling
  `debug trace` truncates `trace.log`; `reap_exited` keeps a child forever on `try_wait` Err.
- **Config typos silently ignored:** submap `oneshot` property, duplicate match
  props (last wins), `label-keys` duplicates/uppercase.
- **Misc:** `id_for_surface` linear scan per commit (SMELL-B remainder,
  `state.rs:2872`); `handle_commit` walks `windows` 2-3×; `impl_xwm_handler!`/`self_!`
  indirection; `active_popup_grab` never cleared on normal dismiss (harmless);
  X11 `new_selection` sets the Wayland clipboard without focus (info);
  `toggle_tabbed` discards nested structure; `insert_window`/`adopt_window` and
  three cell→column→row collapse blocks duplicated; first column/row edge drag
  moves the opposite edge (UX look); fullscreen/overview ignore
  `window.geometry().loc` (CSD offset); culling region uses physical size as
  logical (over-wide at scale 2); flake `src = ./.` (doc edits rebuild + retest;
  use `lib.fileset`), hard-coded `version` (`flake.nix:30`), Xwayland and
  `dbus-update-activation-environment` not in the wrapper PATH; `cargo-audit`
  in the dev shell but never run.

# Test gaps

- **No invariant fuzzing:** the layout fuzz harness asserts no-panic only. Add
  post-op invariants (focus placed-or-floating when windows exist; no empty
  containers; `set_focus(x) ⇒ focused() == x` for every known x; children tile
  parent exactly, sizes ≥ 1) — would have caught BUG-24/40/42/46/48.
- Nothing runs in a group with a non-(0,0) origin.
- `input.rs` has 2 tests, `grabs.rs` none: key filter, screen↔plane transform,
  confine clamp, scroll→zoom, grab teardown via lock/overview, multi-output clamp.
- Session-lock state machine untested beyond `LockAck` arithmetic (double lock,
  foreign unlock, locker replacement) — SEC-07.
- Explicit-sync release tracker untested (BUG-34/49); element z-order untested
  (BUG-35); frame-callback targeting untested (PERF-17).
- `apply_output_config` and `maybe_reload_config` untested (BUG-29, BUG-57).
- No startup-with-bad-XKB test (BUG-20); no case-collision / Mod-vs-Super tests (BUG-36/37).
- IPC: no outbox-drain-after-resume test, no >64 KiB pipelined test; no
  screencopy lifecycle tests.

# Investigated & refuted / corrected (recorded so they aren't re-raised)

- **Config reload "same mtime tick loses the final edit"** — refuted on kernel
  7.2 (multigrain fine timestamps on ext4/btrfs/xfs).
- **"X11 fix: check `is_fullscreen()` in `map_window_request`"** — wouldn't work
  (smithay never populates `net_state` from client properties); corrected in BUG-30.
- **`cycle_column_width` 1-px floor** — effectively unreachable (`WIDTH_PRESETS`
  ⅓/½/⅔ only go below 100 px under a 300 px reference); info only.
- **Zero-output panic at `state.rs:2419`** — doesn't panic (`output_size` uses
  `.get()`); only `:2446` is a latent index, and every caller guards it.
- **`drm/mod.rs:950` replug path (BUG-26)** — near-benign; only misbehaves if a
  *different* monitor is plugged in after going fully headless with a summon open.
- **Explicit-sync `None` placeholder** — a delay, not a leak (BUG-49).
- **Scale/rotation reload dropping the bar zone (BUG-29)** — self-heals on the bar's next commit.
- **BUG-35 for plain tiled neighbours** — no artifact (borders sit in the gap).
- Severity downgrades at verification: IPC outbox (med→low), pointer refresh
  (high→med), tiny-slot geometry (med→low), session scripts (med→low: not in use
  on the desktop). Upgrades: X11 move/resize (low-med→med, button mismatch),
  `Mod`/`Super` shadowing (smell→med bug).
