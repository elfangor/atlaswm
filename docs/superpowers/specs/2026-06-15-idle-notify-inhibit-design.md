# idle-notify + idle-inhibit (with a CalloopData→AtlasState refactor) — design

**Date:** 2026-06-15
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Gaming/screen-share cluster — idle detection + inhibition.
Unblocks swayidle-style auto-lock/DPMS and lets a video/game suppress it.

## Goal

Advertise `ext-idle-notify-v1` (so an external `swayidle`/`hypridle` can run idle
timeouts → dim/lock/DPMS) and `zwp_idle_inhibit_manager_v1` (so mpv/games suppress
the idle countdown). The deferred blocker was that Smithay's `IdleNotifierState::
new(display, loop_handle: LoopHandle<'static, D>)` needs `LoopHandle<'static,
AtlasState>`, but the event loop runs over the `CalloopData` wrapper. We resolve
that by dropping `CalloopData` and running the loop over `AtlasState` directly,
then use Smithay's helpers.

## Background

- The event loop is `EventLoop<CalloopData>` where `CalloopData { state:
  AtlasState, display_handle: DisplayHandle }` (main.rs). `AtlasState` already
  holds its own `display_handle`, so the wrapper's copy is redundant.
- The `Display<AtlasState>` is **owned by a calloop `Generic` source** (state.rs
  `init_wayland_listener`), whose callback does
  `display.get_mut().dispatch_clients(&mut state.state)` — the wrapper is the
  *only* reason the loop's data type isn't `AtlasState`.
- `AtlasState.loop_handle: LoopHandle<'static, CalloopData>` (added for XWayland
  Phase 3) — the type that blocks `IdleNotifierState`.
- `handlers/xwayland.rs` implements `XwmHandler`/`XWaylandShellHandler` on **both**
  `AtlasState` and `CalloopData` via a forwarding macro, precisely because the
  X11Wm runs on the (CalloopData) loop while the shell dispatches through the
  Display (AtlasState). With the loop over `AtlasState`, only the `AtlasState`
  impls are needed.
- Smithay 0.7 provides `wayland::idle_notify` (`IdleNotifierState<D>`,
  `IdleNotifierHandler`, `notify_activity(&Seat)`, `set_is_inhibited(bool)`,
  `delegate_idle_notify!`) and `wayland::idle_inhibit`
  (`IdleInhibitManagerState::new::<D>(&display)`, `IdleInhibitHandler` with
  `inhibit(WlSurface)`/`uninhibit(WlSurface)`, `delegate_idle_inhibit!`).

## Part 1: drop `CalloopData`, loop over `AtlasState`

A type-level, behavior-identical, compiler-checked refactor:

- **main.rs:** `EventLoop<AtlasState>`; delete `struct CalloopData`; the loop data
  is `state: AtlasState` (drop the wrapper's `display_handle`). `event_loop.run(
  None, &mut state, …)`. `ipc::init(&mut state, &handle)` and
  `start_xwayland(&event_loop.handle(), &mut state)` take `&mut AtlasState`.
- **state.rs:** `AtlasState::new(event_loop: &mut EventLoop<'static, AtlasState>,
  …)`; `loop_handle: LoopHandle<'static, AtlasState>`; `init_wayland_listener(
  display, &mut EventLoop<AtlasState>)`; the `Generic` callback →
  `display.get_mut().dispatch_clients(&mut state)`; the `ListeningSocketSource`
  callback uses `state.display_handle` (its own). `Display` ownership unchanged
  (still in the `Generic` source).
- **ipc.rs / winit.rs / backend/drm/mod.rs:** every calloop source callback that
  took `&mut CalloopData` takes `&mut AtlasState`; `data.state` / `state.state`
  → the state directly.
- **handlers/xwayland.rs:** remove the `CalloopData` `XwmHandler` /
  `XWaylandShellHandler` impls and the forwarding macro; keep only the
  `AtlasState` impls (a net reduction). `start_xwayland` / the `X11Wm`
  loop-handle types follow to `AtlasState`.

**Behavior identity:** no logic changes — only the loop's data type and the
mechanical `data.state`→`state` rewrites. The existing suite (290 tests) +
build + clippy staying green is the gate. **Session-gated** beyond that: the
compositor must still launch + run (nested winit and a real session).

## Part 2: idle-notify

- `AtlasState.idle_notifier: IdleNotifierState<AtlasState>`, created in
  `AtlasState::new` via `IdleNotifierState::new(&dh, loop_handle)` (the loop
  handle is now `LoopHandle<'static, AtlasState>`).
