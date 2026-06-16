# Screen sharing #1 — wlr-screencopy output capture (shm) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement `zwlr_screencopy_v1` (v3, shm, full-output) so xdg-desktop-portal-wlr can capture a monitor and feed it to pipewire → Meet/Discord/OBS screen share works.

**Architecture:** Hand-wire the two screencopy globals (Smithay has no helper) using its already-bundled `wayland-protocols-wlr` bindings. `capture_output` advertises an shm buffer + `buffer_done`; `copy` validates the client buffer and parks a `PendingScreencopy`; the DRM render path, right after compositing an output, re-renders that output's element list into an offscreen `GlesTexture` and reads it back via `ExportMem` into the client buffer, then sends `ready`. `failed()` on winit / lock-screen / region / bad buffer.

**Tech Stack:** Rust, Smithay 0.7 (`GlesRenderer`, `ExportMem`, `Offscreen`, `OutputDamageTracker`), `wayland-protocols-wlr` (re-exported by Smithay — no new dep). Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER run `cargo fmt`.

**Commit trailer (every commit):**
```
Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
```

**Per-task gate (run before each commit, all green):**
```
nix develop -c cargo build
nix develop -c cargo clippy --workspace --all-targets
nix develop -c cargo test --workspace
```
Commit DIRECTLY to `master` (the user's standing rule — never a branch).

**Spec:** `docs/superpowers/specs/2026-06-16-screencast-wlr-screencopy-design.md`.

**One refinement vs the spec (deliberate):** the spec said "cursor honored via `overlay_cursor`". To keep #1 simple and robust, #1 captures the **composited frame as-is** (reusing the elements the normal path just rendered — the cursor appears exactly as on the monitor). The `overlay_cursor` flag is stored but not yet used to *exclude* the cursor; precise honoring (re-render without the cursor when `overlay_cursor=false`) moves to sub-project **#3** (cursor polish). xdpw embeds the cursor by default, so the common case is covered.

**Reference API locations** (Smithay 0.7 registry: `/home/elfangor/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/smithay-0.7.0`):
- `src/backend/renderer/mod.rs`: `Offscreen::create_buffer`, `Bind::bind`, `ExportMem::{copy_framebuffer, map_texture}`, `TextureMapping::flipped`.
- `src/backend/renderer/damage/mod.rs:316`: `OutputDamageTracker::render_output(renderer, &mut fb, age, &[E], clear)`.
- `src/wayland/shm/mod.rs:279`: `with_buffer_contents_mut(buf, |ptr,len,BufferData|…)`; `BufferData { offset, width, height, stride, format }`.
- wlr-screencopy bindings: `smithay::reexports::wayland_protocols_wlr::screencopy::v1::server::{zwlr_screencopy_manager_v1, zwlr_screencopy_frame_v1}`.
- Hand-wired-global pattern to mirror: `atlaswm/src/system_bell.rs`.

---

### Task 1: Module + pure `shm_dims_ok` helper

**Files:**
- Create: `atlaswm/src/screencopy.rs`
- Modify: `atlaswm/src/main.rs` (add `mod screencopy;`)

- [ ] **Step 1: Create `atlaswm/src/screencopy.rs` with the pure helper + tests**

```rust
//! wlr-screencopy-unstable-v1 (shm, full-output): lets a wlroots-style
//! screencast client (xdg-desktop-portal-wlr) capture a monitor. Smithay 0.7
//! has no helper, so the two globals are hand-wired here (the pattern
//! `system_bell.rs` uses). Frames are serviced in the DRM render path.

/// Whether a client's shm buffer geometry matches the advertised capture
/// (the output's full size). Stride may be padded (>=). Format equality is
/// checked separately by the caller against the advertised wl_shm format.
pub fn shm_dims_ok(buf_w: i32, buf_h: i32, buf_stride: i32, out_w: i32, out_h: i32) -> bool {
    out_w > 0 && out_h > 0 && buf_w == out_w && buf_h == out_h && buf_stride >= out_w * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_buffer_ok() {
        assert!(shm_dims_ok(1920, 1080, 1920 * 4, 1920, 1080));
    }

    #[test]
    fn padded_stride_ok() {
        assert!(shm_dims_ok(1920, 1080, 1920 * 4 + 64, 1920, 1080));
    }

    #[test]
    fn wrong_size_rejected() {
        assert!(!shm_dims_ok(1280, 1080, 1280 * 4, 1920, 1080));
        assert!(!shm_dims_ok(1920, 720, 1920 * 4, 1920, 1080));
    }

    #[test]
    fn short_stride_rejected() {
        assert!(!shm_dims_ok(1920, 1080, 1920 * 4 - 4, 1920, 1080));
    }

    #[test]
    fn zero_output_rejected() {
        assert!(!shm_dims_ok(0, 0, 0, 0, 0));
    }
}
```

- [ ] **Step 2: Register the module** — in `atlaswm/src/main.rs`, add `mod screencopy;` among the `mod` declarations (alphabetical: after `mod resize;`/before `mod state;` — match the existing ordering).

- [ ] **Step 3: Run the tests** — `nix develop -c cargo test --workspace shm_dims_ok` → the 5 tests PASS.

- [ ] **Step 4: Gate** — build + clippy + test --workspace. NOTE: `shm_dims_ok` is unused until Task 2 → an **expected** `dead_code` warning until then; do not suppress or wire it early. Everything else clean.

- [ ] **Step 5: Commit**
```bash
git add atlaswm/src/screencopy.rs atlaswm/src/main.rs
git commit -m "feat: screencopy module + pure shm_dims_ok helper

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 2: Protocol globals + Dispatch (advertise, park pending)

**Files:**
- Modify: `atlaswm/src/screencopy.rs` (state types, `init`, GlobalDispatch + Dispatch for manager + frame)
- Modify: `atlaswm/src/state.rs` (`screencopy_pending` field + init; call `screencopy::init`)

**Context:** After this task the protocol is live and a capture advertises + accepts a buffer, but is not yet serviced (no `ready` until Task 3). `Output::from_resource(&wl_output)` resolves the output (used in `session_lock.rs` already). `self.is_session()` is true on DRM, false on winit. `self.locked` is the lock state. The manager global version is **3**.

- [ ] **Step 1: Add imports + state types at the top of `atlaswm/src/screencopy.rs`** (below the module doc-comment, above the helper):

```rust
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::reexports::wayland_protocols_wlr::screencopy::v1::server::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};

