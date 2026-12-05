//! The recursive container tree living inside a cell: bare windows,
//! tab groups, and weighted splits. Pure data + geometry; the
//! rows/columns/cells shell lives in `layout.rs`.

use crate::geometry::Rect;
use crate::layout::WindowId;

/// Height of the strip the compositor draws above a tabbed container.
pub(crate) const TAB_STRIP_H: i32 = 10;

/// A share-weighted child. Geometry divides by the SUM of sibling
/// weights, so weights are arbitrary positive floats and never need
/// renormalizing; equal weights reproduce the old equal shares.
#[derive(Debug, Clone)]
pub(crate) struct Weighted {
    pub(crate) w: f32,
    pub(crate) node: Node,
}

impl Weighted {
    pub(crate) fn new(node: Node) -> Self {
        Weighted { w: 1.0, node }
    }
}

/// Weight for a child about to be inserted among `items` so it lands
/// with an equal share (the mean of current weights; 1.0 when empty).
pub(crate) fn mean_w(items: &[Weighted]) -> f32 {
    if items.is_empty() {
        1.0
    } else {
        items.iter().map(|c| c.w).sum::<f32>() / items.len() as f32
    }
}

/// One share's pixel extent: trunc(extent · w / total). The single
/// definition of the share rounding rule — every share-holding
/// container must use it (the LAST child instead takes the remainder,
/// keeping the container exactly filled).
pub(crate) fn share_px(extent: i32, w: f32, total: f32) -> i32 {
    debug_assert!(total > 0.0, "weights must stay positive (got total {total})");
    (extent as f32 * w / total) as i32
}

/// Split `extent` px among siblings by `weights`: each gets its truncated
/// share and the last takes the remainder, so the sizes always sum to
/// `extent`. When there are at least as many pixels as siblings, a sibling
/// that truncated to 0 px is given 1, taken from the largest (BUG-46:
/// minimum-share children in a small slot). Otherwise unchanged, so layouts
/// without a starving child are byte-identical to plain truncation.
pub(crate) fn distribute_px(extent: i32, weights: &[f32]) -> Vec<i32> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let total: f32 = weights.iter().sum();
    let mut px: Vec<i32> = weights[..n - 1].iter().map(|w| share_px(extent, *w, total)).collect();
    px.push(extent - px.iter().sum::<i32>());
    if extent >= n as i32 {
        while let Some(starved) = px.iter().position(|p| *p < 1) {
            let donor = (0..n).max_by_key(|&i| px[i]).expect("n > 0");
            if px[donor] <= 1 {
                break;
            }
            px[donor] -= 1;
            px[starved] += 1;
        }
    }
    px
}

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Window(WindowId),
    Tabs { windows: Vec<WindowId>, active: usize },
    Split { horizontal: bool, children: Vec<Weighted> },
}

impl Node {
    /// The window representing this node on screen (for focus entry from
    /// the cell/column level): a split is represented by its first leaf.
    pub(crate) fn visible(&self) -> WindowId {
        match self {
            Node::Window(w) => *w,
            Node::Tabs { windows, active } => windows[*active],
            Node::Split { children, .. } => children[0].node.visible(),
        }
    }

    /// Every window in this subtree, visible or not, in tree order.
    pub(crate) fn windows(&self) -> Vec<WindowId> {
        match self {
            Node::Window(w) => vec![*w],
            Node::Tabs { windows, .. } => windows.clone(),
            Node::Split { children, .. } => {
                children.iter().flat_map(|c| c.node.windows()).collect()
            }
        }
    }

    pub(crate) fn contains(&self, id: WindowId) -> bool {
        match self {
            Node::Window(w) => *w == id,
            Node::Tabs { windows, .. } => windows.contains(&id),
            Node::Split { children, .. } => children.iter().any(|c| c.node.contains(id)),
        }
    }

    /// Child-index path from this node down to the node DIRECTLY holding
    /// `id` (a `Window` or `Tabs`). Empty path = this node holds it.
    pub(crate) fn path_to(&self, id: WindowId) -> Option<Vec<usize>> {
        match self {
            Node::Window(w) => (*w == id).then(Vec::new),
            Node::Tabs { windows, .. } => windows.contains(&id).then(Vec::new),
            Node::Split { children, .. } => children.iter().enumerate().find_map(|(idx, ch)| {
                ch.node.path_to(id).map(|mut p| {
                    p.insert(0, idx);
                    p
                })
            }),
        }
    }

