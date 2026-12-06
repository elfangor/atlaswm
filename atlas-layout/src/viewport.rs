//! An output-owned view into a plane: where you're looking (`pan`), how
//! zoomed (`zoom` + `at_fit`), and the output's pixel size. Pure — no
//! plane geometry. The M3e zoom ladder + scroll-to-focus live here now;
//! a plane no longer stores a viewport (so one plane can be shown by
//! several outputs at different pan/zoom). Spec:
//! docs/superpowers/specs/2026-06-13-m5-drm-backend-design.md §2.

use std::time::Duration;

use crate::anim::{lerp_f32, lerp_point, AnimClock, Easing};
use crate::geometry::{Point, Rect, Size};

/// Margin around the fit-plane bounding box, plane px each side.
const FIT_MARGIN: i32 = 32;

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pan: Point,
    zoom: f32,
    at_fit: bool,
    /// The output's pixel size — the visible extent at zoom 1.
    size: Size,
    /// An in-flight view glide (scroll-to-focus + zoom easing), or `None`.
    view_anim: Option<ViewAnim>,
}

impl Viewport {
    pub fn new(size: Size) -> Self {
        Viewport { pan: Point { x: 0, y: 0 }, zoom: 1.0, at_fit: false, size, view_anim: None }
    }

    pub fn pan_point(&self) -> Point {
        self.pan
    }
    pub fn zoom(&self) -> f32 {
        self.zoom
    }
    pub fn at_fit(&self) -> bool {
        self.at_fit
    }