use crate::AtlasState;

/// Per-frame resource data: which output to capture. `Option` because a
/// capture for an unresolvable wl_output still must init the new_id, then
/// `failed()`. (`overlay_cursor` is intentionally NOT stored in #1 — the
/// composited frame already includes the cursor; #3 adds exclusion.)
pub struct ScreencopyFrameData {
    pub output: Option<Output>,
}

/// A capture awaiting service: the client has called `copy` with a valid
/// buffer; the next render of `output` fills it and sends `ready`. Only
/// created when the output resolved (so `output` is concrete here).
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub output: Output,
    pub buffer: WlBuffer,
}

/// Create + advertise the manager global (version 3). No per-session state.
pub fn init(dh: &DisplayHandle) {
    dh.create_global::<AtlasState, ZwlrScreencopyManagerV1, ()>(3, ());
}
```

- [ ] **Step 2: Add the manager GlobalDispatch + Dispatch** (append to `screencopy.rs`):

```rust
impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for AtlasState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for AtlasState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                // overlay_cursor ignored in #1 (composited frame includes the
                // cursor); #3 wires exclusion.
                let _ = overlay_cursor;
                state.begin_screencopy(frame, output, data_init);
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                output,
                ..
            } => {
                // Region capture is sub-project #3: init the frame (a new_id
                // must be initialized) with the resolved output, then fail it.
                let frame = data_init.init(
                    frame,
                    ScreencopyFrameData { output: Output::from_resource(&output) },
                );
                frame.failed();
            }
            zwlr_screencopy_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}
