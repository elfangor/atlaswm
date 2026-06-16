# Animation enabler + viewport pan easing — design

**Date:** 2026-06-16
**Status:** design approved by the user ("good for me", with the recommended
calls A–E); spec for async review while the user is away.
**Milestone:** the first sub-project of the **animations** milestone. Render
scheduling (#22/#23) is the on-demand foundation; this adds the *opposite* —
driving renders for an animation's duration — plus the first visible animation.

## Decomposition (the whole milestone)

Animations is too large for one spec. Sub-projects, each its own spec, each
feel-gated by the user's eyes:

1. **This: the enabler + viewport pan easing** — the pure easing/clock core, the
   render-driver loop that rides `schedule_render`, config, and ONE first
   animation (scroll-to-focus pan glide) to exercise + prove it.
2. Later: window open/close, window move/swap/eject reflow, zoom easing,
   focus-travel polish, etc. — each builds on this enabler.

## Approved decisions

- **A. First animation:** viewport pan / scroll-to-focus easing (the most
  fundamental feel of the infinite plane).
- **B. Default:** ON, snappy — 150 ms `ease-out-cubic` — fully config-tunable
  with a master `enable`. Disabled = today's instant behavior, byte-identical.
- **C. Pure core location:** `atlas-layout` (Viewport lives there; it's pure math).
- **D. Scope of this sub-project:** enabler + pan easing ONLY.
- **E. Driver mechanism:** vblank-paced self-`schedule_render` while animating.

## Architecture

### 1. Pure animation core — `atlas-layout/src/anim.rs` (new, unit-tested)

Time-based, stateless w.r.t. frame delta: each frame computes the value from the
absolute `now` (a `Duration` measured against the shared monotonic clock,
`AtlasState.start_time.elapsed()`). No accumulation, no per-frame `dt`.

```rust
/// Easing curve: maps normalized time t∈[0,1] to eased t'∈[0,1], f(0)=0, f(1)=1.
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
                if t < 0.5 { 4.0 * t * t * t }
                else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
            }
        }
    }
}

/// A normalized animation timeline.
#[derive(Debug, Clone, Copy)]
pub struct AnimClock { start: Duration, duration: Duration }
impl AnimClock {
    pub fn new(start: Duration, duration: Duration) -> Self { Self { start, duration } }
    /// Linear progress 0..1, clamped. duration 0 → always 1.0 (instant);
    /// now < start → 0.0; now ≥ start+duration → 1.0.
    pub fn progress(&self, now: Duration) -> f32 { /* (now-start)/duration clamped */ }
    pub fn eased(&self, now: Duration, e: Easing) -> f32 { e.apply(self.progress(now)) }
    pub fn finished(&self, now: Duration) -> bool { now >= self.start + self.duration }
}

/// Integer-point interpolation (rounded). Used for the pan.
pub fn lerp_point(from: Point, to: Point, t: f32) -> Point { /* from + (to-from)*t, round */ }
```

### 2. Viewport pan animation — `atlas-layout/src/viewport.rs` (modify, unit-tested)

The settled `pan` stays the target; an optional in-flight animation glides the
**displayed** pan from the old value to it.

```rust
struct PanAnim { from: Point, clock: AnimClock, easing: Easing }
// new field on Viewport: pan_anim: Option<PanAnim>

impl Viewport {
    /// Begin gliding the displayed pan from `from` to the current settled pan.
    pub fn start_pan_anim(&mut self, from: Point, now: Duration, duration: Duration, easing: Easing) { … }
    /// The pan to RENDER at `now`: the eased value while animating, else settled.
    pub fn animated_pan(&self, now: Duration) -> Point {
        match &self.pan_anim {
            Some(a) if !a.clock.finished(now) =>
                lerp_point(a.from, self.pan_point(), a.clock.eased(now, a.easing)),
            _ => self.pan_point(),
        }
    }
    /// Still gliding at `now`?
    pub fn is_pan_animating(&self, now: Duration) -> bool {
        self.pan_anim.as_ref().map_or(false, |a| !a.clock.finished(now))
    }
    /// Clear a finished animation (called once per frame by the shell).
    pub fn advance_pan(&mut self, now: Duration) {
        if self.pan_anim.as_ref().map_or(false, |a| a.clock.finished(now)) { self.pan_anim = None; }
    }
}
```

`pan_point()` keeps returning the **settled** pan (used by logic / hit-testing);
only the render reads `animated_pan(now)`. (Any existing pan mutation — a zoom
verb, a manual pan keybind — leaves `pan_anim` as-is; only `scroll_to_focus`
starts one in this sub-project, so manual pans/zoom stay instant, which is the
right feel for direct manipulation.)

### 3. Shell wiring — `atlaswm/src/state.rs`

`scroll_to_focus` captures the old pan, scrolls, and (if enabled + the pan
actually moved) starts the glide:

```rust
pub fn scroll_to_focus(&mut self) {
    let rect = …;
    if let Some(rect) = rect {
        let old = self.viewport().pan_point();
        self.viewport_mut().scroll_to(rect);
        if self.config.animations_enable {
            let new = self.viewport().pan_point();
            if new != old {
                let now = self.start_time.elapsed();
                let (d, e) = (self.config.animation_duration, self.config.animation_easing);
                self.viewport_mut().start_pan_anim(old, now, d, e);
            }
        }
    }
}
```

Plus two AtlasState helpers the render-driver uses:

```rust
pub fn is_animating(&self, now: Duration) -> bool {
    self.outputs.iter().any(|o| o.viewport.is_pan_animating(now))
}
pub fn advance_animations(&mut self, now: Duration) {
    for o in self.outputs.iter_mut() { o.viewport.advance_pan(now); }
}
```

### 4. Render-driver loop — `backend/drm/mod.rs` + `winit.rs`

- The render reads `out_state.viewport.animated_pan(now)` (DRM `render_surface`)
  / `state.viewport().animated_pan(now)` (winit Redraw), `now =
  start_time.elapsed()`, in place of `pan_point()`. Label placement (which reads
  the pan) uses the same `now`.
- After a frame, `state.advance_animations(now)` clears finished glides, and **if
  `state.is_animating(now)`, call `schedule_render()` again** → the animation
  self-sustains at vblank rate for its duration, then stops (back to on-demand
  idle). DRM: at the end of `render_surface`. winit: at the end of the Redraw
  arm. (winit currently only redraws via `schedule_render` triggers; this adds
  the while-animating continuation.)

This is the entire interaction with render scheduling: an animation is just a
client of `schedule_render` that keeps asking for the next frame until done.

### 5. Config — `atlaswm/src/config.rs`

```kdl
animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"   // linear | ease-out-cubic | ease-in-out-cubic
}
```

→ `Config { animations_enable: bool (default true), animation_duration: Duration
(default 150ms), animation_easing: Easing (default EaseOutCubic) }`. A bad curve
string is a config error (last-good kept, like other config). Commented block in
DEFAULT_CONFIG + config-reference (the `include_str!` drift test stays green).
`enable #false` (or `duration-ms 0`) → `scroll_to_focus` never starts a glide →
**byte-identical to today** (the safety argument).

## Edge cases

- **Animation interrupted mid-glide** (focus moves again before the first glide
  ends): `scroll_to_focus` re-captures `old = current settled pan` (not the
  animated displayed pan) and starts a fresh glide to the new target. The
  displayed pan jumps from the eased position to the new `from`=settled — but
  since `old` is the *settled* pan and the previous glide was heading there, the
  visible discontinuity is small. (A "retarget from the current displayed pan"
  refinement is a noted follow-up; out of scope here.)
- **VT-resume / output changes:** a glide is just `Option<PanAnim>` on the
  viewport; it finishes by wall-clock `now` and clears on the next
  `advance_pan`. Nothing special needed.
- **Hit-testing during a glide:** pointer logic uses the settled `pan_point()`,
  so for the ~150 ms glide the hit-test geometry can differ slightly from the
  displayed (eased) frame. Accepted (brief; the user isn't usually clicking
  mid-focus-travel). Noted.
- **Disabled:** no glide ever starts; `animated_pan == pan_point`; `is_animating`
  always false; the driver never self-schedules. Behavior-neutral.

## Testing

- **Pure unit (`anim.rs`):** `Easing::apply` endpoints (f(0)=0, f(1)=1) + a
  midpoint per curve + clamping outside [0,1]; `AnimClock::progress`
  (before-start=0, at-start=0, mid=0.5, at-end=1, past-end=1, **duration 0 → 1**);
  `finished`; `lerp_point` (t=0→from, t=1→to, t=0.5→midpoint rounded).
- **Pure unit (`viewport.rs`):** `animated_pan` = `from` at start, = settled at
  end, eased between; `is_pan_animating` true mid-glide / false before-start &
  after-end & when None; `advance_pan` clears a finished glide, keeps an active
  one; a disabled-equivalent (no `start_pan_anim`) → `animated_pan == pan_point`.
- **Build / clippy / workspace + config drift test green.**
- **Display-gated (the user's eyes — the whole point):** does the view *glide*
  to the focused window instead of jumping; is 150 ms ease-out the right feel;
  does `duration-ms`/`curve`/`enable` tune it; does it stay smooth (the driver
  keeps rendering for the duration); is interrupting a glide acceptable; and —
  tie-in — does an idle desktop still drop to low wakeups *after* a glide ends
  (i.e. the driver correctly stops self-scheduling).

## Non-goals (this sub-project)

- Any animation other than scroll-to-focus pan (window open/close, move/reflow,
  zoom easing — later sub-projects).
- Animating manual pan keybinds or zoom verbs (direct manipulation stays instant).
- Retarget-from-displayed-pan on interrupt (noted follow-up).
- Hit-testing at the eased pan.
- Per-output animation precision beyond what falls out (only the active output's
  viewport animates here).

## Dependency note

Rides on render scheduling, whose idle-drop is still unverified (the pending
kill-Claude `~/atlas-idle-wakeups.sh` test). Animations work regardless (they
explicitly drive renders), but the display-gated acceptance above should confirm
that after a glide finishes the compositor returns to idle — which also exercises
the render-scheduling idle behavior. See the `render-scheduling-idle-test-pending`
memory.
