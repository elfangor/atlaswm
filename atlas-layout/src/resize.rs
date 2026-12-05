//! Resize verbs and seam dragging. Shares live in `Weighted` weights
//! (geometry divides by the sum); columns/rows are absolute px.

use crate::geometry::Point;
use crate::layout::{Layout, WindowId};
use crate::node::{Node, Weighted};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// One draggable seam, captured at button-down with the initial state
/// it needs to apply absolute deltas statelessly. Indices alone are
/// not identity — a window closing mid-drag can shift them onto a
/// different column/row/pair — so each variant also carries window
/// anchors captured at grab time; a drag whose anchors no longer match
/// is a no-op.
#[derive(Debug, Clone, Copy)]
pub enum SeamTarget {
    /// Vertical seam owned by column (r, c): width = start + sign·delta.
    /// sign is -1 only for the sheet-boundary left edge of column 0: that
    /// edge follows the pointer, so the row's `x_offset` (`start_offset` at
    /// grab time) moves by what the width gained, and the right edge stays.
    /// `anchor` was visible in the column at grab time; drags bail if
    /// the column no longer contains it.
    ColumnWidth {
        r: usize,
        c: usize,
        start_px: i32,
        sign: i32,
        start_offset: i32,
        anchor: WindowId,
    },
    /// Horizontal seam owned by row r. `anchor` was visible in the row
    /// at grab time; drags bail if the row no longer contains it. sign is
    /// -1 only for the top edge of row 0, which moves the group's origin y
    /// (`start_offset` at grab time) the same way, so the bottom stays.
    RowHeight { r: usize, start_px: i32, sign: i32, start_offset: i32, anchor: WindowId },
    /// Seam between cells idx-1 and idx of column (r, c). `a`/`b` were
    /// the pair's visible windows at grab time; drags bail unless the
    /// cells still CONTAIN them (an active-tab change keeps the drag).
    CellBoundary {
        r: usize,
        c: usize,
        idx: usize,
        extent_px: i32,
        start_a: f32,
        start_b: f32,
        a: WindowId,
        b: WindowId,
    },
    /// Seam between children idx-1 and idx of the split at `depth`
    /// along the path from `window`'s cell root. `horizontal` and the
    /// pair anchors `a`/`b` (visible windows at grab time) pin the
    /// seam's identity: drags bail on an orientation mismatch or when
    /// the children no longer contain their anchors.
    SplitBoundary {
        window: WindowId,
        depth: usize,
        idx: usize,
        horizontal: bool,
        extent_px: i32,
        start_a: f32,
        start_b: f32,
        a: WindowId,
        b: WindowId,
    },
}

/// The two seams a Mod+RightClick drag on a tiled window controls.
#[derive(Debug, Clone, Copy)]
pub struct SeamGrab {
    pub x: Option<SeamTarget>,
    pub y: Option<SeamTarget>,
}

/// The float edge(s) a Mod+RightClick resize at `at` (plane coords) grabs:
/// `-1` = left/top edge, `+1` = right/bottom, per axis (the quadrant under the
/// pointer). Shared by the pointer grab and the seam-highlight hover.
pub fn float_resize_edges(rect: crate::geometry::Rect, at: Point) -> (i32, i32) {
    let edge_x = if at.x < rect.x + rect.w / 2 { -1 } else { 1 };
    let edge_y = if at.y < rect.y + rect.h / 2 { -1 } else { 1 };
    (edge_x, edge_y)
}

/// Plane-space line segments along a float's grabbed edge(s): one per nonzero
/// axis (`edge_x`/`edge_y` in {-1, 0, +1}); a corner (both nonzero) yields two.
pub fn float_edge_segments(
    rect: crate::geometry::Rect,
    edge_x: i32,
    edge_y: i32,
) -> Vec<(Point, Point)> {
    let mut segs = Vec::new();
    if edge_x != 0 {
        let x = if edge_x > 0 { rect.x + rect.w } else { rect.x };
        segs.push((Point { x, y: rect.y }, Point { x, y: rect.y + rect.h }));
    }
    if edge_y != 0 {
        let y = if edge_y > 0 { rect.y + rect.h } else { rect.y };
        segs.push((Point { x: rect.x, y }, Point { x: rect.x + rect.w, y }));
    }
    segs
}

/// What a resize verb resolved to (innermost-first), so the shell can
/// trace or visualize the action. `None` from the verbs = no-op (no
/// focus / unknown id).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeTarget {
    /// Share shifted inside the nearest matching-orientation split.
    SplitShare { horizontal: bool, child: usize },
    /// Column width changed (push-X); px is the new width.
    ColumnWidth { r: usize, c: usize, px: i32 },
    /// Cell share shifted within the column.
    CellShare { r: usize, c: usize, i: usize },
    /// Row height changed (ripple-Y); px is the new height.
    RowHeight { r: usize, px: i32 },
    /// Float resized; the new size.
    Float { w: i32, h: i32 },
}

/// No child's share may fall below this fraction of its container —
/// resize targets are clamped and siblings are floored during
/// redistribution.
pub(crate) const MIN_SHARE: f32 = 0.05;
// The default minimum, named per axis: `Layout.min_px` starts at MIN_ROW_PX
// and `layout { min-size }` changes it (BUG-46); tests name the column one.
#[cfg(test)]
pub(crate) const MIN_COLUMN_PX: i32 = 100;
pub(crate) const MIN_ROW_PX: i32 = 100;
/// Floats may not shrink below this (per axis), enforced by the
/// keyboard resize verbs here and by the compositor's pointer grabs.
pub const MIN_FLOAT_PX: i32 = 50;

