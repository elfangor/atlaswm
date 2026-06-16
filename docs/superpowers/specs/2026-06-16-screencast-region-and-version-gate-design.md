# Screen sharing #3 follow-up — version-gating + region capture — design

**Date:** 2026-06-16
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Screen sharing, Route A. Two **hardware-found** bugs in the
shipped screencopy (#1/#2/#3), surfaced by testing with `grim` and `wf-recorder`
in the real atlaswm session.

## Goal

Fix two real protocol/feature gaps so wlr-screencopy works with the tools the user
actually runs:

- **Bug A — version-gating:** advertise the **v3-only** frame events
  (`linux_dmabuf`, `buffer_done`) ONLY to clients that bound the manager at
  version ≥ 3. Today they're sent unconditionally; a v1 client (grim) receives
  `linux_dmabuf` (frame event opcode 5), which doesn't exist at v1 → "interface
  zwlr_screencopy_frame_v1 has no event 5" → protocol error → the client aborts.
- **Bug B — region capture:** implement `capture_output_region`. wf-recorder uses
  it for a WHOLE monitor (full rect, over shm); #3 scoped region out
  (`capture_output_region → failed()`) on the wrong assumption that region is
  never requested.

## Evidence (WAYLAND_DEBUG traces, real session)

- grim: `bind("zwlr_screencopy_manager_v1", 1, …)` then `capture_output(...)` →
  `interface 'zwlr_screencopy_frame_v1' has no event 5` (we sent the v3
  `linux_dmabuf` to a v1 frame).
- wf-recorder: `bind(…, 3, …)` then
  `capture_output_region(frame, 1, wl_output, 0, 0, 1920, 1080)` → our
  `failed()`. It binds `wl_shm` (not linux-dmabuf), i.e. shm region capture.

The real Meet/Discord/OBS path (xdg-desktop-portal-wlr) binds v3 and uses
`capture_output` (full output), so it is unaffected by both bugs — but grim
(screenshots) and wf-recorder (recording) are real tools the user uses.

## Background (current shipped code, `atlaswm/src/screencopy.rs`)

- `ScreencopyFrameData { output: Option<Output>, overlay_cursor: bool }`.
- `PendingScreencopy { frame, output, buffer, kind, overlay_cursor }`.
- `begin_screencopy(frame, overlay_cursor, output, data_init)`: resolves the
  output, sends `frame.buffer(Xrgb8888, w, h, w*4)`, then **unconditionally**
  `frame.linux_dmabuf(Xrgb8888, w, h)` + `frame.buffer_done()`.
- `CaptureOutputRegion` arm: inits the frame, immediately `failed()`.
- The `copy`/`copy_with_damage` handler validates a full-output buffer
  (shm/dmabuf) and parks.
- `service_screencopy` → `copy_one` → `copy_one_shm` (offscreen render →
  `copy_framebuffer(full_rect)` → readback → row-copy → `flags(YInvert)`) /
  `copy_one_dmabuf` (direct render into the client dmabuf, no YInvert).
- `frame.version()` is available (wayland `Resource`; the `Resource` trait is
  already imported).

## Design

### Bug A — version-gate the v3 events
In `begin_screencopy`, after `frame.buffer(...)`:
```rust
frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride as u32);
if frame.version() >= 3 {
    frame.linux_dmabuf(u32::from(Fourcc::Xrgb8888), w as u32, h as u32);
    frame.buffer_done();
}
```
At v1/v2 the client gets only `buffer` (correct: it copies immediately, no
`buffer_done`). At v3 the behavior is exactly as today.

### Bug B — region capture
Store the capture region on the frame and make both capture entry points produce
it:

- `ScreencopyFrameData` gains `region: Rectangle<i32, Buffer>` (Buffer coords;
  output scale is 1, so buffer = physical = logical here).
- `capture_output` → `region = Rectangle::from_loc_and_size((0, 0), (mode.w,
  mode.h))` (the whole output).
- `capture_output_region(x, y, w, h)` → `region = Rectangle::from_loc_and_size(
  (x, y), (w, h))`. If the region is empty or not fully within the output, send
  `failed()` (invalid request).
- Advertise the buffer at the **region** size: `frame.buffer(Xrgb8888,
  region.w, region.h, region.w*4)` (and the v3 `linux_dmabuf(Xrgb8888,
  region.w, region.h)` under the version gate).

`PendingScreencopy` gains `region: Rectangle<i32, Buffer>` (copied from the frame
data at `copy`).

**Validation (copy handler), against the REGION size (not the full output):**
- shm: `format == Xrgb8888 && shm_dims_ok(buf_w, buf_h, buf_stride, region.w,
  region.h)`.
- dmabuf: `dmabuf_dims_ok(buf_w, buf_h, fourcc, region.w, region.h)` **AND**
  `region == full output` — a dmabuf **sub-region** is rejected with `failed()`
  so the client falls back to shm (decided: nobody the user runs hits dmabuf +
  sub-region; full-output dmabuf — the xdpw case — keeps #2's zero-copy). The
  "region == full output" check: `region.loc == (0,0) && region.size == (mode.w,
  mode.h)`.

**Service:**
- `copy_one_shm`: render the full output to the offscreen (unchanged), then
  `copy_framebuffer(region_rect, Xrgb8888)` reads back just the region; the
  mapping is region-sized; row-copy `region.h` rows of `region.w*4` into the
  client buffer (honoring its stride). `flags(YInvert)` per `mapping.flipped()`,
  then `ready`. For `capture_output` (region == full output) this is identical to
  today's full readback.
- `copy_one_dmabuf`: unchanged. The copy-handler guard guarantees a dmabuf
  capture always has `region == full output`, so the existing direct render into
  the full-output-sized client dmabuf is correct (no region offset needed).

### Sub-region orientation note
For `region.y > 0`, the GL readback's bottom-up origin means `copy_framebuffer`'s
region y-coordinate may map to the mirrored row range; the `YInvert` flag covers
the whole-buffer flip but a partial-y sub-region could be vertically offset.
wf-recorder sends the full rect (`y == 0`), so the primary case is exact;
partial-y sub-regions are session-verified and a one-line offset fix if needed
(documented, not blocking).

## Error handling / edge cases

- v1/v2 client → only `buffer` advertised (Bug A).
- Region empty / outside the output → `failed()`.
- dmabuf + sub-region → `failed()` (client falls back to shm).
- All existing rejects unchanged (winit, locked, unresolved output, bad buffer,
  duplicate-park, `is_alive`).
- `capture_output` full-output behavior (shm + dmabuf) is unchanged — region just
  equals the whole output.

## Config / IPC

None new.

## Testing

- **Pure unit tests:** the existing `shm_dims_ok`/`dmabuf_dims_ok` already cover
  size/format validation (now called with region dims — same logic). Add a tiny
  pure helper `region_in_output(region, out_w, out_h) -> bool` (region non-empty
  and within bounds) + tests; and `is_full_output(region, out_w, out_h) -> bool`
  (the dmabuf full-vs-sub check) + tests.
- **Session-gated** (the real proof, now testable): `grim -o <out> out.png`
  (v1, `capture_output`) produces a correct screenshot — this also finally
  exercises the shm readback end-to-end; `wf-recorder -f out.mp4` (v3,
  `capture_output_region`, shm) records the monitor; an xdpw screen-share
  (OBS/Meet) still works. Build + clippy + suite green.

## Non-goals / future

- dmabuf + sub-region (offscreen + blit) — deferred (unused; falls back to shm).
- `copy_with_damage` damage events — still out (optimization).
- Partial-y sub-region orientation polish — noted above.
