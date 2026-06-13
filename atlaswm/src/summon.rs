//! Summon: overlay a tag's windows (from OTHER planes) as floats on the
//! current plane (core-spec §2 scratchpad "summon"). This module holds
//! the pure overlay geometry; the state lives in state.rs and reuses
//! `gather::gather_ids` for collection.

// summon_rects + its consts are consumed by the summon verbs in Task 4
// (summon_toggle); inert until then. Remove when Task 4 lands.
#![allow(dead_code)]

use atlas_layout::{Point, Rect, Size};

/// Diagonal cascade step between successive summoned floats (plane px).
const SUMMON_STEP: i32 = 40;
/// Minimum overlay size so a tiny viewport still yields a usable float.
const SUMMON_MIN: i32 = 200;

/// `n` overlay rects in plane coordinates: each ~3/5 of the visible rect,
/// the first centered, successive ones cascaded down-right and wrapped to
/// stay within the visible region.
pub fn summon_rects(viewport: Point, visible: Size, n: usize) -> Vec<Rect> {
    let w = (visible.w * 3 / 5).clamp(SUMMON_MIN.min(visible.w), visible.w);
    let h = (visible.h * 3 / 5).clamp(SUMMON_MIN.min(visible.h), visible.h);
    let span_x = (visible.w - w).max(0);
    let span_y = (visible.h - h).max(0);
    (0..n)
        .map(|i| {
            let off = i as i32 * SUMMON_STEP;
            // start centered (span/2), cascade by `off`, wrap within span
            let ox = if span_x == 0 { 0 } else { (span_x / 2 + off) % (span_x + 1) };
            let oy = if span_y == 0 { 0 } else { (span_y / 2 + off) % (span_y + 1) };
            Rect::new(viewport.x + ox, viewport.y + oy, w, h)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_are_sized_centered_and_in_bounds() {
        let vp = Point { x: 1000, y: 500 };
        let vis = Size { w: 1280, h: 800 };
        let r = summon_rects(vp, vis, 1);
        assert_eq!(r.len(), 1);
        let w = 1280 * 3 / 5;
        let h = 800 * 3 / 5;
        // single float centered in the visible region
        assert_eq!(r[0], Rect::new(vp.x + (1280 - w) / 2, vp.y + (800 - h) / 2, w, h));
        // three floats: all the right size and fully within [vp, vp+visible]
        let rs = summon_rects(vp, vis, 3);
        assert_eq!(rs.len(), 3);
        for rect in &rs {
            assert_eq!((rect.w, rect.h), (w, h));
            assert!(rect.x >= vp.x && rect.x + rect.w <= vp.x + vis.w);
            assert!(rect.y >= vp.y && rect.y + rect.h <= vp.y + vis.h);
        }
    }

    #[test]
    fn tiny_viewport_still_yields_a_float() {
        let r = summon_rects(Point { x: 0, y: 0 }, Size { w: 100, h: 100 }, 2);
        assert_eq!(r.len(), 2);
        for rect in &r {
            assert!(rect.w > 0 && rect.h > 0);
            assert!(rect.x >= 0 && rect.y >= 0);
        }
    }
}
