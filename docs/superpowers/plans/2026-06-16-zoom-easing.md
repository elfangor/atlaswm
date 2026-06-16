# Zoom Easing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ease the viewport zoom (ladder / fit / reset) instead of snapping — gliding zoom (and the pan that moves with it) over the configured duration/curve, then idle.

**Architecture:** Extend the shipped pan glide into ONE unified `ViewAnim` (pan + zoom, one clock — always synchronized). The zoom verbs capture the displayed view, apply the op, settle focus, then start a combined glide; the render reads `animated_zoom(now)` alongside `animated_pan(now)`. Reuses the `animations {}` config + the render-driver loop. Disabled / 0-duration = byte-identical.

**Tech Stack:** Rust, the pure `atlas-layout` crate + the `atlaswm` shell/input/backends. Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER `cargo fmt`. Commit directly to `master`. Trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Reference:** spec at `docs/superpowers/specs/2026-06-16-zoom-easing-design.md`.

---

## File Structure

- **Modify** `atlas-layout/src/anim.rs` — add `lerp_f32` + test. (Task 1)
- **Modify** `atlas-layout/src/viewport.rs` — rename `PanAnim`→`ViewAnim` (+`from_zoom`), `start_pan_anim`→`start_view_anim`, add `animated_zoom`, rename `is_pan_animating`→`is_view_animating` / `advance_pan`→`advance_view`; update + extend tests. (Task 1)
- **Modify** `atlaswm/src/state.rs` — `settle_pan_to_focus` + `animate_view_from` helpers, rewrite `scroll_to_focus`, rename in `is_animating`/`advance_animations`. (Task 2)
- **Modify** `atlaswm/src/input.rs` — the 3 zoom verb arms start a combined glide. (Task 2)
- **Modify** `atlaswm/src/winit.rs` + `atlaswm/src/backend/drm/mod.rs` — read `animated_zoom(now)`. (Task 2)

---

### Task 1: Pure core — `lerp_f32` + unify the glide into `ViewAnim` (pan + zoom)

**Files:**
- Modify: `atlas-layout/src/anim.rs`
- Modify: `atlas-layout/src/viewport.rs`

- [ ] **Step 1: Add `lerp_f32` to `anim.rs`**

In `atlas-layout/src/anim.rs`, immediately after the `lerp_point` function (before the `#[cfg(test)] mod tests`), add:

```rust
/// Scalar interpolation: `from` at t=0, `to` at t=1.
pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}
```

And add a test inside `anim.rs`'s `#[cfg(test)] mod tests` (after `lerp_point_endpoints_and_mid`):

```rust
    #[test]
    fn lerp_f32_endpoints_and_mid() {
        assert_eq!(lerp_f32(1.0, 0.5, 0.0), 1.0);
        assert_eq!(lerp_f32(1.0, 0.5, 1.0), 0.5);
        assert!((lerp_f32(1.0, 0.5, 0.5) - 0.75).abs() < 1e-6);
    }
```

- [ ] **Step 2: Re-export `lerp_f32`** (optional but mirrors `lerp_point` not being re-exported — actually `lerp_point` is NOT re-exported in lib.rs; `viewport.rs` uses it via `crate::anim::lerp_point`). Do NOT add a lib.rs re-export. Instead, in `atlas-layout/src/viewport.rs`, change the anim import:

```rust
use crate::anim::{lerp_point, AnimClock, Easing};
```

to:

```rust
use crate::anim::{lerp_f32, lerp_point, AnimClock, Easing};
```

- [ ] **Step 3: Rename `PanAnim`→`ViewAnim` (+`from_zoom`) and the field**

In `atlas-layout/src/viewport.rs`, replace the `PanAnim` struct (with its doc comment) — currently:

```rust
/// An in-flight glide of the *displayed* pan from `from` to the viewport's
/// current settled pan. `Copy` so `Viewport` stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PanAnim {
    from: Point,
    clock: AnimClock,
    easing: Easing,
}
```

with:

