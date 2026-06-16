# Animation Enabler + Viewport Pan Easing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the animation enabler (pure easing/clock core + a render-driver that rides `schedule_render`) and the first visible animation — viewport scroll-to-focus pan easing.

**Architecture:** A pure `atlas-layout::anim` module (`Easing` + `AnimClock` + `lerp_point`), a `Viewport` pan glide (settled `pan` stays the target; an optional `PanAnim` glides the displayed pan), a config block (`animations { enable duration-ms curve }`), and a render loop that reads `animated_pan(now)` and re-`schedule_render`s while `is_animating`. Time-based: each frame computes the value from absolute `now = start_time.elapsed()`, no per-frame dt. Disabled / 0-duration = byte-identical to today.

**Tech Stack:** Rust, Smithay 0.7, the pure `atlas-layout` crate + the `atlaswm` shell/backends. Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER `cargo fmt`. Commit directly to `master`. Trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Reference:** spec at `docs/superpowers/specs/2026-06-16-animation-enabler-design.md`.

---

## File Structure

- **Create** `atlas-layout/src/anim.rs` — pure `Easing` + `AnimClock` + `lerp_point` + tests. (Task 1)
- **Modify** `atlas-layout/src/lib.rs` — `pub mod anim;` + re-export. (Task 1)
- **Modify** `atlas-layout/src/viewport.rs` — `PanAnim` + `pan_anim` field + `start_pan_anim`/`animated_pan`/`is_pan_animating`/`advance_pan` + tests. (Task 2)
- **Modify** `atlaswm/src/config.rs` — `animations` block: `Config` fields, `ScalarOverrides` fields + empty/merge/resolve, the parse arm, `parse_easing`, DEFAULT_CONFIG block. (Task 3)
- **Modify** `docs/config-reference.md` — the same `animations` block (drift test). (Task 3)
- **Modify** `atlaswm/src/state.rs` — `scroll_to_focus` starts the glide; `is_animating`/`advance_animations`. (Task 4)
- **Modify** `atlaswm/src/winit.rs` + `atlaswm/src/backend/drm/mod.rs` — render reads `animated_pan(now)`; re-`schedule_render` while animating. (Task 4)

---

### Task 1: Pure animation core (`anim.rs`)

**Files:**
- Create: `atlas-layout/src/anim.rs`
- Modify: `atlas-layout/src/lib.rs`

- [ ] **Step 1: Create `atlas-layout/src/anim.rs` with this exact content:**