/// Grow (delta > 0) or shrink the share of `items[idx]` by `delta`
/// (a fraction of the container). The target's share is clamped to
/// [MIN_SHARE, 1 - MIN_SHARE·(n-1)] (lower-bounded to MIN_SHARE for
/// large n); siblings absorb the change proportionally to their old
/// weights, each floored at MIN_SHARE. The container's total weight
/// is preserved.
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
    // Distribute 1 - f2 among the siblings proportionally to their old
    // weights, flooring each at MIN_SHARE. A pinned sibling keeps MORE
    // than its proportional cut, shrinking the pool for the rest, so a
    // later sibling can be pushed under the floor too — iterate until
    // no new sibling pins. The loop terminates: every pass pins at
    // least one sibling or assigns and breaks, and the target clamp
    // keeps pool >= MIN_SHARE per unpinned sibling, so the candidates
    // average >= MIN_SHARE and at least one always stays unpinned.
    let mut frac: Vec<Option<f32>> = vec![None; n];
    frac[idx] = Some(f2);
    loop {
        let pool = 1.0 - frac.iter().flatten().sum::<f32>();
        let unpinned_w: f32 =
            items.iter().zip(&frac).filter(|(_, f)| f.is_none()).map(|(c, _)| c.w).sum();
        if unpinned_w <= 0.0 {
            // every sibling pinned — only possible when n·MIN_SHARE > 1
            // (the container can't fit n floors); all floored is the
            // least-bad answer there
            break;
        }
        let mut pinned_any = false;
        for (item, f) in items.iter().zip(frac.iter_mut()) {
            if f.is_none() && pool * item.w / unpinned_w < MIN_SHARE {
                *f = Some(MIN_SHARE);
                pinned_any = true;
            }
        }
        if !pinned_any {
            for (item, f) in items.iter().zip(frac.iter_mut()) {
                if f.is_none() {
                    *f = Some(pool * item.w / unpinned_w);
                }
            }
            break;
        }
    }
    for (item, f) in items.iter_mut().zip(&frac) {
        item.w = f.unwrap_or(MIN_SHARE) * total;
    }
}

/// Set the boundary between items[idx-1] and items[idx] from its
/// grab-start fractions shifted by delta_px — absolute and stateless,
/// recomputed from the start snapshot on every motion event (a drag
/// must not accumulate rounding). Positive delta moves the boundary
/// toward the later child, growing the earlier one. Total weight is
/// preserved; only the pair changes.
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

impl Layout {
    /// Innermost-first resize of whatever flexes on `axis` around the
    /// focused window: nearest matching-orientation split share, else
    /// column width (X, push-X) / cell share then row height (Y).
    /// Floats step their rect instead. `step_px` drives absolute
    /// targets, `step_share` weight-based ones. Returns what the verb
    /// resolved to; `None` = no-op (no focus / unknown id).
    pub fn resize_focused(
        &mut self,
        axis: Axis,
        grow: bool,
        step_px: i32,
        step_share: f32,
    ) -> Option<ResizeTarget> {
        let min_px = self.min_px;
        let f = self.focus?;
        let px = if grow { step_px } else { -step_px };
        let share = if grow { step_share } else { -step_share };
        if self.is_floating(f) {
            // Floats never auto-scroll (matches move_floating_step): the user
            // placed it off-viewport deliberately or is about to drag it.
            let mut rect = self.float_rect(f)?;
            match axis {
                Axis::X => rect.w = (rect.w + px).max(MIN_FLOAT_PX),
                Axis::Y => rect.h = (rect.h + px).max(MIN_FLOAT_PX),
            }
            self.set_float_rect(f, rect);
            return Some(ResizeTarget::Float { w: rect.w, h: rect.h });
        }
        let (r, c, i) = self.find(f)?;
        let path = self.rows[r].columns[c].cells[i].node.path_to(f).expect("focus is in this cell");
        let want_horizontal = axis == Axis::X;
        for depth in (0..path.len()).rev() {
            let root = &mut self.rows[r].columns[c].cells[i].node;
            let Node::Split { horizontal, children } = root.at_mut(&path[..depth]) else {
                continue;
            };
            if *horizontal == want_horizontal {
                debug_assert!(
                    children.len() >= 2,
                    "splits hold >= 2 children (collapse invariant)"
                );
                grow_share(children, path[depth], share);
                return Some(ResizeTarget::SplitShare {
                    horizontal: want_horizontal,
                    child: path[depth],
                });
            }
        }
        let target = match axis {
            Axis::X => {
                let col = &mut self.rows[r].columns[c];
                col.width = (col.width + px).max(min_px);
                ResizeTarget::ColumnWidth { r, c, px: col.width }
            }
            Axis::Y => {
                if self.rows[r].columns[c].cells.len() > 1 {
                    grow_share(&mut self.rows[r].columns[c].cells, i, share);
                    ResizeTarget::CellShare { r, c, i }
                } else {
                    let row = &mut self.rows[r];
                    row.height = (row.height + px).max(min_px);
                    ResizeTarget::RowHeight { r, px: row.height }
                }
            }
        };
        Some(target)
    }