```rust
/// An in-flight glide of the *displayed* VIEW (pan + zoom) from `from_pan`/
/// `from_zoom` to the viewport's current settled pan/zoom. `Copy` so `Viewport`
/// stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewAnim {
    from_pan: Point,
    from_zoom: f32,
    clock: AnimClock,
    easing: Easing,
}
```

Then in `pub struct Viewport`, replace the field:

```rust
    /// An in-flight pan glide (scroll-to-focus easing), or `None` (settled).
    pan_anim: Option<PanAnim>,
```

with:

```rust
    /// An in-flight view glide (scroll-to-focus + zoom easing), or `None`.
    view_anim: Option<ViewAnim>,
```

And in `Viewport::new`, change `pan_anim: None` to `view_anim: None`:

```rust
    pub fn new(size: Size) -> Self {
        Viewport { pan: Point { x: 0, y: 0 }, zoom: 1.0, at_fit: false, size, view_anim: None }
    }
```

- [ ] **Step 4: Replace the four glide methods** (`start_pan_anim`/`animated_pan`/`is_pan_animating`/`advance_pan`) with the view versions. Replace this block:

```rust
    /// Begin gliding the displayed pan from `from` to the current settled pan
    /// (the scroll-to-focus easing). `now`/`duration` are against the shared clock.
    pub fn start_pan_anim(&mut self, from: Point, now: Duration, duration: Duration, easing: Easing) {
        self.pan_anim = Some(PanAnim { from, clock: AnimClock::new(now, duration), easing });
    }

    /// The pan to RENDER at `now`: the eased value while a glide is in flight,
    /// else the settled pan. (`pan_point()` always returns the settled pan, for
    /// logic / hit-testing.)
    pub fn animated_pan(&self, now: Duration) -> Point {
        match &self.pan_anim {
            Some(a) if !a.clock.finished(now) => {
                lerp_point(a.from, self.pan, a.clock.eased(now, a.easing))
            }
            _ => self.pan,
        }
    }

    /// Is a pan glide still in flight at `now`?
    pub fn is_pan_animating(&self, now: Duration) -> bool {
        self.pan_anim.as_ref().is_some_and(|a| !a.clock.finished(now))
    }

    /// Drop a finished glide (called once per frame by the shell).
    pub fn advance_pan(&mut self, now: Duration) {
        if self.pan_anim.as_ref().is_some_and(|a| a.clock.finished(now)) {
            self.pan_anim = None;
        }
    }
```

with:

```rust
    /// Begin gliding the displayed view from `from_pan`/`from_zoom` to the
    /// current settled pan/zoom (scroll-to-focus + zoom easing). `now`/`duration`
    /// are against the shared clock. Pass the currently-displayed pan/zoom
    /// (`animated_pan(now)` / `animated_zoom(now)`) so a mid-glide re-trigger is
    /// smooth.
    pub fn start_view_anim(
        &mut self,
        from_pan: Point,
        from_zoom: f32,
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) {
        self.view_anim = Some(ViewAnim {
            from_pan,
            from_zoom,
            clock: AnimClock::new(now, duration),
            easing,
        });
    }

    /// The pan to RENDER at `now`: the eased value while a glide is in flight,
    /// else the settled pan. (`pan_point()` always returns the settled pan, for
    /// logic / hit-testing.)
    pub fn animated_pan(&self, now: Duration) -> Point {
        match &self.view_anim {
            Some(a) if !a.clock.finished(now) => {
                lerp_point(a.from_pan, self.pan, a.clock.eased(now, a.easing))
            }
            _ => self.pan,
        }
    }

    /// The zoom to RENDER at `now`: the eased value while a glide is in flight,
    /// else the settled zoom. (`zoom()` always returns the settled zoom, for
    /// logic / hit-testing.)
    pub fn animated_zoom(&self, now: Duration) -> f32 {
        match &self.view_anim {
            Some(a) if !a.clock.finished(now) => {
                lerp_f32(a.from_zoom, self.zoom, a.clock.eased(now, a.easing))
            }
            _ => self.zoom,
        }
    }

    /// Is a view glide still in flight at `now`?
    pub fn is_view_animating(&self, now: Duration) -> bool {
        self.view_anim.as_ref().is_some_and(|a| !a.clock.finished(now))
    }

    /// Drop a finished glide (called once per frame by the shell).
    pub fn advance_view(&mut self, now: Duration) {
        if self.view_anim.as_ref().is_some_and(|a| a.clock.finished(now)) {
            self.view_anim = None;
        }
    }
```

