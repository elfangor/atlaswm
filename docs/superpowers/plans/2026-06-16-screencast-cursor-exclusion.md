# Screen sharing #3 — wlr-screencopy cursor-exclusion — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Honor `overlay_cursor=false` — exclude the compositor cursor from a screencopy capture (both shm and dmabuf); `true` keeps it as today.

**Architecture:** Re-store the `overlay_cursor` flag on the parked frame (#1 dropped it). Split the already-separate `cursor_elements` from the content in the DRM render path and pass both to `service_screencopy`, which assembles the per-frame element list (`overlay_cursor ? cursor++content : content`) before calling the unchanged `copy_one`.

**Tech Stack:** Rust, Smithay 0.7. Two files: `atlaswm/src/screencopy.rs` + `atlaswm/src/backend/drm/mod.rs`. Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER `cargo fmt`.

**Commit trailer (every commit):**
```
Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
```
**Per-task gate (all green before commit):** `nix develop -c cargo build` + `… clippy --workspace --all-targets` + `… test --workspace`. Commit DIRECTLY to `master`.

**Spec:** `docs/superpowers/specs/2026-06-16-screencast-cursor-exclusion-design.md`.

**Context — current shipped state (`atlaswm/src/screencopy.rs`):**
- `ScreencopyFrameData { output: Option<Output> }`.
- `PendingScreencopy { frame, output, buffer, kind }`.
- `begin_screencopy(&mut self, frame: New<ZwlrScreencopyFrameV1>, output: WlOutput, data_init)` — advertises shm `buffer` + `linux_dmabuf` + `buffer_done`.
- Manager `CaptureOutput { frame, overlay_cursor, output }` arm: `let _ = overlay_cursor; state.begin_screencopy(frame, output, data_init);`. `CaptureOutputRegion { frame, output, .. }` arm: inits a frame then `failed()`.
- `copy` handler pushes `PendingScreencopy { frame, output, buffer, kind }`.
- `service_screencopy(renderer, output, elements: &[LayerElement], pending)` → per parked frame → `copy_one(renderer, output, elements, &p)`.
- DRM render path (`backend/drm/mod.rs::render_surface`, ~lines 1010-1060): builds content `elements` + a separate `cursor_elements`, combines them (`let elements = cursor_elements.into_iter().chain(elements).collect()`), `render_frame(&elements)`, then `service_screencopy(&mut device.renderer, &output, &elements, &mut state.screencopy_pending)`.

---

### Task 1: Store the `overlay_cursor` flag (behavior-neutral)

**Files:**
- Modify: `atlaswm/src/screencopy.rs`

After this task the flag is parsed + stored on the parked frame but not yet used by the render/service path, so capture behavior is unchanged (cursor still always included). No new tests (a stored bool); the gate is build/clippy/suite green.

- [ ] **Step 1: Add `overlay_cursor` to `ScreencopyFrameData`.** Change the struct to:
```rust
pub struct ScreencopyFrameData {
    pub output: Option<Output>,
    pub overlay_cursor: bool,
}
```

- [ ] **Step 2: Add `overlay_cursor` to `PendingScreencopy`.** Change the struct to:
```rust
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub output: Output,
    pub buffer: WlBuffer,
    pub kind: CaptureKind,
    pub overlay_cursor: bool,
}
```

- [ ] **Step 3: Thread it through `begin_screencopy`.** Change the signature + the `data_init.init`:
  - Signature: `pub fn begin_screencopy(&mut self, frame: New<ZwlrScreencopyFrameV1>, overlay_cursor: bool, output: smithay::reexports::wayland_server::protocol::wl_output::WlOutput, data_init: &mut DataInit<'_, Self>)`
  - The init line: `let frame = data_init.init(frame, ScreencopyFrameData { output: resolved.clone(), overlay_cursor });`

- [ ] **Step 4: Update the manager arms.** In `impl Dispatch<ZwlrScreencopyManagerV1, ()>`:
  - `CaptureOutput` arm → replace `let _ = overlay_cursor; state.begin_screencopy(frame, output, data_init);` with:
```rust
                state.begin_screencopy(frame, overlay_cursor != 0, output, data_init);
```
  - `CaptureOutputRegion` arm → bind `overlay_cursor` and store it in the init:
```rust
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                ..
            } => {
                // Region capture is out of scope (whole-output only); init the
                // frame (a new_id must be initialized), then fail it.
                let frame = data_init.init(
                    frame,
                    ScreencopyFrameData {
                        output: Output::from_resource(&output),
                        overlay_cursor: overlay_cursor != 0,
                    },
                );
                frame.failed();
            }
```

- [ ] **Step 5: Store it on the parked frame.** In the `copy`/`copy_with_damage` handler, add `overlay_cursor: data.overlay_cursor,` to the `PendingScreencopy { … }` push (alongside `frame`, `output`, `buffer`, `kind`).

- [ ] **Step 6: Gate.** build + clippy + test --workspace, ALL clean. (The new `overlay_cursor` is a `pub` field, so rustc/clippy won't flag it as unread even though the service path doesn't use it until Task 2. No expected warnings — if any appear, resolve them.)

- [ ] **Step 7: Commit**
```bash
git add atlaswm/src/screencopy.rs
git commit -m "feat: store screencopy overlay_cursor flag on the parked frame

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 2: Slice the cursor prefix per-frame

**Files:**
- Modify: `atlaswm/src/screencopy.rs` (`service_screencopy` signature + per-frame slice)
- Modify: `atlaswm/src/backend/drm/mod.rs` (pass the cursor count)

**Key constraint:** `LayerElement` is NOT `Clone` (`Rescale`/`RelocateRenderElement` derive only `Debug`). So we do NOT clone/recombine elements. The combined list is already built **cursor-first** (`cursor_elements ++ content`), so the cursor is a known prefix — pass the combined slice + `cursor_count` and SLICE off the prefix when `overlay_cursor=false`. `render_frame` stays exactly as today.

- [ ] **Step 1: New `service_screencopy` signature + per-frame slice.** Replace the whole `service_screencopy` function with:

```rust
/// Service every parked capture whose output is `output`. `elements` is the
/// composited list, built cursor-first (the first `cursor_count` are the cursor,
/// the rest content). Per frame, `overlay_cursor` selects the full slice (cursor
/// + content) or just the content tail — no clone (`LayerElement` isn't Clone).
/// `pending` is `&mut state.screencopy_pending` (disjoint from the renderer).
pub fn service_screencopy(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    cursor_count: usize,
    pending: &mut Vec<PendingScreencopy>,
) {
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
        // Honor the per-capture overlay_cursor: the cursor is the first
        // `cursor_count` elements (topmost). Drop them when not wanted. On a
        // non-pointed output `cursor_count == 0`, so both cases are the full
        // slice (no cursor there anyway).
        let frame_elements: &[crate::winit::LayerElement] = if p.overlay_cursor {
            elements
        } else {
            &elements[cursor_count..]
        };
        match copy_one(renderer, output, frame_elements, &p) {
            Ok(()) => {}
            Err(e) => {
                tracing::warn!("screencopy capture failed: {e}");
                p.frame.failed();
            }
        }
    }
}
```

(`copy_one`, `copy_one_shm`, `copy_one_dmabuf` are UNCHANGED — they take `elements: &[LayerElement]` and now receive the per-frame sub-slice.)

- [ ] **Step 2: Record `cursor_count` in the render path.** In `atlaswm/src/backend/drm/mod.rs::render_surface`, the current code is:
```rust
    // Cursor is topmost: prepend.
    let elements: Vec<LayerElement> = cursor_elements.into_iter().chain(elements).collect();
