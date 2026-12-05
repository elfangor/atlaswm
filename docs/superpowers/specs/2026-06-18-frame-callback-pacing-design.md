# Frame-callback pacing (fix callback-driven client starvation) — design

Status: proposed (2026-06-18). DRM backend only.

## Problem

Callback-driven Wayland clients (Firefox/WebRender, swaylock, many GTK apps)
render their *next* frame only after they receive a `wl_surface.frame`
callback. atlaswm's DRM backend sends those callbacks **only inside
`if presented`** in `render_surface` — i.e. only when a frame with damage was
actually put on scan-out.

Since render scheduling (#22) made the compositor render on-demand, an
otherwise-idle desktop presents only on sporadic external damage. A
callback-driven client then deadlocks: it commits a frame-callback request
(often a no-damage commit, to keep its render clock alive) → the render is
empty → not presented → **its callback is never fired** → it stops rendering →
it never produces damage → nothing presents. The loop only breaks when some
*other* surface damages the screen.

### Evidence (trace capture, 2026-06-18)

Typing in Slack (Firefox) on an idle desktop, with no other activity:

```
key +573.40s -> next present 4224ms later
key +573.45s -> next present 4169ms later
...                              (whole typed burst flushes at ONE present ~+577.6s)
key +577.18s -> next present  442ms later
```

A ~36-keystroke burst produced **zero on-screen updates for ~4–5 s**, then the
entire word appeared at once on the next present. During the starved stretch
the only presents were waybar's **5 s** cpu/memory module ticks (`commit layer`
→ present every 5.00 s) — so Firefox's queued text was flushed only on those
ticks, a cursor move, or unrelated activity. Confirmed independently by the
user: **the lag vanishes whenever Claude Code is actively running** (its
terminal output streams into kitty → continuous presents → continuous
callbacks). kitty itself never lags because it is *input-driven*, not
callback-driven — which is exactly why the previous attempt, validated against
kitty, wrongly concluded frame callbacks were not the cause.

### History — why the obvious fix was reverted

- `89039d0` gated callbacks on `presented` (pre-#22, to stop a 60 Hz idle Timer
  from spamming callbacks).
- `2f75e89` changed the gate to `render_ok` (send on any successful composite,
  empty included) — the right *intent*.
- `10746ac` reverted it: `WAYLAND_DEBUG` on kitty showed callbacks firing every
  ~0.1 ms — an **empty frame re-arms via `Timer::immediate`**, so a client that
  re-requests a callback while idle spins `commit → empty → instant callback →
  commit`. The revert note prescribes the correct path: *"do not reintroduce
  without pacing the empty-frame re-render to the refresh interval."*

This spec implements exactly that pacing.

## Fix

Deliver frame callbacks on any **successful composite** (`render_ok`, empty
included), **but pace empty re-renders to the output refresh interval** so a
callback-driven client is fed at ≤ refresh rate, never in a busy loop.

### Mechanism

1. **Callback gate:** in `render_surface`, change the frame-callback block from
   `if presented` to `if render_ok` (covers windows, `x11_unmanaged`, layer
   surfaces, and the lock surface). A failed composite (`render_frame` /
   `queue_frame` error) still sends nothing — on-screen content isn't current.

2. **"Callbacks owed" detection:** before/while sending, determine whether any
   surface still had a pending `wl_surface.frame` request this frame. smithay
   stores these in `SurfaceAttributes.frame_callbacks` (inspectable via
   `with_states`); `Window::send_frame` / `send_frames_surface_tree` drain them.
   Track a boolean `callbacks_pending` for the frame (true if we fired any, or
   if any remain pending for a surface visible on this output).