- [ ] **Step 5: Update + extend the viewport tests**

In `atlas-layout/src/viewport.rs`'s `#[cfg(test)] mod tests`, the four glide tests reference the old names. Update them:

In `animated_pan_glides_from_old_to_settled`, change the `start_pan_anim` call:

```rust
        v.start_pan_anim(from, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
```

to:

```rust
        v.start_view_anim(from, 1.0, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
```

Rename `is_pan_animating_tracks_the_window` → `is_view_animating_tracks_the_window` and replace its body's calls:

```rust
    #[test]
    fn is_view_animating_tracks_the_window() {
        use std::time::Duration;
        let mut v = vp();
        assert!(!v.is_view_animating(Duration::from_millis(0)), "none -> not animating");
        v.start_view_anim(Point { x: 0, y: 0 }, 1.0, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
        assert!(v.is_view_animating(Duration::from_millis(100)), "mid -> animating");
        assert!(!v.is_view_animating(Duration::from_millis(200)), "at end -> done");
        assert!(!v.is_view_animating(Duration::from_millis(500)), "past end -> done");
    }
```

Rename `advance_pan_clears_a_finished_glide_only` → `advance_view_clears_a_finished_glide_only` and replace its body:

```rust
    #[test]
    fn advance_view_clears_a_finished_glide_only() {
        use std::time::Duration;
        let mut v = vp();
        v.start_view_anim(Point { x: 0, y: 0 }, 1.0, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
        v.advance_view(Duration::from_millis(100)); // not finished -> kept
        assert!(v.is_view_animating(Duration::from_millis(150)));
        v.advance_view(Duration::from_millis(300)); // finished -> cleared
        assert!(!v.is_view_animating(Duration::from_millis(300)));
        assert_eq!(v.animated_pan(Duration::from_millis(300)), v.pan_point());
    }
```

(`animated_pan_without_anim_is_settled_pan` is unchanged — it calls no glide method.)

Then ADD a zoom-glide test (after `animated_pan_without_anim_is_settled_pan`):

```rust
    #[test]
    fn animated_zoom_glides_from_old_to_settled() {
        use std::time::Duration;
        let mut v = vp(); // zoom 1.0
        v.zoom_set(0.5); // settled zoom = 0.5
        let p = v.pan_point();
        v.start_view_anim(p, 1.0, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
        assert_eq!(v.animated_zoom(Duration::from_millis(0)), 1.0, "from");
        assert!((v.animated_zoom(Duration::from_millis(100)) - 0.75).abs() < 1e-6, "mid (linear)");
        assert_eq!(v.animated_zoom(Duration::from_millis(200)), 0.5, "settled");
        assert_eq!(v.animated_zoom(Duration::from_millis(500)), 0.5, "past end");
        v.advance_view(Duration::from_millis(500));
        assert_eq!(v.animated_zoom(Duration::from_millis(600)), v.zoom(), "no anim -> settled zoom");
    }
```

- [ ] **Step 6: Gate**

- `nix develop -c cargo test -p atlas-layout viewport` → the glide tests (renamed + new) pass.
- `nix develop -c cargo test -p atlas-layout anim` → `lerp_f32` test passes.
- `nix develop -c cargo build` → clean. `nix develop -c cargo clippy --workspace --all-targets` → clean. (NOTE: `atlaswm` still calls `start_pan_anim`/`is_pan_animating`/`advance_pan` — those call sites are updated in Task 2. **So the workspace will NOT fully compile until Task 2.** For THIS task, verify `cargo test -p atlas-layout` passes and `cargo build -p atlas-layout` is clean; the full-workspace build is green at the end of Task 2.)

