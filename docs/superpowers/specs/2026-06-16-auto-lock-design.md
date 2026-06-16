# Built-in auto-lock (general idle hook) — design

**Date:** 2026-06-16
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Gaming/screen-share cluster follow-up — built-in auto-lock,
unblocked by the just-shipped idle-notify (`IdleNotifierState`). Lets the user
auto-lock on idle without running an external `swayidle`/`hypridle`.

## Goal

Run an internal idle clock and, after a configured period of inactivity, spawn a
configured command. For locking, that command is the user's locker
(`swaylock`/`hyprlock`/`gtklock`), which then drives the already-shipped
`ext-session-lock-v1` path. This internalizes the single swayidle rule the user
cares about.

**This is a general one-rule idle hook, not a full idle daemon** — no resume
command, no multi-stage dim→lock. A setup needing those still uses swayidle.

## Background

- `ext-session-lock-v1` has **no built-in password UI**: a locker *client* must
  request the lock (`SessionLockHandler::lock` sets `state.locked = true`) and
  owns the unlock path (the protocol `unlock` comes from the locker). atlaswm
  cannot "lock itself" into anything but an unescapable black screen. So
  auto-lock MUST spawn a locker client — the same thing the user would bind to
  `spawn:swaylock` today. This is the standard model (niri/sway-on-swayidle).
- Every input event flows through `process_input_event` (input.rs), which already
  calls `self.idle_notifier.notify_activity(&seat)` at the top — a single
  activity choke point.
- `idle_inhibitors: HashSet<WlSurface>` already tracks live idle inhibitors (a
  playing video/game), feeding `idle_notifier.set_is_inhibited(..)`.
- A 1 Hz calloop `Timer` already exists (main.rs) whose callback calls
  `data.maybe_reload_config()` — a ready-made place to also check the idle
  deadline. A lock timeout is minutes-scale, so 1 s granularity is irrelevant; no
  second timer source is needed.
- `input::spawn_command(argv)` spawns a child (inherits `WAYLAND_DISPLAY` /
  `ATLASWM_SOCKET`) and returns the handle for reaping; the `spawn:<cmd>` bind
  runs `spawn_command(["sh","-c",cmd])`. Auto-lock reuses this verbatim.
- Config is KDL with 1 Hz mtime live-reload; `apply_config` re-applies runtime
  values; `single_arg` rejects extra args on a scalar node; `parse_non_negative`
  validates non-negative integers. A drift test
  (`config_reference_doc_matches_default_config`) requires the ```kdl block in
  `docs/config-reference.md` to be byte-identical to `DEFAULT_CONFIG`.

## Config

A new top-level `idle` block. Absent (the default) = disabled, matching the
no-default-binds / gapless-by-default philosophy.

```kdl
idle {
    timeout 300        // seconds of inactivity before `command` runs; 0/unset = off
    command "swaylock" // run via `sh -c`, exactly like spawn:<cmd>
}
```

- `timeout`: `single_arg` + `parse_non_negative` → `Config.idle_timeout: i32`
  (default `0` = disabled).
- `command`: `single_arg` (a string) → `Config.idle_command: String` (default
  `""` = disabled). Empty command = disabled even if a timeout is set.
- Both re-applied on live reload via `apply_config` (just stored on
  `self.config`; the next tick reads them — changing the timeout re-arms cleanly
  because the trigger always compares against the *current* config).
- Commented example added to `DEFAULT_CONFIG` and `docs/config-reference.md` (the
  drift test stays green because both get the identical commented lines).
- Unknown child nodes / extra args inside `idle` error like other blocks
  (last-good config kept + logged).

## State

```rust
// AtlasState
/// Wall-clock of the last input activity, for the built-in auto-lock idle
/// clock. Reset on every input event (top of process_input_event) and on
/// unlock; pushed forward each tick while an idle inhibitor is held.
pub last_activity: std::time::Instant,
/// True once auto-lock has fired for the current idle stretch, so the 1 Hz
/// tick doesn't re-spawn the locker every second before it grabs the session.
/// Cleared on any activity and on unlock.
pub autolock_fired: bool,
```

`last_activity` is initialized to `Instant::now()` in `AtlasState::new`
(`Instant` has no const default; a fresh now() means a full timeout from
startup). `autolock_fired` starts `false`.

## Behavior

### Activity reset
In `process_input_event`, alongside the existing `notify_activity` call, set
`self.last_activity = Instant::now()` and `self.autolock_fired = false`. (Every
key/pointer/touch event already reaches here.)

### The tick (`AtlasState::maybe_autolock`)
Called from the existing 1 Hz timer callback in main.rs, right after
`data.maybe_reload_config()`:

```
fn maybe_autolock(&mut self):
    inhibited = !self.idle_inhibitors.is_empty()
    if inhibited:
        // Treat a playing video/game as activity: hold the clock fresh so the
        // full timeout applies again once inhibition ends (no lock-the-instant-
        // the-video-stops surprise).
        self.last_activity = Instant::now()
        self.autolock_fired = false
        return
    let cmd = self.config.idle_command (trimmed)
    let timeout = self.config.idle_timeout
    if should_autolock(self.last_activity.elapsed().as_secs(), timeout,
                       self.locked, self.autolock_fired, cmd.is_empty()):
        let child = spawn_command(["sh","-c", cmd])
        self.adopt_child(child)
        self.autolock_fired = true
        self.trace.log("auto-lock fired")