```rust
//! Pure animation primitives: easing curves + a normalized timeline.
//!
//! Time-based and stateless w.r.t. frame delta — each frame computes the value
//! from the absolute `now` (a `Duration` against a shared monotonic clock, i.e.
//! `AtlasState.start_time.elapsed()`). No accumulation, no per-frame `dt`.

use std::time::Duration;

use crate::geometry::Point;

/// Easing curve: maps normalized time t∈[0,1] to eased t'∈[0,1] (f(0)=0, f(1)=1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    Linear,
    #[default]
    EaseOutCubic,
    EaseInOutCubic,
}

impl Easing {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Easing::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
        }
    }
}

/// A normalized animation timeline: `start` + `duration` against the shared clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimClock {
    start: Duration,
    duration: Duration,
}

impl AnimClock {
    pub fn new(start: Duration, duration: Duration) -> Self {
        Self { start, duration }
    }

    /// Linear progress 0..1, clamped. A zero duration is instant (always 1.0);
    /// `now` before `start` is 0.0; at/after `start+duration` is 1.0.
    pub fn progress(&self, now: Duration) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        let Some(elapsed) = now.checked_sub(self.start) else {
            return 0.0;
        };
        (elapsed.as_secs_f32() / self.duration.as_secs_f32()).clamp(0.0, 1.0)
    }

    pub fn eased(&self, now: Duration, easing: Easing) -> f32 {
        easing.apply(self.progress(now))
    }

    pub fn finished(&self, now: Duration) -> bool {
        now >= self.start + self.duration
    }
}

/// Integer-point interpolation (rounded): `from` at t=0, `to` at t=1.
pub fn lerp_point(from: Point, to: Point, t: f32) -> Point {
    Point {
        x: from.x + ((to.x - from.x) as f32 * t).round() as i32,
        y: from.y + ((to.y - from.y) as f32 * t).round() as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn easing_endpoints_are_zero_and_one() {
        for e in [Easing::Linear, Easing::EaseOutCubic, Easing::EaseInOutCubic] {
            assert!((e.apply(0.0) - 0.0).abs() < 1e-6, "{e:?} f(0)");
            assert!((e.apply(1.0) - 1.0).abs() < 1e-6, "{e:?} f(1)");
        }
    }

    #[test]
    fn easing_clamps_outside_unit_interval() {
        assert_eq!(Easing::Linear.apply(-1.0), 0.0);
        assert_eq!(Easing::Linear.apply(2.0), 1.0);
    }

    #[test]
    fn easing_midpoints() {
        assert!((Easing::Linear.apply(0.5) - 0.5).abs() < 1e-6);
        // ease-out-cubic is past halfway at t=0.5 (fast start): 1-(0.5)^3 = 0.875
        assert!((Easing::EaseOutCubic.apply(0.5) - 0.875).abs() < 1e-6);
        // ease-in-out-cubic is symmetric: 0.5 at t=0.5
        assert!((Easing::EaseInOutCubic.apply(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn default_easing_is_ease_out_cubic() {
        assert_eq!(Easing::default(), Easing::EaseOutCubic);
    }

    #[test]
    fn clock_progress_endpoints_and_mid() {
        let c = AnimClock::new(ms(100), ms(200)); // 100..300
        assert_eq!(c.progress(ms(50)), 0.0, "before start");
        assert_eq!(c.progress(ms(100)), 0.0, "at start");
        assert!((c.progress(ms(200)) - 0.5).abs() < 1e-6, "mid");
        assert_eq!(c.progress(ms(300)), 1.0, "at end");
        assert_eq!(c.progress(ms(500)), 1.0, "past end");
    }

    #[test]
    fn clock_zero_duration_is_instant() {
        let c = AnimClock::new(ms(100), ms(0));
        assert_eq!(c.progress(ms(100)), 1.0);
        assert!(c.finished(ms(100)), "0-duration finishes immediately");
    }

    #[test]
    fn clock_finished_boundary() {
        let c = AnimClock::new(ms(100), ms(200));
        assert!(!c.finished(ms(299)));
        assert!(c.finished(ms(300)), "finished at exactly start+duration");
    }

    #[test]
    fn lerp_point_endpoints_and_mid() {
        let a = Point { x: 0, y: 100 };
        let b = Point { x: 200, y: 300 };
        assert_eq!(lerp_point(a, b, 0.0), a);
        assert_eq!(lerp_point(a, b, 1.0), b);
        assert_eq!(lerp_point(a, b, 0.5), Point { x: 100, y: 200 });
    }
}
```

- [ ] **Step 2: Wire the module in `atlas-layout/src/lib.rs`**

Add `pub mod anim;` to the module list and re-export the public types. Change:

```rust
pub mod geometry;
pub mod layout;
mod node;
mod resize;
pub mod viewport;

pub use geometry::{Point, Rect, Size};
```

to:

```rust
pub mod anim;
pub mod geometry;
pub mod layout;
mod node;
mod resize;
pub mod viewport;

pub use anim::{AnimClock, Easing};
pub use geometry::{Point, Rect, Size};
```

- [ ] **Step 3: Run the tests**

Run: `nix develop -c cargo test -p atlas-layout anim`
Expected: the 9 `anim::tests::*` tests PASS.

- [ ] **Step 4: Gate**

