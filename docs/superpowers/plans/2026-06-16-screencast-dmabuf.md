# Screen sharing #2 — wlr-screencopy dmabuf zero-copy — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let xdg-desktop-portal-wlr capture into a dmabuf — render the output's elements directly into the client's dmabuf (GPU→GPU, no `glReadPixels`), with #1's shm path as the fallback.

**Architecture:** Advertise the `linux_dmabuf` frame event (Xrgb8888) alongside shm in `capture_output`. Tag each parked capture `CaptureKind::{Shm, Dmabuf}` at `copy` time (branch on `buffer_type`). In the render path, `copy_one` dispatches by kind: dmabuf binds the client's dmabuf as the render target, renders into it, waits on the render sync point, sends `ready` (no `y_invert`); shm is unchanged from #1.

**Tech Stack:** Rust, Smithay 0.7 (`get_dmabuf`, `buffer_type`/`BufferType`, `GlesRenderer: Bind<Dmabuf>`, `Renderer::wait`, `RenderOutputResult.sync`). All in the existing `atlaswm/src/screencopy.rs`. Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER `cargo fmt`.

**Commit trailer (every commit):**
```
Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
```
**Per-task gate (all green before commit):** `nix develop -c cargo build` + `… clippy --workspace --all-targets` + `… test --workspace`. Commit DIRECTLY to `master`.

**Spec:** `docs/superpowers/specs/2026-06-16-screencast-dmabuf-design.md`.

**Context — the shipped #1 code (`atlaswm/src/screencopy.rs`):** has `ScreencopyFrameData { output: Option<Output> }`, `PendingScreencopy { frame, output, buffer }`, `begin_screencopy` (advertises shm `buffer` + `buffer_done`), the frame `Copy`/`CopyWithDamage` handler (validates shm, parks), `service_screencopy` → `copy_one` (offscreen render + `ExportMem` readback + row-copy + `flags(YInvert)` + `ready`). This plan extends those.

**Verified APIs:** `smithay::wayland::dmabuf::get_dmabuf(&WlBuffer) -> Result<&Dmabuf,_>`; `smithay::backend::renderer::{buffer_type, BufferType}` (`Dmabuf`/`Shm`/`Memory`); `GlesRenderer: Bind<Dmabuf>`; `Renderer::wait(&mut self, &SyncPoint) -> Result<(),_>` (renderer/mod.rs:346); `OutputDamageTracker::render_output(...) -> RenderOutputResult { sync: SyncPoint (owned), damage: Option<&'a …>, .. }`; `Dmabuf` is `Clone`, with `.width()`/`.height()`/`.format()` (the latter → a drm `Format { code: Fourcc, modifier }`). `u32::from(Fourcc::Xrgb8888)` gives the fourcc code.

---

### Task 1: `CaptureKind` enum + pure `dmabuf_dims_ok` helper

**Files:**
- Modify: `atlaswm/src/screencopy.rs`

- [ ] **Step 1: Add the enum + helper + tests.** In `atlaswm/src/screencopy.rs`, immediately AFTER the `shm_dims_ok` function (currently ends at line 50), add:

```rust
/// Which buffer kind a parked capture targets — decided at `copy` time from
/// `buffer_type`, dispatched in `copy_one`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureKind {
    Shm,
    Dmabuf,
}

/// Whether a client's dmabuf matches the advertised capture: exact output size
/// and the advertised `Xrgb8888` fourcc.
pub fn dmabuf_dims_ok(buf_w: i32, buf_h: i32, buf_fourcc: Fourcc, out_w: i32, out_h: i32) -> bool {
    out_w > 0 && out_h > 0 && buf_w == out_w && buf_h == out_h && buf_fourcc == Fourcc::Xrgb8888
}
```

Then in the existing `#[cfg(test)] mod tests { … }` (at the bottom of the file), add:

```rust
    #[test]
    fn dmabuf_matching_ok() {
        assert!(dmabuf_dims_ok(1920, 1080, Fourcc::Xrgb8888, 1920, 1080));
    }

    #[test]
    fn dmabuf_wrong_format_rejected() {
        assert!(!dmabuf_dims_ok(1920, 1080, Fourcc::Argb8888, 1920, 1080));
    }

    #[test]
    fn dmabuf_wrong_size_rejected() {
        assert!(!dmabuf_dims_ok(1280, 1080, Fourcc::Xrgb8888, 1920, 1080));
        assert!(!dmabuf_dims_ok(1920, 720, Fourcc::Xrgb8888, 1920, 1080));
    }
```

(`Fourcc` is already imported at the top of the file. The `tests` module has `use super::*;`, so `Fourcc`/`dmabuf_dims_ok` resolve.)

- [ ] **Step 2: Run the new tests** — `nix develop -c cargo test --workspace dmabuf_` → the 3 `dmabuf_*` tests PASS.

- [ ] **Step 3: Gate** — build + clippy + test --workspace. EXPECTED interim warnings: `CaptureKind` and `dmabuf_dims_ok` are unused until Task 2 → `dead_code` warnings on them are EXPECTED; do NOT suppress or wire early. Nothing else new.