    pub(crate) fn at(&self, path: &[usize]) -> &Node {
        match path.split_first() {
            None => self,
            Some((&idx, rest)) => match self {
                Node::Split { children, .. } => children[idx].node.at(rest),
                _ => self,
            },
        }
    }

    pub(crate) fn at_mut(&mut self, path: &[usize]) -> &mut Node {
        match path.split_first() {
            None => self,
            Some((&idx, rest)) => match self {
                Node::Split { children, .. } => children[idx].node.at_mut(rest),
                _ => self,
            },
        }
    }

    /// Recursively lay this subtree out into `rect`, collecting window
    /// placements and tab-strip segments (plane coordinates; each segment
    /// carries the group's visible window).
    pub(crate) fn place(
        &self,
        rect: Rect,
        out: &mut Vec<(WindowId, Rect)>,
        strips: &mut Vec<(Rect, bool, WindowId)>,
    ) {
        match self {
            Node::Window(w) => out.push((*w, rect)),
            Node::Tabs { windows, active } => {
                // Never negative, even in a 0-px slot (BUG-46).
                let strip_h = TAB_STRIP_H.min(rect.h - 1).max(0);
                let count = windows.len() as i32;
                let seg = rect.w / count;
                let mut sx = rect.x;
                for (t, _) in windows.iter().enumerate() {
                    let w = if t as i32 == count - 1 { rect.w - seg * (count - 1) } else { seg };
                    strips.push((
                        Rect::new(sx, rect.y, w, strip_h),
                        t == *active,
                        windows[*active],
                    ));
                    sx += w;
                }
                out.push((
                    windows[*active],
                    Rect::new(rect.x, rect.y + strip_h, rect.w, rect.h - strip_h),
                ));
            }
            Node::Split { horizontal, children } => {
                // share = weight / sum of sibling weights, in whole pixels
                // (see `distribute_px`: no child starves when it can be helped)
                let weights: Vec<f32> = children.iter().map(|c| c.w).collect();
                if *horizontal {
                    let mut x = rect.x;
                    for (ch, w) in children.iter().zip(distribute_px(rect.w, &weights)) {
                        ch.node.place(Rect::new(x, rect.y, w, rect.h), out, strips);
                        x += w;
                    }
                } else {
                    let mut y = rect.y;
                    for (ch, h) in children.iter().zip(distribute_px(rect.h, &weights)) {
                        ch.node.place(Rect::new(rect.x, y, rect.w, h), out, strips);
                        y += h;
                    }
                }
            }
        }
    }

    /// Remove a window from this subtree, pruning as it goes: splits with
    /// one remaining child collapse into that child; 1-window tab groups
    /// collapse to a bare window. Returns true when this node itself is
    /// now empty and must be removed by its owner (only a bare `Window`
    /// can report that).
    pub(crate) fn remove(&mut self, id: WindowId) -> bool {
        match self {
            Node::Window(w) => *w == id,
            Node::Tabs { windows, active } => {
                if let Some(idx) = windows.iter().position(|w| *w == id) {
                    windows.remove(idx);
                    if idx < *active || *active == windows.len() {
                        *active = active.saturating_sub(1);
                    }
                    if windows.len() == 1 {
                        let survivor = windows[0];
                        *self = Node::Window(survivor);
                    }
                }
                false
            }
            Node::Split { children, .. } => {
                if let Some(idx) = children.iter().position(|c| c.node.contains(id)) {
                    let child_emptied = children[idx].node.remove(id);
                    if child_emptied {
                        children.remove(idx);
                    }
                    if children.len() == 1 {
                        let only = children.remove(0);
                        *self = only.node;
                        return false;
                    }
                    if !child_emptied {
                        // a grandchild may have collapsed into a split of
                        // our own orientation: merge it back in
                        self.flatten_child(idx);
                    }
                }
                false
            }
        }
    }

    /// If the child at `idx` is a split with the same orientation as this
    /// split, splice its children in place — collapses must not leave
    /// same-orientation splits nested (they'd skew the shares). The inner
    /// weights are scaled into the removed child's weight so every spliced
    /// child keeps its on-screen share. No-op for any other shape.
    pub(crate) fn flatten_child(&mut self, idx: usize) {
        let Node::Split { horizontal, children } = self else {
            return;
        };
        let same = matches!(
            children.get(idx),
            Some(Weighted { node: Node::Split { horizontal: h, .. }, .. }) if h == horizontal
        );
        if !same {
            return;
        }
        let removed = children.remove(idx);
        let Node::Split { children: inner, .. } = removed.node else {
            unreachable!("just matched");
        };
        let inner_total: f32 = inner.iter().map(|c| c.w).sum();
        children.splice(
            idx..idx,
            inner.into_iter().map(|c| Weighted { w: removed.w * c.w / inner_total, node: c.node }),
        );
    }
}

