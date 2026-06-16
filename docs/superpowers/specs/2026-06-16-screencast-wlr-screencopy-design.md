# Screen sharing #1 — wlr-screencopy output capture (shm) — design

**Date:** 2026-06-16
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Screen sharing (Meet/Discord/OBS). Route **A** (chosen): atlaswm
implements the `wlr-screencopy` Wayland protocol; the external, mature
**xdg-desktop-portal-wlr (xdpw)** does the D-Bus portal interface, the source
picker, and the pipewire stream. This is sub-project **#1 of 4**:

1. **wlr-screencopy output capture (shm)** ← THIS SPEC (the MVP that makes screen
   share work, via a CPU readback).
2. dmabuf zero-copy path (perf; rides the shipped `linux-dmabuf` v4).
3. cursor/region/damage polish (`capture_output_region`, `copy_with_damage`).
4. NixOS portal wiring + docs (install/configure xdg-desktop-portal + xdpw).

## Goal

Implement `zwlr_screencopy_manager_v1` + `zwlr_screencopy_frame_v1` (protocol
**v3**, **shm path, full-output**) so xdpw can capture a whole monitor and feed it
to pipewire. With xdpw installed, this is enough for browsers (Meet), Discord, and
OBS to share a screen.

## Background

- **Smithay 0.7 has no built-in screencopy** of any kind — it must be hand-wired
  via `GlobalDispatch`/`Dispatch` on `AtlasState` (the pattern
  `atlaswm/src/system_bell.rs` already uses for `xdg_system_bell`).
- **The bindings ship with Smithay:** `wayland_frontend` (which atlaswm enables)
  pulls `wayland-protocols-wlr` 0.3.8 (`server` feature), re-exported at
  `smithay::reexports::wayland_protocols_wlr`. The interfaces are at
  `…::screencopy::v1::server::{zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
  zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1}`. **No new dependency.**
- **Frame readback is supported:** `smithay::backend::renderer::ExportMem`
  (`copy_framebuffer(target_rect, fourcc) -> TextureMapping`, then
  `map_texture(&mapping) -> &[u8]`) reads GPU pixels into CPU memory; GlesRenderer
  implements it. `Offscreen<Target>` + `Bind<Target>` (GlesRenderer:
  `Offscreen<GlesTexture>`/`Offscreen<GlesRenderbuffer>`) provide the offscreen to
  render into. This is the standard Smithay screencopy approach (cosmic-comp etc.).
- **Element building is shared:** `atlaswm/src/winit.rs::output_elements(...)`
  builds the per-output element list (windows + tab strips + layer surfaces +
  cursor) used by both backends. Capture reuses it so a shared screen shows
  exactly what's on the monitor (bars included).
- **shm access:** `smithay::wayland::shm::with_buffer_contents_mut(&buffer, |ptr,
  len, spec| …)` gives the client buffer's bytes + `BufferData { format, width,
  height, stride, offset }`.
- **GL readback is bottom-up.** wlr-screencopy has a `y_invert` frame flag exactly
  for this: we read back as-is and send `flags(y_invert)` rather than flipping in
  the copy.

## Scope (this sub-project)

- Protocol **v3**, **shm only** (no `linux_dmabuf` frame events — clients fall
  back to shm; dmabuf is #2).
- **Full-output only:** `capture_output` works; `capture_output_region` →
  `failed()` (region is #3).
- **Cursor honored** via the `overlay_cursor` flag (include/exclude the cursor
  element when re-rendering for capture).
- **DRM backend only.** Screen share is a real-session feature; nested winit
  capture is out of scope (the manager is still advertised, but a capture on winit
  sends `failed()` — see Edge cases).
- No `damage`/`copy_with_damage` reporting beyond a single full-frame `ready`
  (damage is #3).

## Architecture

### Module + state
New `atlaswm/src/screencopy.rs`:
- `ScreencopyState` holding nothing protocol-specific beyond the global (the
  manager is stateless); created in `AtlasState::new` via
  `display.create_global::<AtlasState, ZwlrScreencopyManagerV1, _>(3, ())`.
- `impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for AtlasState` — bind.
- `impl Dispatch<ZwlrScreencopyManagerV1, ()> for AtlasState` — handles
  `capture_output` / `capture_output_region` / `destroy`.
- `impl Dispatch<ZwlrScreencopyFrameV1, ScreencopyFrameData> for AtlasState` —
  handles `copy` / `copy_with_damage` / `destroy`, where `ScreencopyFrameData`
  carries the frame's `Output` + `overlay_cursor` + `region: Option<Rectangle>`.

On `AtlasState`:
```rust
/// Pending screencopy captures awaiting a client buffer + the next render of
/// their output. Serviced and drained in the DRM render path.
pub screencopy_pending: Vec<PendingScreencopy>,
```
```rust
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub output: Output,
    pub overlay_cursor: bool,
    pub buffer: WlBuffer, // set once `copy` arrives
}
```

### Flow
1. **`capture_output(frame_id, overlay_cursor, output)`** → resolve the
   `Output` (`Output::from_resource`); if unknown → create the frame and send
   `failed()`. Else create the frame resource with `ScreencopyFrameData { output,
   overlay_cursor, region: None }` and immediately send:
   - `buffer(shm_format, w, h, stride)` — `w`/`h` = the output mode size, `stride
     = w * 4`, `shm_format` = the readback format (`Xrgb8888`; see Pixel format).
   - `buffer_done()` (v3).
2. **`capture_output_region(...)`** → create the frame, send `failed()` (out of
   scope this sub-project). (Still parse it so the protocol doesn't error.)
3. **`copy(buffer)`** (on the frame) → validate via the pure
   `shm_buffer_ok(...)` helper (right shm format / width / height / stride). On
   mismatch → `failed()` and drop. On success → push a `PendingScreencopy` onto
   `screencopy_pending` (frame + its output + overlay_cursor + buffer).
4. **Render integration (the core work).** In the DRM render path
   (`backend/drm/mod.rs::render_surface`), AFTER the normal compositing of an
   output, call `state.service_screencopy(output, &mut renderer)`:
   - Drain the pending frames whose `output` matches.
   - For each: build the output's element list via the existing builder (the same
     elements the normal path renders for that output, INCLUDING the cursor iff
     `overlay_cursor`), bind an offscreen `GlesTexture`/renderbuffer sized to the
     output mode, render the elements into it (scale 1, transform Normal),
     `ExportMem::copy_framebuffer(full_rect, Xrgb8888)` → `map_texture` →
     `with_buffer_contents_mut` on the client buffer and copy row-by-row honoring
     `stride`. Send `flags(y_invert)`, then `ready(tv_sec_hi, tv_sec_lo,
     tv_nsec)` (from a `CLOCK_MONOTONIC` now). On any error → `failed()`.
   - Continuous capture: xdpw creates a fresh frame after each `ready`; the cycle
     repeats at the output's refresh cadence (the DRM loop is vblank-driven).

### Pixel format
Advertise a single shm format equal to the readback format to avoid conversion.
GL readback via `ExportMem` with `Fourcc::Xrgb8888` yields the bytes we hand to
the client; we advertise `wl_shm` `Xrgb8888`. (Byte-order/format specifics are
finalized in the plan against the GlesRenderer; if `Xrgb8888` readback is
unavailable, fall back to `Argb8888` and advertise that — the advertised format
always matches what we actually copy.)

## Data flow

```
app (Meet/Discord/OBS)
  ⇄ xdg-desktop-portal (D-Bus)  ⇄  xdg-desktop-portal-wlr (xdpw)
        xdpw  ⇄  wlr-screencopy  ⇄  atlaswm
                                      └ on render: offscreen render → ExportMem readback → client shm buffer
        xdpw → pipewire stream → app