    /// Grow/shrink the focused window's whole row (ripple-Y). No-op
    /// (`None`) on floats.
    pub fn resize_row(&mut self, grow: bool, step_px: i32) -> Option<ResizeTarget> {
        let min_px = self.min_px;
        let f = self.focus?;
        if self.is_floating(f) {
            return None;
        }
        let (r, _, _) = self.find(f)?;
        let px = if grow { step_px } else { -step_px };
        let row = &mut self.rows[r];
        row.height = (row.height + px).max(min_px);
        let height = row.height;
        Some(ResizeTarget::RowHeight { r, px: height })
    }

    /// Resolve the two seams a drag starting at `at` (plane coords)
    /// inside tiled window `id` controls. None for floats/unknown ids.
    pub fn seam_grab(&self, id: WindowId, at: Point) -> Option<SeamGrab> {
        if self.is_floating(id) {
            return None;
        }
        let rect = self.rect_of(id)?;
        let (r, c, i) = self.find(id)?;
        let root = &self.rows[r].columns[c].cells[i].node;
        let path = root.path_to(id)?;
        let left = at.x < rect.x + rect.w / 2;
        let top = at.y < rect.y + rect.h / 2;

        let column_anchor = |r: usize, c: usize| self.rows[r].columns[c].cells[0].node.visible();
        let row_anchor = |r: usize| self.rows[r].columns[0].cells[0].node.visible();

        let x = self.split_seam(root, &path, id, true, !left).or_else(|| {
            let col = &self.rows[r].columns[c];
            Some(if !left {
                SeamTarget::ColumnWidth {
                    r,
                    c,
                    start_px: col.width,
                    sign: 1,
                    start_offset: 0,
                    anchor: column_anchor(r, c),
                }
            } else if c > 0 {
                SeamTarget::ColumnWidth {
                    r,
                    c: c - 1,
                    start_px: self.rows[r].columns[c - 1].width,
                    sign: 1,
                    start_offset: 0,
                    anchor: column_anchor(r, c - 1),
                }
            } else {
                SeamTarget::ColumnWidth {
                    r,
                    c: 0,
                    start_px: col.width,
                    sign: -1,
                    start_offset: self.rows[r].x_offset,
                    anchor: column_anchor(r, 0),
                }
            })
        });

        let y = self.split_seam(root, &path, id, false, !top).or_else(|| {
            let cells = &self.rows[r].columns[c].cells;
            let total: f32 = cells.iter().map(|w| w.w).sum();
            if !top && i + 1 < cells.len() {
                Some(SeamTarget::CellBoundary {
                    r,
                    c,
                    idx: i + 1,
                    extent_px: self.rows[r].height,
                    start_a: cells[i].w / total,
                    start_b: cells[i + 1].w / total,
                    a: cells[i].node.visible(),
                    b: cells[i + 1].node.visible(),
                })
            } else if top && i > 0 {
                Some(SeamTarget::CellBoundary {
                    r,
                    c,
                    idx: i,
                    extent_px: self.rows[r].height,
                    start_a: cells[i - 1].w / total,
                    start_b: cells[i].w / total,
                    a: cells[i - 1].node.visible(),
                    b: cells[i].node.visible(),
                })
            } else if !top {
                Some(SeamTarget::RowHeight {
                    r,
                    start_px: self.rows[r].height,
                    sign: 1,
                    start_offset: 0,
                    anchor: row_anchor(r),
                })
            } else if r > 0 {
                Some(SeamTarget::RowHeight {
                    r: r - 1,
                    start_px: self.rows[r - 1].height,
                    sign: 1,
                    start_offset: 0,
                    anchor: row_anchor(r - 1),
                })
            } else {
                Some(SeamTarget::RowHeight {
                    r: 0,
                    start_px: self.rows[0].height,
                    sign: -1,
                    start_offset: self.active_origin.y,
                    anchor: row_anchor(0),
                })
            }
        });

        Some(SeamGrab { x, y })
    }

    /// Plane-space line segments for the seams a drag controls, for the seam
    /// highlight. Mirrors `drag_seam`'s anchor-validated resolution; a seam
    /// whose anchors no longer match the current layout is skipped.
    pub fn seam_lines(&self, grab: &SeamGrab) -> Vec<(Point, Point)> {
        let mut out = Vec::new();
        if let Some(t) = grab.x.as_ref().and_then(|t| self.seam_segment(t)) {
            out.push(t);
        }
        if let Some(t) = grab.y.as_ref().and_then(|t| self.seam_segment(t)) {
            out.push(t);
        }
        out
    }

