# Commit-driven render scheduling (#22 + #23) — design

**Date:** 2026-06-16
**Status:** approved (brainstorm), pending implementation
**Issues:** #22 (DRM 16ms idle poll), #23 (winit continuous full-redraw). Same
root cause, both backends; this is the unified fix. Also the foundation a future
animation milestone needs (a real frame clock).

## Goal

Render only when the on-screen pixels actually change, instead of polling. Today
the DRM backend re-arms a 16 ms `Timer` on every empty frame (~60 Hz busy-poll
per crtc while idle) and the winit backend calls `request_redraw()`
unconditionally after every frame (continuous redraw at host vsync). Replace both
with a `schedule_render()` mechanism driven by the handful of events that change
pixels. When nothing changes, nothing renders.

**Scope = WHEN to render, not WHAT.** The damage-region / `age 0` optimization
(only repaint changed rectangles) is explicitly OUT of scope — a separate concern.

## Background (current triggers)

- **DRM** (`backend/drm/mod.rs`): the active loop is vblank-driven —
  `DrmEvent::VBlank → frame_finished → render_surface → queue_frame → vblank …`.
  On an empty (no-damage) frame no page-flip is queued, so no vblank fires; the
  code re-arms a `Timer::from_duration(16ms)` that calls `render_surface` again
  → ~60 Hz poll while idle. `render_surface` is also called once from
  `connector_connected` (initial frame).
- **winit** (`winit.rs`): `WinitEvent::Redraw` renders, then unconditionally
  `request_redraw()` → continuous loop at host vsync.
- The event loop runs over `AtlasState` directly (post-CalloopData);
  `AtlasState.loop_handle: LoopHandle<'static, AtlasState>` is available.

## Design

### `AtlasState::schedule_render()`
A single method: "the screen may have changed; ensure a render happens." It
dispatches to whichever backend is active and is a no-op if a render is already
pending for this loop iteration (coalescing). For v1 it schedules **all
outputs** (simple + correct; per-output precision is a noted follow-up).

### DRM: per-crtc `RenderState`
Add to `SurfaceData`:
```rust
enum RenderState { Idle, Queued, WaitingForVblank { pending: bool } }
```
- **`schedule_render` (DRM):** for each crtc surface — `Idle` → set `Queued` and
  arm an **immediate** calloop timer (`Timer::immediate()`, or
  `from_duration(ZERO)`) whose callback runs `render_surface`. `WaitingForVblank`
  → set `pending = true`. `Queued` → no-op. (The immediate timer coalesces many
  `schedule_render` calls in one loop iteration into a single render.)
- **`render_surface` end:** on a presented (non-empty) frame → `queue_frame`,
  state = `WaitingForVblank { pending:false }`. On an empty frame → state =
  `Idle` (NO 16ms re-arm — this deletes the poll).
- **`frame_finished` (vblank):** mark submitted; if state was
  `WaitingForVblank { pending:true }` → render again (something was scheduled
  mid-flight); else → `Idle`.
- The 16 ms idle `Timer` is removed entirely.

### winit: gated redraw
- Drop the unconditional `request_redraw()` at the end of `WinitEvent::Redraw`.
- `schedule_render` (winit) → `backend.winit().window().request_redraw()`.
- `WinitEvent::Redraw` still renders every time it fires (covers host-driven
  resize/expose); it just no longer self-perpetuates. Idle = no redraws.

### Triggers — the correctness crux (complete audit)
Every on-screen pixel change originates from one of these sources; each maps to a
`schedule_render()` call site. Instrumenting these *choke points* (not the ~30
scattered `sync_layout` callers) is what makes "no missed render" tractable.

