//! The zoom ladder: fixed steps from config, ending at fit-plane —
//! which IS the per-plane overview (core spec §3). Zoom is a pure
//! viewport transform; no plane geometry changes.

use crate::geometry::{Point, Rect};
use crate::layout::Layout;

/// Margin around the fit-plane bounding box, plane px each side.
const FIT_MARGIN: i32 = 32;

impl Layout {
    /// True while sitting on the ladder's fit-plane rung.
    pub fn at_fit(&self) -> bool {
        self.at_fit
    }

    /// Set an absolute zoom factor, keeping the visible center fixed —
    /// then scroll minimally so the focused window stays in view
    /// (acceptance finding: a center-preserving zoom-in could leave the
    /// focus off-screen). When the focus remains visible the scroll is
    /// a no-op, so center preservation still holds.
    pub fn zoom_set(&mut self, f: f32) {
        let f = f.clamp(0.01, 1.0);
        let old = self.visible_size();
        let cx = self.viewport.x + old.w / 2;
        let cy = self.viewport.y + old.h / 2;
        self.zoom = f;
        self.at_fit = false;
        let new = self.visible_size();
        self.viewport = Point { x: cx - new.w / 2, y: cy - new.h / 2 };
        self.scroll_to_focus();
    }

    /// Jump back to 100%.
    pub fn zoom_reset(&mut self) {
        self.zoom_set(1.0);
    }

    /// Zoom to the bounding box of every placed window (+margin),
    /// clamped to <= 1.0 (fit never zooms IN); center the viewport on
    /// it. Empty plane: no-op. Returns the resulting factor.
    pub fn zoom_fit(&mut self) -> f32 {
        let placements = self.placements();
        let Some(first) = placements.first().map(|(_, r)| *r) else {
            return self.zoom;
        };
        let bbox = placements.iter().fold(first, |acc, (_, r)| union(acc, *r));
        let w = bbox.w + 2 * FIT_MARGIN;
        let h = bbox.h + 2 * FIT_MARGIN;
        let f = (self.viewport_size.w as f32 / w as f32)
            .min(self.viewport_size.h as f32 / h as f32)
            .clamp(0.01, 1.0);
        self.zoom = f;
        self.at_fit = true;
        let visible = self.visible_size();
        // negative offsets when visible > fit box still center correctly
        self.viewport = Point {
            x: bbox.x - FIT_MARGIN + (w - visible.w) / 2,
            y: bbox.y - FIT_MARGIN + (h - visible.h) / 2,
        };
        f
    }

    /// Step the ladder: steps[0] → … → steps[last] → fit → steps[0].
    /// Off-rung zoom (future continuous gestures) steps from the
    /// nearest rung. Returns the resulting factor.
    pub fn zoom_ladder(&mut self, forward: bool, steps: &[f32]) -> f32 {
        if steps.is_empty() {
            return self.zoom;
        }
        let n = steps.len(); // ladder positions: 0..n are steps, n is fit
        let pos = if self.at_fit {
            n
        } else {
            // nearest step rung
            let mut nearest = 0;
            for (i, s) in steps.iter().enumerate() {
                if (self.zoom - s).abs() < (self.zoom - steps[nearest]).abs() {
                    nearest = i;
                }
            }
            nearest
        };
        let next = if forward { (pos + 1) % (n + 1) } else { (pos + n) % (n + 1) };
        if next == n {
            self.zoom_fit()
        } else {
            self.zoom_set(steps[next]);
            self.zoom
        }
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let r = (a.x + a.w).max(b.x + b.w);
    let btm = (a.y + a.h).max(b.y + b.h);
    Rect { x, y, w: r - x, h: btm - y }
}

#[cfg(test)]
mod tests {
    use crate::geometry::{Point, Rect, Size};
    use crate::layout::Layout;

    fn layout() -> Layout {
        Layout::new(Size { w: 1280, h: 800 })
    }

    const STEPS: [f32; 2] = [1.0, 0.5];

    #[test]
    fn ladder_cycles_steps_then_fit_then_wraps() {
        let mut l = layout();
        let _a = l.insert_window(); // content so fit is well-defined
        assert_eq!(l.zoom(), 1.0);
        l.zoom_ladder(true, &STEPS); // 1.0 -> 0.5
        assert_eq!(l.zoom(), 0.5);
        l.zoom_ladder(true, &STEPS); // 0.5 -> fit
        assert!(l.at_fit());
        l.zoom_ladder(true, &STEPS); // fit -> 1.0
        assert_eq!(l.zoom(), 1.0);
        assert!(!l.at_fit());
        l.zoom_ladder(false, &STEPS); // backward: 1.0 -> fit
        assert!(l.at_fit());
        l.zoom_ladder(false, &STEPS); // fit -> 0.5
        assert_eq!(l.zoom(), 0.5);
    }