```

- [ ] **Step 3: Add `begin_screencopy` on `AtlasState`** — put this in `screencopy.rs` as an `impl AtlasState { … }` block:

```rust
impl AtlasState {
    /// Handle `capture_output`: resolve the output, init the frame, and either
    /// advertise the shm buffer (+ buffer_done) or fail it (unresolved output /
    /// winit / locked / no mode). `ScreencopyFrameData.output` is `Option`, so
    /// the new_id is always initialized and we never need a dummy Output.
    pub fn begin_screencopy(
        &mut self,
        frame: New<ZwlrScreencopyFrameV1>,
        output: smithay::reexports::wayland_server::protocol::wl_output::WlOutput,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let resolved = Output::from_resource(&output);
        let frame = data_init.init(frame, ScreencopyFrameData { output: resolved.clone() });
        // Reject: unresolved output, nested winit (no service path → would hang
        // xdpw), or a locked session (best-effort; see spec edge cases).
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
        let (w, h) = (mode.size.w, mode.size.h);
        let stride = w * 4;
        // Advertise a single shm format equal to the readback format.
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride as u32);
        frame.buffer_done();
    }
}
```

- [ ] **Step 4: Add the frame Dispatch** (append to `screencopy.rs`):

```rust
impl Dispatch<ZwlrScreencopyFrameV1, ScreencopyFrameData> for AtlasState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &ScreencopyFrameData,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer }
            | zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => {
                // Output must have resolved + still be capturable, and the shm
                // buffer must match the output geometry/format.
                let Some(out) = data.output.clone() else {
                    resource.failed();
                    return;
                };
                let ok = out
                    .current_mode()
                    .map(|m| {
                        smithay::wayland::shm::with_buffer_contents(&buffer, |_ptr, _len, spec| {
                            spec.format == wl_shm::Format::Xrgb8888
                                && shm_dims_ok(spec.width, spec.height, spec.stride, m.size.w, m.size.h)
                        })
                        .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !ok || !state.is_session() || state.locked {
                    resource.failed();
                    return;
                }
                state.screencopy_pending.push(PendingScreencopy {
                    frame: resource.clone(),
                    output: out,
                    buffer,
                });
            }
            zwlr_screencopy_frame_v1::Request::Destroy => {
                state.screencopy_pending.retain(|p| p.frame != *resource);
            }
            _ => {}
        }
    }
}
```

- [ ] **Step 5: Add the `screencopy_pending` field to `AtlasState`** — in `atlaswm/src/state.rs`, in `pub struct AtlasState`, add (near the other Vec fields):

```rust
    /// wlr-screencopy captures awaiting the next render of their output.
    /// Serviced + drained in the DRM render path. See `crate::screencopy`.
    pub screencopy_pending: Vec<crate::screencopy::PendingScreencopy>,
```

- [ ] **Step 6: Initialize it + advertise the global in `AtlasState::new`** — in the `AtlasState { … }` construction add `screencopy_pending: Vec::new(),`. Then, where other globals/handlers are set up in `AtlasState::new` (next to `crate::system_bell::init(&dh)` if present, else after the display handle exists), add:

```rust
        crate::screencopy::init(&dh);
```
(Use the same `DisplayHandle` variable the surrounding code uses — likely `dh` or `self.display_handle`/`display.handle()`. Match the local name.)

- [ ] **Step 7: Gate** — build + clippy + test --workspace. Expected interim warnings: `PendingScreencopy.buffer`/`.overlay_cursor`/`.output`/`.frame` may read as partly-unused until Task 3 services them (`frame`/`output`/`buffer` are read in Task 3). If clippy flags genuinely-unused fields, note them — they are resolved in Task 3; do NOT delete them. `shm_dims_ok` is now used (Task 1's warning is gone).

- [ ] **Step 8: Commit**
```bash
git add atlaswm/src/screencopy.rs atlaswm/src/state.rs
git commit -m "feat: advertise wlr-screencopy; advertise buffer + park copy requests

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 3: Render-path service (the offscreen readback → ready)

**Files:**
- Modify: `atlaswm/src/screencopy.rs` (`service_screencopy` + a monotonic-time helper)
- Modify: `atlaswm/src/backend/drm/mod.rs` (call `service_screencopy` after `render_frame`)

**Context (the high-risk task — verify signatures against the cited Smithay source as you go and adapt minimally, explaining any change):** `device.renderer` is a concrete `GlesRenderer`. The just-built `elements: Vec<LayerElement>` (= `RelocateRenderElement<ZoomedElement>`, which implement `RenderElement<GlesRenderer>`) are still in scope after `surface.compositor.render_frame(&mut device.renderer, &elements, …)`. `output` is a local clone. `state.screencopy_pending` is a field DISJOINT from `state.backend` (the renderer lives under `state.backend`), so both can be borrowed at once — the same field-disjoint pattern `render_surface` already uses for `state.space`/`state.tab_strips`.