- `nix develop -c cargo build` → clean.
- `nix develop -c cargo clippy --workspace --all-targets` → clean (note: `AnimClock`/`lerp_point` are referenced by tests + re-exported, so no dead-code warning; if clippy flags `lerp_point` as unused in the non-test lib build, that's expected to resolve in Task 2 which uses it — but it should NOT warn because it is `pub` and re-exported... if it does warn, STOP and report rather than adding `allow`).
- `nix develop -c cargo test --workspace` → all pass (prior 333 + 9 = 342). Note counts.

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/anim.rs atlas-layout/src/lib.rs
git commit -m "$(cat <<'EOF'
feat(layout): pure animation core — Easing + AnimClock + lerp_point

Time-based easing curves and a normalized timeline, fully unit-tested.
Consumed by the viewport pan glide next.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: Viewport pan glide

**Files:**
- Modify: `atlas-layout/src/viewport.rs`

- [ ] **Step 1: Add imports + the `PanAnim` type + the `pan_anim` field**

In `atlas-layout/src/viewport.rs`, change the top import:

```rust
use crate::geometry::{Point, Rect, Size};
```

to:

```rust
use std::time::Duration;

use crate::anim::{lerp_point, AnimClock, Easing};
use crate::geometry::{Point, Rect, Size};
```

Then add the `PanAnim` struct just above `pub struct Viewport`:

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

Add the field to `Viewport` (which currently is `pan, zoom, at_fit, size`):

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pan: Point,
    zoom: f32,
    at_fit: bool,
    /// The output's pixel size — the visible extent at zoom 1.
    size: Size,
    /// An in-flight pan glide (scroll-to-focus easing), or `None` (settled).
    pan_anim: Option<PanAnim>,
}
```

And initialize it in `Viewport::new`. Change:

```rust
    pub fn new(size: Size) -> Self {
        Viewport { pan: Point { x: 0, y: 0 }, zoom: 1.0, at_fit: false, size }
    }
```

to:

```rust
    pub fn new(size: Size) -> Self {
        Viewport { pan: Point { x: 0, y: 0 }, zoom: 1.0, at_fit: false, size, pan_anim: None }
    }
```

- [ ] **Step 2: Write the failing tests** (add to the existing `#[cfg(test)] mod tests` block, after `scroll_to_brings_an_offscreen_rect_into_view`):

```rust
    #[test]
    fn animated_pan_glides_from_old_to_settled() {
        use std::time::Duration;
        let mut v = vp(); // pan (0,0)
        v.scroll_to(Rect::new(2000, 0, 640, 800)); // settled pan.x = 1360
        let settled = v.pan_point();
        let from = Point { x: 0, y: 0 };
        v.start_pan_anim(from, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
        // At start: displayed == from
        assert_eq!(v.animated_pan(Duration::from_millis(0)), from);
        // Mid (linear, 100/200 = 0.5): halfway
        assert_eq!(
            v.animated_pan(Duration::from_millis(100)),
            Point { x: settled.x / 2, y: 0 }
        );
        // End: displayed == settled
        assert_eq!(v.animated_pan(Duration::from_millis(200)), settled);
        // Past end: settled
        assert_eq!(v.animated_pan(Duration::from_millis(500)), settled);
    }

    #[test]
    fn is_pan_animating_tracks_the_window() {
        use std::time::Duration;
        let mut v = vp();
        assert!(!v.is_pan_animating(Duration::from_millis(0)), "none -> not animating");
        v.start_pan_anim(Point { x: 0, y: 0 }, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
        assert!(v.is_pan_animating(Duration::from_millis(100)), "mid -> animating");
        assert!(!v.is_pan_animating(Duration::from_millis(200)), "at end -> done");
        assert!(!v.is_pan_animating(Duration::from_millis(500)), "past end -> done");
    }

    #[test]
    fn advance_pan_clears_a_finished_glide_only() {
        use std::time::Duration;
        let mut v = vp();
        v.start_pan_anim(Point { x: 0, y: 0 }, Duration::from_millis(0), Duration::from_millis(200), Easing::Linear);
        v.advance_pan(Duration::from_millis(100)); // not finished -> kept
        assert!(v.is_pan_animating(Duration::from_millis(150)));
        v.advance_pan(Duration::from_millis(300)); // finished -> cleared
        // After clearing, animated_pan is just the settled pan and nothing animates.
        assert!(!v.is_pan_animating(Duration::from_millis(300)));
        assert_eq!(v.animated_pan(Duration::from_millis(300)), v.pan_point());
    }

    #[test]
    fn animated_pan_without_anim_is_settled_pan() {
        use std::time::Duration;
        let mut v = vp();
        v.pan(50, 60);
        assert_eq!(v.animated_pan(Duration::from_millis(999)), v.pan_point());
    }
```