```

## Error handling

- Unknown / destroyed output → `failed()`.
- Buffer wrong type (not shm) / wrong size / wrong stride → `failed()` (validated
  by `shm_buffer_ok`).
- Offscreen render or `copy_framebuffer`/`map_texture` error → `failed()`,
  capture dropped.
- Client destroys the frame before `ready` → drop it from `screencopy_pending`
  (frame resource dead; guarded by `is_alive()` before sending events).
- `screencopy_pending` is naturally bounded (xdpw holds ~1 in flight per stream);
  a destroyed-output sweep drops orphans.

## Edge cases

- **winit backend:** the manager is advertised, but winit has no
  `service_screencopy` call site, so a pending capture is never serviced → after
  binding, a capture should `failed()` promptly. Simplest: in `capture_output`,
  if `!self.is_session()` (winit), send `failed()` immediately. (Nested screen
  share is out of scope.)
- **Multiple outputs:** `capture_output` targets a specific `wl_output`; we
  capture exactly that one. Each monitor is its own xdpw source.
- **Lock screen active:** while `self.locked`, capture would leak the desktop
  behind the locker. Send `failed()` for any capture while `locked` (no screen
  share through a lock screen).
- **Output hotplug/removal mid-capture:** pending frames for a removed output are
  swept → `failed()`.
- **overlay_cursor:** true → include the cursor element in the captured render;
  false → exclude it.

## Config / IPC

- **No config** — advertising the global is harmless (only a capture client binds
  it), and per-capture safety (lock-screen/ winit `failed()`) is built in. A
  future allow/deny knob or a security_context gate can be added later.
- **No IPC.** (A "screen is being captured" indicator event is a natural
  interaction-feedback follow-up — deferred.)

## Testing

- **Pure unit test:** `shm_buffer_ok(buf_format, buf_w, buf_h, buf_stride,
  want_format, out_w, out_h) -> bool` — matching → true; wrong format / size /
  stride → false. (The validation logic, free of any Wayland/GL state.)
- **No integration test** — the capture path needs DRM + a GL renderer + xdpw + a
  consuming client; it is **session-gated**, verified by the user: with
  xdg-desktop-portal + xdpw installed, run `wf-recorder -o DP-1 out.mp4` (or OBS
  "Screen Capture (PipeWire)", or a Meet "Share screen") → the monitor's contents
  appear, bars included, cursor per the picker. Build + clippy + the existing
  suite stay green.
- The user needs **xdpw installed** to test (sub-project #4, but a prerequisite).

## Non-goals / future (other sub-projects)

- **#2:** dmabuf frame export (advertise `linux_dmabuf`, `ExportDma`/zero-copy).
- **#3:** `capture_output_region`, `copy_with_damage` + `damage` events, finer
  cursor handling.
- **#4:** NixOS xdg-desktop-portal + xdpw wiring + user docs.
- RemoteDesktop (input injection), toplevel/window capture sources, a
  capture-active indicator, a per-app capture allow/deny policy — all later.