/// Every leaf currently shown for this node: the active member of a tab
/// group, and all children of a split (recursively). Each returned id has a
/// placed rect, so this is the candidate set for geometric focus entry.
pub(crate) fn visible_leaves(node: &Node, out: &mut Vec<WindowId>) {
    match node {
        Node::Window(w) => out.push(*w),
        Node::Tabs { windows, active } => out.push(windows[*active]),
        Node::Split { children, .. } => {
            for c in children {
                visible_leaves(&c.node, out);
            }
        }
    }
}

/// The leaf you land on when entering `node` moving in `dir`:
/// Right/Down enter at the first child, Left/Up at the last.
pub(crate) fn entry_leaf(node: &Node, forward: bool) -> WindowId {
    match node {
        Node::Window(w) => *w,
        Node::Tabs { windows, active } => windows[*active],
        Node::Split { children, .. } => {
            let child = if forward { children.first() } else { children.last() };
            entry_leaf(&child.expect("splits are never empty").node, forward)
        }
    }
}

/// Walk ancestors of `path` inside `root` looking for the nearest split
/// on the axis of `dir` with a sibling in that direction; return the leaf
/// to focus, and the (parent path, child index) pair if found.
pub(crate) fn tree_neighbor(
    root: &Node,
    path: &[usize],
    horizontal_axis: bool,
    forward: bool,
) -> Option<WindowId> {
    for depth in (0..path.len()).rev() {
        let Node::Split { horizontal, children } = root.at(&path[..depth]) else {
            continue;
        };
        if *horizontal != horizontal_axis {
            continue;
        }
        let idx = path[depth];
        if forward && idx + 1 < children.len() {
            return Some(entry_leaf(&children[idx + 1].node, true));
        }
        if !forward && idx > 0 {
            return Some(entry_leaf(&children[idx - 1].node, false));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribute_px_matches_truncation_when_no_child_starves() {
        assert_eq!(distribute_px(100, &[1.0, 1.0]), vec![50, 50]);
        assert_eq!(distribute_px(100, &[1.0, 1.0, 1.0]), vec![33, 33, 34]);
        assert_eq!(distribute_px(10, &[3.0]), vec![10]);
    }

    #[test]
    fn distribute_px_gives_every_child_a_pixel_when_it_can() {
        // BUG-46: min-share children in a small slot truncated to 0 px.
        let px = distribute_px(18, &[1.0, 0.05, 0.05]);
        assert_eq!(px.iter().sum::<i32>(), 18);
        assert!(px.iter().all(|p| *p >= 1), "{px:?}");
        // not enough pixels for everyone: still sums to the extent
        let px = distribute_px(2, &[1.0, 1.0, 1.0]);
        assert_eq!(px.iter().sum::<i32>(), 2);
    }

    fn w(raw: u64) -> Node {
        Node::Window(WindowId::test(raw))
    }
    fn id(raw: u64) -> WindowId {
        WindowId::test(raw)
    }
    /// Equal-weight children for test trees.
    fn ws(nodes: Vec<Node>) -> Vec<Weighted> {
        nodes.into_iter().map(Weighted::new).collect()
    }

    #[test]
    fn place_divides_splits_equally_with_remainder_to_the_last() {
        // h-split [1, 2] with a nested v-split [3, 4] as the third child
        let tree = Node::Split {
            horizontal: true,
            children: ws(vec![
                w(1),
                w(2),
                Node::Split { horizontal: false, children: ws(vec![w(3), w(4)]) },
            ]),
        };
        let mut out = Vec::new();
        let mut strips = Vec::new();
        tree.place(Rect::new(0, 0, 100, 50), &mut out, &mut strips);
        assert_eq!(out[0], (id(1), Rect::new(0, 0, 33, 50)));
        assert_eq!(out[1], (id(2), Rect::new(33, 0, 33, 50)));
        assert_eq!(out[2], (id(3), Rect::new(66, 0, 34, 25))); // last absorbs +1
        assert_eq!(out[3], (id(4), Rect::new(66, 25, 34, 25)));
        assert!(strips.is_empty());
    }

    #[test]
    fn place_reserves_strips_for_nested_tabs() {
        let tree = Node::Split {
            horizontal: true,
            children: ws(vec![w(1), Node::Tabs { windows: vec![id(2), id(3)], active: 1 }]),
        };
        let mut out = Vec::new();
        let mut strips = Vec::new();
        tree.place(Rect::new(0, 0, 200, 100), &mut out, &mut strips);
        assert_eq!(out[0], (id(1), Rect::new(0, 0, 100, 100)));
        assert_eq!(out[1], (id(3), Rect::new(100, 10, 100, 90))); // active tab
        assert_eq!(
            strips,
            vec![
                (Rect::new(100, 0, 50, 10), false, id(3)),
                (Rect::new(150, 0, 50, 10), true, id(3)),
            ]
        );
    }

    #[test]
    fn path_to_walks_nested_splits() {
        let tree = Node::Split {
            horizontal: true,
            children: ws(vec![
                w(1),
                Node::Split { horizontal: false, children: ws(vec![w(2), w(3)]) },
            ]),
        };
        assert_eq!(tree.path_to(id(1)), Some(vec![0]));
        assert_eq!(tree.path_to(id(3)), Some(vec![1, 1]));
        assert_eq!(tree.path_to(id(9)), None);
        assert_eq!(w(5).path_to(id(5)), Some(vec![]));
    }

    #[test]
    fn remove_prunes_and_collapses() {
        let mut tree = Node::Split {
            horizontal: true,
            children: ws(vec![
                w(1),
                Node::Split { horizontal: false, children: ws(vec![w(2), w(3)]) },
            ]),
        };
        tree.remove(id(2)); // inner split collapses to bare 3
        assert_eq!(tree.path_to(id(3)), Some(vec![1]));
        tree.remove(id(3)); // outer split collapses to bare 1
        assert_eq!(tree.path_to(id(1)), Some(vec![]));
        assert!(matches!(tree, Node::Window(_)));
    }

    #[test]
    fn remove_reflattens_same_orientation_nesting() {
        // h[1, v[2, h[3, 4]]] — removing 2 collapses the v-split into the
        // inner h-split, which must merge into the outer one: h[1, 3, 4]
        let mut tree = Node::Split {
            horizontal: true,
            children: ws(vec![
                w(1),
                Node::Split {
                    horizontal: false,
                    children: ws(vec![
                        w(2),
                        Node::Split { horizontal: true, children: ws(vec![w(3), w(4)]) },
                    ]),
                },
            ]),
        };
        tree.remove(id(2));
        let Node::Split { children, .. } = &tree else {
            panic!("root stays a split");
        };
        assert_eq!(children.len(), 3);
        assert_eq!(tree.path_to(id(4)), Some(vec![2]));
    }

    #[test]
    fn flatten_scales_inner_weights_into_the_removed_childs_share() {
        // h[a (w=3), h[c (w=1), d (w=3)] (w=1)] — flattening the inner
        // h-split must scale its shares (1/4 and 3/4) into the removed
        // child's weight of 1.0: [a, c, d] with weights [3.0, 0.25, 0.75]
        let mut tree = Node::Split {
            horizontal: true,
            children: vec![
                Weighted { w: 3.0, node: w(1) },
                Weighted {
                    w: 1.0,
                    node: Node::Split {
                        horizontal: true,
                        children: vec![
                            Weighted { w: 1.0, node: w(2) },
                            Weighted { w: 3.0, node: w(3) },
                        ],
                    },
                },
            ],
        };
        tree.flatten_child(1);
        let Node::Split { children, .. } = &tree else {
            panic!("root stays a split");
        };
        let ids: Vec<_> = children.iter().map(|c| c.node.visible()).collect();
        assert_eq!(ids, vec![id(1), id(2), id(3)]);
        let weights: Vec<f32> = children.iter().map(|c| c.w).collect();
        for (got, want) in weights.iter().zip([3.0, 0.25, 0.75]) {
            assert!((got - want).abs() < 1e-6, "weights {weights:?}");
        }
    }

    #[test]
    fn remove_collapses_a_two_tab_group_inside_a_split() {
        let mut tree = Node::Split {
            horizontal: true,
            children: ws(vec![w(1), Node::Tabs { windows: vec![id(2), id(3)], active: 0 }]),
        };
        tree.remove(id(2));
        assert!(matches!(tree.at(&[1]), Node::Window(_)));
        assert!(tree.contains(id(3)));
    }
}