- [ ] **Step 4: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "feat: CaptureKind enum + pure dmabuf_dims_ok helper

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 2: Advertise dmabuf + branch `copy` by buffer kind

**Files:**
- Modify: `atlaswm/src/screencopy.rs`

- [ ] **Step 1: Extend the renderer-module import.** Change the existing line
```rust
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
```
to
```rust
use smithay::backend::renderer::{buffer_type, Bind, BufferType, ExportMem, Offscreen};
```

- [ ] **Step 2: Add the `kind` field to `PendingScreencopy`.** Change the struct to:
```rust
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub output: Output,
    pub buffer: WlBuffer,
    pub kind: CaptureKind,
}
```

- [ ] **Step 3: Advertise dmabuf in `begin_screencopy`.** In `begin_screencopy`, between the `frame.buffer(...)` line and the `frame.buffer_done();` line, insert:
```rust
        // Also offer a dmabuf of the same format (zero-copy path, #2). Xrgb8888
        // is the linux-dmabuf baseline this renderer already advertises to
        // clients, so the client can allocate it and we can bind it; if a
        // specific dmabuf bind fails at copy time we `failed()` (the client
        // falls back to shm).
        frame.linux_dmabuf(u32::from(Fourcc::Xrgb8888), w as u32, h as u32);
```

- [ ] **Step 4: Restructure the frame `Copy`/`CopyWithDamage` handler to branch by buffer kind.** Replace the ENTIRE existing arm body — from `zwlr_screencopy_frame_v1::Request::Copy { buffer }` through the closing of the `state.screencopy_pending.push(...)` block — with:

```rust
            zwlr_screencopy_frame_v1::Request::Copy { buffer }
            | zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => {
                // Output must have resolved + still be capturable.
                let Some(out) = data.output.clone() else {
                    resource.failed();
                    return;
                };
                let Some(mode) = out.current_mode() else {
                    resource.failed();
                    return;
                };
                if !state.is_session() || state.locked {
                    resource.failed();
                    return;
                }
                // Validate by buffer kind: dmabuf (zero-copy) or shm (fallback).
                let kind = match buffer_type(&buffer) {
                    Some(BufferType::Dmabuf) => {
                        let valid = smithay::wayland::dmabuf::get_dmabuf(&buffer)
                            .map(|d| {
                                dmabuf_dims_ok(
                                    d.width() as i32,
                                    d.height() as i32,
                                    d.format().code,
                                    mode.size.w,
                                    mode.size.h,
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
                                        mode.size.w,
                                        mode.size.h,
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
                });
            }
```

> VERIFY while implementing: `Dmabuf::width()`/`height()` return types (cast to `i32` as written; adjust the cast if they are already `i32`) and that `Dmabuf::format()` returns a struct with a `.code: Fourcc` field (drm `Format`). If `.format()` yields the `Fourcc` directly, drop `.code`. Adapt minimally, explain.

- [ ] **Step 5: Gate** — build + clippy + test --workspace. After this task `CaptureKind`/`dmabuf_dims_ok` are USED (Task 1 warnings gone). EXPECTED interim: `PendingScreencopy.kind` is written but not READ until Task 3 → a `dead_code`/unused warning on the field is expected; do NOT remove it. No other new warnings.

- [ ] **Step 6: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "feat: advertise screencopy dmabuf; branch copy by buffer kind

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 3: dmabuf service path in `copy_one`

**Files:**
- Modify: `atlaswm/src/screencopy.rs`

**Context:** `copy_one` currently does the shm offscreen-readback unconditionally. Split it by `p.kind`: keep the shm body as-is (renamed), add the dmabuf body (bind the client dmabuf, render directly, wait on the sync point, `ready` with no `YInvert`).

- [ ] **Step 1: Add the `Renderer` trait import** (needed for `renderer.wait`). Change
```rust
use smithay::backend::renderer::{buffer_type, Bind, BufferType, ExportMem, Offscreen};
```
to
```rust
use smithay::backend::renderer::{buffer_type, Bind, BufferType, ExportMem, Offscreen, Renderer};
```

- [ ] **Step 2: Replace the `copy_one` function** (the whole `fn copy_one(...) -> Result<(), String> { … }`, currently lines ~233-297) with a dispatcher + two bodies:

