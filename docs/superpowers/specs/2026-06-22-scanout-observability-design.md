# Direct-scanout observability + TTY measurement script — design

**Date:** 2026-06-22
**Status:** drafted (brainstormed + approved with the user 2026-06-22).
**Milestone:** gaming/perf — direct scanout, **phase 1 of N**. This phase adds
*eyes* only; the actual fix (if any) is deferred to a measurement-driven follow-up.

## Reframe (why this phase is observability, not a build)

Investigation of the DRM backend + the **smithay 0.7 source** established:
- **Direct scanout is already configured.** atlaswm builds `DrmCompositor` with
  `None` planes (= use *all* KMS planes) and renders with `FrameFlags::DEFAULT`
  (scanout-enabled). `backend/drm/mod.rs:728`, `:1372`.
- **The render-element wrappers do NOT block scanout.** smithay's
  `RescaleRenderElement`, `RelocateRenderElement`, and `CropRenderElement` each
  forward `underlying_storage` verbatim to the inner element
  (`renderer/element/utils/elements.rs:108/292/394`), so the identity-wrapped
  fullscreen dmabuf is still exposed to the plane scanner.
- **The gap is observability.** `render_frame` returns a `RenderFrameResult`
  whose `primary_element` is `PrimaryPlaneElement::Element(_)` (direct scan-out)
  or `Swapchain(_)` (GPU-composited), plus `overlay_elements: Vec<&E>` and
  `cursor_element: Option<&E>`. atlaswm reads only `is_empty` and **discards the
  plane assignment** — so we cannot tell whether scanout is already happening.

So: make it visible, measure on the real GPU, then fix only what's measured
broken — embodying the project rule "never ship a blind GPU change; iterate on a
TTY one change at a time."

## Goal

1. A `debug { trace }`-gated, **render-behaviour-neutral** log of per-CRTC scanout
   state, emitted **on change** (so no 60 Hz flood).
2. A turnkey `scripts/test-scanout.sh` the user launches from a TTY: it brings up
   atlaswm with the trace on, drives a fullscreen dmabuf client, and prints a
   verdict — did the fullscreen window reach the primary plane, or composite?

**Safety property:** the `presented` / `is_empty` / `queue_frame` render-state
logic is **untouched**; the new code only *reads* extra fields of the existing
`RenderFrameResult` and writes a trace line. With `debug { trace #false }`
(the default) it is byte-for-byte inert. It cannot regress rendering or lock the
user out (the lesson behind deferring the actual fix).

## Non-goals (this phase)

- **The fix itself** (phase 3): if measurement shows the fullscreen window
  composites, the remedy (mark its element opaque so smithay promotes it to the
  primary plane / format-modifier work / an unwrapped-element experiment) is a
  separate, measurement-driven, TTY-gated follow-up. Not designed blind here.
- Overlay-plane scanout for non-fullscreen content, multi-plane policy, tearing
  (deferred — smithay 0.7 has no async-flip).
- Any winit-backend change (winit has no DRM planes).

## Architecture

### Component 1 — scanout observability (`atlaswm/src/backend/drm/`)

