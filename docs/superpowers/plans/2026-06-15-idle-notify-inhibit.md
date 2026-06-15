# idle-notify + idle-inhibit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Drop the `CalloopData` wrapper so the event loop runs over `AtlasState`, then wire Smithay's `IdleNotifierState` (`ext-idle-notify-v1`) + `IdleInhibitManagerState` (`zwp_idle_inhibit`).

**Architecture:** Task 1 is a type-level, behavior-identical refactor (loop data `CalloopData`→`AtlasState`; collapses the xwayland double-impl). Tasks 2–3 add Smithay idle globals/handlers; `notify_activity` on input, `set_is_inhibited` from a tracked inhibitor set.

**Tech Stack:** Rust workspace, Smithay 0.7. Build/test ONLY via `nix develop -c cargo …` (plain cargo fails). **NEVER `cargo fmt`** (hand-formatted). `cargo test` takes ONE positional filter. Per-task gate: `nix develop -c cargo build` + `clippy --workspace --all-targets` + `test --workspace` green. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-idle-notify-inhibit-design.md`
**NOTE:** idle behavior is **session-gated** — the user verifies with `swayidle` + a video. Build/clippy/tests are the gate here; Task 1 additionally needs the user to confirm the compositor still launches.

---

## Task 1: drop `CalloopData`, loop over `AtlasState`

**This is one indivisible refactor** — it will NOT compile until every site changes. Strategy: flip the core types, fix every site, then `nix develop -c cargo build` and resolve every error to green. NO logic changes — behavior must stay identical (the 290-test suite is the proof).

**Files & every `CalloopData` site (from a full grep):**
- `atlaswm/src/main.rs`: 30 (struct def), 77 (`EventLoop<CalloopData>`), 89 (`let mut data = CalloopData{…}`).
- `atlaswm/src/state.rs`: 40 (`use crate::CalloopData`), 171–172 + 187 (`loop_handle` type + doc), 385 (`new` arg), 556 (`init_wayland_listener` arg), 577 (`dispatch_clients(&mut state.state)`).
- `atlaswm/src/winit.rs`: 32 (`use`), 466–467 (`init_winit` args).
- `atlaswm/src/ipc.rs`: 15 (`use`), 180 (`init` arg), 281 (`register_client` arg).
- `atlaswm/src/backend/drm/mod.rs`: 68 (`use`), 98 (`DrmBackend.loop_handle` type), 171–172 (`init_drm` args), 185/266/314/431 (`data: &mut CalloopData` callbacks), 392/465/551 (`loop_handle` args).
- `atlaswm/src/handlers/xwayland.rs`: 70 (`use`), 98 (`start_xwayland` arg), 158–168 (the two `XWaylandShellHandler` impls), 178+ (`XwmHandlerImpl for AtlasState`), 671–682 (macro invocations + `impl CalloopData`).

- [ ] **Step 1: main.rs**
  - Delete `pub struct CalloopData { state: AtlasState, display_handle: DisplayHandle }` (and the now-unused `DisplayHandle` import if it becomes unused).
  - `let mut event_loop: EventLoop<CalloopData>` → `EventLoop<AtlasState>`.
  - Delete `let display_handle = display.handle();` (unused after — `AtlasState::new` makes its own).
  - `let state = AtlasState::new(&mut event_loop, display, config);` → `let mut state = …` (needs `mut`). Delete the `let mut data = CalloopData { state, display_handle };` block.
  - `ipc::init(&mut data.state, &handle)` → `ipc::init(&mut state, &handle)`.
  - `init_drm(&mut event_loop, &mut data)` / `init_winit(&mut event_loop, &mut data)` → `&mut state`.
  - `start_xwayland(&event_loop.handle(), &mut data.state)` → `&mut state`.
  - `data.state.config_mtime` → `state.config_mtime`; the timer callback `|_, _, data| { data.state.maybe_reload_config(); … }` → `|_, _, data| { data.maybe_reload_config(); … }` (the callback's `data` is now `&mut AtlasState`).
  - `let child = input::spawn_terminal(); data.state.adopt_child(child);` → `state.adopt_child(child);`; `data.state.config.startup` → `state.config.startup`; `data.state.adopt_child` → `state.adopt_child`.
  - `event_loop.run(None, &mut data, …)` → `event_loop.run(None, &mut state, …)`.

- [ ] **Step 2: state.rs**
  - Delete `use crate::CalloopData;`.
  - `pub loop_handle: …LoopHandle<'static, CalloopData>` → `LoopHandle<'static, AtlasState>`. Update the nearby doc comment (171–172) that explains the CalloopData double-impl — it no longer applies (the loop is over AtlasState; only AtlasState impls the X handlers).
  - `AtlasState::new(event_loop: &mut EventLoop<'static, CalloopData>, …)` → `EventLoop<'static, AtlasState>`.
  - `init_wayland_listener(display, event_loop: &mut EventLoop<CalloopData>)` → `EventLoop<AtlasState>`.
  - The `Generic` source callback: `display.get_mut().dispatch_clients(&mut state.state)` → `dispatch_clients(&mut state)` (the callback's `state` is now `&mut AtlasState`). The `ListeningSocketSource` callback's `state.display_handle.insert_client(…)` is unchanged (AtlasState has `display_handle`).

- [ ] **Step 3: winit.rs**
  - `use crate::{AtlasState, CalloopData};` → `use crate::AtlasState;`.
  - `init_winit(event_loop: &mut EventLoop<CalloopData>, data: &mut CalloopData)` → `&mut EventLoop<AtlasState>, &mut AtlasState`. Inside, replace every `data.state` → `data` and any `&mut CalloopData` callback param → `&mut AtlasState`.

- [ ] **Step 4: ipc.rs**
  - Delete `use crate::CalloopData;`.
  - `init(state: &mut AtlasState, loop_handle: &LoopHandle<'static, CalloopData>)` → `LoopHandle<'static, AtlasState>`.
  - `register_client(handle: &LoopHandle<'static, CalloopData>, …)` → `AtlasState`. Inside both, the source callbacks taking `&mut CalloopData` → `&mut AtlasState`; any `data.state` → `data`.

- [ ] **Step 5: backend/drm/mod.rs**
  - Delete `use crate::CalloopData;`.
  - `DrmBackend.loop_handle: LoopHandle<'static, CalloopData>` → `AtlasState`.
  - `init_drm(event_loop: &mut EventLoop<'static, CalloopData>, data: &mut CalloopData)` → `AtlasState`.
  - The session/udev/libinput/drm source callbacks `|event, _, data: &mut CalloopData|` (185, 266, 314, 431) → `&mut AtlasState`; every `data.state` inside → `data`.
  - The `loop_handle: &LoopHandle<'static, CalloopData>` params (392, 465, 551) → `AtlasState`.

- [ ] **Step 6: handlers/xwayland.rs (collapse the double-impl)**
  - `use crate::{state::InsertMode, AtlasState, CalloopData};` → drop `CalloopData`.
  - `start_xwayland(loop_handle: &LoopHandle<'static, CalloopData>, …)` → `AtlasState`. In the source callback (`move |event, _, data| …`), `data` is now `&mut AtlasState`: `data.state.xwm = Some(wm)` → `data.xwm = Some(wm)`; `data.client_for_xwayland()` stays (see below). `X11Wm::start_wm(wm_handle.clone(), …)` now takes `LoopHandle<AtlasState>` — consistent.
  - Delete `impl XWaylandShellHandler for CalloopData { … }` (keep the `AtlasState` impl + `delegate_xwayland_shell!(AtlasState)`).
  - Delete `impl_xwm_handler!(CalloopData, self_state);` and the now-unused `macro_rules! self_state` (keep `impl_xwm_handler!(AtlasState, self_);` and `macro_rules! self_`).
  - Move `client_for_xwayland` from `impl CalloopData` to `impl AtlasState`, reading `self.xwayland_client` directly:
    ```rust
    impl AtlasState {
        /// The XWayland `Client` (captured at spawn), needed by
        /// `X11Wm::start_wm` on the `Ready` event.
        fn client_for_xwayland(&self) -> smithay::reexports::wayland_server::Client {
            self.xwayland_client
                .clone()
                .expect("XWayland client present once spawned")
        }
    }
    ```
    Delete the old `impl CalloopData { … }` block.
  - Update the module doc comment (top of the file) that describes the CalloopData double-impl rationale — it's now a single AtlasState impl (trim it; don't leave a misleading explanation).

- [ ] **Step 7: build-fix to green**

`nix develop -c cargo build 2>&1 | tail -30` — fix EVERY error (they're all the same mechanical kind: a missed `CalloopData`/`data.state`). Repeat until it builds. Then:
`nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -10` (fix any new lint) and
`nix develop -c cargo test --workspace 2>&1 | tail -8`.
Expected: build OK, clippy clean, **290 tests pass** (behavior-identical — no test should change).

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src
git commit -m "refactor: run the event loop over AtlasState (drop CalloopData)

The CalloopData wrapper was vestigial (Display lives in a calloop source; the
wrapper's display_handle duplicated AtlasState's). Loop over AtlasState
directly: loop_handle is now LoopHandle<AtlasState> (unblocks idle-notify), and
the xwayland XwmHandler/XWaylandShellHandler double-impl + forwarding macro
collapse to the AtlasState impls. Behavior-identical (290 tests green).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: idle-notify (`ext-idle-notify-v1`)

**Files:**
- Modify: `atlaswm/src/state.rs` (field + create + `IdleNotifierHandler` + delegate, OR put the handler in a handlers submodule — match the codebase: small handlers like this can live in `state.rs` next to other `impl … for AtlasState`, but the project keeps protocol handlers under `handlers/`. Put the handler + delegates in `atlaswm/src/handlers/idle.rs`, new.)
- Create: `atlaswm/src/handlers/idle.rs`
- Modify: `atlaswm/src/handlers/mod.rs` (register the module)
- Modify: `atlaswm/src/input.rs` (`notify_activity` on input)

- [ ] **Step 1: Field + create the state** in `atlaswm/src/state.rs`:
  - Import: `use smithay::wayland::idle_notify::IdleNotifierState;` (near other `smithay::wayland` imports).
  - In `struct AtlasState`: `pub idle_notifier: IdleNotifierState<AtlasState>,`.
  - In `AtlasState::new`, after the loop_handle is available (the field is set from `event_loop.handle()`), create: `let idle_notifier = IdleNotifierState::new(&dh, event_loop.handle());` and set `idle_notifier,` in the struct literal. (`event_loop.handle()` is `LoopHandle<'static, AtlasState>` after Task 1.)

- [ ] **Step 2: Create `atlaswm/src/handlers/idle.rs`:**

```rust
//! ext-idle-notify-v1 + zwp_idle_inhibit: idle detection (for swayidle/hypridle)
//! and inhibition (a video/game suppresses the idle countdown).

use smithay::{
    delegate_idle_notify,
    wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState},
};

use crate::state::AtlasState;

impl IdleNotifierHandler for AtlasState {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.idle_notifier
    }
}

delegate_idle_notify!(AtlasState);
```

- [ ] **Step 3: Register the module** in `atlaswm/src/handlers/mod.rs`: add `mod idle;` (or `pub mod idle;` matching the others).

- [ ] **Step 4: Notify activity on input** in `atlaswm/src/input.rs`, at the very top of `process_input_event` (after the `fn` signature, before the `match event`):

```rust
        // ext-idle-notify: any input is activity — reset the idle timers (fires
        // `resumed` to an idle daemon if it had idled). Cheap; cloned seat to
        // avoid borrowing self twice.
        let seat = self.seat.clone();
        self.idle_notifier.notify_activity(&seat);
```

- [ ] **Step 5: Full gate**

`nix develop -c cargo build 2>&1 | tail -8 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -8 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/handlers/idle.rs atlaswm/src/handlers/mod.rs atlaswm/src/input.rs
git commit -m "feat: advertise ext-idle-notify-v1 (idle detection for swayidle)

IdleNotifierState global + handler; notify_activity on every input event so an
external idle daemon's timeouts work.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: idle-inhibit (`zwp_idle_inhibit`)

**Files:**
- Modify: `atlaswm/src/state.rs` (fields + create)
- Modify: `atlaswm/src/handlers/idle.rs` (`IdleInhibitHandler` + delegate)

- [ ] **Step 1: Fields + create the state** in `atlaswm/src/state.rs`:
  - Imports: `use smithay::wayland::idle_inhibit::IdleInhibitManagerState;` and ensure `std::collections::HashSet` + `WlSurface` are available.
  - In `struct AtlasState`:
    ```rust
    pub idle_inhibit_manager: IdleInhibitManagerState,
    /// Surfaces currently holding an idle inhibitor; any present suppresses idle.
    pub idle_inhibitors: std::collections::HashSet<WlSurface>,
    ```
  - In `AtlasState::new`: `let idle_inhibit_manager = IdleInhibitManagerState::new::<Self>(&dh);` and set `idle_inhibit_manager,` + `idle_inhibitors: std::collections::HashSet::new(),` in the struct literal.

- [ ] **Step 2: Handler + delegate** in `atlaswm/src/handlers/idle.rs` — add:

```rust
use smithay::{
    delegate_idle_inhibit,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    wayland::idle_inhibit::IdleInhibitHandler,
};

impl IdleInhibitHandler for AtlasState {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors.insert(surface);
        self.idle_notifier.set_is_inhibited(!self.idle_inhibitors.is_empty());
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle_inhibitors.remove(&surface);
        self.idle_notifier.set_is_inhibited(!self.idle_inhibitors.is_empty());
    }
}

delegate_idle_inhibit!(AtlasState);
```

(Merge the `use` lines with the existing ones at the top of the file rather than duplicating the `smithay::{…}` block.)

- [ ] **Step 3: Full gate**

`nix develop -c cargo build 2>&1 | tail -8 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -8 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green.

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/handlers/idle.rs
git commit -m "feat: advertise zwp_idle_inhibit (a video/game suppresses idle)

IdleInhibitManagerState + handler tracking inhibitor surfaces; any present sets
IdleNotifierState inhibited so the idle countdown pauses.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final verification (after all tasks)

- [ ] Whole gate green: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`.
- [ ] `wayland-info` (or a client) shows `ext_idle_notifier_v1` + `zwp_idle_inhibit_manager_v1` advertised.
- [ ] Update `CLAUDE.md`: shipped note (idle-notify + idle-inhibit + the CalloopData→AtlasState refactor, **session-test-pending**); the impedance is now resolved; remaining gaming/screen-share sub-projects (direct scanout, tearing, screen sharing) still open.

## Session-gated (user verifies, not blocking)

- **Refactor:** the compositor still launches + runs (nested winit AND a real session); XWayland still works (xterm/Discord tile + take input).
- **idle-notify:** `swayidle -d -w timeout 5 'echo IDLED' resume 'echo RESUMED'` → after 5 s of no input it prints IDLED; moving the mouse/typing prints RESUMED. (Or bind `timeout 300 'swaylock'` for real auto-lock.)
- **idle-inhibit:** play a video in a client that requests idle-inhibit (mpv with `--keep-open`, or a browser playing video) → swayidle's timeout does NOT fire while it plays; closing it resumes the countdown.
