# Window Open Animation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A newly-mapped application window fades + scales in ("pop in") — opacity `0→1`, scale `0.9→1.0` around its centre — over the configured animation duration.

**Architecture:** A pure `atlas_layout::OpenAnim` (an `AnimClock` + easing) gives eased progress → scale/alpha. The shell holds `AtlasState.window_open_anims: HashMap<WindowId, OpenAnim>`, started in `map_window`, driven by the existing `is_animating`/`advance_animations` vblank loop, and rendered by extending the 3b per-window render path in `output_elements` (alpha on the surface element + a centre `RescaleRenderElement`). Byte-identical when no window is open- or size-animating, and when animations are disabled.

**Tech Stack:** Rust, Smithay 0.7, the existing `atlas-layout` anim core. Build/test via `nix develop -c cargo {test,clippy} ...`.

---

## Spec

`docs/superpowers/specs/2026-06-23-window-open-animation-design.md`. Scope: **open only** (no close — out of scope). Effect: fade + scale. Windows: all app toplevels (tiled + float), **not** layer surfaces. Config: reuse `animations { enable duration-ms curve }`, `START_SCALE = 0.9`.

---

### Task 1: `OpenAnim` pure type (atlas-layout)

**Files:**
- Modify: `atlas-layout/src/anim.rs` (add `OpenAnim` after `SizeAnim`, ends ~line 155, before the `#[cfg(test)] mod tests`)
- Modify: `atlas-layout/src/lib.rs:10` (re-export)
- Test: `atlas-layout/src/anim.rs` (the existing `#[cfg(test)] mod tests`)

- [ ] **Step 1: Write the failing tests**