- [ ] **Step 3: Run them to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout viewport`
Expected: FAIL — `start_pan_anim`/`animated_pan`/`is_pan_animating`/`advance_pan` not found.

- [ ] **Step 4: Add the four methods** to `impl Viewport` (place them after `scroll_to`, before the closing `}` of the impl):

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
        self.pan_anim.as_ref().map_or(false, |a| !a.clock.finished(now))
    }

    /// Drop a finished glide (called once per frame by the shell).
    pub fn advance_pan(&mut self, now: Duration) {
        if self.pan_anim.as_ref().map_or(false, |a| a.clock.finished(now)) {
            self.pan_anim = None;
        }
    }
```

- [ ] **Step 5: Run them to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout viewport`
Expected: PASS (the 4 new tests + the existing viewport tests).

- [ ] **Step 6: Gate**

- `nix develop -c cargo build` → clean.
- `nix develop -c cargo clippy --workspace --all-targets` → clean.
- `nix develop -c cargo test --workspace` → all pass (342 + 4 = 346). Note counts.

- [ ] **Step 7: Commit**

```bash
git add atlas-layout/src/viewport.rs
git commit -m "$(cat <<'EOF'
feat(layout): viewport pan glide (animated_pan / is_pan_animating)

A settled pan + an optional PanAnim that eases the displayed pan to it.
pan_point() stays the settled value (logic/hit-test); the render reads
animated_pan(now). Wired to scroll-to-focus + the render driver next.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 3: Config — `animations { enable duration-ms curve }`

**Files:**
- Modify: `atlaswm/src/config.rs`
- Modify: `docs/config-reference.md`

- [ ] **Step 1: Add the three resolved fields to `Config`**

In `atlaswm/src/config.rs`, in `pub struct Config`, after the `pub idle_command: String,` field (the last field), add:

```rust
    pub idle_command: String,
    /// Animations. `animations_enable` false (or `animation_duration` 0) =
    /// instant (byte-identical to no animations). `animation_duration` is the
    /// glide length; `animation_easing` the curve. Set by `animations { enable
    /// duration-ms curve }`.
    pub animations_enable: bool,
    pub animation_duration: std::time::Duration,
    pub animation_easing: atlas_layout::Easing,
```

- [ ] **Step 2: Add the three override fields to `ScalarOverrides` + `empty()` + `merged_with()` + `resolve()`**

In `struct ScalarOverrides`, after `idle_command: Option<String>,` add:

```rust
    idle_command: Option<String>,
    animations_enable: Option<bool>,
    animation_duration: Option<std::time::Duration>,
    animation_easing: Option<atlas_layout::Easing>,
```

In `ScalarOverrides::empty()`, after `idle_command: None,` add:

```rust
            idle_command: None,
            animations_enable: None,
            animation_duration: None,
            animation_easing: None,
```

In `merged_with()`, after `idle_command: other.idle_command.or(self.idle_command),` add:

```rust
            idle_command: other.idle_command.or(self.idle_command),
            animations_enable: other.animations_enable.or(self.animations_enable),
            animation_duration: other.animation_duration.or(self.animation_duration),
            animation_easing: other.animation_easing.or(self.animation_easing),
```

In `resolve()`, after `idle_command: self.idle_command.unwrap_or_default(),` add (defaults: ON, 150ms, ease-out-cubic):

```rust
            idle_command: self.idle_command.unwrap_or_default(),
            animations_enable: self.animations_enable.unwrap_or(true),
            animation_duration: self
                .animation_duration
                .unwrap_or(std::time::Duration::from_millis(150)),
            animation_easing: self.animation_easing.unwrap_or(atlas_layout::Easing::EaseOutCubic),
```

- [ ] **Step 3: Add the `parse_easing` helper**

In `atlaswm/src/config.rs`, just above `pub(crate) fn parse_color` (around line 1362), add:

```rust
/// Parse an easing-curve name into an `atlas_layout::Easing`.
fn parse_easing(s: &str) -> Result<atlas_layout::Easing, String> {
    match s {
        "linear" => Ok(atlas_layout::Easing::Linear),
        "ease-out-cubic" => Ok(atlas_layout::Easing::EaseOutCubic),
        "ease-in-out-cubic" => Ok(atlas_layout::Easing::EaseInOutCubic),
        other => Err(format!(
            "animations curve: unknown curve {other:?} (expected linear, ease-out-cubic, or ease-in-out-cubic)"
        )),
    }
}
```

- [ ] **Step 4: Add the `animations` parse arm**

In `atlaswm/src/config.rs`, find the `"idle" => { ... }` arm in the node-name match (the block-parsing loop). Add a new arm right after the `idle` arm's closing `}` (mirrors the `idle` block — `no_entries`, a children block, a per-child match):

```rust
            "animations" => {
                no_entries(node, "animations")?;
                let children = node
                    .children()
                    .ok_or("animations: expected a children block")?;
                for child in children.nodes() {
                    let cname = child.name().value();
                    match cname {
                        "enable" => {
                            let val = single_arg(child, "animations enable")?;
                            let b = val
                                .as_bool()
                                .ok_or("animations enable: expected a boolean (#true / #false)")?;
                            scalars.animations_enable = Some(b);
                        }
                        "duration-ms" => {
                            let val = single_arg(child, "animations duration-ms")?;
                            let v = parse_non_negative("animations duration-ms", val)?;
                            scalars.animation_duration =
                                Some(std::time::Duration::from_millis(v as u64));
                        }
                        "curve" => {
                            let s = single_arg(child, "animations curve")?
                                .as_string()
                                .ok_or("animations curve: expected a string value")?;
                            scalars.animation_easing = Some(parse_easing(s)?);
                        }
                        other => {
                            return Err(format!("animations: unknown key {other:?}"));
                        }
                    }
                }
            }
```

- [ ] **Step 5: Add the `animations` block to `DEFAULT_CONFIG`**

In `atlaswm/src/config.rs`, in the `DEFAULT_CONFIG` raw string, find the `resize {` block (around line 78) and add an `animations` block right after the `resize { ... }` block's closing `}` (before the next block). Insert exactly:

```kdl

// Animations. enable #false (or duration-ms 0) = instant. curve is one of
// linear, ease-out-cubic, ease-in-out-cubic.
animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}
```

(Match the surrounding indentation/blank-line style of the other DEFAULT_CONFIG blocks exactly — leading blank line between blocks as the file already does.)

- [ ] **Step 6: Mirror the block in `docs/config-reference.md`**

`docs/config-reference.md` embeds `DEFAULT_CONFIG` verbatim (a drift test enforces it). Add the SAME `animations { … }` block (including the two comment lines and the blank line above it) to `docs/config-reference.md` at the SAME position relative to the `resize { … }` block, so the two texts stay byte-identical.

- [ ] **Step 7: Run the config + drift tests**

Run: `nix develop -c cargo test -p atlaswm config`
Expected: PASS — in particular `config_reference_doc_matches_default_config` (proves DEFAULT_CONFIG and config-reference.md match) and the default-config-parses test.

- [ ] **Step 8: Gate**

- `nix develop -c cargo build` → clean.
- `nix develop -c cargo clippy --workspace --all-targets` → clean.
- `nix develop -c cargo test --workspace` → all pass (346, unless you added config unit tests; report the count).

- [ ] **Step 9: Commit**

```bash
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "$(cat <<'EOF'
feat(config): animations { enable duration-ms curve } block