    /// Output-local pixel position (before the exclusive-zone `content_offset`)
    /// where a plane point is drawn. The exact inverse of the screen→plane
    /// transform input uses (`(local - content_offset) / zoom + pan`): caller
    /// adds its own `content_offset`. At `zoom == 1` this is exactly `plane - pan`;
    /// at other zooms it is best-effort (rounded), matching the renderer.
    pub fn plane_to_screen(&self, plane: Point) -> Point {
        Point {
            x: (((plane.x - self.pan.x) as f32) * self.zoom).round() as i32,
            y: (((plane.y - self.pan.y) as f32) * self.zoom).round() as i32,
        }
    }
    pub fn size(&self) -> Size {
        self.size
    }
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
    }

    /// The plane rect visible on screen is `size / zoom` at the pan origin.
    pub fn visible_size(&self) -> Size {
        Size {
            w: (self.size.w as f32 / self.zoom) as i32,
            h: (self.size.h as f32 / self.zoom) as i32,
        }
    }

    /// The plane point at the center of the visible region (anchor-set).
    pub fn viewport_center(&self) -> Point {
        let v = self.visible_size();
        Point { x: self.pan.x + v.w / 2, y: self.pan.y + v.h / 2 }
    }

    /// Free panning (screen px; zoomed out covers more plane). Unbounded.
    pub fn pan(&mut self, dx: i32, dy: i32) {
        let dx = (dx as f32 / self.zoom) as i32;
        let dy = (dy as f32 / self.zoom) as i32;
        self.pan.x = self.pan.x.saturating_add(dx);
        self.pan.y = self.pan.y.saturating_add(dy);
    }

    /// Pan so `p` sits at the center of the visible region (anchor-jump).
    pub fn center_on(&mut self, p: Point) {
        let v = self.visible_size();
        self.pan = Point { x: p.x.saturating_sub(v.w / 2), y: p.y.saturating_sub(v.h / 2) };
    }

    /// Set an absolute zoom factor, keeping the visible center fixed. The
    /// shell calls `scroll_to(focus_rect)` afterward to keep focus in view
    /// (focus lives on the plane now).
    pub fn zoom_set(&mut self, f: f32) {
        let f = f.clamp(0.01, 1.0);
        let old = self.visible_size();
        let cx = self.pan.x + old.w / 2;
        let cy = self.pan.y + old.h / 2;
        self.zoom = f;
        self.at_fit = false;
        let new = self.visible_size();
        self.pan = Point { x: cx - new.w / 2, y: cy - new.h / 2 };
    }

    /// Jump back to 100%.
    pub fn zoom_reset(&mut self) {
        self.zoom_set(1.0);
    }

    /// The factor that fits `bbox` (+margin) in the viewport, clamped to <= 1.0.
    fn fit_factor(&self, bbox: Rect) -> f32 {
        let w = bbox.w + 2 * FIT_MARGIN;
        let h = bbox.h + 2 * FIT_MARGIN;
        (self.size.w as f32 / w as f32).min(self.size.h as f32 / h as f32).clamp(0.01, 1.0)
    }

    /// Zoom to a content bbox (+margin), clamped to <= 1.0, centered on it.
    /// `None` (empty plane) is a no-op. Returns the resulting factor.
    pub fn zoom_fit(&mut self, bbox: Option<Rect>) -> f32 {
        let Some(bbox) = bbox else {
            return self.zoom;
        };
        let f = self.fit_factor(bbox);
        self.zoom = f;
        self.at_fit = true;
        let w = bbox.w + 2 * FIT_MARGIN;
        let h = bbox.h + 2 * FIT_MARGIN;
        let visible = self.visible_size();
        self.pan = Point {
            x: bbox.x - FIT_MARGIN + (w - visible.w) / 2,
            y: bbox.y - FIT_MARGIN + (h - visible.h) / 2,
        };
        f
    }

    /// Step the ladder: steps (descending), then fit as the last rung. Only
    /// the steps closer than the fit are rungs: a step at or past it would
    /// show more empty plane than the fit. Zooming out goes to the next rung
    /// below the current zoom (fit after the last step); zooming in, to the
    /// next step above it. It stops at both ends (no wrap). `bbox` feeds the
    /// fit rung (`None`: empty plane, no fit). Returns the resulting factor,
    /// or `None` when nothing changed.
    pub fn zoom_ladder(&mut self, forward: bool, steps: &[f32], bbox: Option<Rect>) -> Option<f32> {
        // Steps closer than this are the same rung (float noise, a pinch
        // landing a hair off a step).
        const EPS: f32 = 0.001;
        if steps.is_empty() {
            return None;
        }
        let fit = bbox.map(|b| self.fit_factor(b));
        let rungs = steps.iter().copied().filter(|s| fit.is_none_or(|f| *s > f + EPS));
        let z = self.zoom;
        if forward {
            if self.at_fit {
                return None;
            }
            if let Some(s) = rungs.filter(|s| *s < z - EPS).reduce(f32::max) {
                self.zoom_set(s);
                return Some(self.zoom);
            }
            bbox.map(|b| self.zoom_fit(Some(b)))
        } else {
            let s = rungs.filter(|s| *s > z + EPS).reduce(f32::min)?;
            self.zoom_set(s);
            Some(self.zoom)
        }
    }

    /// Pull the view back onto `bbox` after content shrinks (e.g. a window
    /// closed) so it no longer shows empty plane beyond the content's edges.
    ///
    /// On each axis this is the *minimal* move into the band of pans that show
    /// no avoidable dead space. When the content is larger than the viewport
    /// that band is `[start, end - visible]` (clamp inside the content); when
    /// it's smaller it's `[end - visible, start]` (the content stays fully
    /// visible) — both are `clamp(pan, min(a,b), max(a,b))` with `a = start`,
    /// `b = end - visible`. Minimal-move means content that's already fully
    /// visible (e.g. a half-width window with slack on both sides) does NOT
    /// jump. Pure; the shell calls `scroll_to(focus)` after so the focused
    /// window is still guaranteed visible. Only meaningful after a
    /// content-shrinking op — free panning is intentionally never clamped.
    pub fn settle_to_content(&mut self, bbox: Rect) {
        let vis = self.visible_size();
        let (ax, bx) = (bbox.x, bbox.right() - vis.w);
        self.pan.x = self.pan.x.clamp(ax.min(bx), ax.max(bx));
        let (ay, by) = (bbox.y, bbox.bottom() - vis.h);
        self.pan.y = self.pan.y.clamp(ay.min(by), ay.max(by));
    }

    /// Slide the view the minimal distance that makes `target` (a
    /// plane-coord rect, e.g. the focused window) fully visible. Oversized
    /// targets align their top-left. The old `Layout::scroll_to_focus`,
    /// now pure on (viewport, target).
    pub fn scroll_to(&mut self, target: Rect) {
        let visible = self.visible_size();
        let vp = Rect::new(self.pan.x, self.pan.y, visible.w, visible.h);
        if vp.contains_rect(&target) {
            return;
        }
        if target.x < vp.x || target.w >= vp.w {
            self.pan.x = target.x;
        } else if target.right() > vp.right() {
            self.pan.x = target.right() - vp.w;
        }
        if target.y < vp.y || target.h >= vp.h {
            self.pan.y = target.y;
        } else if target.bottom() > vp.bottom() {
            self.pan.y = target.bottom() - vp.h;
        }
    }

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
        self.view_anim =
            Some(ViewAnim { from_pan, from_zoom, clock: AnimClock::new(now, duration), easing });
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

    /// Pinch-to-zoom around a focal point: set zoom to `f` while keeping the
    /// plane point currently under `focal` fixed on screen. `focal` is screen px
    /// relative to the visible region's top-left (output-local minus the content
    /// offset). Unlike `zoom_set` (which keeps the centre fixed), this keeps the
    /// fingers' point fixed. Clamped to (0, 1].
    pub fn zoom_set_around(&mut self, f: f32, focal_x: i32, focal_y: i32) {
        let f = f.clamp(0.01, 1.0);
        let plane_x = self.pan.x + (focal_x as f32 / self.zoom) as i32;
        let plane_y = self.pan.y + (focal_y as f32 / self.zoom) as i32;
        self.zoom = f;
        self.at_fit = false;
        self.pan = Point {
            x: plane_x - (focal_x as f32 / f) as i32,
            y: plane_y - (focal_y as f32 / f) as i32,
        };
    }

    /// Cancel an in-flight view glide so direct manipulation (touch pan/pinch)
    /// snaps to — and is read from — the settled value, not an eased ghost.
    pub fn cancel_view_anim(&mut self) {
        self.view_anim = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp() -> Viewport {
        Viewport::new(Size { w: 1280, h: 800 })
    }

    #[test]
    fn visible_size_and_pan_scale_with_zoom() {
        let mut v = vp();
        assert_eq!(v.visible_size(), Size { w: 1280, h: 800 });
        v.zoom_set(0.5);
        assert_eq!(v.visible_size(), Size { w: 2560, h: 1600 });
        let x0 = v.pan_point().x;
        v.pan(100, 0); // 100 screen px = 200 plane px at 0.5
        assert_eq!(v.pan_point().x - x0, 200);
    }

    #[test]
    fn zoom_set_around_keeps_focal_point_fixed() {
        let mut v = vp();
        v.center_on(Point { x: 4000, y: 2000 });
        let (fx, fy) = (300, 250); // focal, relative to visible-region origin
        let plane_of_focal = |v: &Viewport| Point {
            x: v.pan_point().x + (fx as f32 / v.zoom()) as i32,
            y: v.pan_point().y + (fy as f32 / v.zoom()) as i32,
        };
        let before = plane_of_focal(&v);
        v.zoom_set_around(0.5, fx, fy);
        assert_eq!(v.zoom(), 0.5);
        let after = plane_of_focal(&v);
        // The plane point under the fingers stays put (within rounding).
        assert!((before.x - after.x).abs() <= 2, "x {} ~ {}", before.x, after.x);
        assert!((before.y - after.y).abs() <= 2, "y {} ~ {}", before.y, after.y);
    }

    #[test]
    fn zoom_keeps_the_visible_center_fixed() {
        let mut v = vp();
        v.pan(-320, 0); // pan (-320, 0)
        v.zoom_set(0.5);
        assert_eq!(v.pan_point(), Point { x: -960, y: -400 }, "center preserved");
        v.zoom_set(1.0);
        assert_eq!(v.pan_point(), Point { x: -320, y: 0 });
    }

    #[test]
    fn center_on_and_viewport_center_round_trip_with_zoom() {
        let mut v = vp();
        v.zoom_set(0.5); // visible 2560x1600
        v.center_on(Point { x: 0, y: 0 });
        assert_eq!(v.pan_point(), Point { x: -1280, y: -800 });
        assert_eq!(v.viewport_center(), Point { x: 0, y: 0 });
    }

    #[test]
    fn fit_covers_bbox_with_margin_and_clamps() {
        let mut v = vp();
        let f = v.zoom_fit(Some(Rect::new(0, 0, 3280, 800)));
        let expected = (1280.0_f32 / 3344.0).min(800.0 / 864.0).min(1.0);
        assert!((f - expected).abs() < 1e-3, "got {f}, want {expected}");
        assert!(v.at_fit());
        let visible_w = (1280.0 / f) as i32;
        let bbox_center_x = (-32 + (3280 + 32)) / 2;
        assert_eq!(v.pan_point().x, bbox_center_x - visible_w / 2);
    }

    #[test]
    fn fit_none_bbox_is_a_noop() {
        let mut v = vp();
        let before = v.zoom();
        assert_eq!(v.zoom_fit(None), before);
        assert!(!v.at_fit());
    }

    #[test]
    fn ladder_steps_out_to_fit_and_stops_at_both_ends() {
        const STEPS: [f32; 2] = [1.0, 0.5];
        // A big plane: its overview (~39 %) is farther out than every step.
        let bbox = Some(Rect::new(0, 0, 3000, 2000));
        let mut v = vp();
        v.pan(300, 200);
        let pan = v.pan_point();
        assert_eq!(v.zoom_ladder(false, &STEPS, bbox), None, "zoom in at 100 %: nothing");
        assert_eq!((v.zoom(), v.at_fit(), v.pan_point()), (1.0, false, pan));
        v.zoom_ladder(true, &STEPS, bbox); // 1.0 -> 0.5
        assert_eq!(v.zoom(), 0.5);
        v.zoom_ladder(true, &STEPS, bbox); // 0.5 -> fit
        assert!(v.at_fit());
        assert_eq!(v.zoom_ladder(true, &STEPS, bbox), None, "zoom out at fit: nothing");
        assert!(v.at_fit());
        v.zoom_ladder(false, &STEPS, bbox); // fit -> 0.5
        assert_eq!(v.zoom(), 0.5);
        v.zoom_ladder(false, &STEPS, bbox); // 0.5 -> 1.0
        assert_eq!(v.zoom(), 1.0);
    }

    #[test]
    fn ladder_skips_steps_the_overview_already_beats() {
        // A small plane fits at ~93 %: 50 % would show more empty plane than
        // the overview, so the ladder goes 100 % -> overview, and back.
        const STEPS: [f32; 2] = [1.0, 0.5];
        let bbox = Some(Rect::new(0, 0, 640, 800));
        let mut v = vp();
        v.zoom_ladder(true, &STEPS, bbox);
        assert!(v.at_fit(), "100 % -> overview, not 50 %");
        assert!(v.zoom() > 0.9, "overview of a small plane: {}", v.zoom());
        v.zoom_ladder(false, &STEPS, bbox);
        assert_eq!((v.zoom(), v.at_fit()), (1.0, false), "overview -> 100 %");
    }

    #[test]
    fn ladder_out_from_between_rungs_goes_to_the_next_step_out() {
        // A pinch left the zoom at 60 %: zooming out goes to 50 %, the next
        // step out, before the overview.
        let mut v = vp();
        v.zoom_set(0.6);
        v.zoom_ladder(true, &[1.0, 0.5], Some(Rect::new(0, 0, 3000, 2000)));
        assert_eq!((v.zoom(), v.at_fit()), (0.5, false));
    }

    #[test]
    fn ladder_in_from_between_rungs_goes_to_100() {
        // A touchpad pinch leaves the zoom between rungs.
        let mut v = vp();
        v.zoom_set(0.8);
        v.zoom_ladder(false, &[1.0, 0.5], None);
        assert_eq!(v.zoom(), 1.0);
    }

    #[test]
    fn settle_pulls_back_trailing_dead_space() {
        // Content 0..1920 (wider than the 1280 viewport); the view is panned to
        // 1280..2560, so 1920..2560 is empty plane past the content — exactly
        // the "closed the right-most window" symptom. Settle clamps the pan to
        // the content's right edge so no dead space shows.
        let mut v = vp();
        v.pan(1280, 0);
        v.settle_to_content(Rect::new(0, 0, 1920, 800));
        assert_eq!(v.pan_point().x, 640, "1920 - 1280, flush to content right");
    }

    #[test]
    fn settle_is_a_noop_when_view_is_within_content() {
        let mut v = vp();
        v.pan(320, 0); // visible 320..1600, fully inside content 0..1920
        v.settle_to_content(Rect::new(0, 0, 1920, 800));
        assert_eq!(v.pan_point().x, 320, "no move when there's no dead space");
    }

    #[test]
    fn settle_brings_offscreen_smaller_content_into_view() {
        let mut v = vp(); // 1280 wide
        v.pan(1280, 0); // viewport 1280..2560 — content 0..640 is fully off-screen
        v.settle_to_content(Rect::new(0, 0, 640, 800));
        assert_eq!(v.pan_point().x, 0, "minimal move flushes it into view");
    }

    #[test]
    fn settle_does_not_jump_already_visible_smaller_content() {
        let mut v = vp(); // 1280 wide
        v.pan(-300, 0); // content 0..640 fully visible with slack on both sides
        v.settle_to_content(Rect::new(0, 0, 640, 800));
        assert_eq!(v.pan_point().x, -300, "minimal move: no surprising jump");
    }

    #[test]
    fn settle_clamps_leading_dead_space() {
        let mut v = vp();
        v.pan(-500, 0); // panned left of the content into empty plane
        v.settle_to_content(Rect::new(0, 0, 1920, 800));
        assert_eq!(v.pan_point().x, 0, "no empty plane before the content");
    }

    #[test]
    fn settle_handles_both_axes() {
        let mut v = vp(); // 1280x800
        v.pan(2000, 2000);
        v.settle_to_content(Rect::new(0, 0, 1920, 1600));
        assert_eq!(v.pan_point(), Point { x: 640, y: 800 });
    }

    #[test]
    fn scroll_to_brings_an_offscreen_rect_into_view() {
        let mut v = vp(); // pan (0,0), visible 1280x800
        v.scroll_to(Rect::new(2000, 0, 640, 800)); // off to the right
        assert_eq!(v.pan_point().x, 2640 - 1280);
        v.scroll_to(Rect::new(2100, 0, 100, 100)); // already inside: no move
        assert_eq!(v.pan_point().x, 2640 - 1280);
    }

    #[test]
    fn animated_pan_glides_from_old_to_settled() {
        use std::time::Duration;
        let mut v = vp(); // pan (0,0)
        v.scroll_to(Rect::new(2000, 0, 640, 800)); // settled pan.x = 1360
        let settled = v.pan_point();
        let from = Point { x: 0, y: 0 };
        v.start_view_anim(
            from,
            1.0,
            Duration::from_millis(0),
            Duration::from_millis(200),
            Easing::Linear,
        );
        // At start: displayed == from
        assert_eq!(v.animated_pan(Duration::from_millis(0)), from);
        // Mid (linear, 100/200 = 0.5): halfway
        assert_eq!(v.animated_pan(Duration::from_millis(100)), Point { x: settled.x / 2, y: 0 });
        // End: displayed == settled
        assert_eq!(v.animated_pan(Duration::from_millis(200)), settled);
        // Past end: settled
        assert_eq!(v.animated_pan(Duration::from_millis(500)), settled);
    }

    #[test]
    fn is_view_animating_tracks_the_window() {
        use std::time::Duration;
        let mut v = vp();
        assert!(!v.is_view_animating(Duration::from_millis(0)), "none -> not animating");
        v.start_view_anim(
            Point { x: 0, y: 0 },
            1.0,
            Duration::from_millis(0),
            Duration::from_millis(200),
            Easing::Linear,
        );
        assert!(v.is_view_animating(Duration::from_millis(100)), "mid -> animating");
        assert!(!v.is_view_animating(Duration::from_millis(200)), "at end -> done");
        assert!(!v.is_view_animating(Duration::from_millis(500)), "past end -> done");
    }

    #[test]
    fn advance_view_clears_a_finished_glide_only() {
        use std::time::Duration;
        let mut v = vp();
        v.start_view_anim(
            Point { x: 0, y: 0 },
            1.0,
            Duration::from_millis(0),
            Duration::from_millis(200),
            Easing::Linear,
        );
        v.advance_view(Duration::from_millis(100)); // not finished -> kept
        assert!(v.is_view_animating(Duration::from_millis(150)));
        v.advance_view(Duration::from_millis(300)); // finished -> cleared
        assert!(!v.is_view_animating(Duration::from_millis(300)));
        assert_eq!(v.animated_pan(Duration::from_millis(300)), v.pan_point());
    }

    #[test]
    fn animated_pan_without_anim_is_settled_pan() {
        use std::time::Duration;
        let mut v = vp();
        v.pan(50, 60);
        assert_eq!(v.animated_pan(Duration::from_millis(999)), v.pan_point());
    }

    #[test]
    fn animated_zoom_glides_from_old_to_settled() {
        use std::time::Duration;
        let mut v = vp(); // zoom 1.0
        v.zoom_set(0.5); // settled zoom = 0.5
        let p = v.pan_point();
        v.start_view_anim(
            p,
            1.0,
            Duration::from_millis(0),
            Duration::from_millis(200),
            Easing::Linear,
        );
        assert_eq!(v.animated_zoom(Duration::from_millis(0)), 1.0, "from");
        assert!((v.animated_zoom(Duration::from_millis(100)) - 0.75).abs() < 1e-6, "mid (linear)");
        assert_eq!(v.animated_zoom(Duration::from_millis(200)), 0.5, "settled");
        assert_eq!(v.animated_zoom(Duration::from_millis(500)), 0.5, "past end");
        v.advance_view(Duration::from_millis(500));
        assert_eq!(
            v.animated_zoom(Duration::from_millis(600)),
            v.zoom(),
            "no anim -> settled zoom"
        );
    }

    #[test]
    fn plane_to_screen_at_zoom_1_is_offset_by_pan() {
        let mut vp = Viewport::new(Size { w: 1920, h: 1080 });
        vp.pan(100, 40); // pan takes screen px; at zoom 1 pan_point == (100, 40)
                         // A window at plane (1920, 0) appears 1920-100 = 1820 px right of the origin.
        let s = vp.plane_to_screen(Point { x: 1920, y: 0 });
        assert_eq!(s, Point { x: 1820, y: -40 });
    }

    #[test]
    fn plane_to_screen_round_trips_screen_to_plane_inverse() {
        // Forward must invert the established input transform:
        //   plane = local / zoom + pan   (with content_offset 0)
        let mut vp = Viewport::new(Size { w: 1920, h: 1080 });
        vp.pan(300, 0);
        let plane = Point { x: 2200, y: 17 };
        let s = vp.plane_to_screen(plane); // == local at content_offset 0
        let pan = vp.pan_point();
        let back = Point { x: s.x + pan.x, y: s.y + pan.y }; // local/1 + pan
        assert_eq!(back, plane);
    }
}
