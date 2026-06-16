# Screen sharing #2 — wlr-screencopy dmabuf zero-copy — design

**Date:** 2026-06-16
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Screen sharing, Route A (wlr-screencopy + xdg-desktop-portal-wlr).
Sub-project **#2 of 4** — the perf upgrade over #1's shm CPU readback.

1. wlr-screencopy output capture (shm) — SHIPPED (#1, session-test-pending).
2. **dmabuf zero-copy path** ← THIS SPEC.
3. cursor-exclusion / region / damage polish.
4. NixOS portal wiring + docs.

## Goal

Let xdg-desktop-portal-wlr capture into a **dmabuf** (GPU buffer) instead of shm:
render the output's elements **directly into the client's dmabuf** (GPU→GPU, no
`glReadPixels`), eliminating the per-frame CPU readback of #1. Keep #1's shm path
as the universal fallback — the client (xdpw) chooses shm or dmabuf per its
capabilities.

## Background

- #1 (shipped) hand-wires `zwlr_screencopy_v1` v3: `capture_output` advertises an
  `Xrgb8888` shm buffer + `buffer_done`; `copy` validates + parks a
  `PendingScreencopy { frame, output, buffer }`; the DRM render path's
  `screencopy::service_screencopy` → `copy_one` renders the output's `elements`
  into an offscreen `GlesTexture` and reads them back via `ExportMem` into the shm
  buffer (`y_invert` flag set, since GL readback is bottom-up).
- wlr-screencopy v3 has a frame event `linux_dmabuf(format: u32 fourcc, width,
  height)` advertising a dmabuf format the compositor can fill, sent alongside the
  shm `buffer` event before `buffer_done`. The client may then `copy` a
  dmabuf-backed `wl_buffer`.
- atlaswm already advertises **`linux-dmabuf` v4 with render-node feedback**, so
  the client allocates dmabufs (with modifiers) through that global; the
  screencopy event only carries the fourcc.
- Smithay 0.7 APIs (verified):
  - `smithay::wayland::dmabuf::get_dmabuf(&wl_buffer) -> Result<&Dmabuf, _>`.
  - `smithay::backend::renderer::buffer_type(&wl_buffer) -> Option<BufferType>`
    (`Dmabuf` / `Shm` / `Memory`).
  - `GlesRenderer: Bind<Dmabuf>` — bind a `Dmabuf` as a render target.
  - `OutputDamageTracker::render_output(...) -> RenderOutputResult { sync:
    SyncPoint, .. }`.
  - The `Renderer` can wait on a `SyncPoint` before the buffer is consumed.
  - `ImportDma::dmabuf_formats() -> FormatSet` (the renderer's dmabuf formats).
  - `Dmabuf` is `Clone` (Arc-backed); `Dmabuf::{width(), height(), format()}`.

## Scope (this sub-project)

- Advertise the `linux_dmabuf` frame event (Xrgb8888) alongside shm.
- Accept + service a dmabuf-backed client buffer by rendering directly into it.
- Keep the shm path (#1) as the fallback, unchanged in behavior.
- Single GPU only (one `GlesRenderer`) — a dmabuf from another node fails import →
  `failed()` (the box is one RTX 3080).
- No multi-format / multi-modifier menu — advertise the single `Xrgb8888` fourcc
  (matches shm). Modifier negotiation is the `linux-dmabuf` global's job.

## Architecture

### 1. Advertise (capture_output)
In `begin_screencopy`, after the shm `buffer(Xrgb8888, w, h, w*4)` event and
before `buffer_done()`, also send:
```
frame.linux_dmabuf(Fourcc::Xrgb8888 as u32, w as u32, h as u32);
```
Send the dmabuf event only if `Xrgb8888` is in the renderer's renderable dmabuf
formats (it universally is; guard defensively so we never advertise a format we
can't bind). The shm `buffer` event is always sent (fallback). `buffer_done`
closes the advertisement.

### 2. Branch at copy
`PendingScreencopy` gains `kind: CaptureKind` where
```rust
pub enum CaptureKind { Shm, Dmabuf }
```
In the `copy`/`copy_with_damage` handler, dispatch on `buffer_type(&buffer)`:
- `Some(BufferType::Dmabuf)` → `get_dmabuf(&buffer)`; validate with a pure
  `dmabuf_dims_ok(buf_w, buf_h, buf_fourcc, out_w, out_h)` (size == output,
  fourcc == Xrgb8888). OK → park `kind: Dmabuf`; else `failed()`.
- `Some(BufferType::Shm)` → the existing shm validation (`shm_dims_ok` + format);
  OK → park `kind: Shm`; else `failed()`.
- `None`/other → `failed()`.
The duplicate-park guard, winit/locked guard, and unresolved-output guard from #1
apply to both.

### 3. Service (copy_one split by kind)
`copy_one` branches on `p.kind`, sharing the element render:
- **Dmabuf:**
  ```
  let mut dmabuf = get_dmabuf(&p.buffer)?.clone();
  let mut fb = renderer.bind(&mut dmabuf)?;
  let res = OutputDamageTracker::from_output(output)
      .render_output(renderer, &mut fb, 0, elements, [0,0,0,1])?;
  renderer.wait(&res.sync)?;     // GPU done before the client reads it
  // NO y_invert — a direct render is upright.
  p.frame.ready(hi, lo, nsec);
  ```
- **Shm:** unchanged from #1 (offscreen `GlesTexture` → `copy_framebuffer`
  readback → row-copy honoring stride → `flags(YInvert)` → `ready`).

The `render_output(... elements ...)` call is identical in both; only the bind
target and the post-step (readback+flip vs sync) differ.

### y_invert divergence (the one new behavior)
The shm path sends `flags(YInvert)` (GL `glReadPixels` is bottom-up). The dmabuf
path renders directly into the target in scanout orientation, so it sends **no**
`YInvert`. If a dmabuf capture appears vertically flipped on hardware, this flag
is the single knob to flip — a hardware-verify item.

## Data flow

```
xdpw allocates a dmabuf (via linux-dmabuf v4) → copy(dmabuf wl_buffer)
  → atlaswm parks Dmabuf capture
  → on render: bind client dmabuf, render_output(elements) into it, wait(sync)
  → ready  → xdpw imports the dmabuf into its pipewire stream (zero copy)
```

## Error handling

- `get_dmabuf` Err / `bind(dmabuf)` Err (wrong node / unsupported modifier) →
  `copy_one` returns Err → `service_screencopy` sends `failed()`; the client may
  retry with shm.
- `dmabuf_dims_ok` fail → `failed()` at copy.
- `render_output` / `wait` Err → `failed()`.
- All #1 reject paths (winit, locked, region, unresolved output, dead frame)
  unchanged.

## Edge cases

- Client picks shm even though dmabuf was offered → the #1 shm path runs
  (unchanged).
- Mixed: different frames choosing different kinds → each `PendingScreencopy`
  carries its own `kind`; serviced independently.
- A dmabuf from another GPU → `bind` fails → `failed()` (single-GPU box).
- Renderer can't render Xrgb8888 to a dmabuf (shouldn't happen) → the advertise
  guard skips the `linux_dmabuf` event, so the client only sees shm.

## Config / IPC

None new (same as #1).

## Testing

- **Pure unit test:** `dmabuf_dims_ok(buf_w, buf_h, buf_fourcc, out_w, out_h)` —
  matching → true; wrong size / wrong fourcc → false. (Mirror of `shm_dims_ok`.)
- **No integration test** — the dmabuf path needs DRM + a GL renderer + xdpw
  *choosing* dmabuf + a consumer; **session-gated**, verified by the user: with
  xdpw installed, OBS "Screen Capture (PipeWire)" / a Meet share → the monitor
  appears (xdpw typically negotiates dmabuf on a GPU); confirm correct
  orientation (the y_invert divergence) and lower CPU than #1's readback. Build +
  clippy + the existing suite stay green.

## Non-goals / future

- **#3:** `overlay_cursor` exclusion, `capture_output_region`, `copy_with_damage`
  damage events.
- **#4:** NixOS xdg-desktop-portal + xdpw wiring + user docs.
- Multi-format / explicit-modifier advertisement, multi-GPU import, direct
  scanout — later / separate.
- Caching the shm offscreen texture across frames (a #1 perf note) — independent.
