# Repository review — 2026-07-15 (master @ df0b7ed)

Full-repository audit run as 11 parallel finders (one per subsystem, both
crates) → an adversarial skeptic re-reads the code for every finding → a
synthesis pass. 15 raw findings, **10 survived verification**. This document is
the **actionable tracker**: each item is self-contained (evidence, impact, fix
direction, verification) so it can be picked up in any order.

**Method note.** Every confirmed finding was checked twice: once by the finder,
once by an independent verifier that opened the code and tried to *refute* it.
Five findings were killed at verification (see "Investigated & refuted" below) —
including a scary-looking claim that relative pointer motion leaks to a client
while the session is locked. That one was re-verified by hand against the pinned
smithay fork and is a **false positive**: `session_lock::lock()` drops pointer
focus via `pointer.motion(self, None, …)` (`session_lock.rs:130`), and smithay's
`PointerTarget for WlSurface::leave` (`seat/pointer.rs:246-255`) deactivates the
pointer constraint on focus-leave, so `pointer_locked()` is false while locked
and the early-return at `input.rs:438` is never taken.

**Overall health.** Good shape. No CRITICAL defects, no memory-unsafety / FFI
soundness issues, no reachable panic on the core client-input path. The
`atlas-layout` TDD discipline and the `sync_layout` choke point are holding.
Risk is concentrated at **lifecycle boundaries** (teardown, session-lock, GPU
hotplug), not steady-state logic.

**Relationship to the 2026-07-04 review.** Two low items reconfirm still-open
entries from that tracker (**BUG-09**, **BUG-11**) and are kept under their
original IDs (with refinements noted). New items continue the global ID
sequence from **BUG-12**. Cross-references to related open items (SEC-04,
BUG-10) are noted inline.

## Status board

| ID | Sev | Area | Item | Status |
|----|-----|------|------|--------|
| BUG-12 / SEC-06 | 🟠 high | idle/lock | Dead idle-inhibitor surface never pruned → **auto-lock permanently defeated** | ✅ fixed 2026-07-15 (validated by daily-use time-box 2026-12-04) |
| BUG-13 | 🟡 med | drm | GPU watchdog exits whole session on one failing crtc | ✅ fixed 2026-07-16 |
| BUG-14 | 🟡 low | lock/ipc | Focus IPC event emitted while locked, contradicting real focus | ✅ fixed 2026-07-16 |
| BUG-15 | 🟡 low | config/input | Default `Mod+period` (plane-next) unreachable on azerty/fr | ✅ fixed 2026-07-16 |
| BUG-16 | 🟡 low | input/lock | `drag_resize` not cleared on lock-driven grab teardown → animations die | ✅ fixed 2026-07-15 (validated by daily-use time-box 2026-12-04) |
| BUG-17 | 🟡 low | ipc | Accept source busy-loops + floods log under fd exhaustion (EMFILE) | ✅ fixed 2026-07-16 |
| BUG-09 | 🟡 low | drm | Whole-GPU removal leaks DRM event source (reconfirmed; mechanism refined) | ✅ fixed 2026-07-16 |
| BUG-18 | 🟡 low | drm | dmabuf + syncobj globals never created if primary GPU arrives via late hotplug | ✅ fixed 2026-07-16 |
| BUG-19 | 🟡 low | screencopy | shm capture region not re-validated → OOB framebuffer read on transform change | ✅ fixed 2026-07-16 |
| BUG-11 | 🟡 low | winit (dev) | `bind()/render_output()/submit().unwrap()` aborts nested session (reconfirmed) | ✅ fixed 2026-07-16 |

**Suggested tackle order:** ~~BUG-12~~ ✅ → ~~BUG-16~~ ✅ (both done 2026-07-15) →
BUG-14 (one-line guard) → the DRM lifecycle cluster BUG-09/BUG-17/BUG-18 (all in
`backend/drm/`, do together) → BUG-13 (needs a small design decision) → BUG-15,
BUG-19, BUG-11.