| What changes pixels | Trigger site |
|---|---|
| Window placement, focus borders, tab strips, resize/seam highlights, gaps, plane switch, gather/summon/overview, fullscreen, labels | end of `state.sync_layout()` |
| Config reload (colors/appearance/gaps) | `apply_config` → `sync_layout` (covered) |
| A client surface (window / layer / lock) attaches a new buffer | `compositor::commit` handler |
| Cursor position (DRM draws the sprite) + any keyboard/pointer/button-driven effect | end of `process_input_event` |
| IPC-dispatched actions (`atlasctl action`) | end of `handle_action` (also covers bind actions; redundant-but-harmless with `process_input_event`) |
| Client sets a new cursor image | `cursor_image` SeatHandler |
| A screencast client requests a frame (keeps the loop alive **only while capturing**) | screencopy `copy` / `copy_with_damage` handler |

**Argument for completeness:** pixels change iff (a) a client commits new content
[`commit`], (b) the layout/decoration changes [`sync_layout`], (c) the cursor
moves or an input action has an effect [`process_input_event` / `handle_action` /
`cursor_image`], or (d) a capture is requested [`copy`]. There is no other path
that mutates the rendered element set. New-window map calls `sync_layout`;
mapping a client's first buffer is a `commit`; both are covered.

### The screencopy interaction (must-get-right)
A screencast wants frames even when the desktop is static. With polling gone, a
static desktop wouldn't render → the capture would freeze. Resolution: the
screencopy `copy` handler calls `schedule_render()`. wlr-screencopy clients
(xdpw, wf-recorder, grim) create a fresh frame and call `copy` for each captured
frame, so each `copy` drives one render+service+`ready`; the client's next `copy`
drives the next. The capture cadence is thus client-driven, no continuous loop.

## Edge cases

- **Startup:** `connector_connected` renders the first frame (unchanged), then
  `Idle` until the first `schedule_render` (the spawned terminal/clients commit →
  render). winit renders on its first `Redraw`.
- **VT switch / session resume:** the resume path already calls `reset_state()` +
  a render to restart the vblank loop — it must instead `schedule_render()` (so
  the surface returns to a clean `Queued`/render rather than relying on the old
  self-sustaining loop).
- **Lock screen:** locking changes the element set via `sync_layout` (unlock) and
  the lock surface's `commit`; an animated locker commits each frame → scheduled.
- **Hotplug:** a newly-connected output renders its first frame on connect, then
  schedules like any other (per-output `RenderState` starts `Idle`).
- **Coalescing:** multiple `schedule_render` in one loop iteration → one render
  (the immediate-timer / `pending` flag dedupe).

## Error handling

- A `render_surface` error still logs and leaves the surface `Idle` (a later
  `schedule_render` retries) — no worse than today.
- If the immediate timer fails to arm (calloop error), log and fall back to a
  one-shot short timer so a render still happens (defensive; shouldn't occur).

## Testing

- **Unit-testable:** the `RenderState` transition logic (`Idle`/`Queued`/
  `WaitingForVblank{pending}` → next state on schedule/present/vblank) as a pure
  state machine, if extracted to a small pure fn. Cover: schedule-while-idle →
  Queued; schedule-while-waiting → pending; vblank-with-pending → render again;
  vblank-without-pending → Idle; empty-frame → Idle.
- **Build/clippy/suite green** (workspace tests unchanged otherwise).
- **Session-gated acceptance (the real proof — display):** everything that should
  update still does, AND idle CPU/wakeups drop. Checklist: type in a terminal
  (content updates); move/resize/swap/close windows; move the cursor (sprite
  follows on DRM); switch planes / cross monitors; toggle overview/gather/summon;
  fullscreen; jump-to-window labels appear; a locker animates; a screen-share
  (wf-recorder/OBS) stays live on a static desktop; config live-reload repaints.
  Confirm with `powertop`/wakeups that an idle session no longer wakes ~60×/s per
  monitor.

## Non-goals / future

- Damage-region / `age`-based partial repaint (separate optimization).
- Per-output precision (schedule only the monitor whose plane changed) — v1
  schedules all outputs.
- A frame-clock API for animations (this milestone provides the foundation; the
  animation milestone builds the easing/clock on top).