```rust
fn copy_one(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    match p.kind {
        CaptureKind::Shm => copy_one_shm(renderer, output, elements, p),
        CaptureKind::Dmabuf => copy_one_dmabuf(renderer, output, elements, p),
    }
}

/// Zero-copy: render the composited `elements` directly into the client's
/// dmabuf, wait for the GPU, then `ready`. No `YInvert` — a direct render is
/// upright (unlike the shm `glReadPixels` path).
fn copy_one_dmabuf(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    // Own the dmabuf for the duration of the render+wait (Arc-cheap clone).
    let mut dmabuf = smithay::wayland::dmabuf::get_dmabuf(&p.buffer)
        .map_err(|e| format!("get_dmabuf: {e:?}"))?
        .clone();
    // Render into it; extract the owned SyncPoint before the framebuffer/tracker
    // borrows end.
    let sync = {
        let mut fb = renderer
            .bind(&mut dmabuf)
            .map_err(|e| format!("bind dmabuf: {e}"))?;
        let mut dt = OutputDamageTracker::from_output(output);
        dt.render_output(renderer, &mut fb, 0, elements, [0.0, 0.0, 0.0, 1.0])
            .map_err(|e| format!("render_output: {e:?}"))?
            .sync
    };
    // The client reads the dmabuf after `ready`; make sure the GPU is done.
    renderer.wait(&sync).map_err(|e| format!("wait: {e}"))?;
    let (hi, lo, nsec) = monotonic_now();
    p.frame.ready(hi, lo, nsec);
    Ok(())
}

/// Fallback: render into an offscreen texture, read it back via ExportMem into
/// the client's shm buffer (with `YInvert`, since GL readback is bottom-up).
fn copy_one_shm(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    let mode = output.current_mode().ok_or("output has no mode")?;
    let (w, h) = (mode.size.w, mode.size.h);
    let size: Size<i32, BufferCoord> = Size::from((w, h));
    let fourcc = Fourcc::Xrgb8888;

    // Offscreen target + render the composited elements into it. Annotate the
    // target as GlesTexture: GlesRenderer impls Offscreen/Bind for several
    // targets, so inference otherwise defaults to `()`.
    let mut texture: GlesTexture = renderer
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

> NOTE: `copy_one_shm` is the verbatim body of the old `copy_one` (only the name changed). `copy_one_dmabuf` is new. The `?.sync` on `render_output` moves the owned `SyncPoint` out of the temporary `RenderOutputResult` (whose only borrow is its `damage` field) before the `fb`/`dt` borrows end — this compiles because `SyncPoint` is owned. If the borrow checker objects, bind the result to a local and read `.sync` from it inside the block, returning the moved `SyncPoint`.

- [ ] **Step 3: Gate** — build + clippy + test --workspace, ALL clean (no warnings — `kind` is now read in `copy_one`). The dmabuf render path is display-gated; nothing new to unit-test (the 3 `dmabuf_dims_ok` tests from Task 1 cover the pure logic).

- [ ] **Step 4: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "feat: zero-copy screencopy dmabuf service (render into client dmabuf)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 4: Document it shipped (CLAUDE.md)

**Files:**
- Modify: `CLAUDE.md`

- [ ] **Step 1:** Add a concise shipped note in the house style near the screen-sharing #1 paragraph: what shipped (the dmabuf zero-copy path — advertise `linux_dmabuf(Xrgb8888)` alongside shm; `CaptureKind::{Shm,Dmabuf}` chosen at `copy` via `buffer_type`; `copy_one_dmabuf` binds the client dmabuf as the render target, renders the elements straight in, `Renderer::wait`s the sync point, `ready` with NO `y_invert` — the one new behavior vs shm's flip; shm path unchanged as fallback), the safety (a dmabuf bind/import failure → `failed()` → client falls back to shm; single-GPU box), the pure `dmabuf_dims_ok` test, that it's screen-sharing **#2 of 4** (next: #3 cursor/region/damage, #4 NixOS wiring), and that it's **session-gated** (xdpw must *choose* dmabuf — usual on a GPU; verify orientation + lower CPU than #1). Reference `…/2026-06-16-screencast-dmabuf*`.

- [ ] **Step 2: Commit**
```bash
git add CLAUDE.md
git commit -m "docs: record screen sharing #2 (dmabuf zero-copy) shipped in CLAUDE.md

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final review

After all tasks, dispatch a whole-feature review (spec compliance + correctness), focusing on:
- **Shm fallback unchanged:** `copy_one_shm` is byte-identical to the old `copy_one`; a client that picks shm behaves exactly as #1. A client with no dmabuf support still works.
- **Dmabuf correctness:** the client dmabuf is owned across render+wait; the `SyncPoint` is waited before `ready` (no read-before-render-done); no `YInvert` on the dmabuf path (orientation — the one hardware-verify item); `failed()` on get_dmabuf/bind/render/wait error so the client can fall back.
- **No double-ready / lifecycle:** unchanged from #1 (one terminal event per frame; duplicate-park guard; `is_alive` check).
- **Advertise consistency:** `linux_dmabuf(Xrgb8888)` is sent only inside `begin_screencopy` (a real-session, unlocked, resolved-output capture), after the shm `buffer`, before `buffer_done`.
- Build + clippy + `cargo test --workspace` green; new tests = the 3 `dmabuf_dims_ok`.

Then report completion — **session-gated**: with xdpw installed, a screen share (OBS PipeWire / Meet) should negotiate **dmabuf** on the GPU; confirm the capture is correct (esp. orientation — the no-`y_invert` path) and CPU is lower than #1's readback. If a dmabuf capture is vertically flipped, the fix is to send `Flags::YInvert` on the dmabuf path too (one line).