**Pure helper + state (unit-testable).** A small value type capturing one
output's scanout state, plus its `Display`:
```rust
// in backend/drm/mod.rs (or a small backend/drm/scanout.rs)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanoutState {
    pub primary_scanout: bool, // true = client element on the primary plane (direct scan-out)
    pub overlays: usize,       // elements on overlay planes
    pub cursor_plane: bool,    // cursor on its own plane
}
impl std::fmt::Display for ScanoutState { /* "primary=SCANOUT|composite overlays=N cursor=plane|composite" */ }
```
- **Read at the call site** (`render_surface`, `backend/drm/mod.rs` ~1372–1401),
  right after `render_frame` returns `Ok(render_result)` and **before**
  `queue_frame`, build a `ScanoutState` from the result:
  `primary_scanout = matches!(render_result.primary_element, PrimaryPlaneElement::Element(_))`,
  `overlays = render_result.overlay_elements.len()`,
  `cursor_plane = render_result.cursor_element.is_some()`.
  (Reading the enum discriminant + lengths copies no element references, so it
  doesn't fight the `render_result` borrow used by the existing `is_empty` arm.)
- **Log on change only.** `SurfaceData` (the per-CRTC struct, `backend/drm/mod.rs`
  ~137) gains `last_scanout: Option<ScanoutState>`. When the freshly computed
  state differs from `last_scanout`, and tracing is enabled, emit one line via the
  existing trace mechanism, including the connector name and the previous state:
  `scanout <conn>: <new>   (was <old|none>)`. Then store it. Steady state is
  silent.
- Import: `smithay::backend::drm::compositor::PrimaryPlaneElement` (already
  re-exported alongside `DrmCompositor`/`FrameFlags`).
- **Disabled path identical:** when `trace` is off, the only added cost is
  building a `Copy` struct + comparing to `last_scanout` (no I/O, no allocation);
  no render decision changes.

### Component 2 — `scripts/test-scanout.sh`

A sibling of `scripts/test-drm.sh`, specialised for the measurement. It:
1. **Stops the display-manager** and installs a `trap` to **restore it** on any
   exit (timeout / Ctrl-C / crash) — same safety harness as `test-drm.sh`.
2. Builds atlaswm (`nix build .#atlaswm` or the existing script's build step) and
   runs it as a session in a **temp environment**: `XDG_CONFIG_HOME` → a temp dir
   holding a `config.kdl` with `debug { trace #true }` (so the real user config is
   untouched), and `XDG_STATE_HOME` → a temp dir (so it reads a clean
   `trace.log`).
3. **Auto-spawns a fullscreen dmabuf client** to exercise the fullscreen path —
   default `mpv --fullscreen --loop` on a generated `testsrc` pattern
   (`ffmpeg -f lavfi -i testsrc` → a temp file; both via `nix run nixpkgs#…` so no
   global install needed). Wired through the temp config's `spawn-at-startup` so
   atlaswm launches it with the correct `WAYLAND_DISPLAY`. Configurable: an
   argument/env overrides the client command (e.g. a specific game); if the
   default tools are unavailable it prints a one-line "launch a fullscreen client
   yourself in the spawned terminal" fallback. The initial desktop (terminal +
   any bar) composites, then the fullscreen mpv appears — so the trace naturally
   shows the **composite → (hoped) SCANOUT transition**.
4. Runs for a timeout (default ~30 s; arg-overridable, like `test-drm.sh`),
   sampling `nvidia-smi --query-gpu=utilization.gpu` a few times as corroboration
   (direct scan-out ⇒ the compositor does ~no composite work).
5. **Prints a verdict** from the captured `trace.log` scanout lines: whether a
   `primary=SCANOUT` state was ever reached while the fullscreen client was up,
   the transition timeline, and the GPU-utilisation samples; if it stayed
   `composite`, it says so and points at phase 3.

The script is the deliverable the user runs; its output is the measurement that
drives the (separate) phase-3 fix decision.

## Testing

- **Unit (pure):** `ScanoutState`'s `Display` formatting and the change-detection
  predicate (new != last). A couple of `#[test]`s; no DRM types constructed.
- **Build/clippy-gated, behaviour-neutral:** the `render_surface` wiring (the
  disabled path is inert; `cargo test --workspace` + clippy stay green; winit
  untouched).
- **The actual measurement is the script's TTY run** — that is the whole point,
  and only the user's RTX 3080 can produce it.

## Implementation order (for the plan)

1. `ScanoutState` type + `Display` + change predicate, unit-tested (pure).
2. `SurfaceData.last_scanout` field; read `render_result` plane assignment in
   `render_surface`; log-on-change behind `trace`. Build/clippy gate.
3. `scripts/test-scanout.sh` (DM stop/restore harness, temp XDG dirs + trace
   config, fullscreen mpv via `spawn-at-startup`, nvidia-smi sampling, verdict).
4. A short README "Measuring direct scanout" note pointing at the script.