- [ ] **Step 1: Add `service_screencopy` + the time helper to `screencopy.rs`**

Add these imports to the top `use` block:
```rust
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::utils::{Buffer as BufferCoord, Rectangle, Size};
```

Append:
```rust
/// CLOCK_MONOTONIC now, split for `zwlr_screencopy_frame_v1.ready`.
fn monotonic_now() -> (u32, u32, u32) {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime with a valid clock id + our stack timespec.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    let secs = ts.tv_sec as u64;
    (((secs >> 32) as u32), (secs as u32), ts.tv_nsec as u32)
}

/// Service every parked capture whose output is `output`: re-render the
/// just-composited `elements` into an offscreen, read back via ExportMem into
/// the client's shm buffer, send flags + ready. Drains serviced frames.
/// `pending` is `&mut state.screencopy_pending` (disjoint from the renderer).
pub fn service_screencopy(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    pending: &mut Vec<PendingScreencopy>,
) {
    // Take only the frames for THIS output; leave others parked. Compare by
    // connector name (Output doesn't guarantee PartialEq across the codebase;
    // name is the stable key used elsewhere, e.g. lock_surface_for).
    let out_name = output.name();
    let mut i = 0;
    while i < pending.len() {
        if pending[i].output.name() != out_name {
            i += 1;
            continue;
        }
        let p = pending.remove(i);
        if !p.frame.is_alive() {
            continue;
        }
        match copy_one(renderer, output, elements, &p) {
            Ok(()) => {}
            Err(e) => {
                tracing::warn!("screencopy capture failed: {e}");
                p.frame.failed();
            }
        }
    }
}

fn copy_one(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    let mode = output.current_mode().ok_or("output has no mode")?;
    let (w, h) = (mode.size.w, mode.size.h);
    let size: Size<i32, BufferCoord> = Size::from((w, h));
    let fourcc = Fourcc::Xrgb8888;

    // Offscreen target + render the composited elements into it.
    let mut texture = renderer
        .create_buffer(fourcc, size)
        .map_err(|e| format!("create_buffer: {e}"))?;
    let flipped;
    let mapping;
    {
        let mut fb = renderer.bind(&mut texture).map_err(|e| format!("bind: {e}"))?;
        let mut dt = OutputDamageTracker::from_output(output);
        dt.render_output(renderer, &mut fb, 0, elements, [0.0, 0.0, 0.0, 1.0])
            .map_err(|e| format!("render_output: {e:?}"))?;
        let m = renderer
            .copy_framebuffer(&fb, Rectangle::from_size(size), fourcc)
            .map_err(|e| format!("copy_framebuffer: {e}"))?;
        flipped = smithay::backend::renderer::TextureMapping::flipped(&m);
        mapping = m;
    }
    let pixels = renderer
        .map_texture(&mapping)
        .map_err(|e| format!("map_texture: {e}"))?;

    // Copy into the client's shm buffer, honoring its stride.
    let src_stride = (w * 4) as usize;
    let copied = smithay::wayland::shm::with_buffer_contents_mut(&p.buffer, |ptr, len, spec| {
        let dst_stride = spec.stride as usize;
        let base = spec.offset as usize;
        // SAFETY: `ptr`/`len` describe the shm pool mapping for this buffer.
        let dst = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        for row in 0..h as usize {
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

> VERIFY while implementing (cite paths above): (a) `OutputDamageTracker::from_output` exists (else use `OutputDamageTracker::new(size_physical, scale, transform)` from the output's mode/scale/transform); (b) `render_output`'s arg order is `(renderer, &mut framebuffer, age, &[E], clear)`; (c) `create_buffer`/`bind`/`copy_framebuffer`/`map_texture` signatures match; (d) `TextureMapping::flipped` is the trait method (import the `TextureMapping` trait or call as shown). If a signature differs, adapt minimally and note it — do NOT change the algorithm (offscreen render → ExportMem readback → row-copy with y_invert flag).

- [ ] **Step 2: Make `LayerElement` reachable** — confirm `crate::winit::LayerElement` is `pub` (it is used as the return type of `output_elements`). If it is `pub(crate)` or private, make it `pub`/`pub(crate)` so `screencopy.rs` can name it. (Match its existing visibility; widen only if needed.)

- [ ] **Step 3: Call `service_screencopy` from the DRM render path** — in `atlaswm/src/backend/drm/mod.rs`, in `render_surface`, immediately AFTER the `match surface.compositor.render_frame(...) { … }` block (around line 1048, before the frame-callback loop), add:

```rust
    // wlr-screencopy: fill any parked captures for THIS output from the frame
    // we just composited. `state.screencopy_pending` is field-disjoint from
    // `state.backend` (which roots `device.renderer`), so both borrow at once
    // (same pattern as state.space/tab_strips above). `elements` and `output`
    // are locals still in scope.
    crate::screencopy::service_screencopy(
        &mut device.renderer,
        &output,
        &elements,
        &mut state.screencopy_pending,
    );
    let _ = state.display_handle.flush_clients();