Run: `nix develop -c cargo test -p atlas-layout` → all atlas-layout tests pass (prior 176 + lerp_f32 + animated_zoom = 178).

- [ ] **Step 7: Commit**

```bash
git add atlas-layout/src/anim.rs atlas-layout/src/viewport.rs
git commit -m "$(cat <<'EOF'
feat(layout): unify the viewport glide into ViewAnim (pan + zoom)

Extend the pan glide to cover zoom: ViewAnim{from_pan, from_zoom} with one
clock, add animated_zoom + lerp_f32, rename to start_view_anim /
is_view_animating / advance_view. The atlaswm call sites are updated in the
next commit (workspace build is green there).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: Shell + zoom verbs + render (zoom easing goes live)

**Files:**
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/input.rs`
- Modify: `atlaswm/src/winit.rs`
- Modify: `atlaswm/src/backend/drm/mod.rs`

This updates the (now-renamed) call sites AND wires zoom easing. The workspace compiles green at the end.

- [ ] **Step 1: `state.rs` — `settle_pan_to_focus` + `animate_view_from` + rewrite `scroll_to_focus`**

In `atlaswm/src/state.rs`, replace the current `scroll_to_focus` method (the whole `pub fn scroll_to_focus(&mut self) { ... }` block) with these THREE methods:

```rust
    /// Settle the active output's pan so the focused window is visible — the
    /// non-animating part of `scroll_to_focus`, so the zoom verbs can reuse it
    /// without starting a second glide. No-op when nothing is focused.
    pub fn settle_pan_to_focus(&mut self) {
        let rect = {
            let layout = self.active_layout();
            layout.focused().and_then(|id| layout.rect_of(id))
        };
        if let Some(rect) = rect {
            self.viewport_mut().scroll_to(rect);
        }
    }

    /// Start a view glide from a captured (displayed) pan/zoom to the current
    /// settled view, if animations are enabled and the view actually moved.
    /// Callers capture `old_*` via `animated_pan(now)`/`animated_zoom(now)`
    /// BEFORE mutating the viewport, so a mid-glide re-trigger stays smooth.
    fn animate_view_from(
        &mut self,
        old_pan: atlas_layout::Point,
        old_zoom: f32,
        now: std::time::Duration,
    ) {
        if !self.config.animations_enable {
            return;
        }
        let vp = self.viewport();
        if old_pan == vp.pan_point() && old_zoom == vp.zoom() {
            return; // nothing moved → no glide
        }
        let duration = self.config.animation_duration;
        let easing = self.config.animation_easing;
        self.viewport_mut().start_view_anim(old_pan, old_zoom, now, duration, easing);
    }

    /// Scroll the active output so the focused window is visible, easing the pan
    /// (focus travel). Zoom is unchanged here, so only the pan glides.
    pub fn scroll_to_focus(&mut self) {
        let now = self.start_time.elapsed();
        let old_pan = self.viewport().animated_pan(now);
        let old_zoom = self.viewport().animated_zoom(now);
        self.settle_pan_to_focus();
        self.animate_view_from(old_pan, old_zoom, now);
    }
```

(Note: `scroll_to_focus` no longer guards on "pan moved" itself — `animate_view_from` skips a no-op glide. Behavior is the same: a pan move glides, no move does nothing.)

- [ ] **Step 2: `state.rs` — rename in `is_animating` / `advance_animations`**

Replace:

```rust
    pub fn is_animating(&self, now: std::time::Duration) -> bool {
        self.outputs.iter().any(|o| o.viewport.is_pan_animating(now))
    }

    pub fn advance_animations(&mut self, now: std::time::Duration) {
        for o in self.outputs.iter_mut() {
            o.viewport.advance_pan(now);
        }
    }
```

