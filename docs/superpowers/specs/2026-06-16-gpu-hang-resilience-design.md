# DRM GPU-hang resilience — render-failure → clean exit — design

**Date:** 2026-06-16
**Status:** drafted autonomously (user away, authorized "implement a milestone
item"); pending the user's async review.
**Motivation:** On 2026-06-16 the user's session froze on an nvidia GPU firmware
fault (Xid 62 GSP/PMU halt → "GPU Reset Required"). atlaswm did not crash — the
GPU wedged, every `render_frame` failed, and atlaswm just logged
`render_frame failed` warnings forever, leaving an opaque, unrecoverable session
for ~1.5 h until a hard reboot. See the `gpu-xid62-freeze` memory.

## Goal

When the GPU stops rendering (sustained `render_frame`/`queue_frame` failure),
**exit the compositor cleanly** instead of holding a silently-broken session.
This returns the user to greetd (the login manager), releases DRM master (so a
TTY / recovery is reachable), and logs a clear reason.

**Honest scope — what this does NOT do:** it does not *un-wedge* the GPU. An Xid
62 firmware halt needs a full reset (a reboot) regardless. This converts an
opaque multi-minute freeze into a **fast, clean exit with a logged cause** and a
released GPU — recovery posture, not prevention. (Prevention is driver-level; see
the `gpu-xid62-freeze` memory: switch off the open module to actually disable
GSP. That is the user's NixOS domain and out of scope here.)

## Non-goals

- Detecting a *blocking* GPU call (a render that hangs rather than returns an
  error). Our crash kept the event loop alive (clients still got responses), so
  failures surface as `render_frame`/`queue_frame` **errors**, which this catches.
  A true blocking-call watchdog (a separate thread/timeout) is a much larger,
  riskier change and is explicitly out of scope.
- Per-output teardown / re-init, GPU reset attempts, or driver interaction.
- A configurable threshold (a constant is fine for v1; revisit from real use).
- Any winit-backend behaviour (the host owns rendering there; this is DRM-only).

## Design

### Pure failure tracker (`backend/drm/gpu_health.rs`)
A small pure type, unit-tested like `render_state.rs`:

```rust
pub struct GpuHealth {
    /// Elapsed-time stamp of the first failure in the current uninterrupted
    /// failure streak. `None` = healthy (a render has succeeded since the last
    /// failure). Uses `Duration` from `AtlasState.start_time.elapsed()`.
    failing_since: Option<Duration>,
}

impl GpuHealth {
    pub fn new() -> Self { Self { failing_since: None } }

    /// A render succeeded — the GPU is alive; clear any failure streak.
    pub fn record_success(&mut self) { self.failing_since = None; }

    /// Same as a success-reset: used on VT-resume to forget any streak that
    /// accrued while the device was paused.
    pub fn reset(&mut self) { self.failing_since = None; }

    /// A render failed at `now`. Returns `true` when the streak has lasted
    /// longer than `give_up_after` (the GPU looks unrecoverable → caller exits).
    /// The first failure of a streak starts the clock and returns `false`.
    pub fn record_failure(&mut self, now: Duration, give_up_after: Duration) -> bool {
        let since = *self.failing_since.get_or_insert(now);
        now.saturating_sub(since) > give_up_after
    }
}
```

**Global, not per-surface.** One `GpuHealth` for the whole compositor: ANY
successful present clears the streak. So while *some* output still renders, the
GPU is "alive" and a single failing connector never triggers an exit; only when
**no** render succeeds anywhere for the whole window do we give up. That is the
correct signal for a GPU-wide wedge (which is what an Xid fault is).

### Threshold
`const GPU_GIVE_UP: Duration = Duration::from_secs(5);` in `backend/drm/mod.rs`.
Long enough to rule out transients (a mode-set blip, a hotplug, a VT round-trip),
short enough that the user isn't left guessing. A genuine wedge fails for far
longer than 5 s.

### Integration into `render_surface`
Today the `presented` match treats every non-queued outcome the same. Split out a
`render_ok` signal (distinct from `presented`, because an **empty** frame is a
*success* — the GPU rendered fine, there was just nothing to scan out):

| render_frame | queue_frame | `presented` | `render_ok` |
|---|---|---|---|
| `Err` | — | false | **false** (failure) |
| `Ok`, empty | — | false | **true** (success) |
| `Ok`, non-empty | `Ok` | true | **true** (success) |
| `Ok`, non-empty | `Err` | false | **false** (failure) |

`presented` keeps its exact current meaning (drives `on_present` + the
frame-callback gate — unchanged). `render_ok` feeds the health tracker.

At the **end** of `render_surface` (after the `&mut state.backend` borrow for the
renderer/surface has ended — `gpu_health` is a field-disjoint sibling of
`backend`, and `shutdown()` needs `&mut self`):

```rust
let now = state.start_time.elapsed();
if render_ok {
    state.gpu_health.record_success();
} else if state.gpu_health.record_failure(now, GPU_GIVE_UP) {
    tracing::error!(
        "GPU appears unrecoverable: rendering has failed continuously for over \
         {}s — exiting to the login manager. This is most likely an nvidia Xid \
         GPU fault (check `journalctl -k` for 'Xid'); the GPU needs a reboot.",
        GPU_GIVE_UP.as_secs()
    );
    state.shutdown();
}
```

`state.shutdown()` (the existing `Mod+Shift+E` path: closes windows, reaps
children, removes the IPC socket, `loop_signal.stop()`) ends the session cleanly;
the loop exits after this iteration and greetd takes over.

### VT-resume reset
In the `SessionEvent::ActivateSession` handler, after re-activating devices, call
`gpu_health.reset()` (alongside the per-surface `RenderState = Idle` reset) so a
failure streak that accrued while the device was paused (a stray render on a
paused device) doesn't carry into the resumed session.

### State wiring
`AtlasState.gpu_health: GpuHealth` (new field, next to `screencopy_pending`),
initialized `GpuHealth::new()` in `AtlasState::new`. DRM-only in practice; winit
never calls `record_*`, so it stays `None` forever there (inert).

## Edge cases

- **Transient error then success:** the success resets the streak → no exit.
  Requires 5 s of *continuous* failure to fire.
- **Idle + wedged GPU:** detection needs a render to be *attempted*. With
  on-demand rendering, a wedged GPU on a perfectly static desktop won't trigger
  until something schedules a render — which happens the instant the user moves
  the mouse / a client commits. In the real scenario the user *is* interacting
  (they noticed the freeze), so renders are attempted and the exit fires. Noted,
  acceptable.
- **One bad connector, GPU otherwise fine:** the other output's successful
  renders keep `record_success` clearing the streak → no false exit.
- **Startup:** `failing_since` starts `None`; the first frames succeed → stays
  healthy.

## Testing

- **Unit (pure `GpuHealth`):** first failure → `false` (clock starts); failure
  within window → `false`; failure past the window → `true`; `record_success`
  mid-streak → next failure restarts the clock (so it takes another full window);
  `reset` clears; an empty-frame success keeps it healthy.
- **Build / clippy / workspace tests green.**
- **NOT unit-testable (hardware-gated, safe failure mode):** that a real GPU hang
  actually triggers the exit — can't simulate an Xid. The logic is exercised by
  the unit tests; the live path only fires on sustained real failure, and the
  worst case of a false trigger is a clean exit-to-greetd (recoverable), never a
  crash or data loss.

## Files

- **Create** `atlaswm/src/backend/drm/gpu_health.rs` — the pure tracker + tests.
- **Modify** `atlaswm/src/backend/drm/mod.rs` — `mod gpu_health;`, the
  `GPU_GIVE_UP` const, the `render_ok` split + end-of-`render_surface` health
  check + exit, and the VT-resume `reset()`.
- **Modify** `atlaswm/src/state.rs` — the `gpu_health` field + init.