    fn seam_segment(&self, target: &SeamTarget) -> Option<(Point, Point)> {
        match target {
            SeamTarget::ColumnWidth { r, c, sign, anchor, .. } => {
                let col = self.rows.get(*r)?.columns.get(*c)?;
                if !col.cells.iter().any(|cell| cell.node.contains(*anchor)) {
                    return None;
                }
                let ids: Vec<WindowId> =
                    col.cells.iter().flat_map(|cell| cell.node.windows()).collect();
                let bbox = self.union_rect(&ids)?;
                let x = if *sign >= 0 { bbox.x + bbox.w } else { bbox.x };
                Some((Point { x, y: bbox.y }, Point { x, y: bbox.y + bbox.h }))
            }
            SeamTarget::RowHeight { r, sign, anchor, .. } => {
                let row = self.rows.get(*r)?;
                if !row
                    .columns
                    .iter()
                    .any(|col| col.cells.iter().any(|cell| cell.node.contains(*anchor)))
                {
                    return None;
                }
                let ids: Vec<WindowId> = row
                    .columns
                    .iter()
                    .flat_map(|col| col.cells.iter())
                    .flat_map(|cell| cell.node.windows())
                    .collect();
                let bbox = self.union_rect(&ids)?;
                let y = if *sign >= 0 { bbox.y + bbox.h } else { bbox.y };
                Some((Point { x: bbox.x, y }, Point { x: bbox.x + bbox.w, y }))
            }
            SeamTarget::CellBoundary { a, b, .. } => {
                let map = self.placement_map();
                let ra = *map.get(a)?;
                map.get(b)?; // pair must still exist
                let y = ra.y + ra.h;
                Some((Point { x: ra.x, y }, Point { x: ra.x + ra.w, y }))
            }
            SeamTarget::SplitBoundary { a, b, horizontal, .. } => {
                let map = self.placement_map();
                let ra = *map.get(a)?;
                map.get(b)?;
                if *horizontal {
                    let x = ra.x + ra.w;
                    Some((Point { x, y: ra.y }, Point { x, y: ra.y + ra.h }))
                } else {
                    let y = ra.y + ra.h;
                    Some((Point { x: ra.x, y }, Point { x: ra.x + ra.w, y }))
                }
            }
        }
    }

    /// Innermost matching-orientation split seam on the chosen side of
    /// the window, if any.
    fn split_seam(
        &self,
        root: &Node,
        path: &[usize],
        id: WindowId,
        horizontal: bool,
        later_side: bool, // right/bottom half
    ) -> Option<SeamTarget> {
        for depth in (0..path.len()).rev() {
            let Node::Split { horizontal: h, children } = root.at(&path[..depth]) else {
                continue;
            };
            if *h != horizontal {
                continue;
            }
            let idx = path[depth];
            let boundary = if later_side && idx + 1 < children.len() {
                Some(idx + 1)
            } else if !later_side && idx > 0 {
                Some(idx)
            } else {
                None
            };
            if let Some(bidx) = boundary {
                let total: f32 = children.iter().map(|c| c.w).sum();
                let extent = self.subtree_extent(children, horizontal);
                return Some(SeamTarget::SplitBoundary {
                    window: id,
                    depth,
                    idx: bidx,
                    horizontal,
                    extent_px: extent,
                    start_a: children[bidx - 1].w / total,
                    start_b: children[bidx].w / total,
                    a: children[bidx - 1].node.visible(),
                    b: children[bidx].node.visible(),
                });
            }
        }
        None
    }

    /// Pixel extent of a split (= union of its children's placed
    /// windows) along an axis. Hidden tabs aren't placed, but their
    /// active sibling spans the same rect, so the union usually matches
    /// the slot. Not always exact: a Tabs group at a v-split's leading
    /// edge places its window TAB_STRIP_H below the slot top, so the
    /// measured extent can run up to TAB_STRIP_H short and shares move
    /// ~1% faster than the pointer. A lower bound, good enough for a
    /// drag.
    fn subtree_extent(&self, children: &[Weighted], horizontal: bool) -> i32 {
        let ids: Vec<WindowId> = children.iter().flat_map(|c| c.node.windows()).collect();
        self.union_rect(&ids).map_or(1, |r| if horizontal { r.w } else { r.h }).max(1)
    }