Defaults: enabled, 150ms, ease-out-cubic. enable #false / duration-ms 0 =
instant (byte-identical to no animations). DEFAULT_CONFIG + config-reference
updated (drift test green).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 4: Shell wiring + render driver (the animation goes live)

**Files:**
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/winit.rs`
- Modify: `atlaswm/src/backend/drm/mod.rs`

This is the integration. Compile + unit gated; the FEEL is display-gated (the user's eyes). After this, `scroll_to_focus` glides and the render path drives + stops the animation.

- [ ] **Step 1: `scroll_to_focus` starts the glide**

In `atlaswm/src/state.rs`, replace the `scroll_to_focus` method body:

```rust
    pub fn scroll_to_focus(&mut self) {
        let rect = {
            let layout = self.active_layout();
            layout.focused().and_then(|id| layout.rect_of(id))
        };
        if let Some(rect) = rect {
            self.viewport_mut().scroll_to(rect);
        }
    }
```

with:

```rust
    pub fn scroll_to_focus(&mut self) {
        let rect = {
            let layout = self.active_layout();
            layout.focused().and_then(|id| layout.rect_of(id))
        };
        if let Some(rect) = rect {
            let old = self.viewport().pan_point();
            self.viewport_mut().scroll_to(rect);
            // Ease the active output's view to the new pan (the scroll-to-focus
            // glide). Disabled / 0-duration → no glide → instant (as before).
            if self.config.animations_enable {
                let new = self.viewport().pan_point();
                if new != old {
                    let now = self.start_time.elapsed();
                    let duration = self.config.animation_duration;
                    let easing = self.config.animation_easing;
                    self.viewport_mut().start_pan_anim(old, now, duration, easing);
                }
            }
        }
    }
```

- [ ] **Step 2: Add `is_animating` + `advance_animations` to `AtlasState`**

In `atlaswm/src/state.rs`, add these two methods to the `impl AtlasState` block, right after `scroll_to_focus`:

```rust
    /// Is any output's viewport mid-glide at `now`? Drives the render loop's
    /// "keep rendering while animating" continuation.
    pub fn is_animating(&self, now: std::time::Duration) -> bool {
        self.outputs.iter().any(|o| o.viewport.is_pan_animating(now))
    }

    /// Drop finished glides (called once per frame by each backend's render).
    pub fn advance_animations(&mut self, now: std::time::Duration) {
        for o in self.outputs.iter_mut() {
            o.viewport.advance_pan(now);
        }
    }
```

- [ ] **Step 3: winit — read `animated_pan(now)` + continue while animating**

In `atlaswm/src/winit.rs`, in the `WinitEvent::Redraw` arm: first, at the very top of the arm (right after `let size = ...; let damage = ...;` and before `if !state.overview {`), add a frame timestamp:

```rust
                let now = state.start_time.elapsed();
```

Then change the pan read (currently `let vp = state.viewport().pan_point();`) to:

```rust
                    let vp = state.viewport().animated_pan(now);
```

Then at the END of the `WinitEvent::Redraw` arm — after `state.space.refresh(); state.popups.cleanup(); let _ = display.flush_clients();` and before the arm's closing `}` — add the driver continuation:

```rust
                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // Animation driver: drop finished glides, and if anything is
                // still animating, ask for the next frame (winit coalesces).
                // Stops self-scheduling when the glide ends → back to on-demand.
                state.advance_animations(now);
                if state.is_animating(now) {
                    state.schedule_render();
                }
```

(Keep the existing comment block that explains the no-unconditional-redraw, if present — add the driver lines after it.)

- [ ] **Step 4: DRM — read `animated_pan(now)` + continue while animating**

In `atlaswm/src/backend/drm/mod.rs`, in `render_surface`: the line `let pan = out_state.viewport.pan_point();` (just after `let out_state = ...`). Add a frame timestamp on the line BEFORE it and switch the read:

```rust
    let now = state.start_time.elapsed();
    let pan = out_state.viewport.animated_pan(now);
    let zoom = out_state.viewport.zoom() as f64;