```
Insert a `cursor_count` capture BEFORE the chain consumes `cursor_elements` (the `let elements = …` line and `render_frame(&elements)` are otherwise UNCHANGED):
```rust
    // Cursor is topmost: prepend. Record how many cursor elements lead the
    // combined list so screencopy can slice them off for an overlay_cursor=false
    // capture (LayerElement isn't Clone, so we slice rather than recombine).
    let cursor_count = cursor_elements.len();
    let elements: Vec<LayerElement> = cursor_elements.into_iter().chain(elements).collect();
```

- [ ] **Step 3: Pass `cursor_count` to `service_screencopy`.** Replace the existing call:
```rust
    crate::screencopy::service_screencopy(
        &mut device.renderer,
        &output,
        &elements,
        &mut state.screencopy_pending,
    );
```
with:
```rust
    crate::screencopy::service_screencopy(
        &mut device.renderer,
        &output,
        &elements,
        cursor_count,
        &mut state.screencopy_pending,
    );
```
(`render_frame` still uses `&elements` — unchanged. `elements` is borrowed by the service call, not moved.)

- [ ] **Step 4: Gate.** build + clippy + test --workspace, ALL clean. (No new warnings — `overlay_cursor` is now read in `service_screencopy`. No clone introduced.)

- [ ] **Step 5: Commit**
```bash
git add atlaswm/src/screencopy.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat: screencopy honors overlay_cursor (slice cursor prefix on request)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