    /// Apply an absolute drag delta (px since button-down) to a seam.
    /// Indices AND identity anchors are re-validated; a stale target is
    /// a no-op. Does not scroll the viewport: the pointer anchors the
    /// user's attention, and the viewport must not fight the drag.
    pub fn drag_seam(&mut self, target: &SeamTarget, delta_px: i32) {
        let min_px = self.min_px;
        match target {
            SeamTarget::ColumnWidth { r, c, start_px, sign, start_offset, anchor } => {
                let Some(row) = self.rows.get_mut(*r) else { return };
                let Some(col) = row.columns.get_mut(*c) else { return };
                if !col.cells.iter().any(|cell| cell.node.contains(*anchor)) {
                    return;
                }
                col.width = (start_px + sign * delta_px).max(min_px);
                if *sign < 0 {
                    row.x_offset = start_offset + (start_px - col.width);
                }
            }
            SeamTarget::RowHeight { r, start_px, sign, start_offset, anchor } => {
                let Some(row) = self.rows.get_mut(*r) else { return };
                if !row
                    .columns
                    .iter()
                    .any(|col| col.cells.iter().any(|cell| cell.node.contains(*anchor)))
                {
                    return;
                }
                row.height = (start_px + sign * delta_px).max(min_px);
                if *sign < 0 {
                    self.active_origin.y = start_offset + (start_px - row.height);
                }
            }
            SeamTarget::CellBoundary { r, c, idx, extent_px, start_a, start_b, a, b } => {
                let Some(col) = self.rows.get_mut(*r).and_then(|row| row.columns.get_mut(*c))
                else {
                    return;
                };
                if *idx == 0 || *idx >= col.cells.len() {
                    return;
                }
                if !(col.cells[*idx - 1].node.contains(*a) && col.cells[*idx].node.contains(*b)) {
                    return;
                }
                set_boundary(&mut col.cells, *idx, *start_a, *start_b, delta_px, *extent_px);
            }
            SeamTarget::SplitBoundary {
                window,
                depth,
                idx,
                horizontal,
                extent_px,
                start_a,
                start_b,
                a,
                b,
            } => {
                let Some((r, c, i)) = self.find(*window) else { return };
                let root = &mut self.rows[r].columns[c].cells[i].node;
                let Some(path) = root.path_to(*window) else { return };
                if *depth >= path.len() {
                    return;
                }
                let Node::Split { horizontal: h, children } = root.at_mut(&path[..*depth]) else {
                    return;
                };
                if *h != *horizontal {
                    return;
                }
                if *idx == 0 || *idx >= children.len() {
                    return;
                }
                if !(children[*idx - 1].node.contains(*a) && children[*idx].node.contains(*b)) {
                    return;
                }
                set_boundary(children, *idx, *start_a, *start_b, delta_px, *extent_px);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Rect, Size};
    use crate::layout::{Dir, Layout, WindowId};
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
        let mut items: Vec<Weighted> =
            (0..21).map(|i| Weighted::new(Node::Window(WindowId::test(i)))).collect();
        grow_share(&mut items, 0, 0.1); // must not panic (clamp min > max)
        for s in shares(&items) {
            assert!(s.is_finite() && s > 0.0, "share {s} not finite-positive");
        }
    }

    #[test]
    fn repeated_grows_never_starve_a_middle_sibling() {
        // The final-review sequence: max-grow A, then B, then A again
        // drove the middle sibling's share to ~0.0006 (a 0-px window)
        // before siblings were floored during redistribution.
        let mut items = vec![
            Weighted::new(Node::Window(WindowId::test(1))),
            Weighted::new(Node::Window(WindowId::test(2))),
            Weighted::new(Node::Window(WindowId::test(3))),
        ];
        grow_share(&mut items, 0, 5.0);
        grow_share(&mut items, 1, 5.0);
        grow_share(&mut items, 0, 5.0);
        let s = shares(&items);
        for sh in &s {
            assert!(*sh >= MIN_SHARE - 1e-4, "share fell under the floor: {s:?}");
        }
        // and through the real rounding rule: no child truncates to 0 px
        // (the last child takes the remainder, so check the first two)
        let total: f32 = items.iter().map(|c| c.w).sum();
        for c in items.iter().take(2) {
            let px = crate::node::share_px(800, c.w, total);
            assert!(px >= 39, "0.05 of 800 px truncates to 39, got {px}");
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

    fn layout() -> Layout {
        Layout::new(Size { w: 1280, h: 800 })
    }

    #[test]
    fn resize_with_no_focus_is_none() {
        assert_eq!(layout().resize_focused(Axis::X, true, 50, 0.05), None);
    }

    #[test]
    fn grow_x_widens_column_and_slides_later_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // column to the right of a
        l.set_focus(a);
        let target = l.resize_focused(Axis::X, true, 50, 0.05);
        assert_eq!(target, Some(ResizeTarget::ColumnWidth { r: 0, c: 0, px: 690 }));
        assert_eq!(l.rect_of(a).unwrap().w, 690);
        assert_eq!(l.rect_of(b).unwrap().x, 690, "push-X: b slides right");
    }

    #[test]
    fn shrink_x_clamps_at_min_column_px() {
        let mut l = layout();
        let a = l.insert_window();
        for _ in 0..100 {
            l.resize_focused(Axis::X, false, 50, 0.05);
        }
        assert_eq!(l.rect_of(a).unwrap().w, MIN_COLUMN_PX);
    }

    #[test]
    fn grow_y_adjusts_cell_share_in_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // stacked under a, equal 400/400
        l.set_focus(a);
        let target = l.resize_focused(Axis::Y, true, 50, 0.05);
        assert_eq!(target, Some(ResizeTarget::CellShare { r: 0, c: 0, i: 0 }));
        assert_eq!(l.rect_of(a).unwrap().h, 440); // 0.55 * 800
        assert_eq!(l.rect_of(b).unwrap().y, 440);
    }

    #[test]
    fn grow_y_single_cell_falls_through_to_row_height() {
        let mut l = layout();
        let a = l.insert_window();
        let target = l.resize_focused(Axis::Y, true, 50, 0.05);
        assert_eq!(target, Some(ResizeTarget::RowHeight { r: 0, px: 850 }));
        assert_eq!(l.rect_of(a).unwrap().h, 850, "row grew");
    }

    #[test]
    fn grow_x_inside_h_split_adjusts_split_share() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // h-split: a | b inside one cell
        l.set_focus(a);
        let target = l.resize_focused(Axis::X, true, 50, 0.05);
        assert_eq!(target, Some(ResizeTarget::SplitShare { horizontal: true, child: 0 }));
        let (ra, rb) = (l.rect_of(a).unwrap(), l.rect_of(b).unwrap());
        assert_eq!(ra.w + rb.w, 640, "column width unchanged");
        assert_eq!(ra.w, (640.0_f32 * 0.55) as i32);
    }

