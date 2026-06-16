# Screencopy version-gating + region capture — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix two hardware-found screencopy bugs — (A) only send the v3-only frame events to v3 clients, and (B) implement `capture_output_region` — so grim (v1, full), wf-recorder (v3, region/shm), and xdpw (v3, full) all work.

**Architecture:** All in `atlaswm/src/screencopy.rs`. (A) gate `linux_dmabuf`+`buffer_done` behind `frame.version() >= 3`. (B) store a capture `region` on the frame (`capture_output` = full output, `capture_output_region` = given rect), advertise + validate at region size, and have the shm service path read back the sub-rect via `copy_framebuffer(region)`; a dmabuf capture is restricted to the full output (sub-region dmabuf → `failed()` → shm fallback).

**Tech Stack:** Rust, Smithay 0.7 (`Resource::version`, `Rectangle::from_loc_and_size`, `ExportMem::copy_framebuffer` with a sub-rect). Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER `cargo fmt`.

**Commit trailer (every commit):**
```
Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
```
**Per-task gate (all green before commit):** `nix develop -c cargo build` + `… clippy --workspace --all-targets` + `… test --workspace`. Commit DIRECTLY to `master`.

**Spec:** `docs/superpowers/specs/2026-06-16-screencast-region-and-version-gate-design.md`.

**Current shipped code (`atlaswm/src/screencopy.rs`):**
- Imports include `use smithay::utils::{Buffer as BufferCoord, Rectangle, Size};` and `use smithay::reexports::wayland_server::{… Resource …};` (Resource is in scope).
- `ScreencopyFrameData { output: Option<Output>, overlay_cursor: bool }`.
- `PendingScreencopy { frame, output, buffer, kind, overlay_cursor }`.
- `begin_screencopy(&mut self, frame, overlay_cursor: bool, output: WlOutput, data_init)` — advertises `frame.buffer(Xrgb8888, w, h, w*4)` then unconditionally `frame.linux_dmabuf(u32::from(Fourcc::Xrgb8888), w, h)` + `frame.buffer_done()`.
- Manager arms: `CaptureOutput { frame, overlay_cursor, output }` → `begin_screencopy(frame, overlay_cursor != 0, output, data_init)`; `CaptureOutputRegion { frame, overlay_cursor, output, .. }` → init frame + `failed()`.
- `copy`/`copy_with_damage` handler validates against the full output size, parks `PendingScreencopy`.
- `copy_one_shm` (offscreen full render → `copy_framebuffer(Rectangle::from_size(size))` → readback → row-copy → `flags(YInvert)`) / `copy_one_dmabuf` (direct render).

---

### Task 1: Pure region helpers

**Files:** Modify `atlaswm/src/screencopy.rs`.

- [ ] **Step 1: Add the helpers** after the existing `dmabuf_dims_ok` function:

```rust
/// Whether a requested capture region is non-empty and fully within the output.
pub fn region_in_output(region: Rectangle<i32, BufferCoord>, out_w: i32, out_h: i32) -> bool {
    region.size.w > 0
        && region.size.h > 0
        && region.loc.x >= 0
        && region.loc.y >= 0
        && region.loc.x + region.size.w <= out_w
        && region.loc.y + region.size.h <= out_h
}

/// Whether the region covers the entire output (the only region a dmabuf capture
/// supports — a sub-region dmabuf falls back to shm).
pub fn is_full_output(region: Rectangle<i32, BufferCoord>, out_w: i32, out_h: i32) -> bool {
    region.loc.x == 0 && region.loc.y == 0 && region.size.w == out_w && region.size.h == out_h
}
```

- [ ] **Step 2: Add tests** inside the existing `#[cfg(test)] mod tests { … }`:

```rust
    #[test]
    fn region_within_output_ok() {
        let r = Rectangle::from_loc_and_size((100, 50), (200, 100));
        assert!(region_in_output(r, 1920, 1080));
    }

    #[test]
    fn full_region_ok() {
        let r = Rectangle::from_loc_and_size((0, 0), (1920, 1080));
        assert!(region_in_output(r, 1920, 1080));
        assert!(is_full_output(r, 1920, 1080));
    }

    #[test]
    fn region_out_of_bounds_rejected() {
        assert!(!region_in_output(Rectangle::from_loc_and_size((0, 0), (2000, 1080)), 1920, 1080));
        assert!(!region_in_output(Rectangle::from_loc_and_size((-1, 0), (100, 100)), 1920, 1080));
        assert!(!region_in_output(Rectangle::from_loc_and_size((1900, 0), (100, 100)), 1920, 1080));
    }

    #[test]
    fn empty_region_rejected() {
        assert!(!region_in_output(Rectangle::from_loc_and_size((0, 0), (0, 1080)), 1920, 1080));
        assert!(!region_in_output(Rectangle::from_loc_and_size((0, 0), (1920, 0)), 1920, 1080));
    }

    #[test]
    fn sub_region_is_not_full_output() {
        assert!(!is_full_output(Rectangle::from_loc_and_size((10, 0), (1910, 1080)), 1920, 1080));
        assert!(!is_full_output(Rectangle::from_loc_and_size((0, 0), (1280, 720)), 1920, 1080));
    }
```