**Cross-cutting themes:**
1. **Teardown/cleanup hygiene** is the dominant failure mode (BUG-12, BUG-16,
   BUG-09): state survives the event that should retire it. `sync_layout`
   governs steady state well; the exit/lock/unplug paths are less disciplined.
2. **"Locked" is treated as a screen overlay in places, not a global mode every
   subsystem consults** (BUG-12, BUG-14, BUG-16) — three subsystems each handle
   the lock inconsistently.
3. **DRM/GPU hotplug + multi-crtc is under-hardened** (BUG-13, BUG-09, BUG-18) —
   the rough edges of recently-shipped hotplug.
4. **Renderer/capture error paths `unwrap` instead of degrading** (BUG-19,
   BUG-11).

---

# 🟠 High

## BUG-12 / SEC-06 — Dead idle-inhibitor surface never pruned → auto-lock permanently defeated

- **Files:** `atlaswm/src/handlers/idle.rs:22-30` (`inhibit`/`uninhibit`);
  `atlaswm/src/state.rs:272` (`idle_inhibitors` field), `:3223-3249`
  (`maybe_autolock`); `atlaswm/src/main.rs:149-157` (1 Hz tick).
- **What:** `IdleInhibitHandler::inhibit` inserts the client's `WlSurface` into
  `idle_inhibitors`; `uninhibit` removes it. But smithay only calls `uninhibit`
  on the inhibitor object's explicit `Destroy` request — the inhibitor `Dispatch`
  implements **no `destroyed` hook**, so a client that disconnects or crashes
  without sending `zwp_idle_inhibitor_v1.destroy` never triggers `uninhibit`.
  Smithay documents this: "It is up to the compositor to ignore inhibiting
  surfaces which are invisible or dead." atlaswm never prunes: the set is only
  `insert`/`remove`/`is_empty`, with no `is_alive()` check anywhere.
- **Impact:** A dead surface lingers forever, keeping the set non-empty.
  `maybe_autolock` resets `last_activity` and clears `autolock_fired` on every
  1 Hz tick whenever the set is non-empty (`state.rs:3227-3231`), so the
  **security auto-lock never fires again for the rest of the session**. The same
  stale state leaves `idle_notifier` stuck inhibited (`set_is_inhibited` is only
  recomputed inside `inhibit`/`uninhibit`), so ext-idle-notify clients
  (swayidle/hypridle) that could otherwise lock also stop firing.
- **Reachability:** Any unprivileged Wayland client can do this deliberately
  (`zwp_idle_inhibit_manager_v1` is advertised unconditionally). It also happens
  **non-maliciously** whenever an ordinary inhibiting app (mpv, a game) is
  SIGKILLed. Bites only when `idle { command … }` is configured — i.e. the
  intended configuration for auto-lock.
- **Severity:** High, not critical — it defeats auto-lock (defense-in-depth)
  rather than bypassing an already-active lock.
- **Fix:** Prune dead surfaces on every idle tick and push the recomputed flag
  into the notifier: `idle_inhibitors.retain(|s| s.is_alive());` then
  `idle_notifier.set_is_inhibited(!idle_inhibitors.is_empty());`. Running this on
  the tick lets both the internal auto-lock and ext-idle-notify recover once the
  owning client dies.
- **Verification:** Nested (winit) is enough — bind an idle-inhibitor client
  (or `mpv --idle`), `kill -9` it, confirm the idle command fires after the
  timeout instead of never. Confidence: **high** (verified against the smithay
  fork checkout `3f741a9`).
- **✅ Fixed 2026-07-15 (040769c):** new `prune_dead_idle_inhibitors()` runs on
  the 1 Hz tick (before `maybe_autolock`), `retain()`s only live surfaces, and
  pushes the recomputed inhibited flag into `idle_notifier` when the set
  changed. 417 workspace tests green, clippy clean. Live check above still
  pending (needs a real seat + client death — not unit-testable).