```

> IF the borrow checker rejects `&mut device.renderer` + `&mut state.screencopy_pending` together: hoist the list out first with `let mut taken = std::mem::take(&mut state.screencopy_pending);` BEFORE the `state.backend.as_mut()` borrow, service `&mut taken`, then append the leftovers back after the borrow ends (`state.screencopy_pending.append(&mut taken);` — note `service_screencopy` only drains this-output frames, so other-output frames remain in `taken`). Explain whichever path you take.

- [ ] **Step 4: Gate** — build + clippy + test --workspace, ALL clean (no warnings; the `PendingScreencopy` fields are now all read). The render path is display-gated so there is nothing new to unit-test here.

- [ ] **Step 5: Commit**
```bash
git add atlaswm/src/screencopy.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat: service wlr-screencopy via offscreen render + ExportMem readback

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 4: Document it shipped (CLAUDE.md)

**Files:**
- Modify: `CLAUDE.md`

- [ ] **Step 1:** Add a concise shipped note in the house style near the gaming/screen-share area: what shipped (wlr-screencopy v3, shm, full-output; xdpw rides it), the architecture (hand-wired globals via Smithay's bundled wayland-protocols-wlr — no new dep; park `copy` → service in the DRM render path by re-rendering the output's elements to an offscreen + `ExportMem` readback into the client shm buffer; `y_invert` flag; `failed()` on winit/lock/region/bad-buffer), the refinement (composited-frame capture, `overlay_cursor` exclusion deferred to #3), that it's **session-gated** (needs xdpw + a consumer; test with `wf-recorder`/OBS/Meet), the pure `shm_dims_ok` test, and that this is screen-sharing **#1 of 4** (next: #2 dmabuf, #3 cursor/region/damage, #4 NixOS portal wiring). Reference `…/2026-06-16-screencast-wlr-screencopy*`.

- [ ] **Step 2: Commit**
```bash
git add CLAUDE.md
git commit -m "docs: record screen sharing #1 (wlr-screencopy shm) shipped in CLAUDE.md

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final review

After all tasks, dispatch a whole-feature review (spec compliance + correctness), focusing on:
- The common/disabled path is untouched: with no screencast client bound, `service_screencopy` sees an empty `screencopy_pending` and returns immediately every frame (the per-frame cost is one `Vec::is_empty`-equivalent loop that does nothing). Confirm no render regression.
- `failed()` is sent on every reject path (winit, locked, unknown output, bad buffer, render/readback error) so xdpw never hangs.
- No panic path (the no-output capture case must `failed()`).
- Buffer copy honors stride and bounds-checks (no OOB write into the shm pool).
- y_invert flag matches `TextureMapping::flipped`.
- Build + clippy + `cargo test --workspace` green; new tests = the 5 `shm_dims_ok`.

Then report completion — **session-gated**: the user installs xdpw (the nix snippet already provided), rebuilds, logs into atlaswm, and shares a monitor via OBS "Screen Capture (PipeWire)" / `wf-recorder` / a Meet "Share screen" → the monitor's contents (bars included) appear; the wofi chooser picks which monitor.
```