### Task 3: Document it shipped (CLAUDE.md)

**Files:**
- Modify: `CLAUDE.md`

- [ ] **Step 1:** Add a concise shipped note in the house style near the screen-sharing #2 paragraph: what shipped (cursor-exclusion — honor `overlay_cursor=false`/the portal hidden-cursor mode; re-stored the flag on the parked frame, split `cursor_elements` from content at the render→service handoff, `service_screencopy` assembles `overlay_cursor ? cursor++content : content` before `copy_one`, so both shm + dmabuf inherit it; `overlay_cursor=true` byte-identical to before; a non-pointed output has no cursor anyway), the **scope** (region capture + `copy_with_damage` damage events deliberately DROPPED — region isn't requested by the whole-output xdpw chooser; damage is an optimization clients work without), that it's screen-sharing **#3 of 4** (only #4 NixOS wiring/docs remains — the nix config is already applied), and that it's **session-gated** (verify the cursor disappears from a share when the app/portal sets cursor-hidden). Reference `…/2026-06-16-screencast-cursor-exclusion*`.

- [ ] **Step 2: Commit**
```bash
git add CLAUDE.md
git commit -m "docs: record screen sharing #3 (cursor-exclusion) shipped in CLAUDE.md

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final review

After all tasks, dispatch a whole-feature review (spec compliance + correctness), focusing on:
- **`overlay_cursor=true` byte-identical to before:** the full `elements` slice (cursor + content) is exactly the prior combined list; `render_frame(&elements)` is unchanged. Confirm no visual change to scanout and no change to a default (cursor-embedded) capture.
- **`overlay_cursor=false` excludes the cursor:** `&elements[cursor_count..]` (content tail) reaches `copy_one`.
- **Slice safety:** `cursor_count = cursor_elements.len()` and the combined list is `cursor ++ content`, so `cursor_count <= elements.len()` always → `&elements[cursor_count..]` never panics. On a non-pointed output `cursor_count == 0` → full slice (no cursor present anyway).
- **No clone introduced** (`LayerElement` isn't `Clone`); the render-path change is just recording `cursor_count` before the existing chain. `elements` is borrowed (not moved) by `service_screencopy`.
- **Both paths covered:** the slice is above `copy_one`, so shm and dmabuf both honor the flag with no per-path code.
- **No regression to the parked-frame lifecycle** (duplicate guard, is_alive, one terminal event).
- Build + clippy + `cargo test --workspace` green (test count unchanged — no new unit tests).

Then report completion — **session-gated**: with a screen share active, toggling the app/portal cursor mode to hidden removes the cursor from the shared frame; embedded keeps it.
