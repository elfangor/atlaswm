//! Resize verbs and seam dragging. Shares live in `Weighted` weights
//! (geometry divides by the sum); columns/rows are absolute px.

use crate::node::Weighted;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// Floor for the RESIZED child's share of its container. Siblings
/// absorb changes proportionally and an already-small sibling can end
/// up below the floor — only the resize target is clamped.
pub(crate) const MIN_SHARE: f32 = 0.05;
#[allow(dead_code)] // consumed by Task 3 (resize_focused column clamp)
pub(crate) const MIN_COLUMN_PX: i32 = 100;
#[allow(dead_code)] // consumed by Task 3 (resize_row clamp)
pub(crate) const MIN_ROW_PX: i32 = 100;
#[allow(dead_code)] // consumed by Tasks 3 and 7 (float resize clamps)
pub(crate) const MIN_FLOAT_PX: i32 = 50;

/// Grow (delta > 0) or shrink the share of `items[idx]` by `delta`
/// (a fraction of the container). The target's share is clamped to
/// [MIN_SHARE, 1 - MIN_SHARE·(n-1)] (lower-bounded to MIN_SHARE for
/// large n); siblings shrink proportionally and may fall below
/// MIN_SHARE.
#[allow(dead_code)] // consumed by Task 3 (resize_focused)
pub(crate) fn grow_share(items: &mut [Weighted], idx: usize, delta: f32) {
    let n = items.len();
    if n < 2 || idx >= n {
        return;
    }
    if !delta.is_finite() {
        return;
    }
    let total: f32 = items.iter().map(|c| c.w).sum();
    let f = items[idx].w / total;
    let hi = (1.0 - MIN_SHARE * (n - 1) as f32).max(MIN_SHARE);
    let f2 = (f + delta).clamp(MIN_SHARE, hi);
    let others = total - items[idx].w;
    if others <= 0.0 || (1.0 - f2) <= 0.0 {
        return;
    }
    // Solve w' so that w' / (others + w') == f2; siblings keep their
    // weights, so their shares shrink/grow proportionally.
    items[idx].w = f2 * others / (1.0 - f2);
}