- `IdleNotifierHandler for AtlasState`: `idle_notifier_state(&mut self) ->
  &mut IdleNotifierState<Self>` returns `&mut self.idle_notifier`.
  `delegate_idle_notify!(AtlasState)`.
- **Activity:** in `process_input_event`, on keyboard/pointer/touch activity
  events, call `self.idle_notifier.notify_activity(&self.seat)` (resets the idle
  timers; fires `resumed` if currently idled). Non-activity events (device
  add/remove) don't notify.

This is the protocol an external idle daemon consumes; atlaswm ships no built-in
idle policy (the user's `swayidle`/`hypridle` config drives dim/lock/DPMS).

## Part 3: idle-inhibit

- `AtlasState.idle_inhibit_manager: IdleInhibitManagerState`, created via
  `IdleInhibitManagerState::new::<AtlasState>(&dh)`.
- `AtlasState.idle_inhibitors: HashSet<WlSurface>` — the surfaces holding an
  inhibitor.
- `IdleInhibitHandler for AtlasState`: `inhibit(surface)` inserts;
  `uninhibit(surface)` removes; both then call
  `self.idle_notifier.set_is_inhibited(!self.idle_inhibitors.is_empty())`.
  `delegate_idle_inhibit!(AtlasState)`.
- **Count-based policy:** any live inhibitor suppresses idle. (Visibility-aware
  inhibition — only when the inhibitor's surface is mapped/on the active plane —
  is a noted future refinement; count-based over-inhibits at worst, which is
  safe.)

## Config / IPC

None new. Idle policy lives in the external idle daemon; inhibition is automatic.

## Edge cases

- The refactor must keep the X11Wm/XWayland path working (it now dispatches on
  `AtlasState` directly — verified by build + a nested xterm/Discord run).
- An inhibitor surface destroyed without `uninhibit` → Smithay calls `uninhibit`
  on destroy (the inhibitor is a resource); the set is pruned, idle resumes.
- `notify_activity` is cheap and called per input event — no throttle needed
  (Smithay only reschedules timers, no allocation).
- A session with no idle daemon running → idle-notify advertises but nothing
  consumes it (harmless); idle-inhibit likewise.

## Testing

- **Part 1 (refactor):** the existing test suite + build + clippy stay green
  (behavior-identical type refactor). No new tests.
- **Parts 2–3:** build/clippy-gated (Smithay delegates; no pure logic to
  unit-test beyond the inhibitor-set bookkeeping, which is trivial). The real
  behavior is **session-gated**, verified by the user: run `swayidle -w timeout
  5 'echo idled' resume 'echo resumed'` → it idles after 5 s of no input and
  resumes on activity; play a video / hold an idle-inhibitor (e.g. mpv, or
  `wayland-info` shows the globals) → the idle countdown is suppressed.

## Non-goals / future

- DPMS / output power management (`wlr-output-power-management`) — a separate
  protocol; swayidle can still spawn `swaylock` on timeout.
- Built-in auto-lock (atlaswm running its own idle timeout → lock) — deferrable
  now that the protocol exists; the external daemon covers it.
- Visibility-aware idle-inhibition (only when the inhibitor surface is mapped).
- The other gaming/screen-share sub-projects (direct scanout, tearing-control,
  screen sharing) — separate specs.