with:

```rust
    pub fn is_animating(&self, now: std::time::Duration) -> bool {
        self.outputs.iter().any(|o| o.viewport.is_view_animating(now))
    }

    pub fn advance_animations(&mut self, now: std::time::Duration) {
        for o in self.outputs.iter_mut() {
            o.viewport.advance_view(now);
        }
    }
```

- [ ] **Step 3: `input.rs` — `ZoomLadder` arm starts a combined glide**

In `atlaswm/src/input.rs`, in the `KeyAction::ZoomLadder(forward)` arm, replace this section (from `let steps` through `self.sync_layout();`):

```rust
                // The fit rung needs the active view's content bbox.
                let steps = self.config.zoom_steps.clone();
                let bbox = self.active_layout().content_bbox();
                let f = self.viewport_mut().zoom_ladder(forward, &steps, bbox);
                // Old behavior: zoom_set (the step rungs) scrolled to focus,
                // zoom_fit did not. Scroll only when it landed on a step.
                if !self.viewport().at_fit() {
                    self.scroll_to_focus();
                }
                if self.trace.is_enabled() {
                    let fit = if self.viewport().at_fit() { " (fit)" } else { "" };
                    self.trace.log(&format!("  -> zoom {f:.2}{fit}"));
                }
                self.sync_layout();
```

with:

```rust
                // The fit rung needs the active view's content bbox.
                let steps = self.config.zoom_steps.clone();
                let bbox = self.active_layout().content_bbox();
                // Capture the displayed view before the op so the zoom (and the
                // pan that moves with it) glide together from where it is now.
                let now = self.start_time.elapsed();
                let old_pan = self.viewport().animated_pan(now);
                let old_zoom = self.viewport().animated_zoom(now);
                let f = self.viewport_mut().zoom_ladder(forward, &steps, bbox);
                // Step rungs scroll to focus; the fit rung centers on the bbox.
                if !self.viewport().at_fit() {
                    self.settle_pan_to_focus();
                }
                self.animate_view_from(old_pan, old_zoom, now);
                if self.trace.is_enabled() {
                    let fit = if self.viewport().at_fit() { " (fit)" } else { "" };
                    self.trace.log(&format!("  -> zoom {f:.2}{fit}"));
                }
                self.sync_layout();
```

- [ ] **Step 4: `input.rs` — `ZoomFit` arm glides to the fit target**

Replace the `KeyAction::ZoomFit` arm body:

```rust
            KeyAction::ZoomFit => {
                // fit centers on the content bbox — no scroll-to-focus.
                let bbox = self.active_layout().content_bbox();
                let f = self.viewport_mut().zoom_fit(bbox);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("  -> zoom fit {f:.2}"));
                }
                self.sync_layout();
            }
```

with:

```rust
            KeyAction::ZoomFit => {
                // fit centers on the content bbox — no scroll-to-focus.
                let bbox = self.active_layout().content_bbox();
                let now = self.start_time.elapsed();
                let old_pan = self.viewport().animated_pan(now);
                let old_zoom = self.viewport().animated_zoom(now);
                let f = self.viewport_mut().zoom_fit(bbox);
                self.animate_view_from(old_pan, old_zoom, now);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("  -> zoom fit {f:.2}"));
                }
                self.sync_layout();
            }
```

- [ ] **Step 5: `input.rs` — `ZoomReset` arm glides**

Replace the `KeyAction::ZoomReset` arm body:

```rust
            KeyAction::ZoomReset => {
                self.viewport_mut().zoom_reset();
                self.scroll_to_focus();
                if self.trace.is_enabled() {
                    self.trace.log("  -> zoom 1.00");
                }
                self.sync_layout();
            }
```

with:

```rust
            KeyAction::ZoomReset => {
                let now = self.start_time.elapsed();
                let old_pan = self.viewport().animated_pan(now);
                let old_zoom = self.viewport().animated_zoom(now);
                self.viewport_mut().zoom_reset();
                self.settle_pan_to_focus();
                self.animate_view_from(old_pan, old_zoom, now);
                if self.trace.is_enabled() {
                    self.trace.log("  -> zoom 1.00");
                }
                self.sync_layout();
            }
```