```

Then at the END of `render_surface` — after `let _ = state.display_handle.flush_clients();` and BEFORE the GPU-hang-resilience block (`if render_ok { … }`) — add the driver continuation (`now` is in scope from above; the `&mut state.backend` borrow has ended, so `advance_animations`/`is_animating`/`schedule_render` are reachable, same as the gpu_health block):

```rust
    let _ = state.display_handle.flush_clients();

    // Animation driver: drop finished glides; if anything is still animating,
    // schedule the next frame. On a presented frame the surface is
    // WaitingForVblank, so this sets `pending` and the vblank re-renders →
    // vblank-paced glide. Stops when the glide ends → back to idle.
    state.advance_animations(now);
    if state.is_animating(now) {
        state.schedule_render();
    }
```

(The GPU-hang-resilience `if render_ok { … }` block stays AFTER this.)

- [ ] **Step 5: Gate**

- `nix develop -c cargo build` → clean, no warnings.
- `nix develop -c cargo clippy --workspace --all-targets` → clean.
- `nix develop -c cargo test --workspace` → all pass (same count as Task 3 — no new tests; behavior preserved at the unit level). Note the count.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "$(cat <<'EOF'
feat: viewport scroll-to-focus pan easing (animation enabler live)

scroll_to_focus starts a pan glide (when animations enabled + the pan
moved); both backends render animated_pan(now) and re-schedule_render while
is_animating, then stop — the animation rides render scheduling and idles
when done. Disabled / 0-duration = instant, byte-identical to before.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Self-Review

**1. Spec coverage:** pure `Easing`/`AnimClock`/`lerp_point` (T1) ✓; `Viewport` `PanAnim`/`start_pan_anim`/`animated_pan`/`is_pan_animating`/`advance_pan` (T2) ✓; config `animations { enable duration-ms curve }` → 3 Config fields, defaults ON/150ms/ease-out-cubic, DEFAULT_CONFIG + config-reference + drift (T3) ✓; `scroll_to_focus` glide + `is_animating`/`advance_animations` (T4 S1–2) ✓; render reads `animated_pan(now)` + re-schedule-while-animating on BOTH backends (T4 S3–4) ✓; disabled/0-duration byte-identical (the `if animations_enable` guard + 0-duration AnimClock instant) ✓. No spec requirement uncovered.

**2. Placeholder scan:** no TBD/TODO; every code step has complete code + exact anchors.

**3. Type consistency:** `Easing` (variants `Linear`/`EaseOutCubic`/`EaseInOutCubic`, `Default`=`EaseOutCubic`) used identically in anim.rs, the re-export, config (`atlas_layout::Easing`), and viewport. `AnimClock::{new, progress, eased, finished}`, `lerp_point(from,to,t)`, `start_pan_anim(from, now, duration, easing)`, `animated_pan(now)`, `is_pan_animating(now)`, `advance_pan(now)`, `is_animating(now)`/`advance_animations(now)` — names + signatures match across tasks. `animation_duration: Duration` / `animation_easing: Easing` / `animations_enable: bool` consistent in Config, overrides, resolve, and the `scroll_to_focus` reads. `now: std::time::Duration` is `start_time.elapsed()` everywhere.

## Acceptance

- Tasks 1–3 are fully unit-gated (pure core + viewport + config/drift). Task 4 is compile + unit gated.
- **Display-gated (the user's eyes — the whole point):** the view *glides* to the focused window instead of jumping; 150 ms ease-out-cubic feels right; `animations { duration-ms / curve / enable }` tunes it (and `enable #false` restores the instant jump); the glide stays smooth for its full duration; **and after a glide ends the desktop returns to idle** (the driver stops self-scheduling — also exercises render-scheduling's idle behaviour, the pending `~/atlas-idle-wakeups.sh` test).