- [ ] **Step 3:** `nix develop -c cargo test --workspace region_in_output region full_region empty_region sub_region` → the new tests PASS (run `nix develop -c cargo test --workspace region` to catch them all).

- [ ] **Step 4: Gate** — build + clippy + test --workspace. EXPECTED: `region_in_output`/`is_full_output` unused until Task 3 → `dead_code` warnings on them are expected; do not suppress. Nothing else new.

- [ ] **Step 5: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "feat: pure region_in_output + is_full_output helpers

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 2: Version-gate the v3-only frame events (Bug A)

**Files:** Modify `atlaswm/src/screencopy.rs`.

**Context:** This alone fixes grim (binds v1, uses `capture_output`): a v1 client must only receive `buffer` (events `linux_dmabuf`=5 / `buffer_done`=6 are v3-only and crash a v1 client). `frame.version()` returns the negotiated version (`Resource::version`, already in scope).

- [ ] **Step 1:** In `begin_screencopy`, replace the advertise block (currently):
```rust
        // Advertise a single shm format equal to the readback format.
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride as u32);
        // Also offer a dmabuf … (#2)
        frame.linux_dmabuf(u32::from(Fourcc::Xrgb8888), w as u32, h as u32);
        frame.buffer_done();
```
with:
```rust
        // shm buffer (event 0) is valid at every version.
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride as u32);
        // linux_dmabuf (event 5) + buffer_done (event 6) are v3-only — sending
        // them to a v1/v2 client (e.g. grim binds v1) is a protocol error
        // ("no event 5"). Gate on the negotiated frame version.
        if frame.version() >= 3 {
            frame.linux_dmabuf(u32::from(Fourcc::Xrgb8888), w as u32, h as u32);
            frame.buffer_done();
        }
```
(Match the exact comment lines in the current file when locating the block; the key change is wrapping the last two calls in `if frame.version() >= 3 { … }`.)

- [ ] **Step 2: Gate** — build + clippy + test --workspace, all clean.

- [ ] **Step 3: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "fix: version-gate screencopy linux_dmabuf + buffer_done (v3-only events)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 3: Region capture end-to-end (Bug B)

**Files:** Modify `atlaswm/src/screencopy.rs`.

**Context:** Store a `region` on the frame; `capture_output` → full output, `capture_output_region` → given rect. Advertise + validate at region size; shm reads back the sub-rect; dmabuf is full-output-only. This is cohesive (protocol + service together) so region capture is never left half-working.

- [ ] **Step 1: Add `region` to `ScreencopyFrameData` and `PendingScreencopy`:**
```rust
pub struct ScreencopyFrameData {
    pub output: Option<Output>,
    pub overlay_cursor: bool,
    pub region: Rectangle<i32, BufferCoord>,
}
```
```rust
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub output: Output,
    pub buffer: WlBuffer,
    pub kind: CaptureKind,
    pub overlay_cursor: bool,
    pub region: Rectangle<i32, BufferCoord>,
}
```