- [ ] **Step 6: Render — read `animated_zoom(now)` (both backends)**

In `atlaswm/src/winit.rs`, in the `WinitEvent::Redraw` arm, change:

```rust
                    let zoom = state.viewport().zoom() as f64;
```

to:

```rust
                    let zoom = state.viewport().animated_zoom(now) as f64;
```

In `atlaswm/src/backend/drm/mod.rs`, in `render_surface`, change:

```rust
    let zoom = out_state.viewport.zoom() as f64;
```

to:

```rust
    let zoom = out_state.viewport.animated_zoom(now) as f64;
```

(`now` is already in scope in both render paths from the pan-easing sub-project.)

- [ ] **Step 7: Gate (full workspace now compiles)**

- `nix develop -c cargo build` → clean, no warnings (all `start_pan_anim`/`is_pan_animating`/`advance_pan` call sites are now renamed; no leftover references — `git grep -n "pan_anim\|start_pan_anim\|is_pan_animating\|advance_pan" atlaswm/src atlas-layout/src` should be EMPTY).
- `nix develop -c cargo clippy --workspace --all-targets` → clean.
- `nix develop -c cargo test --workspace` → all pass (346 + lerp_f32 + animated_zoom = 348). Note the count.

- [ ] **Step 8: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "$(cat <<'EOF'
feat: zoom easing — glide the ladder/fit/reset (animations sub-project 2)

The zoom verbs capture the displayed view, apply the op, settle focus, then
start one combined pan+zoom glide (animate_view_from); both backends render
animated_zoom(now). scroll_to_focus now uses the shared settle + view glide.
Disabled / 0-duration = byte-identical.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Self-Review

**1. Spec coverage:** `lerp_f32` (T1.1) ✓; `ViewAnim`+`from_zoom`/`animated_zoom`/`start_view_anim`/`is_view_animating`/`advance_view` (T1.3–4) ✓; `pan_point()`/`zoom()` stay settled (unchanged) ✓; `settle_pan_to_focus` + `scroll_to_focus` rewrite (T2.1) ✓; is_animating/advance rename (T2.2) ✓; the 3 zoom verbs start a combined glide (T2.3–5) ✓; render reads animated_zoom (T2.6) ✓; disabled/0-duration byte-identical (the `animate_view_from` enable+no-move guard + instant AnimClock) ✓; overview-entry no glide (the early returns in ZoomLadder fire before the capture) ✓; mid-glide re-trigger smooth (old_* = displayed) ✓. No gap.

**2. Placeholder scan:** none; every step has complete code + exact anchors.

**3. Type consistency:** `ViewAnim{from_pan: Point, from_zoom: f32, clock, easing}`; `start_view_anim(from_pan, from_zoom, now, duration, easing)`; `animated_pan(now)->Point`; `animated_zoom(now)->f32`; `is_view_animating(now)->bool`; `advance_view(now)`; `lerp_f32(from,to,t)->f32`; `settle_pan_to_focus`/`animate_view_from(old_pan, old_zoom, now)`/`scroll_to_focus` — all names+signatures match across T1/T2 and the call sites (state.rs is_animating/advance, the 3 input.rs zoom arms, the 2 render reads). The Task-1-only intermediate (workspace doesn't fully build until T2) is called out in T1 Step 6.

## Acceptance

- T1 fully unit-gated (pure); T2 compile + unit gated.
- **Display-gated (the user's eyes):** `Mod+z`/`Mod+scroll`/`zoom-fit`/`zoom-reset` glide the zoom (not snap); the pan rides the zoom smoothly; `duration-ms`/`curve`/`enable` tune it (shared with pan); a fast re-trigger is smooth; overview entry/exit unaffected; after a glide ends the desktop idles. `enable #false` restores instant snapping.
