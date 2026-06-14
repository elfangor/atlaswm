# M5 Phase 1+2 — Backend abstraction + DRM bring-up Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run atlaswm as a standalone DRM/KMS compositor launched from a TTY — the backend abstraction (winit + DRM coexist) plus a minimal DRM backend that lights up the connected monitor(s) with the existing tiling, with libinput input and VT switching.

**Architecture:** A `Backend` enum `{ Winit, Drm }` replaces the concrete winit backend field; per-output state moves into `OutputState` (`output` + `Viewport`) held in `AtlasState.outputs: Vec<OutputState>` with an `active_output` index (winit = 1 output; DRM = one per connected connector, each showing the active plane at its own viewport — per-output *attachment* is Phase 3). The DRM backend is modeled directly on **Smithay 0.7's anvil `udev.rs`** (LibSeatSession + udev + libinput + GBM/EGL/`GlesRenderer` + `DrmOutputManager`/`DrmCompositor`, vblank-driven), simplified to single-GPU.

**Tech Stack:** Rust, Smithay 0.7 (`backend_drm` already in the flake's features), `libseat`/logind, libinput, GBM/EGL/GLES. `nix develop -c cargo …`.

**Spec:** `docs/superpowers/specs/2026-06-13-m5-drm-backend-design.md` §1, §3, §4.

---

## Plan shape (read first)

Two parts with very different natures:

- **Part A (Tasks 1–2): backend abstraction.** atlaswm-side restructure (`OutputState`/`outputs`/`Backend` enum). **Behavior-neutral, verified nested in winit** (N=1 output). Fully specified with code; this is the "Phase 1" content, now built knowing its DRM consumer.
- **Part B (Tasks 3–7): the DRM backend.** Heavy Smithay-framework integration (udev/libseat/DrmCompositor/GBM). This **cannot be unit-tested** and is **gated on the user's real hardware** (boot a TTY, run it). It is specified as **architecture + the anvil reference + incremental hardware gates**, NOT pre-written line-by-line — the implementer adapts **anvil's `udev.rs`** (Smithay 0.7) for the exact API calls. Each task ends at a concrete "you can see X on the monitor / in the log" checkpoint. This is the correct specification level for framework integration of this size (the same way the Phase 0 migration was contract+gate, not every-line); pretending to pre-write 600 lines of intricate, unverifiable Smithay DRM code would be worse than pointing at the canonical reference.

**Reference (cite in every Part B task):** anvil `udev.rs` at `https://github.com/Smithay/smithay/blob/v0.7.0/anvil/src/udev.rs` — the canonical Smithay 0.7 DRM backend. Also anvil `state.rs`/`drawing.rs`/`render.rs` for the render-element glue, and `cargo doc -p smithay` (`backend::drm`, `backend::udev`, `backend::session::libseat`, `backend::libinput`, `backend::allocator::gbm`).

**Key Smithay 0.7 types (from anvil):** `backend::session::libseat::LibSeatSession`, `backend::session::Session`/`SessionEvent`, `backend::udev::{UdevBackend, UdevEvent, primary_gpu, all_gpus}`, `backend::libinput::{LibinputInputBackend, LibinputSessionInterface}`, `backend::drm::{DrmDevice, DrmDeviceFd, DrmNode, DrmEvent}`, `backend::drm::output::{DrmOutput, DrmOutputManager}`, `backend::drm::compositor::{DrmCompositor, FrameFlags}`, `backend::drm::DrmScanner` (`backend::drm::scanner`), `backend::allocator::gbm::{GbmDevice, GbmAllocator, GbmBufferFlags}`, `backend::egl::{EGLDisplay, EGLContext}`, `backend::renderer::gles::GlesRenderer`. (anvil wraps the renderer in `GpuManager`/`MultiRenderer` for multi-GPU — **we simplify to a single `GlesRenderer`** bound to the primary GPU's GBM/EGL so the render-element types stay identical to the winit path; see Task 5 note. If the `DrmCompositor` trait bounds fight a bare `GlesRenderer`, fall back to anvil's single-node `GpuManager`.)

**Gate:** Part A: `nix develop -c cargo test --workspace` + clippy + nested smoke. Part B: `nix develop -c cargo build --workspace` + clippy + the per-task **manual hardware gate**. Baseline: 218 tests, clippy clean.

---

## Task 1: `OutputState` + `outputs: Vec` (Part A — nested-verifiable)

**Files:**
- Modify: `atlaswm/src/state.rs` (struct + fields + accessors; migrate the ~15 viewport / 2 output sites)
- Modify: `atlaswm/src/winit.rs` (push one `OutputState`)
- Modify: `atlaswm/src/input.rs`, `atlaswm/src/ipc.rs` (renamed view access)

The view currently lives in `AtlasState.viewport: Viewport` + `output: Option<Output>`. Move both into a per-output `OutputState`, held in a `Vec` with an active index. Winit pushes exactly one. **Behavior-neutral nested.**

- [ ] **Step 1: Define `OutputState` + replace the fields**

In `state.rs`, add the struct (near `Plane`):
```rust
/// One output (monitor): its Smithay `Output`, and the view (pan/zoom)
/// INTO whatever plane it shows. Output-owned viewport (M5). Phase 3 adds
/// `attached: PlaneId` + `global_pos`; the DRM backend keys its
/// per-output `DrmCompositor` by the output's name/crtc separately.
pub struct OutputState {
    pub output: Output,
    pub viewport: atlas_layout::Viewport,
}
```
Replace the fields `pub viewport: atlas_layout::Viewport` and `pub output: Option<Output>` with:
```rust
    /// All outputs (monitors). winit = exactly 1; DRM = one per connected
    /// connector. Non-empty after backend init.
    pub outputs: Vec<OutputState>,
    /// Index into `outputs` of the active output (keyboard focus / verb
    /// target). Always valid after init.
    pub active_output: usize,
```
In the constructor, replace the `viewport: …` and `output: None` initializers with `outputs: Vec::new(),` and `active_output: 0,`. (Backend init pushes the OutputState(s) before the event loop runs; nothing reads the view before then.)

- [ ] **Step 2: Add accessors**

```rust
    /// The active output (verb target / keyboard focus). Panics only if
    /// called before backend init populates `outputs` (invariant: never).
    pub fn active_output_state(&self) -> &OutputState {
        &self.outputs[self.active_output]
    }
    pub fn active_output_state_mut(&mut self) -> &mut OutputState {
        let i = self.active_output;
        &mut self.outputs[i]
    }
    /// The active output's view. Replaces the old `self.viewport` field.
    pub fn viewport(&self) -> &atlas_layout::Viewport {
        &self.active_output_state().viewport
    }
    pub fn viewport_mut(&mut self) -> &mut atlas_layout::Viewport {
        &mut self.active_output_state_mut().viewport
    }
```

- [ ] **Step 3: Migrate the call sites**

`grep -rn "self\.viewport\b\|state\.viewport\b\|self\.output\b\|state\.output\b" atlaswm/src/` and transform:
- read `self.viewport.X` → `self.viewport().X`; `state.viewport.X` → `state.viewport().X`
- mutate `self.viewport.X(..)` → `self.viewport_mut().X(..)` (pan, center_on, zoom_set, zoom_reset, zoom_ladder, zoom_fit, scroll_to, set_size)
- `self.output.clone()` (sync_layout, fullscreen) → `self.active_output_state().output.clone()`
- `ipc.rs viewport_json(&state.viewport)` → `viewport_json(state.viewport())`
The `scroll_to_focus()` helper: `self.viewport.scroll_to(rect)` → `self.viewport_mut().scroll_to(rect)`. (Note the borrow: it reads `self.active_layout()` then mutates `self.viewport_mut()` — capture the rect first into a local, then call `viewport_mut`, to avoid overlapping borrows.)

- [ ] **Step 4: winit pushes one `OutputState`**

In `winit.rs init_winit`, replace `state.output = Some(output.clone()); … state.viewport.set_size(size)` with:
```rust
    state.space.map_output(&output, (0, 0));
    state.outputs.push(crate::state::OutputState {
        output: output.clone(),
        viewport: atlas_layout::Viewport::new(atlas_layout::Size { w: mode.size.w, h: mode.size.h }),
    });
    state.active_output = 0;
```
The `Resized` handler: `state.viewport.set_size(..)` → `state.viewport_mut().set_size(..)` (active output is the winit one). The Redraw arm's `state.viewport.pan_point()/zoom()` → `state.viewport().…`.

- [ ] **Step 5: Build, clippy, nested smoke**

`nix develop -c cargo build -p atlaswm` (compiles), `nix develop -c cargo clippy --workspace --all-targets` (clean), `nix develop -c cargo test --workspace` (218 pass). Nested smoke (if runnable): tile/pan/zoom/focus behave as before. Behavior-neutral.

- [ ] **Step 6: Commit**
```bash
git add atlaswm/src/state.rs atlaswm/src/winit.rs atlaswm/src/input.rs atlaswm/src/ipc.rs
git commit -m "atlaswm: per-output OutputState + outputs Vec (multi-output state model)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: `Backend` enum (Part A — nested-verifiable)

**Files:**
- Modify: `atlaswm/src/state.rs` (the `backend` field → enum)
- Create: `atlaswm/src/backend/mod.rs` (the `Backend` enum) — or put the enum in `state.rs` if you prefer; a module anticipates the DRM backend module
- Modify: `atlaswm/src/winit.rs` (wrap/unwrap the winit variant)

`self.backend: Option<WinitGraphicsBackend<GlesRenderer>>` is winit-confined (only `winit.rs` uses it). Generalize to an enum so the DRM backend can coexist.

- [ ] **Step 1: Define the enum**

Create `atlaswm/src/backend/mod.rs`:
```rust
//! Backend abstraction: winit (nested dev) and DRM (real session) share
//! the compositor state; only graphics/presentation differs.
use smithay::backend::{renderer::gles::GlesRenderer, winit::WinitGraphicsBackend};

pub enum Backend {
    Winit(WinitGraphicsBackend<GlesRenderer>),
    // Drm(crate::backend::drm::DrmBackend) — added in Task 4.
}

impl Backend {
    /// The winit graphics backend, or panic (only valid in the winit path).
    pub fn winit_mut(&mut self) -> &mut WinitGraphicsBackend<GlesRenderer> {
        match self {
            Backend::Winit(b) => b,
        }
    }
}
```
Add `mod backend;` to `main.rs`. Change the field to `pub backend: Option<crate::backend::Backend>`.

- [ ] **Step 2: Wrap/unwrap in winit.rs**

`state.backend = Some(backend)` → `state.backend = Some(crate::backend::Backend::Winit(backend))`. The render-loop accesses `state.backend.as_mut().unwrap()` (`.window_size()`, `.bind()`, `.submit()`) → `state.backend.as_mut().unwrap().winit_mut()` (or `match` on it). Keep the renderer/framebuffer flow identical.

- [ ] **Step 3: Build, clippy, nested smoke + commit**

`nix develop -c cargo build -p atlaswm`; clippy; `cargo test --workspace`; nested smoke unchanged.
```bash
git add atlaswm/src/state.rs atlaswm/src/main.rs atlaswm/src/backend/mod.rs atlaswm/src/winit.rs
git commit -m "atlaswm: Backend enum (winit variant; DRM coexists next)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: Backend selection + DRM entry point (Part B begins)

**Files:**
- Modify: `atlaswm/src/main.rs` (choose backend at startup)
- Create: `atlaswm/src/backend/drm/mod.rs` (the DRM module; `init_drm` entry, stub first)
- Modify: `atlaswm/Cargo.toml` (add `libc`, `smithay-drm-extras` if anvil uses it; the smithay `backend_drm`/`backend_libinput`/`backend_session`/`backend_udev`/`backend_egl`/`renderer_gl`/`backend_gbm` features — verify which the flake/crate already enables)

- [ ] **Step 1: Decide the entry path**

`main.rs` currently calls `crate::winit::init_winit`. Select: if `--session`/`--tty` is passed OR there is no `WAYLAND_DISPLAY`/`DISPLAY` in env → `crate::backend::drm::init_drm(&mut event_loop, &mut data)?`; else winit. (anvil keys off a CLI arg; mirror that — a `--tty-udev`-style flag is fine.)

- [ ] **Step 2: Stub `init_drm`**

Create `atlaswm/src/backend/drm/mod.rs` with `pub fn init_drm(event_loop, data) -> Result<(), Box<dyn Error>>` that for now logs `"DRM backend: starting"` and returns `Ok(())` (Tasks 4–7 fill it). Confirm the feature flags compile (the smithay `backend_drm` feature is already in the flake; add `backend_udev`, `backend_libinput`, `backend_session`, `backend_egl`, `backend_gbm`, `renderer_gl` to the `features` list in `atlaswm/Cargo.toml` `[dependencies.smithay]` if not present — check `cargo doc -p smithay` / build errors).

- [ ] **Step 3: Gate** — `nix develop -c cargo build --workspace` compiles with the new features; `cargo run -- --session` from a normal shell logs "DRM backend: starting" and exits cleanly. Commit.
```bash
git add atlaswm/src/main.rs atlaswm/src/backend/drm/mod.rs atlaswm/Cargo.toml Cargo.lock
git commit -m "atlaswm: DRM backend entry point + feature flags (stub)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 4: DRM session + primary GPU + renderer (HARDWARE-GATED)

**Reference:** anvil `udev.rs` — the `UdevData` struct, `run_udev()` init through `device_added()`.

**Deliverable:** `init_drm` opens a libseat session, finds the primary GPU, opens it (DRM + GBM + EGL + `GlesRenderer`), inserts the udev + session event sources into calloop — and **logs the GPU node + connected connectors** without crashing. No pixels yet.

- [ ] **Step 1: Build the DRM backend struct + session** — `DrmBackend { session: LibSeatSession, primary_gpu: DrmNode, devices: HashMap<DrmNode, DeviceData> }` (simplified from anvil's `UdevData`; single-GPU so no `GpuManager` — store the GBM/EGL/renderer per device). `LibSeatSession::new()` → `(session, notifier)`; insert `notifier` into calloop (handler stub for now, Task 7 fills VT). Adapt anvil's session setup.
- [ ] **Step 2: udev + primary GPU** — `UdevBackend::new(session.seat())`; `primary_gpu(&session.seat())` → `DrmNode`. Insert the `UdevBackend` source (handler calls `device_added`/`device_changed`/`device_removed` — stub all but `device_added` for now). Adapt anvil.
- [ ] **Step 3: `device_added` opens the GPU** — `session.open(path, flags)` → fd → `DrmDevice::new(fd, true)`, `GbmDevice::new(fd)`, `EGLDisplay::new(gbm)`, `GlesRenderer` from an `EGLContext`. `GbmAllocator::new(gbm, RENDERING | SCANOUT)`. Insert the `DrmDevice` source (handler stub → Task 5's vblank). Store in `devices[node]`. **Single GlesRenderer**, not GpuManager (see the plan-shape note). Adapt anvil's `device_added`, dropping the multi-GPU `GpuManager`/`add_node` calls.
- [ ] **Step 4: GATE (hardware)** — from a TTY (Ctrl+Alt+F3, log in), `cargo run -- --session` (built via `nix develop -c cargo build --release` then run the binary, OR `nix develop -c cargo run -- --session` if the TTY shell can enter the dev shell). Expect log lines: primary GPU node, "device added", and the connected connectors enumerated. No crash, no pixels. `Ctrl+C` exits. Commit.

---

## Task 5: Modeset + render the tiling per connector (HARDWARE-GATED — first pixels)

**Reference:** anvil `connector_connected` / `render_surface` / `frame_finish`.

**Deliverable:** every connected connector becomes an `OutputState` (a Smithay `Output` + a `DrmCompositor`), and the **active plane's tiling renders on the monitor(s)**, vblank-driven. This is the de-risk: real pixels via DRM on nvidia-open.

- [ ] **Step 1: Connector → Output + DrmCompositor** — in `device_changed`/`connector_connected` (adapt anvil): use `DrmScanner` to find connected connectors + crtcs; pick the preferred mode (`ModeTypeFlags::PREFERRED`); build a Smithay `Output` (+ `create_global`); create a `DrmCompositor`/`DrmOutput` (via `DrmOutputManager` as anvil does, or `DrmCompositor::new` directly) with the `GbmAllocator`, the GBM framebuffer exporter, the renderer's formats. **Push an `OutputState { output, viewport: Viewport::new(mode_size) }`** into `state.outputs` and remember the mapping `(DrmNode, crtc) → outputs index` (store in the device's `SurfaceData`). All outputs start showing the **active plane** (Phase 3 adds per-output attachment).
- [ ] **Step 2: Reuse the per-output render** — render each surface from its `OutputState`: build the `AtlasRenderElement` list from the active plane's placements (the same composition `winit.rs` Redraw builds — extract that into a shared `render_output_elements(state, output_idx) -> Vec<…>` helper in Task 1/2 if not already, so winit + DRM share it), apply that output's `Viewport`, `drm_output.render_frame(renderer, &elements, clear_color, FrameFlags…)` then `queue_frame(...)`. **GlesRenderer is the renderer for both backends, so the element types are identical.**
- [ ] **Step 2b: vblank loop** — the `DrmDevice` source's `DrmEvent::VBlank` → `frame_submitted` + schedule the next render (anvil's `frame_finish` + timer). Send wayland frame callbacks to the windows on that output (so clients draw). Adapt anvil's vblank throttling (a simple "render on vblank" is fine for v1).
- [ ] **Step 2c: graceful render errors (folds in issue #5)** — the DRM render/`render_frame`/`queue_frame` path must NOT `unwrap`-panic the session on a transient GPU/backend error: log + skip the frame (or reschedule) for recoverable errors, graceful shutdown for fatal ones. (The winit backend's `unwrap`s are dev-only and out of scope — #5's real concern is here, the user's actual session.)
- [ ] **Step 2d: backend-neutral dmabuf (folds in issue #8)** — the DRM backend needs a linux-dmabuf global for hardware-accelerated clients (today the global is created only in `winit.rs`, so under DRM `dmabuf_state` is `None` and `dmabuf.rs`'s `winit_mut()` path is unreachable — no current bug, but the real session needs it). Create the dmabuf global from the DRM renderer's formats, and make `DmabufHandler::dmabuf_imported` import via a **backend-neutral** path (a `Backend::import_dmabuf`/renderer accessor) instead of `winit_mut().renderer()`, so Winit and DRM share the handler.
- [ ] **Step 3: GATE (hardware)** — from a TTY, run it; spawn a terminal (`ATLASWM_TERM`); **the monitor(s) light up showing the tiling**, `watch date` keeps updating (live frames). With 2 monitors, both show the active plane (each its own viewport — pan one with `Mod+Ctrl+hjkl` after Task 6 input lands; for now just confirm pixels). Commit.

---

## Task 6: libinput input (HARDWARE-GATED)

**Reference:** anvil's `LibinputInputBackend` setup + `process_input_event`.

**Deliverable:** keyboard + mouse work under DRM (the existing `input.rs` handling, fed by libinput instead of winit).

- [ ] **Step 1: libinput init** — `Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()))`, `udev_assign_seat(seat)`, wrap in `LibinputInputBackend`, insert into calloop → `state.process_input_event(event)`. atlaswm's `process_input_event`/`handle_action` is backend-agnostic (Smithay `InputEvent`), so it should consume libinput events as-is. Wire the configured xkb keymap + repeat (same as winit). Pointer: feed motion to the per-output pointer transform (the active output under the pointer — for v1 a single global pointer is fine; multi-output pointer layout is Phase 3).
- [ ] **Step 2: GATE (hardware)** — keyboard binds (spawn `Mod+Return`, focus `Mod+hjkl`, pan, zoom) and the mouse work on the real session. Commit.

---

## Task 7: VT switching / session pause-resume (HARDWARE-GATED)

**Reference:** anvil's `SessionEvent::{PauseSession, ActivateSession}` handling.

**Deliverable:** Ctrl+Alt+F-key switches away from atlaswm to another VT and back without crashing or corrupting the display.

- [ ] **Step 1: Handle `SessionEvent`** — on `PauseSession`: suspend libinput, pause each device (`DrmOutputManager::pause()` / drop DRM master). On `ActivateSession`: resume libinput, reactivate devices, schedule a redraw of every output. Adapt anvil.
- [ ] **Step 2: GATE (hardware)** — switch to a TTY (Ctrl+Alt+F3) and back (Ctrl+Alt+F-atlaswm); the session resumes, monitors redraw, input still works. Commit.

---

## Task 8: docs + acceptance

**Files:** Modify `CLAUDE.md`.

- [ ] **Step 1:** Record **M5 Phase 1+2 (backend abstraction + DRM bring-up) shipped, pending user acceptance**: the `Backend` enum + `OutputState`/`outputs` model; the DRM backend (libseat/udev/libinput/GBM/EGL/single GlesRenderer/DrmCompositor, vblank-driven) running from a TTY, lighting up the connected monitor(s) with the active plane (each its own viewport), input + VT switching. Note the simplifications (single GlesRenderer not GpuManager; all outputs show the active plane — per-output attachment is Phase 3). Next: **Phase 3** (multi-output plane attachment + verbs + per-output pointer) then **Phase 4** (`wayland-sessions/atlaswm.desktop` greeter integration).
- [ ] **Step 2: Gate** — `nix develop -c cargo build --workspace`, `cargo test --workspace` (218 pass — Part A behavior-neutral; Part B adds no unit tests), clippy clean. Commit.
- [ ] **Step 3: Manual acceptance (hardware — the real gate):**
  1. Part A regression (nested winit): tile/pan/zoom/focus/overview/anchors behave as before.
  2. Boot a TTY → run atlaswm `--session`; the connected monitor(s) light up with the tiling; spawn a terminal; `watch date` ticks (live frames).
  3. Keyboard binds + mouse work (libinput).
  4. With 2 monitors: both show the active plane (each pannable independently — the shared-canvas demo; full per-output plane attachment is Phase 3).
  5. VT-switch to a TTY and back; resumes cleanly.
  6. Quit cleanly; the TTY is usable afterward.

---

## Self-Review

**1. Spec coverage (§1 model / §3 multi-output / §4 plumbing):**
- `OutputState` + `outputs` Vec + `active_output` (§1) → Task 1. ✓
- `Backend` enum, winit stays, startup selects (§3 phase 1) → Tasks 2–3. ✓
- LibSeatSession + udev + libinput + GBM/EGL/GlesRenderer + DrmCompositor per output, vblank, VT (§4) → Tasks 4–7. ✓
- Per-output viewport, all outputs show the active plane for now; per-output *attachment* deferred to Phase 3 → noted in Task 5 + Task 8. ✓
- `.desktop`/greeter = Phase 4 (out of this plan). ✓

**2. Placeholder scan:** Part A (Tasks 1–2) has complete code. Part B (Tasks 3–7) is deliberately architecture + anvil-reference + hardware-gates (flagged in "Plan shape") — the correct level for unverifiable framework integration; each task has a concrete deliverable + hardware gate, not "TBD". No vague "handle errors".

**3. Type consistency:** `OutputState { output, viewport }`, `active_output_state()/_mut()`, `viewport()/viewport_mut()`, `Backend::{Winit, Drm}`, `Backend::winit_mut()`, `init_drm`, `DrmBackend { session, primary_gpu, devices }` — consistent across tasks. The Smithay type names are taken from anvil v0.7.0 (Plan shape table). ✓

**Risk note:** Part B is the unvalidated part (nvidia-open DRM) — but de-risked (the user's Hyprland proves the stack). The single-`GlesRenderer`-not-`GpuManager` simplification is the main place to fall back to anvil's pattern if trait bounds fight. Each Part B task is an independent hardware checkpoint, so a failure is isolated to one gate.