```

### The pure gate (unit-tested)
A free function in a small module (e.g. `atlaswm/src/autolock.rs`) so the trigger
conditions are testable without a real clock:

```rust
/// Whether the idle auto-lock command should fire this tick.
/// `no_command` is true when the configured command is empty (disabled).
pub fn should_autolock(
    elapsed_secs: u64,
    timeout_secs: i32,
    locked: bool,
    already_fired: bool,
    no_command: bool,
) -> bool {
    if no_command || timeout_secs <= 0 || locked || already_fired {
        return false;
    }
    elapsed_secs >= timeout_secs as u64
}
```

(The inhibitor check stays in `maybe_autolock` because it also mutates state —
the gate is the pure decision given an already-non-inhibited tick.)

### Unlock reset
In `SessionLockHandler::unlock` (handlers/session_lock.rs), after clearing
`locked`, also set `self.last_activity = Instant::now()` and
`self.autolock_fired = false`, so the countdown restarts clean after an unlock
(otherwise a stale `elapsed()` could immediately re-fire if the user unlocked via
a path that didn't count as input — belt-and-suspenders; a correct-password
unlock is keyboard input, which already resets).

## Edge cases

- **Already locked** (any locker — manual `spawn:swaylock` or auto): the `locked`
  gate skips, so no second locker is spawned.
- **Idle inhibitor held**: the clock is held fresh; auto-lock cannot fire; the
  full timeout applies again after inhibition ends.
- **External swayidle also running**: both may fire; harmless — the second
  locker is a no-op behind `locked`. Auto-lock is off by default, so no conflict
  unless the user opts into both.
- **No locker installed / bad command**: `spawn_command` logs a warning and
  returns `None`; nothing locks (identical to a bad `spawn:` bind). `autolock_fired`
  is still set, so it won't spam-spawn every second; the next input retries.
- **Timeout changed live to 0 / command cleared**: the gate returns false on the
  next tick → disabled immediately.
- **VT switch / suspend**: out of scope (auto-lock-on-suspend is a separate
  concern; swayidle's `before-sleep` covers it). The idle clock keeps running on
  `Instant`, which advances across a VT switch; on return the user is likely to
  be locked already or to provide input.

## Config / IPC

- **Config:** the new `idle { timeout  command }` block (above).
- **IPC:** none. A "locked" / "about-to-lock" indicator event is a separate
  interaction-feedback follow-up.

## Testing

- **Pure unit tests** (`should_autolock`): below timeout → false; at/above
  timeout → true; locked → false; already-fired → false; no command → false;
  timeout 0 → false.
- **No new integration test** — the spawn-on-idle path needs a real seat + a
  locker client; it is **session-gated**, verified by the user: set `idle {
  timeout 5  command "swaylock" }`, don't touch input for 5 s → swaylock appears;
  move the mouse before 5 s → no lock; start a video (idle inhibitor) → no lock
  while playing, full timeout after it ends. Build + clippy + the existing suite
  stay green.

## Non-goals / future

- Multi-stage idle (dim → lock), resume commands, before-sleep — use swayidle.
- Auto-lock-on-suspend / DPMS — separate (output power management) protocols.
- A "locked"/"about-to-lock" IPC indicator or bar glyph (interaction-feedback
  follow-up).
- Per-output / per-app idle policy.
