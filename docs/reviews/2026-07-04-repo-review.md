# Repository review — 2026-07-04 (master @ 4fec98b)

Whole-repo review across three axes (critical bugs, security, feature gaps),
run as three parallel agents. This document is the **actionable tracker**: each
item is self-contained (evidence, repro/impact, fix direction, verification) so
we can pick it up in any order and close it out independently.

**Confidence note:** the critical-bug pass and the security pass *independently*
converged on `SEC-01`/`BUG-01` (the lock-screen focus escape) — highest-
confidence item in the set. `atlas-layout` and the IPC layer came out clean,
including a fuzz pass (3000 seeds × 200 ops, debug asserts live, zero panics).
Everything serious sits in the recently-shipped hotplug / session-lock /
multi-output shell paths.

> **Update 2026-07-15** — reconciled against the
> [2026-07-15 review](2026-07-15-repo-review.md). Since 07-04: **FEAT-01**
> (popup grabs) and **BUG-10** (screencopy overflow) shipped; **FEAT-04**
> (pointer accel) and **FEAT-08** (VT-switch binds while locked) are now
> partial. **BUG-09** and **BUG-11** were reconfirmed by the 07-15 review
> (still open; BUG-09's mechanism was corrected — the fd is *not* closed, so
> it's a benign accumulating leak, not a session-kill). **SEC-04** gained a
> concrete related finding there (BUG-17: accept busy-loop under EMFILE). Rows
> and sections are annotated inline.

## Status board

| ID | Sev | Area | Item | Status |
|----|-----|------|------|--------|
| BUG-01 | 🔴 crit | lock/input | Keyboard focus escapes lock surface → password capture | ✅ fixed 2026-07-04 |
| BUG-02 | 🔴 crit | plane/hotplug | Stale `PlaneId` → `.expect()` session crash | ✅ fixed 2026-07-04 |
| BUG-03 | 🟠 high | hotplug | `wl_output` global never destroyed on unplug | ✅ fixed 2026-07-05 |
| BUG-04 | 🟠 high | hotplug | Non-atomic bring-up leaves phantom output | ✅ fixed 2026-07-05 |
| BUG-05 | 🟠 high | hotplug | `assign_crtcs` hands out occupied crtc → black monitor | ✅ fixed 2026-07-05 |
| BUG-06 | 🟠 high | plane/input | Pointer-cross skips `dismiss_scratchpads` → stranded floats | ✅ fixed 2026-07-05 |
| BUG-07 | 🟠 high | hotplug | Missing `sync_reference_to_active_output` on unplug | ✅ fixed 2026-07-05 |
| BUG-08 | 🟠 high | lock/scale | Lock surface sized in raw physical pixels | ✅ fixed 2026-07-05 |
| BUG-09 | 🟡 low | drm | Whole-GPU removal leaks DRM event source | ☐ todo (reconfirmed 07-15) |
| BUG-10 | 🟡 low | screencopy | Region math overflows `i32` in debug builds | ✅ fixed 2026-07-10 |
| BUG-11 | 🟡 low | winit (dev) | `bind()/submit().unwrap()` crashes nested dev session | ☐ todo (reconfirmed 07-15) |
| SEC-02 | 🟡 low | clipboard | `wlr-data-control` readable while locked | ☐ todo |
| SEC-03 | ℹ️ info | xwayland | Abstract X11 socket not filesystem-gated | ☐ todo |
| SEC-04 | ℹ️ info | ipc | No cap on concurrent IPC connections | ☐ todo (see 07-15 BUG-17) |
| SEC-05 | ℹ️ info | xwayland | `u32→i32` client sizes; no release overflow-checks | ☐ todo |
| FEAT-01 | ✨ | xdg-shell | Popup grabs are a no-op (only TODO in tree) | ✅ shipped 2026-07-14 |
| FEAT-02 | ✨ | power | No DPMS / monitor power-off | ☐ todo |
| FEAT-03 | ✨ | color | No gamma control (night light) | ☐ todo |
| FEAT-04 | ✨ | input | Zero libinput device config | ◐ partial (accel shipped 07-06) |
| FEAT-05 | ✨ | output | Can't set mode/refresh/VRR or disable an output | ☐ todo |
| FEAT-06 | ✨ | dnd | No drag icon under cursor | ☐ todo |
| FEAT-07 | ✨ | timing | `wp_presentation` missing | ☐ todo |
| FEAT-08 | ✨ | lock | No binds allowed while locked | ◐ partial (VT-switch 07-10) |
| FEAT-09 | ✨ | cursor | `wp_cursor_shape_v1` missing | ☐ todo |
| FEAT-10 | ✨ | activation | xdg-activation inert; no urgency data source | ☐ todo |

**Suggested tackle order** (max daily-driver payoff, low coupling first):
BUG-01 → BUG-02 → FEAT-08 (rides on BUG-01's guard) → BUG-06 → BUG-07 →
BUG-03..05 (the coupled hotplug cluster, do together) → BUG-08 → feature work
(FEAT-01 → FEAT-02 → FEAT-04 → FEAT-03 → FEAT-07).

---

# 🔴 Critical

## BUG-01 / SEC-01 — Keyboard focus escapes the lock surface → password capture

- **Files:** `atlaswm/src/state.rs:3080`, `:3527-3539` (`update_focus`);
  `atlaswm/src/handlers/layer_shell.rs:66`, `:159-167` (`handle_layer_commit`);
  `atlaswm/src/input.rs:628` (locked key filter). Invariant broken:
  `atlaswm/src/handlers/session_lock.rs:1-7` ("while locked … input is routed
  only to lock surfaces").
- **Defect:** while `state.locked`, the key filter does
  `if state.locked { return FilterResult::Forward; }` — keys go to whatever
  holds keyboard focus, *assuming* focus is pinned to the lock surface. Two
  unguarded paths move focus off it while locked:
  1. `sync_layout → update_focus` calls `keyboard.set_focus(...)` with no
     `locked` guard. `sync_layout` runs while locked from: new toplevel map
     (`map_window`, `state.rs:1716`), new layer surface (`layer_shell.rs:66`),
     config reload (`apply_config`, `state.rs:3172`, fired by the 1 Hz mtime
     poll regardless of lock state).
  2. Exclusive-interactivity layer surfaces grab keyboard focus on *every*
     commit (`layer_shell.rs:159-167`), no `locked` check.
  The lock sets focus once (in `lock()`/`new_surface`) and never re-asserts it,
  so once stolen the leak persists until unlock.
- **Exploit:** a background app running when the user locks maps a zero-size /
  off-screen wlr-layer-shell surface with `keyboard_interactivity=Exclusive`
  and commits → focus transfers, render still shows only the lock surface, and
  every subsequent keystroke (including the unlock **password**) is delivered
  to the attacker as `wl_keyboard.key`. Variant B: map any new toplevel while
  locked → `update_focus` hands focus to a normal window → password lands there
  and the user can no longer type to unlock (DoS). **Passes daily-use
  validation** because benign triggers are quiet: a steady waybar redraw commits
  with unchanged geometry and is gated out; the leak only fires on a *new*
  surface/window map or a config change while locked.
- **Not accepted by the trust model:** `docs/architecture.md` §Security model
  only accepts that *any client may drive the lock manager* (no client filter);
  it does not accept input escaping to non-lock surfaces. `session_lock.rs`
  promises the opposite.
- **Fix direction:** gate both focus-setting paths on `!self.locked` — early
  return in `update_focus` while locked (leave focus on the lock surface), and
  skip the Exclusive-layer grab in `handle_layer_commit` while locked. Small,
  localized.
- **Verify:** nested winit session, lock, then (a) spawn a new toplevel and
  (b) map an Exclusive layer surface — confirm keystrokes still reach only the
  lock surface (add a focused-surface assertion / trace). Regression test in the
  input/lock layer if one can be expressed without a live seat.
- **✅ Resolved 2026-07-04:** early-return `if self.locked` at the top of
  `update_focus` (`state.rs`) pins keyboard focus to the lock surface across any
  locked `sync_layout`; the Exclusive-layer grab in `handle_layer_commit`
  (`layer_shell.rs`) now gated on `&& !state.locked`. Lock sets focus directly
  (`session_lock.rs` `lock()`/`new_surface()`), and `unlock()` clears `locked`
  before its `sync_layout`, so lock/unlock are unaffected. Pure-logic-free guard
  → no unit test (shell crate has no `AtlasState` harness); needs the nested
  daily-use check above. 392 workspace tests green, clippy clean.

## BUG-02 — Stale `PlaneId` → `.expect()` session crash on dual monitors

- **Files:** `close_active_plane` `atlaswm/src/state.rs:1804-1821`; panic site
  `active_plane_layout()` `state.rs:1160`
  (`.expect("active plane is always in the pool")`). Unguarded consumers that
  set `self.active` to a possibly-dead id then `sync_layout`:
  - pointer output-cross `atlaswm/src/input.rs:454-457`
  - `focus-output:N` verb `state.rs:1436-1439`
  - hotplug teardown `atlaswm/src/backend/drm/mod.rs:1858` (then `sync_layout` 1872)
  - replug restore `drm/mod.rs:835` (and headless-replug `:880`, `sync_layout` 902)
- **Defect:** `close_active_plane` removes a plane from the pool but only
  re-points the *active* output's `attached` (via `switch_plane`); other
  outputs' `attached` and `remembered` views still reference the dead id. The
  paths above assign `self.active` from those stale fields without an existence
  check (note `switch_plane` itself *does* validate — these don't).
- **Repro:** dual monitors both on the default empty plane P → `close-plane`
  (active output re-attaches, the other keeps P) → move the mouse onto the other
  monitor → `active_plane_layout()` panics → whole session dies.
- **Fix direction:** on `close_active_plane`, re-point every output/`remembered`
  reference off the closed id (to a sensible fallback plane); and/or make the
  four assignment sites validate-before-use like `switch_plane` does. Prefer
  fixing at the source (`close_active_plane`) so no consumer can observe a dead
  id.
- **Verify:** `atlas-layout`/shell unit test for the re-point; live repro of the
  dual-monitor sequence above (nested with two winit outputs).
- **✅ Resolved 2026-07-04:** extracted a pure `repoint_plane(current, dead,
  replacement)` helper (`state.rs`, sibling to `pick_survivor`) with a
  TDD'd unit test; `close_active_plane` now re-points every non-active
  `output.attached` and every `remembered` view off the closed plane to the
  plane the active output moved to (`self.active` after `step_plane`). The four
  `self.active = attached` consumers can no longer observe a dead id. 392
  workspace tests green (incl. the new `repoint_plane_*` test), clippy clean.

---

# 🟠 High

## BUG-03 — `wl_output` global never destroyed on unplug

- **Files:** `atlaswm/src/backend/drm/mod.rs:762` (`let _global = …` drops the
  `GlobalId` immediately); `teardown_camera` `drm/mod.rs:1867-1870` (never calls
  `remove_global` — no such call exists anywhere in the crate).
- **Defect:** smithay's global user-data holds a strong `Output` clone, so
  dropping `OutputState` does **not** retire the global. A code comment claiming
  the drop retires it is wrong. Unplug → clients still see the monitor; replug →
  a *second* "DP-2" global appears (one backed by a dead output). Bars/layer
  clients bind the stale one (surfaces never render), grim/slurp get overlapping
  stale xdg-output geometry, and each cycle leaks the old `Output` + layer map.
- **Fix direction:** hold the `GlobalId` in `OutputState` and call
  `display_handle.remove_global::<AtlasState>(global_id)` in `teardown_camera`.
- **Verify:** unplug/replug a monitor (or nested output add/remove); confirm via
  `wayland-info`/a bar that the old output disappears and no duplicate appears.
- **Couples with:** BUG-04, BUG-05 (do the hotplug cluster together).
- **✅ Resolved 2026-07-05:** `OutputState` now holds the `GlobalId`;
  `connector_connected` stores it and `teardown_camera` calls
  `display_handle.remove_global::<AtlasState>(global)` (also covers whole-GPU
  `UdevEvent::Removed`, which routes through `teardown_camera`). Corrected the
  false "dropping the OutputState drops its global" comment. winit stores its
  global too for struct consistency.

## BUG-04 — Non-atomic bring-up leaves a phantom output

- **File:** `atlaswm/src/backend/drm/mod.rs:762-825`.
- **Defect:** the wl_output global is created, state advertised, and
  `space.map_output` called *before* the fallible `create_surface` /
  `DrmCompositor::new` block; on error nothing is undone and no `OutputState` is
  pushed. Combined with BUG-03 the phantom is unremovable.
- **Fix direction:** construct the surface/compositor first (or use a
  scope-guard) so the global + map_output only happen after success; on failure
  clean up everything created.
- **Verify:** force `create_surface` to fail (occupied crtc via BUG-05, or a
  fault-injection flag) and confirm no output is advertised afterward.
- **✅ Resolved 2026-07-05:** reordered `connector_connected` so the fallible
  `create_surface`/`DrmCompositor::new` block runs BEFORE `create_global` +
  `space.map_output` + the `OutputState` push. A failure now returns with
  nothing registered (no global, no Space mapping, no OutputState) — no phantom
  output. `change_current_state` still runs first; smithay stores it and
  advertises on the later `create_global`.

## BUG-05 — `assign_crtcs` hands out an occupied crtc → replugged monitor black

- **File:** `atlaswm/src/backend/drm/mod.rs:686` (`used` seeded empty each call).
- **Defect:** `assign_crtcs` doesn't seed `used` with the crtcs already held by
  live `device.surfaces`. If the surviving monitor holds a crtc a newly-plugged
  (earlier-enumerated) connector can also drive, `hotplug_rescan` assigns the
  occupied crtc, `create_surface` fails ("hotplug bring-up failed"), nothing
  retries → the new monitor never lights.
- **Fix direction:** seed `used` from `device.surfaces` keys before assigning.
- **Verify:** replug on a setup where connectors share crtc routing; confirm the
  new monitor lights. Hard to unit-test — reason through `assign_crtcs` with a
  seeded set + live check.
- **✅ Resolved 2026-07-05:** `assign_crtcs` takes an `occupied: &[crtc::Handle]`
  seed; both call sites (`scan_connectors`, `hotplug_rescan`) pass
  `device.surfaces.keys()`, so crtcs held by live surfaces are reserved and a
  new connector can't be handed one `create_surface` would reject. Safe against
  swaps: a vanished monitor arrives as its own separate udev rescan and is torn
  down (freeing its crtc) before reuse; already-live connectors are skipped in
  bring-up by name regardless of the crtc `assign_crtcs` gives them.

## BUG-06 — Pointer-cross plane switch skips `dismiss_scratchpads` → stranded floats

- **Files:** `atlaswm/src/input.rs:450-464` (pointer output-cross);
  `focus_output` `state.rs:1432-1445`. Compare against every plane *verb*, which
  does dismiss. Prune sites: `summon_dismiss` `state.rs:2050`, `remove_managed_window`
  summon prune `state.rs:1785` (both operate on whatever plane is active *at
  dismiss time*).
- **Defect:** crossing outputs / `focus-output` changes `self.active` without
  dismissing gather/summon. Summon a tag on monitor A (plane P), cross to
  monitor B (different plane), dismiss → floats are removed from B's plane and
  remain in P's layout forever → ghost duplicate windows on P and dead float
  rects (phantom borders) after the windows close. Permanent layout corruption.
- **Fix direction:** call `dismiss_scratchpads` on the pointer-cross and
  `focus_output` paths, matching the plane verbs (or dismiss keyed to the plane
  the summon happened on).
- **Verify:** `atlas-layout` test for dismiss-targets-origin-plane; live repro of
  the cross-monitor summon/dismiss sequence.
- **✅ Resolved 2026-07-05:** both plane-changing paths (pointer output-cross in
  `input.rs`, `focus_output` in `state.rs`) now call `dismiss_scratchpads()`
  before reassigning `self.active`, matching every plane verb (which already
  dismiss before `switch_plane`). **Design choice recorded:** took the review's
  primary option — dismiss-on-cross, consistent with the existing model — rather
  than making summon/gather remember a home plane (which would introduce *new*
  "scratchpad persists across a plane switch" behaviour the codebase doesn't have
  today). Revisit if the persist-across-monitors UX is actually wanted.

## BUG-07 — Missing `sync_reference_to_active_output` on unplug

- **File:** `teardown_camera` `atlaswm/src/backend/drm/mod.rs:1854-1859`;
  contract `state.rs:2304-2308` (doc says it must run right after `active_output`
  changes).
- **Defect:** teardown elects a survivor and fixes `active_output`/`active` but
  never calls `sync_reference_to_active_output()`. On mixed-resolution monitors,
  maximize / width-set / column defaults stay sized to the *dead* monitor until
  an unrelated event resets them.
- **Fix direction:** call `sync_reference_to_active_output()` after the survivor
  election in `teardown_camera`.
- **Verify:** unplug the active monitor on a mixed-res dual setup; confirm
  maximize/width defaults immediately match the survivor.
- **✅ Resolved 2026-07-05:** `teardown_camera` now calls
  `sync_reference_to_active_output()` right after electing the survivor and
  reassigning `active_output`/`active` (only when the removed camera was
  active). Reference size is a layout property, not the camera view, so the
  survivor's pan is untouched (pure model preserved).

## BUG-08 — Lock surface sized in raw physical mode pixels

- **File:** `atlaswm/src/handlers/session_lock.rs:71-75`
  (`s.size = (mode.size.w, mode.size.h)`).
- **Defect:** ignores output scale and transform — on `scale=2` that's 4× the
  logical area; on a 90°/270° transform the orientation is wrong. Latent at the
  current scale-1/Normal config; **will surface in the pending scale=2
  validation run** (see the output-scale memory).
- **Fix direction:** size the lock surface from the output's *logical* geometry
  (scale + transform applied), consistent with how other surfaces are sized.
- **Verify:** part of the scale=2 nested run — lock and confirm the lock surface
  fills exactly one logical output.
- **✅ Resolved 2026-07-05:** `session_lock::new_surface` now sizes the lock
  surface from `output_size(idx)` (the shared transform- + scale-aware logical
  size) found by output name, instead of the raw `current_mode()` physical size.
  No-op at scale 1 / Normal transform. Still wants the scale=2 nested confirm
  above — folds into [[output-scale-hidpi-pending-validation]]'s pending run.

---

# 🟡 Low / dev-only

## BUG-09 — Whole-GPU removal leaks the DRM event source

- **File:** `atlaswm/src/backend/drm/mod.rs:341-356` (`UdevEvent::Removed`);
  field already `#[allow(dead_code)]`-annotated.
- **Defect:** drops `DeviceData` but never removes `drm_token` from the event
  loop. The notifier stays registered against a revoked fd; if it polls
  ready-with-error the loop spins logging `DrmEvent::Error`.
- **Fix direction:** `loop_handle.remove(drm_token)` on device removal.
- **Verify:** GPU-remove path (rare) — reason through + check no error spin.
- **Still open — reconfirmed 2026-07-15 (→ 07-15 BUG-09):** the token is still
  leaked. The 07-15 verify pass **corrected the mechanism**: the smithay
  `DrmDeviceNotifier` holds its *own* `Arc<DrmDeviceInternal>`, so dropping
  `DeviceData` does **not** close the fd — there is no EBADF/error-spin and no
  session-kill (the original "loop spins on `DrmEvent::Error`" mechanism is
  wrong). It's a benign accumulating leak (one fd + source registration per GPU
  add/remove cycle). Fix unchanged.

## BUG-10 — Screencopy region math overflows `i32` in debug builds

- **File:** `atlaswm/src/screencopy.rs` (region math from client-supplied coords).
- **Defect:** client-supplied region coordinates can overflow `i32` in a *debug*
  build (release has no overflow checks — see SEC-05). Bounded because the region
  is subsequently validated against the output; debug-only panic.
- **Fix direction:** use checked/saturating arithmetic before the validation, or
  validate ranges first.
- **Verify:** unit test with adversarial region coords.
- **✅ Resolved 2026-07-10 (5e59af3):** `region_in_output` and the scale
  conversion now use `checked_add`/`checked_mul` on client-supplied region
  coords (`screencopy.rs:82-95`) — adversarial coords fail validation instead of
  panicking in a debug build. (Distinct from 07-15 **BUG-19**, a *different*
  screencopy defect: the shm path not re-validating the region after a transform
  change.)

## BUG-11 — winit `bind()/submit().unwrap()` crashes the nested dev session

- **File:** winit backend path (`atlaswm/src/backend/winit.rs`).
- **Defect:** `bind()`/`submit()` `.unwrap()`s crash the nested dev session on
  transient EGL errors. **Dev-only** (winit is nested-under-Hyprland dev, not the
  real session), so low priority.
- **Fix direction:** log-and-skip the frame instead of unwrapping.
- **Verify:** dev-session soak; not session-critical.
- **Still open — reconfirmed 2026-07-15 (→ 07-15 BUG-11):** unchanged; the winit
  Redraw path still `.unwrap()`s `bind()`/`render_output()`/`submit()`
  (`winit.rs:252/300/462/564/567`). Dev/nested backend only.

---

# 🟡 Security (residual — mostly accepted-by-design)

The IPC surface is genuinely hardened (64 KiB request cap, bounded fail-closed
256-line outbox, byte-indexed to avoid UTF-8 split panics, `SO_PEERCRED` uid
check failing closed, IPC actions blocked while locked at `input.rs:1268`).
Screencopy is gated on `is_session() && !locked` at *both* `begin_screencopy`
(`screencopy.rs:210`) and `copy` (`:259`). Config-reload/spawn is last-good-on-
error with no client-controlled data reaching argv. The one actionable security
item is **BUG-01/SEC-01** above.

## SEC-02 — `wlr-data-control` + primary selection readable while locked

- **File:** `atlaswm/src/state.rs:522-523` (`DataControlState::new(..., |_| true)`).
- **Defect:** any client may read/write the selection with no lock gate → a
  clipboard-manager-style client can read clipboard contents while locked.
  Mirrors wlroots; falls under the accepted "no client filter on privileged
  globals" posture, but the trust doc calls out session-lock specifically, not
  clipboard-while-locked. Bounded (same-user, clipboard only).
- **Fix direction (future):** a `wp_security_context_v1` filter (same fix as the
  broader privileged-global filtering the doc defers).

## SEC-03 — XWayland abstract socket not filesystem-permission gated (info)

- **File:** `atlaswm/src/handlers/xwayland.rs:107-115`
  (`open_abstract_socket = true`).
- **Note:** smithay binds an abstract AF_UNIX socket in addition to the 0700
  `/tmp/.X11-unix/Xn` path; abstract sockets ignore filesystem perms, so any
  process in the same netns can reach the X server (X-auth gated only). Stock
  XWayland/smithay behaviour, same-user in practice — noted for completeness,
  not a deviation atlaswm introduced. Only actionable if abstract sockets aren't
  actually needed (could pass `false`).

## SEC-04 — No cap on concurrent IPC connections (info)

- **File:** `atlaswm/src/ipc.rs:232-262`.
- **Note:** each accepted client is a calloop source with no connection-count
  limit; a same-user process could open many to exhaust fds. Benign under the
  same-user trust boundary; per-message DoS is already well-defended. Optional
  hardening: a max-connections cap.
- **Related — 2026-07-15 BUG-17:** the accept source is Level-triggered, so once
  fds *are* exhausted (EMFILE/ENFILE) `accept()` fails without draining the
  queue and the source busy-loops at 100% CPU, flooding `session.log`. A
  concrete availability angle on the missing cap — fix both together (backoff or
  unregister-on-EMFILE + a max-connections cap).

## SEC-05 — `u32→i32` X11 client sizes; no release overflow-checks (info)

- **Files:** `atlaswm/src/handlers/xwayland.rs:334-337`
  (`geo.size.w = w as i32` from client `u32`); `Cargo.toml` (no
  `overflow-checks` profile override).
- **Note:** a client width ≥ 2³¹ wraps negative; only mis-sizes the client's own
  floating/OR window and downstream tolerates odd geometry. Low impact; a
  validating clamp would be cleaner. No other client-supplied dimension reaches
  an allocation unchecked (screencopy validates every region).

---

# ✨ Feature gaps (not on the existing roadmap)

Internals are unusually clean — **one** TODO in the whole workspace *(the
popup-grab TODO — since shipped, see FEAT-01)*, no
`unimplemented!`/`todo!`, no parsed-but-unhonored config, symmetric IPC. These
are missing protocols/subsystems, not half-built ones. (Roadmap items —
close/reflow anims, direct scanout, keybind redesign, per-window screen-share,
tearing control, spawn-at-anchor, urgent border, fractional-scale — verified
genuinely absent and are **not** repeated here.)

## FEAT-01 — Popup grabs are a no-op (the only TODO in the tree)

- **Evidence:** `atlaswm/src/handlers/xdg_shell.rs:191-192`
  `fn grab(&mut self, _surface, ...) { // TODO popup grabs (M2) }`.
- **Impact:** context menus/dropdowns request an explicit grab; atlaswm ignores
  it → no dismiss-on-click-outside, no keyboard routing to the menu, no
  nested-menu chains. Spec-noncompliant; bites GTK/Firefox menus.
- **Size:** S–M. smithay's `PopupManager`/`PopupGrab` machinery exists; anvil is
  a ~60-line reference.
- **✅ Shipped 2026-07-14 (3196a18):** popup grabs implemented — menu dismissal
  on outside-click, keyboard routing into menus, nested-menu chains. The M2 TODO
  is gone (`xdg_shell.rs` `grab()` is now a real impl). Follow-up df0b7ed
  forcibly ends popup grabs before locking (a lock-bypass regression the feature
  introduced).

## FEAT-02 — No monitor power management (DPMS)

- **Evidence:** `grep -rniE "dpms|power_off" atlaswm/src` → zero functional hits;
  `zwlr_output_power_management_v1` absent. `autolock.rs` only spawns a locker.
- **Impact:** dual panels stay lit 24/7 behind the lock; `wlopm`/swayidle-driven
  "screen off" can't work either.
- **Size:** M (DRM connector DPMS off/on + skip rendering; the protocol global
  is a bonus).

## FEAT-03 — No gamma control (night light)

- **Evidence:** `grep -rniE "gamma|night" atlaswm/src` → zero.
- **Impact:** `wlsunset`/`gammastep` can't work — felt every evening.
- **Size:** M–L. No smithay helper; hand-wire like `screencopy.rs` did + DRM
  atomic `GAMMA_LUT`.

## FEAT-04 — Zero libinput device configuration

- **Evidence:** whole `input {}` config is xkb + repeat
  (`docs/config-reference.md:30-37`); `backend/drm/mod.rs` never calls
  `config_accel_*`/`config_tap_*`/etc. on added devices.
- **Impact:** no flat accel profile (directly relevant to PoE2 mouse aim), no
  natural-scroll, no tap-to-click, no scroll speed, no per-device settings.
- **Size:** M (config section + apply-on-DeviceAdded + reload hook).
- **◐ Partial (2026-07-06, 1f4c183/ac3f03f/f1d6373):** `input { mouse {} touchpad {} }`
  with `accel-speed`/`accel-profile` shipped — classified + tracked pointer
  devices, applied on device-add and re-applied on live reload. Still open:
  tap-to-click, natural-scroll, scroll speed/method, and the other per-device
  libinput knobs. (Awaiting the live DRM accel check — see the pointer-accel
  memory.)

## FEAT-05 — Output config can't set mode/refresh, VRR, or disable an output

- **Evidence:** `connector_connected` hard-codes PREFERRED mode
  (`backend/drm/mod.rs:740-746`); `outputs {}` only takes
  `x/y/plane/transform/scale` (`config.rs:1179-1232`). `wlr-output-management`
  absent.
- **Impact:** can't force 144 Hz if EDID prefers otherwise, no adaptive-sync, no
  "turn off the second monitor" — all relevant on the RTX 3080 gaming setup.
- **Size:** M.

## FEAT-06 — Drag-and-drop has no drag icon

- **Evidence:** `ClientDndGrabHandler`/`ServerDndGrabHandler` are empty default
  impls (`handlers/mod.rs:133-134`); `grep -rn "dnd_icon|drag_icon" atlaswm/src`
  → zero, including `render.rs`.
- **Impact:** dragging a file shows nothing under the cursor. (Wayland↔Wayland
  *transfer* works; XWayland DnD bridge is a separate large/upstream item.)
- **Size:** S–M (icon render at cursor).

## FEAT-07 — `wp_presentation` (presentation-time) missing

- **Evidence:** only comment hits. DRM backend already has accurate per-crtc
  vblank timestamps (`render_state.rs`).
- **Impact:** mpv falls back to degraded frame pacing; Vulkan/SDL games lose
  vsync-aware timing feedback.
- **Size:** S–M (smithay has the helper; wire feedback into the vblank handler).

## FEAT-08 — No binds allowed while locked

- **Evidence:** `atlaswm/src/input.rs:628-630` forwards *every* key to the lock
  surface.
- **Impact:** volume/brightness/media keys dead at the lock screen (sway solves
  with `--locked` binds).
- **Size:** S (a per-bind `allow-when-locked` flag). **Rides on BUG-01's guard** —
  do them together.
- **◐ Partial (2026-07-10, c5caef4):** the `KeyAction::allowed_while_locked`
  gate now exists and VT-switch binds fire while locked (the last-resort TTY
  escape from a stuck locker). Still open: the *user-facing* per-bind
  `allow-when-locked` flag so volume/brightness/media keys work at the lock
  screen — today `allowed_while_locked()` hard-returns true only for `VtSwitch`.

## FEAT-09 — `wp_cursor_shape_v1` missing

- **Evidence:** no matches; `cursor.rs` loads only the default sprite.
- **Impact:** GTK ≥4.16 / Chromium/Electron / SDL3 prefer it (wl_surface
  fallback still works today); also atlaswm's own pointer never changes shape
  (e.g. resize arrows during `Mod+drag`).
- **Size:** S (smithay ships `CursorShapeManagerState`).

## FEAT-10 — xdg-activation fully inert; no urgency data source

- **Evidence:** `handlers/activation.rs:20-27` drops every request with a debug
  log.
- **Impact:** even valid user-initiated tokens (terminal → `gio launch`,
  notification "click to focus") do nothing; the request isn't recorded as an
  urgent hint, so the **roadmapped urgent-border-colour has no data source yet**.
- **Size:** S to at least mark urgency + emit an IPC event for waybar.

**Situational-for-later (thin stubs):** IME/text-input family
(`text-input-v3`/`input-method-v2`/`virtual-keyboard-v1`),
`keyboard-shortcuts-inhibit` (VMs), touchpad gestures (`zwp_pointer_gestures` —
the infinite-canvas brand feature if it ever runs on a laptop), `zwp_tablet_v2`,
numlock-at-startup, and misc small absences (`xdg-foreign`,
`single-pixel-buffer`, `content-type`, `cursor-shape` covered above,
`drm-lease`, `security-context`). None urgent.

**Cleared as non-gaps:** clipboard managers work (wlr-data-control + primary),
screencopy is more complete than most hand-rolled impls, `maximize_request`
no-op is a legit tiling choice (smithay still sends a configure so clients don't
hang).