Add to the `#[cfg(test)] mod tests` block in `atlas-layout/src/anim.rs` (use the module's existing `Duration` import; `OpenAnim` and `Easing` are in the parent — reference as `super::OpenAnim` / `super::Easing::Linear` or via the `use super::*;` the test module already has):

```rust
#[test]
fn open_anim_scales_and_fades_from_start_to_one() {
    let d = Duration::from_millis(100);
    let a = OpenAnim::new(Duration::ZERO, d, Easing::Linear);
    // start: 0.9 scale, 0 alpha
    assert!((a.scale(Duration::ZERO) - 0.9).abs() < 1e-6);
    assert!((a.alpha(Duration::ZERO) - 0.0).abs() < 1e-6);
    // half (linear): 0.95 scale, 0.5 alpha
    assert!((a.scale(Duration::from_millis(50)) - 0.95).abs() < 1e-3);
    assert!((a.alpha(Duration::from_millis(50)) - 0.5).abs() < 1e-3);
    // end: settles to 1.0 / 1.0
    assert!((a.scale(d) - 1.0).abs() < 1e-6);
    assert!((a.alpha(d) - 1.0).abs() < 1e-6);
    assert!(a.finished(d));
}

#[test]
fn open_anim_clamps_and_zero_duration_is_instant() {
    let a = OpenAnim::new(Duration::ZERO, Duration::from_millis(100), Easing::Linear);
    // before start (now < start is impossible from ZERO; past end clamps)
    assert!((a.scale(Duration::from_millis(500)) - 1.0).abs() < 1e-6);
    assert!((a.alpha(Duration::from_millis(500)) - 1.0).abs() < 1e-6);
    // zero-duration => instant (always settled)
    let z = OpenAnim::new(Duration::ZERO, Duration::ZERO, Easing::Linear);
    assert!((z.scale(Duration::ZERO) - 1.0).abs() < 1e-6);
    assert!((z.alpha(Duration::ZERO) - 1.0).abs() < 1e-6);
    assert!(z.finished(Duration::ZERO));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout open_anim`
Expected: FAIL — `cannot find type OpenAnim`.

- [ ] **Step 3: Implement `OpenAnim`**

Add after `SizeAnim`'s `impl` block (after line ~155, before `#[cfg(test)]`) in `atlas-layout/src/anim.rs`:

```rust
/// A window "pop in": eased progress drives a fade (`alpha`) and a subtle grow
/// (`scale`) from `START_SCALE` to 1.0. Presentation only (no geometry) — the
/// render path multiplies the window's alpha and rescales it around its centre.
/// Time-based like the other anims (computed from the absolute `now`). `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenAnim {
    clock: AnimClock,
    easing: Easing,
}

impl OpenAnim {
    /// Scale at the start of the pop (grows to 1.0).
    pub const START_SCALE: f32 = 0.9;

    pub fn new(now: Duration, duration: Duration, easing: Easing) -> Self {
        Self { clock: AnimClock::new(now, duration), easing }
    }

    /// Eased grow `START_SCALE..1.0` (settles to 1.0 once finished).
    pub fn scale(&self, now: Duration) -> f32 {
        lerp_f32(Self::START_SCALE, 1.0, self.clock.eased(now, self.easing))
    }

    /// Eased fade `0.0..1.0` (settles to 1.0 once finished).
    pub fn alpha(&self, now: Duration) -> f32 {
        self.clock.eased(now, self.easing)
    }

    pub fn finished(&self, now: Duration) -> bool {
        self.clock.finished(now)
    }
}
```

- [ ] **Step 4: Re-export it**

In `atlas-layout/src/lib.rs:10`, change:

```rust
pub use anim::{AnimClock, Easing, PointAnim, SizeAnim};
```
to:
```rust
pub use anim::{AnimClock, Easing, OpenAnim, PointAnim, SizeAnim};
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout open_anim`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add atlas-layout/src/anim.rs atlas-layout/src/lib.rs
git commit -m "feat(anim): add OpenAnim (pop-in fade+scale core)"
```

---

### Task 2: Shell state — field, start, drive, cleanup, capture

**Files:**
- Modify: `atlaswm/src/state.rs` — field (after line 241), init (after line 599), `is_animating` (line 1089), `advance_animations` (line 1098), new `window_open_scales` capture (after `window_size_scales`, ~line 1132), start in `map_window` (after `self.windows.push((id, window));` ~line 1474), cleanup in `remove_managed_window` (beside `window_size_anims.remove(&id)` ~line 1536), the hidden-tab unmap loop (~line 2574), and the fullscreen-skip (~line 2522).

No unit test — this is shell plumbing, compile-checked here and verified on display in Task 4.

- [ ] **Step 1: Add the field**

In `atlaswm/src/state.rs`, after the `window_size_anims` field (line 241):

```rust
    /// Per-window "pop in" (open) animation: a fade+scale started in
    /// `map_window`, read by the per-window render path, dropped on finish /
    /// close / unmap. Mirrors `window_size_anims`.
    pub window_open_anims: std::collections::HashMap<WindowId, atlas_layout::OpenAnim>,
```

- [ ] **Step 2: Init the field**

After the `window_size_anims: std::collections::HashMap::new(),` initializer (line 599):

```rust
            window_open_anims: std::collections::HashMap::new(),
```

- [ ] **Step 3: Drive — `is_animating` + `advance_animations`**

In `is_animating` (line 1089), add a third `||` clause:

```rust
            || self.window_size_anims.values().any(|a| !a.finished(now))
            || self.window_open_anims.values().any(|a| !a.finished(now))
```

In `advance_animations` (after line 1098):

```rust
        self.window_size_anims.retain(|_, a| !a.finished(now));
        self.window_open_anims.retain(|_, a| !a.finished(now));
```

- [ ] **Step 4: Capture — `window_open_scales`**

After the `window_size_scales` method (ends ~line 1132) in `atlaswm/src/state.rs`:

```rust
    /// Per-window `(scale, alpha)` for each open-animating window this frame.
    /// EMPTY ⇒ no window is popping in ⇒ the render takes the flat batch
    /// (byte-identical — the safety property). The render path applies `alpha`
    /// to the surface and rescales by `scale` around the window's centre.
    pub fn window_open_scales(
        &self,
        now: std::time::Duration,
    ) -> std::collections::HashMap<WindowId, (f32, f32)> {
        let mut out = std::collections::HashMap::new();
        for (id, anim) in &self.window_open_anims {
            if anim.finished(now) {
                continue;
            }
            out.insert(*id, (anim.scale(now), anim.alpha(now)));
        }
        out
    }
```

- [ ] **Step 5: Start the anim in `map_window`**

In `map_window`, immediately after `self.windows.push((id, window));` (~line 1474) and before the IPC `Window mapped` emit:

```rust
        // Window open animation (pop in): a newly-mapped app window fades +
        // scales in. Disabled / duration 0 => no clock (byte-identical). Layer
        // surfaces never reach map_window, so bars/launchers are excluded.
        if self.config.animations_enable && !self.config.animation_duration.is_zero() {
            self.window_open_anims.insert(
                id,
                atlas_layout::OpenAnim::new(
                    self.start_time.elapsed(),
                    self.config.animation_duration,
                    self.config.animation_easing,
                ),
            );
        }
```

- [ ] **Step 6: Cleanup — close, unmap, fullscreen-skip**

In `remove_managed_window`, beside `self.window_size_anims.remove(&id);` (~line 1536):

```rust
        self.window_open_anims.remove(&id);
```

In the hidden-tab unmap loop, beside `self.window_size_anims.remove(id);` (~line 2574):

```rust
                self.window_open_anims.remove(id);
```

In the fullscreen-skip in `sync_layout`, beside `self.window_size_anims.remove(id);` (~line 2522):

```rust
                self.window_open_anims.remove(id);
```

- [ ] **Step 7: Compile**

Run: `nix develop -c cargo check`
Expected: builds clean (the capture is unused until Task 3 — that's fine; it's `pub`, no dead-code warning).

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "feat(open-anim): state, start in map_window, drive + cleanup, capture"
```

---

### Task 3: Render — fade + centre scale in the per-window path

**Files:**
- Modify: `atlaswm/src/render.rs` — `output_elements` signature (line 177-181), the `size_scales.is_empty()` gate (line 226) and the per-window `else` loop (~line 262-310).
- Modify: `atlaswm/src/winit.rs:228` (capture + call), `atlaswm/src/backend/drm/mod.rs:1138` (capture + call).

Active-output path only (`output_elements`); the divergent `output_elements_for_plane` is intentionally NOT changed (spec: a non-active output renders raw).

- [ ] **Step 1: Add the `open` param to `output_elements`**

In `atlaswm/src/render.rs`, the `output_elements` signature (after the `size_scales:` param, line 181) gains:

```rust
    open: &HashMap<WindowId, (f32, f32)>,
```

- [ ] **Step 2: Gate on both maps**

Change the per-window branch condition (line 226) from:

```rust
    if size_scales.is_empty() {
```
to:
```rust
    if size_scales.is_empty() && open.is_empty() {
```

- [ ] **Step 3: Apply alpha + centre scale in the per-window loop**

Replace the body of the `for window in space.elements().rev()` loop (the part from `let win_elems` through the `content.extend(...)`, ~lines 285-309) with this — it resolves the id ONCE, applies the open alpha to `render_elements`, and picks the transform (open centre-scale takes precedence over the size top-left-scale; the rare both-animating overlap shows the pop, which is correct for an appearing window):

```rust
            // Resolve this window's id once (for both scale lookups).
            let id = windows.iter().find(|(_, w)| w == window).map(|(wid, _)| *wid);
            let open_anim = id.and_then(|id| open.get(&id).copied()); // (scale, alpha)
            let alpha = open_anim.map(|(_, a)| a).unwrap_or(1.0);
            let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = window
                .render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                    renderer,
                    loc,
                    Scale::from(1.0),
                    alpha,
                );
            let size_scale = id.and_then(|id| size_scales.get(&id).copied());
            // Size-rescale origin = the window's top-left in content space.
            let size_origin =
                Point::<i32, Physical>::from((loc_logical.x - pan.x, loc_logical.y - pan.y));
            // Open-rescale origin = the window's centre (grow from the middle).
            let geo_size = window.geometry().size;
            let open_origin = Point::<i32, Physical>::from((
                size_origin.x + geo_size.w / 2,
                size_origin.y + geo_size.h / 2,
            ));
            content.extend(win_elems.into_iter().map(|elem| {
                let inner = if let Some((s, _)) = open_anim {
                    AtlasRenderElement::ScaledWindow(RescaleRenderElement::from_element(
                        elem,
                        open_origin,
                        (s as f64, s as f64),
                    ))
                } else if let Some((sx, sy)) = size_scale {
                    AtlasRenderElement::ScaledWindow(RescaleRenderElement::from_element(
                        elem,
                        size_origin,
                        (sx, sy),
                    ))
                } else {
                    AtlasRenderElement::Window(elem)
                };
                content_relocate(RescaleRenderElement::from_element(inner, origin, zoom))
            }));
```

(Leave the loop's preceding lines — `let Some(loc_logical) = ...`, `geo_loc`, `loc` — unchanged.)

- [ ] **Step 4: Pass the capture from winit**

In `atlaswm/src/winit.rs`, beside `let size_scales = state.window_size_scales(now);` (line 228):

```rust
                    let open_scales = state.window_open_scales(now);
```
and add `&open_scales` to the `output_elements(...)` argument list immediately after `&size_scales` (find the `output_elements(` call in the same winit render block).

- [ ] **Step 5: Pass the capture from DRM**

In `atlaswm/src/backend/drm/mod.rs`, beside `let size_scales = state.window_size_scales(now);` (line 1138):

```rust
    let open_scales = state.window_open_scales(now);
```
and add `&open_scales` to the `output_elements(...)` call immediately after `&size_scales` (in the `divergent` `None` arm that builds the active-output elements).

- [ ] **Step 6: Build + clippy + tests**

Run: `nix develop -c cargo clippy --workspace && nix develop -c cargo test --workspace`
Expected: clippy clean; all tests pass (atlas-layout incl. the 2 new `open_anim` tests; atlaswm unchanged count + green).

- [ ] **Step 7: Commit**

```bash
git add atlaswm/src/render.rs atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat(open-anim): render fade + centre scale in the per-window path"
```

---

### Task 4: Verify + document

**Files:**
- Modify: `docs/history.md` (add a `2026-06-23` entry), `CLAUDE.md` (frontier: move "window open/close" remaining → open done, close still pending).

- [ ] **Step 1: Display verification (user-gated)**

Rebuild + relogin (or nested winit), then confirm:
- A new terminal/app **pops in** (subtle grow from 90% + fade).
- Tiled, floating (a dialog / `Mod+drag` float) windows pop; a window that opens **fullscreen** appears instantly (known limitation — fullscreen renders via the dedicated path, not the Space per-window path; note it, don't fix here).
- **waybar / wallpaper / the wofi launcher do NOT pop** (instant).
- `animations { enable #false }` (or `duration-ms 0`) → windows appear instantly (no pop).
- `duration-ms` / `curve` tune the pop; a fast burst of opens stays smooth.

- [ ] **Step 2: Document**

Add to `docs/history.md` under a `## 2026-06-23` bullet:

```markdown
- **Window open animation ("pop in")** — a newly-mapped app window fades +
  scales in (0.9→1.0, alpha 0→1); reuses `animations{}`; `OpenAnim`
  (atlas-layout) + `window_open_anims` + the 3b per-window render path. Open
  only — close stays out of scope (needs a buffer snapshot).
```

Update `CLAUDE.md`'s frontier "Animations remaining" line to drop window-open and keep window-close + reflow.

- [ ] **Step 3: Commit**

```bash
git add docs/history.md CLAUDE.md
git commit -m "docs: window open animation shipped (pop in)"
```

---

## Notes / known limitations

- **Fullscreen-on-map** appears instantly: a fullscreen window renders via the dedicated `fullscreen_elements` path, not the Space per-window path, so the open scale/alpha don't apply. Rare (windows usually open tiled/float, then go fullscreen). Out of scope to fix here.
- **Concurrent open + size anim** on the same window (a resize within the first ~150 ms of life — rare): the open pop takes precedence for that burst (no scale composition); correct-looking for an appearing window. Documented deviation from the spec's "multiply scales" — composing a centre-uniform and a top-left-per-axis rescale would need a new nested render variant; not worth it.
- **Divergent (non-active) output**: no open animation (renders raw), consistent with every other anim.