- [ ] **Step 2: Rewrite `begin_screencopy`** to take a region request and compute/validate the region (this supersedes Task 2's version of the function — the version-gate is retained):
```rust
    pub fn begin_screencopy(
        &mut self,
        frame: New<ZwlrScreencopyFrameV1>,
        overlay_cursor: bool,
        output: smithay::reexports::wayland_server::protocol::wl_output::WlOutput,
        region_req: Option<Rectangle<i32, BufferCoord>>,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let resolved = Output::from_resource(&output);
        // Region defaults to the whole output (capture_output); a region request
        // (capture_output_region) overrides it. Needs the mode for the full case;
        // if there's no mode we still init the frame, then fail below.
        let full = resolved
            .as_ref()
            .and_then(|o| o.current_mode())
            .map(|m| Rectangle::from_loc_and_size((0, 0), (m.size.w, m.size.h)))
            .unwrap_or_else(|| Rectangle::from_loc_and_size((0, 0), (0, 0)));
        let region = region_req.unwrap_or(full);
        let frame = data_init.init(
            frame,
            ScreencopyFrameData { output: resolved.clone(), overlay_cursor, region },
        );
        let Some(out) = resolved else {
            frame.failed();
            return;
        };
        if !self.is_session() || self.locked {
            frame.failed();
            return;
        }
        let Some(mode) = out.current_mode() else {
            frame.failed();
            return;
        };
        if !region_in_output(region, mode.size.w, mode.size.h) {
            frame.failed();
            return;
        }
        let (w, h) = (region.size.w, region.size.h);
        let stride = w * 4;
        // shm buffer (event 0) — every version. Advertise at the REGION size.
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride as u32);
        // linux_dmabuf (5) + buffer_done (6) are v3-only.
        if frame.version() >= 3 {
            frame.linux_dmabuf(u32::from(Fourcc::Xrgb8888), w as u32, h as u32);
            frame.buffer_done();
        }
    }
```

- [ ] **Step 3: Update the manager arms.** `CaptureOutput`:
```rust
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                state.begin_screencopy(frame, overlay_cursor != 0, output, None, data_init);
            }
```
`CaptureOutputRegion` (no longer an immediate `failed()`):
```rust
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => {
                let region = Rectangle::from_loc_and_size((x, y), (width, height));
                state.begin_screencopy(frame, overlay_cursor != 0, output, Some(region), data_init);
            }
```

- [ ] **Step 4: Validate against the region in the `copy`/`copy_with_damage` handler.** Replace the handler's validation+park body with (the guards before it — `data.output` resolve, mode, is_session/locked — stay as they are; change the per-kind validation to use `data.region` and add the dmabuf full-output guard, and store `region` in the push):
```rust
                // Validate by buffer kind, against the capture REGION size.
                let region = data.region;
                let kind = match buffer_type(&buffer) {
                    Some(BufferType::Dma) => {
                        // dmabuf only for a full-output capture; a sub-region
                        // dmabuf falls back to shm.
                        if !is_full_output(region, mode.size.w, mode.size.h) {
                            resource.failed();
                            return;
                        }
                        let valid = smithay::wayland::dmabuf::get_dmabuf(&buffer)
                            .map(|d| {
                                dmabuf_dims_ok(
                                    d.width() as i32,
                                    d.height() as i32,
                                    d.format().code,
                                    region.size.w,
                                    region.size.h,
                                )
                            })
                            .unwrap_or(false);
                        if !valid {
                            resource.failed();
                            return;
                        }
                        CaptureKind::Dmabuf
                    }
                    Some(BufferType::Shm) => {
                        let valid = smithay::wayland::shm::with_buffer_contents(
                            &buffer,
                            |_ptr, _len, spec| {
                                spec.format == wl_shm::Format::Xrgb8888
                                    && shm_dims_ok(
                                        spec.width,
                                        spec.height,
                                        spec.stride,
                                        region.size.w,
                                        region.size.h,
                                    )
                            },
                        )
                        .unwrap_or(false);
                        if !valid {
                            resource.failed();
                            return;
                        }
                        CaptureKind::Shm
                    }
                    _ => {
                        resource.failed();
                        return;
                    }
                };
                if state.screencopy_pending.iter().any(|p| p.frame == *resource) {
                    resource.failed();
                    return;
                }
                state.screencopy_pending.push(PendingScreencopy {
                    frame: resource.clone(),
                    output: out,
                    buffer,
                    kind,
                    overlay_cursor: data.overlay_cursor,
                    region,
                });
```
> NOTE: the `copy` handler already has `let Some(out) = data.output.clone()`, `let Some(mode) = out.current_mode()`, and the `!is_session()||locked` guards before this block — keep them. `mode` is in scope for the `is_full_output`/`shm_dims_ok` calls above.

- [ ] **Step 5: Make `copy_one_shm` read back the region.** Replace `copy_one_shm` with (renders the FULL output to the offscreen, then `copy_framebuffer(p.region)` reads only the sub-rect; row-copy uses the region dims):
```rust
fn copy_one_shm(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    let mode = output.current_mode().ok_or("output has no mode")?;
    let full_size: Size<i32, BufferCoord> = Size::from((mode.size.w, mode.size.h));
    let fourcc = Fourcc::Xrgb8888;
    let region = p.region;
    let (rw, rh) = (region.size.w, region.size.h);

    // Offscreen target sized to the FULL output; render the full frame, then
    // read back only the requested region.
    let mut texture: GlesTexture = renderer
        .create_buffer(fourcc, full_size)
        .map_err(|e| format!("create_buffer: {e}"))?;
    let flipped;
    let mapping;
    {
        let mut fb = renderer.bind(&mut texture).map_err(|e| format!("bind: {e}"))?;
        let mut dt = OutputDamageTracker::from_output(output);
        dt.render_output(renderer, &mut fb, 0, elements, [0.0, 0.0, 0.0, 1.0])
            .map_err(|e| format!("render_output: {e:?}"))?;
        let m = renderer
            .copy_framebuffer(&fb, region, fourcc)
            .map_err(|e| format!("copy_framebuffer: {e}"))?;
        flipped = smithay::backend::renderer::TextureMapping::flipped(&m);
        mapping = m;
    }
    let pixels = renderer
        .map_texture(&mapping)
        .map_err(|e| format!("map_texture: {e}"))?;

    // Copy the region into the client's (region-sized) shm buffer, honoring stride.
    let src_stride = (rw * 4) as usize;
    let copied = smithay::wayland::shm::with_buffer_contents_mut(&p.buffer, |ptr, len, spec| {
        let dst_stride = spec.stride as usize;
        let base = spec.offset as usize;
        // SAFETY: `ptr`/`len` describe the shm pool mapping for this buffer.
        let dst = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        for row in 0..rh as usize {
            let s = row * src_stride;
            let d = base + row * dst_stride;
            if s + src_stride > pixels.len() || d + src_stride > dst.len() {
                return false;
            }
            dst[d..d + src_stride].copy_from_slice(&pixels[s..s + src_stride]);
        }
        true
    })
    .map_err(|e| format!("shm access: {e}"))?;
    if !copied {
        return Err("buffer too small for copy".into());
    }

    if flipped {
        p.frame.flags(zwlr_screencopy_frame_v1::Flags::YInvert);
    }
    let (hi, lo, nsec) = monotonic_now();
    p.frame.ready(hi, lo, nsec);
    Ok(())
}
```
(`copy_one_dmabuf` is UNCHANGED — the copy handler guarantees a dmabuf capture has `region == full output`, so the direct full-output render into the client dmabuf is correct.)

- [ ] **Step 6: Gate** — build + clippy + test --workspace, ALL clean (no warnings — the Task 1 helpers are now used; `region` fields are read in `copy_one_shm`/the copy handler). `frame.version()` and the region are exercised.

- [ ] **Step 7: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "feat: screencopy capture_output_region (shm sub-rect; dmabuf full-output only)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 4: Document it (CLAUDE.md)

**Files:** Modify `CLAUDE.md`.

- [ ] **Step 1:** Add a concise shipped note in the house style near the screen-sharing #3 paragraph: two hardware-found fixes — (A) **version-gating** the v3-only frame events (`linux_dmabuf`/`buffer_done`) behind `frame.version()>=3` (grim binds v1 → "no event 5" → was crashing v1 clients); (B) **region capture** — implemented `capture_output_region` (wf-recorder uses it even for a full monitor, over shm; #3 wrongly deferred it). Store a `region` on the frame (`capture_output` = full output, `capture_output_region` = given rect), advertise/validate at region size; shm reads the sub-rect via `copy_framebuffer(region)`, dmabuf is full-output-only (sub-region dmabuf → `failed()` → shm fallback). Note these were **found by real hardware testing** (grim/wf-recorder WAYLAND_DEBUG traces) and that the xdpw (v3/`capture_output`) path was already unaffected. New pure helpers `region_in_output`/`is_full_output` (tested). Reference `…/2026-06-16-screencast-region-and-version-gate*`. **Session-gated:** `grim` screenshot + `wf-recorder` recording both work.

- [ ] **Step 2: Commit**
```bash
git add CLAUDE.md
git commit -m "docs: record screencopy version-gating + region capture fixes

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final review

After all tasks, dispatch a whole-feature review (spec compliance + correctness), focusing on:
- **Bug A:** `linux_dmabuf`+`buffer_done` only when `version >= 3`; a v1 client gets only `buffer`. `capture_output` v3 behavior unchanged.
- **Bug B:** region stored + advertised/validated at region size; `capture_output` → full output (behavior identical to before — region = whole output, `copy_framebuffer(full rect)`); `capture_output_region` → sub-rect readback; dmabuf restricted to full output (sub-region → `failed()`).
- **Slice/region safety:** `region_in_output` rejects empty/out-of-bounds; `copy_framebuffer(region)` reads a valid sub-rect of the full-output offscreen; row-copy bounds-checked with region dims.
- **No regression:** `copy_one_dmabuf` unchanged + only ever sees full-output regions; the shm full-output path equals the prior behavior when region == full output.
- Build + clippy + `cargo test --workspace` green; new tests = the 5 region helper tests.

Then report completion — **session-gated, now testable**: `grim -o <out> /tmp/s.png` (proves v1 + capture_output + shm readback), `wf-recorder -f /tmp/v.mp4` (proves v3 + region + shm), and an xdpw screen-share (OBS/Meet) still works. The user reboots/relogins into the new build first (a stale compositor was the earlier red herring — confirm `wayland-info` lists `zwlr_screencopy_manager_v1`).
```
