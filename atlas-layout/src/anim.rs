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
        if self.duration.is_zero() {
            return true;
        }
        now >= self.start + self.duration
    }
}

/// Integer-point interpolation (rounded): `from` at t=0, `to` at t=1.
pub fn lerp_point(from: Point, to: Point, t: f32) -> Point {
    Point {
        x: (from.x as f32 + (to.x as f32 - from.x as f32) * t).round() as i32,
        y: (from.y as f32 + (to.y as f32 - from.y as f32) * t).round() as i32,
    }
}

/// Scalar interpolation: `from` at t=0, `to` at t=1.
pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// A glide of a point from `from` to `to` over `clock`. Self-contained (unlike
/// the viewport's `ViewAnim`, which reads its settled target off the `Viewport`)
/// — a window has no such holder, so both ends live here. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointAnim {
    from: Point,
    to: Point,
    clock: AnimClock,
    easing: Easing,
}

impl PointAnim {
    pub fn new(from: Point, to: Point, now: Duration, duration: Duration, easing: Easing) -> Self {
        Self { from, to, clock: AnimClock::new(now, duration), easing }
    }

    /// The eased point at `now` (settles to `to` once finished).
    pub fn current(&self, now: Duration) -> Point {
        if self.clock.finished(now) {
            self.to
        } else {
            lerp_point(self.from, self.to, self.clock.eased(now, self.easing))
        }
    }

    pub fn finished(&self, now: Duration) -> bool {
        self.clock.finished(now)
    }
}

/// A glide of a size `(w, h)` from `from` to `to` over `clock`. Sibling of
/// `PointAnim` (same self-contained both-ends model — a window has no holder
/// for its settled size mid-glide). Used by the window size-scale animation
/// (3b): the eased size drives a per-axis render rescale of the window. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeAnim {
    from: (i32, i32),
    to: (i32, i32),
    clock: AnimClock,
    easing: Easing,
}

impl SizeAnim {
    pub fn new(
        from: (i32, i32),
        to: (i32, i32),
        now: Duration,
        duration: Duration,
        easing: Easing,
    ) -> Self {
        Self { from, to, clock: AnimClock::new(now, duration), easing }
    }

    /// The eased size at `now` (settles to `to` once finished). Each axis is
    /// lerped (rounded) and clamped to ≥1 — a 0 dimension makes a degenerate
    /// (zero-scale) `RescaleRenderElement`.
    pub fn current(&self, now: Duration) -> (i32, i32) {
        if self.clock.finished(now) {
            return (self.to.0.max(1), self.to.1.max(1));
        }
        let t = self.clock.eased(now, self.easing);
        let w = (self.from.0 as f32 + (self.to.0 as f32 - self.from.0 as f32) * t).round() as i32;
        let h = (self.from.1 as f32 + (self.to.1 as f32 - self.from.1 as f32) * t).round() as i32;
        (w.max(1), h.max(1))
    }

    pub fn finished(&self, now: Duration) -> bool {
        self.clock.finished(now)
    }
}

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
        // ease-in-out-cubic strictly below 0.5 (the t<0.5 branch): 4*0.25^3 = 0.0625
        assert!((Easing::EaseInOutCubic.apply(0.25) - 0.0625).abs() < 1e-6);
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
        // negative deltas
        let c = Point { x: 200, y: 0 };
        let d = Point { x: 0, y: -100 };
        assert_eq!(lerp_point(c, d, 0.0), c);
        assert_eq!(lerp_point(c, d, 1.0), d);
        assert_eq!(lerp_point(c, d, 0.5), Point { x: 100, y: -50 });
    }

    #[test]
    fn lerp_f32_endpoints_and_mid() {
        assert_eq!(lerp_f32(1.0, 0.5, 0.0), 1.0);
        assert_eq!(lerp_f32(1.0, 0.5, 1.0), 0.5);
        assert!((lerp_f32(1.0, 0.5, 0.5) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn point_anim_current_from_eased_to() {
        let a = PointAnim::new(
            Point { x: 0, y: 0 },
            Point { x: 200, y: 100 },
            ms(0),
            ms(200),
            Easing::Linear,
        );
        assert_eq!(a.current(ms(0)), Point { x: 0, y: 0 }, "from at start");
        assert_eq!(a.current(ms(100)), Point { x: 100, y: 50 }, "eased mid");
        assert_eq!(a.current(ms(200)), Point { x: 200, y: 100 }, "to at end");
        assert_eq!(a.current(ms(500)), Point { x: 200, y: 100 }, "to past end");
        assert!(!a.finished(ms(100)));
        assert!(a.finished(ms(200)));
    }

    #[test]
    fn size_anim_current_from_eased_to() {
        let a = SizeAnim::new((100, 200), (300, 400), ms(0), ms(200), Easing::Linear);
        assert_eq!(a.current(ms(0)), (100, 200), "from at start");
        assert_eq!(a.current(ms(100)), (200, 300), "eased mid");
        assert_eq!(a.current(ms(200)), (300, 400), "to at end");
        assert_eq!(a.current(ms(500)), (300, 400), "to past end");
        assert!(!a.finished(ms(100)));
        assert!(a.finished(ms(200)));
    }

    #[test]
    fn size_anim_zero_duration_is_instant() {
        let a = SizeAnim::new((100, 200), (300, 400), ms(0), ms(0), Easing::Linear);
        assert!(a.finished(ms(0)), "0-duration finishes immediately");
        assert_eq!(a.current(ms(0)), (300, 400), "settles to `to` at once");
    }

    #[test]
    fn size_anim_clamps_dims_to_at_least_one() {
        // Shrinking toward 0 must never produce a 0 (degenerate rescale).
        let a = SizeAnim::new((10, 10), (0, 0), ms(0), ms(200), Easing::Linear);
        // Past end: the settled `to` is also clamped.
        assert_eq!(a.current(ms(500)), (1, 1), "settled 0 clamped to 1");
        // Mid-glide eased value also clamped (never below 1).
        let (w, h) = a.current(ms(199));
        assert!(w >= 1 && h >= 1, "eased dims clamped: ({w}, {h})");
    }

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
        assert!((a.scale(Duration::from_millis(500)) - 1.0).abs() < 1e-6);
        assert!((a.alpha(Duration::from_millis(500)) - 1.0).abs() < 1e-6);
        let z = OpenAnim::new(Duration::ZERO, Duration::ZERO, Easing::Linear);
        assert!((z.scale(Duration::ZERO) - 1.0).abs() < 1e-6);
        assert!((z.alpha(Duration::ZERO) - 1.0).abs() < 1e-6);
        assert!(z.finished(Duration::ZERO));
    }
}