---

# 🟡 Medium

## BUG-13 — GPU watchdog exits the whole session on a single failing crtc

- **Files:** `atlaswm/src/backend/drm/mod.rs:1929-1943` (`record_success`/
  `record_failure` + `state.shutdown()`); `atlaswm/src/backend/drm/gpu_health.rs`
  (the tracker + its doc invariant); `render_state.rs:76-80` (`PaceRepaint`).
- **What:** `gpu_health.rs` documents the watchdog as global-but-forgiving:
  "ANY successful present clears the streak, so a single failing connector never
  triggers an exit — only a GPU-wide wedge does." That invariant only holds if a
  healthy crtc actually renders within the 5 s (`GPU_GIVE_UP`) window.
  `record_success()` is only called from `render_surface`, which is on-demand: a
  static/idle output never renders, so it never clears the streak. Meanwhile a
  persistently-failing crtc that keeps being driven (a self-pacing client via
  `PaceRepaint`, or a running animation — `is_animating` is global) keeps calling
  `record_failure` with no intervening success, and after 5 s `record_failure`
  returns true → `state.shutdown()` logs the user out.
- **Impact:** With one monitor showing a static desktop (never rendering) and
  another whose crtc rejects page-flips (marginal cable / atomic-commit reject)
  while a client drives it every frame, the watchdog concludes "GPU
  unrecoverable" and shuts down an otherwise-healthy session.
- **Severity:** Medium — needs a hardware fault on one output *and* every peer
  output idle for the full window. Consequence (full logout of a functional
  session) is severe, but the trigger is specific.
- **Fix (needs a small design decision):** make the health signal genuinely
  GPU-wide. Options: (a) track last-success vs last-failure timestamps and only
  give up when *nothing* has presented in the window; (b) per-crtc streaks, give
  up only when every live surface has been failing; (c) exclude connector-local
  `queue_frame`/atomic-commit failures from the GPU-wide signal, reserving
  give-up for `render_frame`/renderer errors.
- **Verification:** hard to reproduce without a flaky connector; reason about it
  against the chosen design. Confidence: **high** on the defect.

---

# 🟡 Low

## BUG-14 — Focus IPC event emitted while locked, contradicting real keyboard focus

- **Files:** `atlaswm/src/state.rs:3094-3098` (focus-diff IPC emission in
  `sync_layout`), `:3532-3542` (`update_focus` locked early-return).
- **What:** `update_focus()` correctly early-returns while `self.locked` (the
  BUG-01 fix — keyboard focus stays pinned to the lock surface), but the
  focus-diff IPC emission that follows runs **unconditionally** and reads
  `active_layout().focused()`. A client mapping a new toplevel while locked
  (`map_window` → `sync_layout`, not gated by `locked`) changes
  `active_layout().focused()` and emits `Event::Focus{ id }` for a normal window
  while real keyboard focus is on the lock surface.
- **Impact:** IPC subscribers (waybar, `atlasctl subscribe`) are told a window
  is focused during the lock. Consistency mismatch on the IPC boundary — **not**
  a lock bypass (keyboard focus is correctly protected).
- **Fix:** guard the emission at `state.rs:3094-3098` with `if !self.locked`.
  `unlock()` clears `locked` before its own `sync_layout`, so correct post-unlock
  focus is emitted then.
- **Verification:** `atlasctl subscribe`, lock, spawn a window, confirm no
  `Focus` event fires. Confidence: **high**.

## BUG-15 — Default `Mod+period` (plane-next) is unreachable on azerty/fr

- **Files:** `atlaswm/src/config.rs:182` (the bind), `:27` (raw-sym doc), `:1390`
  (`p.sym == raw_sym`), `:1665` (`parse_key_pattern`); `input.rs:632-650`
  (raw-sym derivation).