/// Set the boundary between items[idx-1] and items[idx] from its
/// grab-start fractions shifted by delta_px — absolute and stateless,
/// recomputed from the start snapshot on every motion event (a drag
/// must not accumulate rounding). Positive delta moves the boundary
/// toward the later child, growing the earlier one. Total weight is
/// preserved; only the pair changes.
#[allow(dead_code)] // consumed by Task 4 (seam grab + drag)
pub(crate) fn set_boundary(
    items: &mut [Weighted],
    idx: usize,
    start_a: f32,
    start_b: f32,
    delta_px: i32,
    extent_px: i32,
) {
    if idx == 0 || idx >= items.len() {
        return;
    }
    // both already at/under the floor: nothing sensible to drag
    if start_a + start_b <= 2.0 * MIN_SHARE {
        return;
    }
    let delta = delta_px as f32 / extent_px.max(1) as f32;
    let total: f32 = items.iter().map(|c| c.w).sum();
    let fa = (start_a + delta).clamp(MIN_SHARE, (start_a + start_b - MIN_SHARE).max(MIN_SHARE));
    let fb = start_a + start_b - fa;
    items[idx - 1].w = fa * total;
    items[idx].w = fb * total;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::WindowId;
    use crate::node::{Node, Weighted};

    fn pair() -> Vec<Weighted> {
        vec![
            Weighted::new(Node::Window(WindowId::test(1))),
            Weighted::new(Node::Window(WindowId::test(2))),
        ]
    }

    fn shares(items: &[Weighted]) -> Vec<f32> {
        let t: f32 = items.iter().map(|c| c.w).sum();
        items.iter().map(|c| c.w / t).collect()
    }

    #[test]
    fn grow_share_takes_from_siblings_proportionally() {
        let mut items = pair();
        grow_share(&mut items, 0, 0.1);
        let s = shares(&items);
        assert!((s[0] - 0.6).abs() < 1e-4, "got {s:?}");
        assert!((s[1] - 0.4).abs() < 1e-4);
    }

    #[test]
    fn grow_share_clamps_at_min_share() {
        let mut items = pair();
        grow_share(&mut items, 0, 5.0); // absurd grow
        let s = shares(&items);
        assert!((s[1] - MIN_SHARE).abs() < 1e-4, "sibling pinned at MIN_SHARE, got {s:?}");
    }

    #[test]
    fn shrink_clamps_self_at_min_share() {
        let mut items = pair();
        grow_share(&mut items, 0, -5.0);
        let s = shares(&items);
        assert!((s[0] - MIN_SHARE).abs() < 1e-4, "got {s:?}");
    }

    #[test]
    fn grow_share_noop_on_single_child_or_bad_idx() {
        let mut one = vec![Weighted::new(Node::Window(WindowId::test(1)))];
        grow_share(&mut one, 0, 0.1);
        assert!((one[0].w - 1.0).abs() < 1e-6);
        let mut items = pair();
        grow_share(&mut items, 7, 0.1);
        assert_eq!(shares(&items), vec![0.5, 0.5]);
    }

    #[test]
    fn grow_share_survives_many_children() {
        let mut items: Vec<Weighted> = (0..21)
            .map(|i| Weighted::new(Node::Window(WindowId::test(i))))
            .collect();
        grow_share(&mut items, 0, 0.1); // must not panic (clamp min > max)
        for s in shares(&items) {
            assert!(s.is_finite() && s > 0.0, "share {s} not finite-positive");
        }
    }

    #[test]
    fn grow_share_preserves_sibling_ratios() {
        let mut items = vec![
            Weighted::new(Node::Window(WindowId::test(1))),
            Weighted::new(Node::Window(WindowId::test(2))),
            Weighted::new(Node::Window(WindowId::test(3))),
        ];
        items[1].w = 2.0; // shares: 0.25, 0.5, 0.25
        grow_share(&mut items, 0, 0.1);
        let s = shares(&items);
        assert!((s[0] - 0.35).abs() < 1e-4, "got {s:?}");
        assert!((s[1] / s[2] - 2.0).abs() < 1e-3, "siblings shrink proportionally: {s:?}");
    }

    #[test]
    fn set_boundary_is_pairwise_stateless_and_preserves_total() {
        let mut items = vec![
            Weighted::new(Node::Window(WindowId::test(1))),
            Weighted::new(Node::Window(WindowId::test(2))),
            Weighted::new(Node::Window(WindowId::test(3))),
        ];
        let third = 1.0 / 3.0;
        // 160px of an 800px extent = +0.2 of the container
        set_boundary(&mut items, 1, third, third, 160, 800);
        let s = shares(&items);
        assert!((s[0] - (third + 0.2)).abs() < 1e-4, "got {s:?}");
        assert!((s[1] - (third - 0.2)).abs() < 1e-4);
        assert!((s[2] - third).abs() < 1e-4, "third child untouched");
        let total: f32 = items.iter().map(|c| c.w).sum();
        assert!((total - 3.0).abs() < 1e-4);
        // stateless: re-applying from the SAME snapshot is idempotent
        set_boundary(&mut items, 1, third, third, 160, 800);
        let s2 = shares(&items);
        assert!((s2[0] - (third + 0.2)).abs() < 1e-4, "absolute, not cumulative: {s2:?}");
    }

    #[test]
    fn set_boundary_clamps_both_sides() {
        let mut items = pair();
        set_boundary(&mut items, 1, 0.5, 0.5, 5000, 800);
        let s = shares(&items);
        assert!((s[1] - MIN_SHARE).abs() < 1e-4, "got {s:?}");
        set_boundary(&mut items, 1, 0.5, 0.5, -5000, 800);
        let s = shares(&items);
        assert!((s[0] - MIN_SHARE).abs() < 1e-4, "got {s:?}");
    }
}