3. **Paced re-arm (the crux):** a new per-crtc `RenderState` transition. When a
   render is **empty** (`render_ok && !presented`):
   - if `callbacks_pending` → arm the next render via a **refresh-interval
     timer** (`Timer` at `now + frame_duration`, e.g. ~16 ms @ 60 Hz, derived
     from the output mode), **not** `Timer::immediate`;
   - else → go `Idle` exactly as today (no re-arm — preserves #22: a desktop
     where nothing wants callbacks still has zero idle wakeups).
   A `presented` (damaged) frame behaves as today: `WaitingForVblank`, and the
   vblank re-renders if a schedule arrived mid-flight.

   This yields a **60 Hz frame clock that exists only while some client is
   actively requesting callbacks**, and stops within one frame of the last
   request. Net effect: Firefox/swaylock get ~60 callbacks/s to render against;
   an idle kitty (cursor-blink) ticks at vblank, not sub-ms; a fully idle
   desktop still sleeps.

4. **Frame duration source:** the active output mode's refresh
   (`Output::current_mode().refresh`, mHz → `Duration`); fall back to 16 ms if
   unavailable. Per-crtc.

### Locked state (swaylock) — in scope, high priority

When `locked`, `render_surface` renders only the lock surface; waybar and
windows are not drawn, so there is **no incidental 5 s tick** to bail out a
callback-driven locker — it starves *completely* (frozen unlock UI → user
cannot enter the password → forced reboot; observed 2026-06-18). The same
`render_ok` gate + paced re-arm must cover the lock-surface callback path
(already inside the same block). The lock surface's pending callbacks count
toward `callbacks_pending`, so an animated/feedback locker is fed at refresh
rate. This restores the behaviour the pre-#22 continuous loop used to provide.

## Scope / non-goals

- **DRM only.** winit sends callbacks unconditionally every redraw
  (`winit.rs`), so it never had this; untouched.
- **kitty ~2 s spawn:** likely the client's own GPU/font cold-start, not this
  bug (a new window's first buffer commit has damage → presents immediately).
  **Verification item, not a fix target** — confirm post-fix whether a fresh
  kitty's first frame ever waits on a callback during the map-on-commit
  configure handshake; if not, out of scope.
- Not changing the on-demand model for compositor-driven repaints; only
  decoupling *frame-callback delivery* from compositor damage.
- No per-output frame-callback precision beyond "which output the surface is
  on" (the existing send-to-all-windows behaviour is retained).

## Safety argument

- A desktop with **no client requesting callbacks** is byte-identical to today:
  empty frame → `Idle`, no re-arm, zero idle wakeups (#22 preserved).
- The busy-loop that sank `2f75e89` is structurally impossible: the empty
  re-render is armed via a refresh-interval timer, never `Timer::immediate`, so
  the `commit → empty → callback → commit` cycle is clamped to ≤ refresh rate.
- A failed composite still sends no callbacks (unchanged).

## Tests

- `RenderState` unit tests for the new transition: empty + callbacks-pending →
  paced re-arm; empty + none-pending → `Idle`; presented → `WaitingForVblank`
  (unchanged); the paced timer never collapses to immediate.
- Existing render-state tests stay green.

## Display / session-gated verification

1. Idle desktop (Claude Code not running), type a sentence in Slack/Firefox →
   appears in real time, no multi-second batching.
2. swaylock: lock, type password with nothing else animating → indicator/dots
   update live; unlock works without external stimulus.
3. Idle desktop with **nothing** requesting callbacks → `powertop`/wakeups do
   **not** rise to 60 Hz (the #22 win holds); confirm via the trace heartbeat +
   render cadence dropping to idle.
4. kitty cursor-blink visible but otherwise idle → ticks at refresh, not sub-ms
   (no busy loop).
5. Re-check the kitty spawn time (verification item above).

## Rollout

Build subagent-driven per project MO: (1) the pure `RenderState` pacing
transition + unit tests; (2) wire `render_surface` (gate + detection + frame
duration); (3) opus integration pass tracing the no-busy-loop + idle-preserved
+ lock-surface properties. Keep the temp `debug { trace }` instrumentation
(commit/render/input/heartbeat) until display-verified, then revert it.