- **What:** Binds match the **raw (unshifted)** keysym. `period` is resolved by
  name (layout-unaware) to the XKB `period` keysym, but on azerty/fr `.` sits at
  shift-level 1 of the `;` key — the level-0 sym is `semicolon`. No press yields
  `raw_sym == period` unshifted, and with Shift held the bind's `shift == false`
  clause fails anyway, so `"Mod+period" "plane-next"` fires on **no** physical
  key. The sibling `"Mod+comma" "plane-prev"` works by luck (`comma` *is* the
  level-0 sym there). The inline azerty caveat (`config.rs:215-216`) only warns
  about the digit row, not this punctuation default.
- **Impact:** plane-next has no working default key on the target keyboard
  (workarounds: the `Mod+o` planes submap, `atlasctl action`).
- **Fix:** pick an unshifted-reachable default for plane-next on azerty, or bind
  punctuation by keycode/level-0 sym. More broadly, audit punctuation defaults
  against the azerty level-0 map. (Ties into the roadmap's keybind redesign.)
- **Verification:** press the bind on the fr/azerty daily driver. Confidence:
  **high**.

## BUG-16 — `drag_resize` not cleared when lock tears down a resize grab → animations die session-wide

- **Files:** `atlaswm/src/grabs.rs:165` (cleared only on button-release), `:258`
  (`unset()` clears `pending_float_anchor` but not `drag_resize`);
  `atlaswm/src/handlers/session_lock.rs:103-107` (forced `unset_grab` on lock);
  `atlaswm/src/input.rs:945`/`:985` (Seam/ResizeFloat set `drag_resize`);
  `atlaswm/src/state.rs:2880` (animations gated on `drag_resize.is_none()`),
  `:1116` (seam highlight rendered while `drag_resize.is_some()`).
- **What:** `PlaneDragGrab` clears `data.drag_resize` only on the button-release
  path. A lock during an in-flight Seam/ResizeFloat drag calls
  `pointer.unset_grab()`, which runs `unset()` (not the button-release branch),
  leaving `drag_resize = Some(..)` stuck after the grab is gone.
- **Impact:** for the rest of the session (until the next clean `Mod+RightClick`
  release), `sync_layout` computes `anim = None` for all move/size actions —
  **window move/size animations silently stop working** — and a stale seam
  highlight overlay renders.
- **Fix:** move `data.drag_resize = None;` from `PlaneDragGrab::button()` into
  `PlaneDragGrab::unset()` (next to `pending_float_anchor = None;`), so every
  teardown path clears it.
- **Verification:** start a `Mod+RightClick` seam resize, trigger auto-lock/lock
  mid-drag, unlock, confirm move animations still play. Confidence: **high**.
- **✅ Fixed 2026-07-15 (624e6d9):** moved `data.drag_resize = None;` from
  `PlaneDragGrab::button()` into `unset()`, which every teardown path (button
  release *and* forced `unset_grab`) invokes; the explicit clear in `button()`
  was redundant and removed. 417 workspace tests green, clippy clean.

## BUG-17 — IPC accept source busy-loops + floods log under fd exhaustion (EMFILE)

- **Files:** `atlaswm/src/ipc.rs:233` (`Generic::new(listener, READ, Mode::Level)`),
  `:253-258` (non-`WouldBlock` error arm: warn + `break`).
- **What:** the listener is a Level-triggered calloop source. On EMFILE/ENFILE
  the pending connection is **not** drained from the accept queue, so the fd
  stays readable and calloop immediately re-dispatches — which fails accept,
  warns, and breaks again. The inline comment ("warn beats a silent 100% CPU
  spin") is mistaken: the warn doesn't stop the spin, only makes it noisy.
- **Impact:** any same-uid process opening fds up to `RLIMIT_NOFILE` pegs the
  compositor at 100% CPU and floods `session.log` (which CLAUDE.md flags as
  fast-growing) until fds free up. Same-uid is inside the IPC trust boundary,
  hence low. Related to the 07-04 tracker's **SEC-04** (no cap on concurrent IPC
  connections).
- **Fix:** on a non-`WouldBlock` accept error, avoid the tight re-dispatch —
  temporarily deregister the source with a short backoff timer, or rate-limit the
  warn; on EMFILE/ENFILE, close an idle client to make room and log once per
  burst.
- **Verification:** lower `RLIMIT_NOFILE`, exhaust fds, connect. Confidence:
  **high**.

## BUG-09 — Whole-GPU removal leaks the DRM event source (reconfirmed; mechanism refined)

- **Files:** `atlaswm/src/backend/drm/mod.rs:343-364` (`UdevEvent::Removed`
  handler), `:621/634` (`drm_token` stashed with `#[allow(dead_code)]`).
- **What:** `device_added()` inserts the `DrmDevice` notifier as a calloop source
  and stashes its `RegistrationToken` as `DeviceData.drm_token`, but the `Removed`
  handler only does `backend.devices.remove(&node)` — it never calls
  `loop_handle.remove(drm_token)`. Each GPU add/remove cycle leaks one fd + one
  `Arc<DrmDeviceInternal>` + one source registration.
- **Refinement over the original BUG-09 write-up:** the verifier checked the
  smithay fork and found the notifier holds **its own** `Arc<DrmDeviceInternal>`,
  so dropping `DeviceData` does **not** close the fd (contra the "closed/invalid
  fd → EBADF busy-spin → session death" mechanism). `process_events` always
  returns `Ok(PostAction::Continue)` and can't tear down the loop. So this is a
  **benign, slowly-accumulating** leak on repeated GPU hotplug/rebind — not a
  session-kill. Confirms low severity (the 07-04 doc already had it as 🟡 low).
- **Fix:** call `loop_handle.remove(drm_token)` before dropping `DeviceData` in
  the `Removed` handler (thread the `LoopHandle`, already cloned for the udev
  source).
- **Verification:** repeatedly bind/unbind a secondary GPU; watch fd count.
  Confidence: **high** (real leak), mechanism corrected.

## BUG-18 — dmabuf + syncobj globals never created if the primary GPU arrives via a late hotplug

- **Files:** `atlaswm/src/backend/drm/mod.rs:452` (`init_drm` else-branch),
  `:470/475` (`create_drm_dmabuf_global`/`create_drm_syncobj_global`),
  `:318-338` (`UdevEvent::Added` handler).
- **What:** the two global creators run **exactly once**, at the tail of
  `init_drm`. If the primary GPU isn't in the initial udev `device_list`
  (`init_drm` takes the else-branch), the creators hit their internal guards
  (`devices.get(&primary_gpu)` is None) and early-return with a warning. The
  later `Added` handler calls `device_added` + `scan_connectors` but **never
  re-invokes** the creators — so nothing ever triggers "then".
- **Impact:** on a boot where the primary DRM node enumerates late (slow/deferred
  probe), connectors light up and rendering works, but `zwp_linux_dmabuf_v1` /
  `wp_linux_drm_syncobj` are never advertised for the whole session — Mesa
  clients fall back to slow shm and xdg-desktop-portal-wlr refuses to start
  (breaking screen-share), exactly the failure the explicit-sync work fixed.
- **Severity:** low — the else-branch is a defensive path; on a normal boot the
  primary is coldplugged and the `Some()` branch runs. Genuinely reachable but
  low-probability.
- **Fix:** in the `Added` handler, after a successful `device_added` +
  `scan_connectors` for `node == backend.primary_gpu`, call the two creators
  (both already no-op if the globals exist).
- **Verification:** hard to force; reason about the else-branch. Confidence:
  **high**.

## BUG-19 — shm screencopy region not re-validated → OOB framebuffer read on transform change

- **Files:** `atlaswm/src/screencopy.rs:235` (`begin_screencopy` one-time
  validation), `:286` (dmabuf branch re-checks), `:307-326` (shm branch — only
  `shm_dims_ok`, no region re-check), `:472/488` (`copy_one_shm` sizes offscreen
  at current `capture_size` but passes the stale `region` to `copy_framebuffer`).
- **What:** the capture `region` is validated against the output's capture size
  once, at `begin_screencopy`. At service time the dmabuf branch re-checks the
  region against the fresh `cap`, but the shm branch only confirms the client's
  buffer matches `region.size` — it never re-validates `region` against the
  current capture size. If the output's logical size shrinks between negotiation
  and copy, `region` can exceed the freshly-allocated smaller framebuffer and
  `copy_framebuffer` reads a rectangle partly outside it.
- **Refined trigger (from verification):** a DRM mode change / re-plug does *not*
  reach this (it calls `fail_pending_for_output`). The truly reachable trigger is
  a **live config reload flipping an output transform** (`apply_output_config` →
  `change_current_state`; a Normal→90/270 flip swaps w/h) concurrently with an
  active screencast — `apply_output_config` does not clear `screencopy_pending`.
- **Impact:** out-of-range pixels come back as undefined/uninitialized GPU memory
  copied verbatim into the client buffer and delivered via `ready` — an info leak
  across the screencopy privacy boundary (or a driver-dependent copy error).
- **Severity:** low — trigger is not client-controlled (needs a user changing an
  output transform mid-screencast) and leaks freshly-allocated PBO memory, not a
  guaranteed cross-client framebuffer.
- **Fix:** in the shm branch, re-validate at copy time —
  `if !region_in_output(region, cap.w, cap.h) { resource.failed(); return; }` —
  mirroring the dmabuf branch. Belt-and-suspenders: clamp `region` against
  `full_size` inside `copy_one_shm`. (Distinct from the 07-04 tracker's
  **BUG-10**, a debug-only `i32` overflow in region math.)
- **Verification:** start a screencast, flip an output transform via config
  reload, inspect the delivered frame. Confidence: **medium** (defect certain;
  trigger narrow).

## BUG-11 — winit Redraw unwraps bind/render/submit → per-frame error aborts nested session (reconfirmed)

- **Files:** `atlaswm/src/winit.rs:252/462` (`bind().unwrap()`), `:300/564`
  (`render_output(...).unwrap()`), `:567` (`submit(...).unwrap()`).
- **What:** the winit Redraw handler unwraps every renderer step. `render_output`
  can fail when a client buffer becomes unusable mid-frame (a dmabuf that imports
  but fails at draw) or on EGL context loss (a documented NVIDIA quirk in this
  repo after a peer GL client crashes) — panicking and tearing down the whole
  nested compositor instead of skipping the frame.
- **Impact:** dev/nested backend only (the DRM production backend is separate),
  so blast radius is limited — but still a client-influenceable crash.
- **Fix:** handle the `Result` — on bind/render/submit error, `warn!` and skip
  the frame (matching the graceful early-returns used elsewhere).
- **Verification:** nested; hard to force render_output to Err on demand.
  Confidence: **medium**. (Was BUG-11 on the 07-04 tracker; still open.)

---

# Investigated & refuted (not bugs)

Recorded so they aren't re-raised:

- **Pointer-lock relative motion "leaks" to a client while locked** — *false
  positive* (re-verified by hand). `lock()` drops pointer focus
  (`session_lock.rs:130`), which deactivates the pointer constraint via smithay's
  `WlSurface::leave` (`seat/pointer.rs:246-255`); `pointer_locked()` is then false
  and the `input.rs:438` early-return is not taken while locked.
- Four further finder candidates (in `layout-core`, `layout-resize-viewport-anim`,
  and others — e.g. an `i32` overflow in `content_bbox` on extreme plane
  coordinates, and NaN acceptance in the viewport zoom setters) did not survive
  verification as reachable defects. If plane coordinates ever grow unbounded in
  practice, the `content_bbox` arithmetic is worth a second look, but no current
  path reaches the overflow.