    #[test]
    fn zoom_keeps_the_visible_center_fixed() {
        // Reworked when zoom_set gained its trailing scroll_to_focus:
        // the original pan(1000, 600) left the focused window (a, at
        // 0..640 x 0..800) off-view, so the round trip now scrolls. To
        // isolate the center math, pan only as far as keeps a fully
        // visible at BOTH zoom levels — then the scroll is a no-op and
        // center preservation must hold exactly.
        let mut l = layout();
        let _a = l.insert_window();
        l.pan(-320, 0); // viewport (-320, 0); a visible in -320..960 x 0..800
        // center = (320, 400)
        l.zoom_set(0.5); // visible becomes 2560x1600
        assert_eq!(l.viewport(), Point { x: -960, y: -400 }, "center preserved");
        l.zoom_set(1.0); // back: visible 1280x800 around the same center
        assert_eq!(l.viewport(), Point { x: -320, y: 0 });
    }

    #[test]
    fn zoom_in_keeps_the_focused_window_visible() {
        let mut l = layout();
        let a = l.insert_window(); // col 0: 0..640 x 0..800
        let _b = l.insert_window(); // col 1: 640..1280
        l.zoom_set(0.5); // visible 2560x1600, viewport recenters to (-640, -400)
        l.set_focus(a); // a fully visible in -640..1920: no scroll
        // 400 screen px = 800 plane px at 0.5: viewport (-1440, -400);
        // the view spans -1440..1120, a is fully visible but sits right
        // of the view center (-160).
        l.pan(-400, 0);
        // A purely center-preserving zoom-in would land the viewport at
        // (-800, 0): the view -800..480 cuts a (0..640) off at the right.
        l.zoom_set(1.0);
        let vis = l.visible_size();
        let vp = Rect::new(l.viewport().x, l.viewport().y, vis.w, vis.h);
        let rect = l.rect_of(a).unwrap();
        assert!(
            vp.contains_rect(&rect),
            "focused window {rect:?} fell out of the visible rect {vp:?}"
        );
    }

    #[test]
    fn fit_covers_the_bbox_with_margin_and_clamps() {
        let mut l = layout();
        let _a = l.insert_window(); // col 0: 0..640 x 0..800
        let b = l.insert_window(); // col 1: 640..1280
        // widen col 1 (solo window: no splits, so column width, push-X)
        l.set_focus(b);
        for _ in 0..20 {
            l.resize_focused(crate::resize::Axis::X, true, 100, 0.05);
        }
        // Derivation: col0 = 0..640 (default width = viewport w / 2);
        // col1 starts at 640 with default width 640, grown 20 x 100px
        // = 2640, so it spans 640..3280. bbox = 0..3280 x 0..800.
        // Margin 32 each side: fit box 3344 x 864. Factors:
        // 1280/3344 ~= 0.3828 horizontal, 800/864 ~= 0.9259 vertical;
        // the smaller (horizontal) wins.
        let f = l.zoom_fit();
        let expected = (1280.0_f32 / 3344.0).min(800.0 / 864.0).min(1.0);
        assert!((f - expected).abs() < 1e-3, "got {f}, want {expected}");
        assert!(l.at_fit());
        // bbox centered: visible = 1280/f wide; viewport.x = bbox center - visible/2
        let visible_w = (1280.0 / f) as i32;
        let bbox_center_x = (-32 + (3280 + 32)) / 2;
        assert_eq!(l.viewport().x, bbox_center_x - visible_w / 2);
    }

    #[test]
    fn fit_never_zooms_in_and_empty_plane_is_a_noop() {
        let mut l = layout();
        let _a = l.insert_window(); // 640x800 (full row height)
        // Shrink the row so the bbox + margin fits the viewport both
        // ways and the <= 1.0 clamp actually fires. (Plan deviation,
        // derived: at full height the fit box is 704x864 and the
        // vertical factor 800/864 ~= 0.926 would win — fit would NOT
        // be 1.0. At 640x600 the fit box is 704x664; factors
        // 1280/704 ~= 1.82 and 800/664 ~= 1.20 both exceed 1.0.)
        l.resize_focused(crate::resize::Axis::Y, false, 200, 0.05);
        let f = l.zoom_fit();
        assert_eq!(f, 1.0, "fit clamps to 1.0");
        let mut empty = layout();
        let before = empty.zoom();
        assert_eq!(empty.zoom_fit(), before, "empty plane: no-op");
        assert!(!empty.at_fit());
    }

    #[test]
    fn scroll_to_focus_uses_the_visible_rect() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // 640..1280 — visible at zoom 1
        l.zoom_set(0.5); // visible 2560x1600 from center-shifted origin
        l.set_focus(a);
        l.set_focus(b);
        // both windows fit in the zoomed-out visible rect: no scrolling
        let vp_before = l.viewport();
        l.focus_dir(crate::layout::Dir::Left); // focus a, still visible
        assert_eq!(l.viewport(), vp_before, "no scroll needed while zoomed out");
    }

    #[test]
    fn pan_covers_more_plane_when_zoomed_out() {
        let mut l = layout();
        let _a = l.insert_window();
        l.zoom_set(0.5);
        let x0 = l.viewport().x;
        l.pan(100, 0); // 100 screen px = 200 plane px at 0.5
        assert_eq!(l.viewport().x - x0, 200);
    }

    #[test]
    fn ladder_steps_from_nearest_rung() {
        let mut l = layout();
        let _a = l.insert_window();
        l.zoom_set(0.9); // off-rung (only reachable by future gestures)
        l.zoom_ladder(true, &STEPS); // nearest rung is 1.0; forward -> 0.5
        assert_eq!(l.zoom(), 0.5);
    }
}