    #[test]
    fn grow_y_inside_h_split_falls_through_past_it() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.split_spawn(true); // h-split, single cell in column
        l.set_focus(b);
        l.resize_focused(Axis::Y, true, 50, 0.05);
        assert_eq!(l.rect_of(b).unwrap().h, 850, "no v-split, 1 cell: row grows");
    }

    #[test]
    fn grow_y_inside_v_split_adjusts_split_share() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(false); // v-split: a above b inside one cell
        l.set_focus(a);
        l.resize_focused(Axis::Y, true, 50, 0.05);
        let (ra, rb) = (l.rect_of(a).unwrap(), l.rect_of(b).unwrap());
        assert_eq!(ra.h, (800.0_f32 * 0.55) as i32); // 440
        assert_eq!(rb.y, 440);
        assert_eq!(ra.h + rb.h, 800, "row height unchanged");
    }

    #[test]
    fn grow_x_picks_innermost_matching_split() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // h[a, b], 320 each
        let _c = l.split_spawn(false); // b wraps: h[a, v[b, c]]
        l.set_focus(b);
        let d = l.split_spawn(true); // b wraps again: h[a, v[h[b, d], c]]
        l.set_focus(b);
        l.resize_focused(Axis::X, true, 50, 0.05);
        let (ra, rb, rd) = (l.rect_of(a).unwrap(), l.rect_of(b).unwrap(), l.rect_of(d).unwrap());
        assert_eq!(ra.w, 320, "outer h-split untouched");
        // inner h-split spans 320px; b's share grew to 0.55
        assert_eq!(rb.w, (320.0_f32 * 0.55) as i32); // 176
        assert_eq!(rb.w + rd.w, 320, "inner extent unchanged");
    }

    #[test]
    fn grow_x_with_focus_in_nested_tabs_resizes_the_group() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // stack: a / b
        l.toggle_tabbed(); // Tabs[a, b] at the cell root, b active
        let c = l.split_spawn(true); // wraps the whole group: h[Tabs[a, b], c]
        l.set_focus(b); // focus INSIDE the tab group
        l.resize_focused(Axis::X, true, 50, 0.05);
        // The path's last element indexes the Tabs node in its parent
        // h-split, so grow_share targets the GROUP's share (0.5 -> 0.55 of
        // the 640px column), not a tab: visible tab b is 640 * 0.55 wide.
        let (rb, rc) = (l.rect_of(b).unwrap(), l.rect_of(c).unwrap());
        assert_eq!(rb.w, (640.0_f32 * 0.55) as i32); // 352
        assert_eq!(rb.w + rc.w, 640, "column width unchanged");
        let _ = a;
    }

    #[test]
    fn resize_row_grows_and_rows_below_slide() {
        let mut l = layout();
        let a = l.insert_window();
        l.set_focus(a);
        let b = {
            // second row below: move a window down past the sheet edge
            let w = l.insert_window();
            l.set_focus(w);
            l.move_window_dir(Dir::Down);
            w
        };
        l.set_focus(a);
        let target = l.resize_row(true, 50);
        assert_eq!(target, Some(ResizeTarget::RowHeight { r: 0, px: 850 }));
        assert_eq!(l.rect_of(a).unwrap().h, 850);
        assert_eq!(l.rect_of(b).unwrap().y, 850, "ripple-Y");
    }

    #[test]
    fn float_resize_steps_and_clamps() {
        let mut l = layout();
        let a = l.insert_window();
        l.toggle_floating();
        let before = l.float_rect(a).unwrap();
        let target = l.resize_focused(Axis::X, true, 50, 0.05);
        assert_eq!(target, Some(ResizeTarget::Float { w: before.w + 50, h: before.h }));
        assert_eq!(l.float_rect(a).unwrap().w, before.w + 50);
        for _ in 0..100 {
            l.resize_focused(Axis::Y, false, 50, 0.05);
        }
        assert_eq!(l.float_rect(a).unwrap().h, MIN_FLOAT_PX);
        let before = l.float_rect(a).unwrap();
        let row_target = l.resize_row(true, 50); // no-op on floats
        assert_eq!(row_target, None);
        let after = l.float_rect(a).unwrap();
        assert_eq!((after.w, after.h), (before.w, before.h));
    }

    #[test]
    fn seam_grab_solo_column_right_half_targets_column_width() {
        let mut l = layout();
        let a = l.insert_window(); // 640x800 at origin
        let g = l.seam_grab(a, Point { x: 600, y: 100 }).unwrap();
        match g.x {
            Some(SeamTarget::ColumnWidth { c: 0, sign: 1, start_px: 640, .. }) => {}
            other => panic!("want ColumnWidth c=0 sign=1, got {other:?}"),
        }
        // top half, first row: sheet boundary → row itself, inverted
        match g.y {
            Some(SeamTarget::RowHeight { r: 0, sign: -1, .. }) => {}
            other => panic!("want RowHeight r=0 sign=-1, got {other:?}"),
        }
    }

    #[test]
    fn seam_grab_left_half_targets_previous_column() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window(); // second column, x 640..1280
        let g = l.seam_grab(b, Point { x: 650, y: 700 }).unwrap();
        match g.x {
            Some(SeamTarget::ColumnWidth { c: 0, sign: 1, .. }) => {}
            other => panic!("left edge of col 1 is col 0's seam, got {other:?}"),
        }
        match g.y {
            Some(SeamTarget::RowHeight { r: 0, sign: 1, .. }) => {}
            other => panic!("bottom half → row 0 bottom seam, got {other:?}"),
        }
    }

    #[test]
    fn seam_grab_stacked_cells_targets_cell_boundary() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window_below();
        // a occupies y 0..400; bottom half of a → boundary between cells 0|1
        let g = l.seam_grab(a, Point { x: 100, y: 350 }).unwrap();
        match g.y {
            Some(SeamTarget::CellBoundary { idx: 1, extent_px: 800, .. }) => {}
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn seam_grab_h_split_targets_split_boundary() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.split_spawn(true); // a | b in one cell
        l.set_focus(a);
        // a occupies x 0..320; right half of a → boundary inside the split
        let g = l.seam_grab(a, Point { x: 300, y: 100 }).unwrap();
        match g.x {
            Some(SeamTarget::SplitBoundary { idx: 1, extent_px: 640, .. }) => {}
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn drag_seam_column_width_applies_and_clamps() {
        let mut l = layout();
        let a = l.insert_window();
        let g = l.seam_grab(a, Point { x: 600, y: 700 }).unwrap();
        let t = g.x.unwrap();
        l.drag_seam(&t, 100);
        assert_eq!(l.rect_of(a).unwrap().w, 740);
        l.drag_seam(&t, -10_000);
        assert_eq!(l.rect_of(a).unwrap().w, MIN_COLUMN_PX, "absolute from start, clamped");
    }

    #[test]
    fn drag_seam_cell_boundary_moves_shares_pairwise() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        let g = l.seam_grab(a, Point { x: 100, y: 350 }).unwrap();
        let t = g.y.unwrap();
        l.drag_seam(&t, 80); // boundary down 80px of 800 → +0.1 share
        assert_eq!(l.rect_of(a).unwrap().h, 480);
        assert_eq!(l.rect_of(b).unwrap().y, 480);
    }

    #[test]
    fn drag_seam_survives_structure_change() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        let g = l.seam_grab(a, Point { x: 100, y: 350 }).unwrap();
        let t = g.y.unwrap();
        l.remove_window(b); // structure changes mid-drag
        l.drag_seam(&t, 80); // must not panic; no-op is fine
    }

    /// h[v[a, b], c] in one 640x800 cell: a top-left, b below, c right.
    fn nested_split_tree(l: &mut Layout) -> (WindowId, WindowId, WindowId) {
        let a = l.insert_window();
        let c = l.split_spawn(true); // h[a, c]
        l.set_focus(a);
        let b = l.split_spawn(false); // a wraps: h[v[a, b], c]
        let (ra, rb, rc) = (l.rect_of(a).unwrap(), l.rect_of(b).unwrap(), l.rect_of(c).unwrap());
        assert_eq!((ra.x, ra.y, ra.w, ra.h), (0, 0, 320, 400), "a top-left quadrant");
        assert_eq!((rb.x, rb.y, rb.w, rb.h), (0, 400, 320, 400), "b below a");
        assert_eq!((rc.x, rc.y, rc.w, rc.h), (320, 0, 320, 800), "c right half");
        (a, b, c)
    }

    #[test]
    fn drag_split_boundary_moves_the_inner_seam() {
        let mut l = layout();
        let (a, b, c) = nested_split_tree(&mut l);
        // right half of a (mid-x 160) → the outer h-split's only seam
        let g = l.seam_grab(a, Point { x: 300, y: 100 }).unwrap();
        let t = match g.x {
            Some(t @ SeamTarget::SplitBoundary { depth: 0, idx: 1, .. }) => t,
            other => panic!("want SplitBoundary depth=0 idx=1, got {other:?}"),
        };
        // +64px of the 640px extent = +0.1 share: v[a, b] 0.5 → 0.6
        l.drag_seam(&t, 64);
        assert_eq!(l.rect_of(a).unwrap().w, 384); // 640 * 0.6
        assert_eq!(l.rect_of(b).unwrap().w, 384);
        let rc = l.rect_of(c).unwrap();
        assert_eq!((rc.x, rc.w), (384, 256), "c takes the remainder");
    }

    #[test]
    fn seam_grab_left_edge_of_first_column_inverts_sign() {
        let mut l = layout();
        let (a, _b, _c) = nested_split_tree(&mut l);
        // left half of a: no h-seam on that side → sheet-boundary edge
        let g = l.seam_grab(a, Point { x: 100, y: 100 }).unwrap();
        match g.x {
            Some(SeamTarget::ColumnWidth { c: 0, sign: -1, .. }) => {}
            other => panic!("want ColumnWidth c=0 sign=-1, got {other:?}"),
        }
    }

    #[test]
    fn dragging_the_first_columns_left_edge_moves_that_edge() {
        let mut l = layout();
        let a = l.insert_window(); // x 0..640
        let b = l.insert_window(); // x 640..1280
        let t = l.seam_grab(a, Point { x: 100, y: 100 }).unwrap().x.unwrap();
        l.drag_seam(&t, -100);
        let ra = l.rect_of(a).unwrap();
        assert_eq!((ra.x, ra.w), (-100, 740), "the left edge follows the pointer");
        assert_eq!(l.rect_of(b).unwrap().x, 640, "the right edge and b stay put");
        l.drag_seam(&t, 100);
        let ra = l.rect_of(a).unwrap();
        assert_eq!((ra.x, ra.w), (100, 540), "and back the other way");
    }

    #[test]
    fn the_first_columns_left_edge_stops_at_the_minimum_width() {
        let mut l = layout();
        let a = l.insert_window();
        let t = l.seam_grab(a, Point { x: 100, y: 100 }).unwrap().x.unwrap();
        l.drag_seam(&t, 2000);
        let ra = l.rect_of(a).unwrap();
        assert_eq!((ra.x + ra.w, ra.w), (640, MIN_ROW_PX), "the right edge never moves");
    }

    #[test]
    fn dragging_the_first_rows_top_edge_moves_that_edge() {
        let mut l = layout();
        let a = l.insert_window(); // y 0..800
        let b = l.insert_window();
        l.move_window_dir(crate::Dir::Down); // b: second row, y 800..
        let b_y = l.rect_of(b).unwrap().y;
        let t = l.seam_grab(a, Point { x: 100, y: 100 }).unwrap().y.unwrap();
        l.drag_seam(&t, -100);
        let ra = l.rect_of(a).unwrap();
        assert_eq!((ra.y, ra.h), (-100, 900), "the top edge follows the pointer");
        assert_eq!(l.rect_of(b).unwrap().y, b_y, "the row below stays put");
    }

    #[test]
    fn drag_seam_noops_after_split_collapse() {
        let mut l = layout();
        let (a, b, c) = nested_split_tree(&mut l);
        let g = l.seam_grab(a, Point { x: 300, y: 100 }).unwrap();
        let t = g.x.unwrap(); // outer h-split seam
        l.remove_window(c); // h-split collapses: cell root is now v[a, b]
        let (ra, rb) = (l.rect_of(a).unwrap(), l.rect_of(b).unwrap());
        l.drag_seam(&t, 64);
        assert_eq!(l.rect_of(a).unwrap(), ra, "stale split drag must no-op");
        assert_eq!(l.rect_of(b).unwrap(), rb);
    }

    #[test]
    fn drag_seam_noops_when_the_pair_drifts() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // focus follows: stack is a, b, c, d
        let c = l.insert_window_below();
        let d = l.insert_window_below();
        // b spans y 200..400; bottom half → the b|c boundary (idx 2)
        let g = l.seam_grab(b, Point { x: 100, y: 350 }).unwrap();
        let t = g.y.unwrap();
        l.remove_window(a); // idx 2 now names the c|d boundary, not b|c
                            // 3 equal cells of 800: trunc(800/3) = 266, last takes remainder
        let pre: Vec<_> = [b, c, d].iter().map(|w| l.rect_of(*w).unwrap()).collect();
        assert_eq!((pre[0].h, pre[1].h, pre[2].h), (266, 266, 268));
        l.drag_seam(&t, 80);
        let post: Vec<_> = [b, c, d].iter().map(|w| l.rect_of(*w).unwrap()).collect();
        assert_eq!(post, pre, "drifted pair → drag no-ops");
    }

    #[test]
    fn seam_lines_column_seam_is_vertical_at_the_boundary() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // column 0
        let b = l.insert_window(); // column 1, [a][b]
        let rb = l.rect_of(b).unwrap();
        let at = Point { x: rb.x + 1, y: rb.y + rb.h / 2 }; // left half of b
        let grab = l.seam_grab(b, at).unwrap();
        let ra = l.rect_of(a).unwrap();
        let lines = l.seam_lines(&grab);
        assert!(
            lines.iter().any(|(p0, p1)| p0.x == p1.x && p0.x == ra.x + ra.w),
            "a vertical seam at a's right edge; got {lines:?}"
        );
    }

    #[test]
    fn seam_lines_cell_boundary_is_horizontal() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let _b = l.insert_window_below(); // column 0 cells [a, b]
        let ra = l.rect_of(a).unwrap();
        let at = Point { x: ra.x + ra.w / 2, y: ra.y + ra.h - 1 }; // lower half of a
        let grab = l.seam_grab(a, at).unwrap();
        let lines = l.seam_lines(&grab);
        assert!(
            lines.iter().any(|(p0, p1)| p0.y == p1.y && p0.y == ra.y + ra.h),
            "a horizontal seam at a's bottom edge; got {lines:?}"
        );
    }

    #[test]
    fn seam_lines_split_seam_matches_orientation() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.split_spawn(true); // a|b h-split in one cell, focus b
        let ra = l.rect_of(a).unwrap();
        let rb = l.rect_of(b).unwrap();
        let at = Point { x: rb.x + 1, y: rb.y + rb.h / 2 }; // left half of b
        let grab = l.seam_grab(b, at).unwrap();
        let lines = l.seam_lines(&grab);
        assert!(
            lines.iter().any(|(p0, p1)| p0.x == p1.x && p0.x == ra.x + ra.w),
            "a vertical split seam at a's right edge; got {lines:?}"
        );
    }

    #[test]
    fn float_resize_edges_picks_the_quadrant() {
        let rect = Rect { x: 100, y: 100, w: 200, h: 100 };
        assert_eq!(float_resize_edges(rect, Point { x: 110, y: 110 }), (-1, -1));
        assert_eq!(float_resize_edges(rect, Point { x: 290, y: 190 }), (1, 1));
        assert_eq!(float_resize_edges(rect, Point { x: 290, y: 110 }), (1, -1));
    }

    #[test]
    fn float_edge_segments_corner_yields_two() {
        let rect = Rect { x: 100, y: 100, w: 200, h: 100 };
        let segs = float_edge_segments(rect, 1, 1);
        assert_eq!(segs.len(), 2);
        assert!(segs.iter().any(|(p0, p1)| p0.x == p1.x && p0.x == 300), "right edge");
        assert!(segs.iter().any(|(p0, p1)| p0.y == p1.y && p0.y == 200), "bottom edge");
        assert_eq!(float_edge_segments(rect, -1, 0).len(), 1);
    }
}
