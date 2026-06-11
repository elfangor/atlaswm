//! The recursive container tree living inside a cell: bare windows,
//! tab groups, and equal-share splits. Pure data + geometry; the
//! rows/columns/cells shell lives in `layout.rs`.

use crate::geometry::Rect;
use crate::layout::WindowId;

/// Height of the strip the compositor draws above a tabbed container.
pub(crate) const TAB_STRIP_H: i32 = 10;

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Window(WindowId),
    Tabs { windows: Vec<WindowId>, active: usize },
    Split { horizontal: bool, children: Vec<Node> },
}

impl Node {
    /// The window representing this node on screen (for focus entry from
    /// the cell/column level): a split is represented by its first leaf.
    pub(crate) fn visible(&self) -> WindowId {
        match self {
            Node::Window(w) => *w,
            Node::Tabs { windows, active } => windows[*active],
            Node::Split { children, .. } => children[0].visible(),
        }
    }

    /// Every window in this subtree, visible or not, in tree order.
    pub(crate) fn windows(&self) -> Vec<WindowId> {
        match self {
            Node::Window(w) => vec![*w],
            Node::Tabs { windows, .. } => windows.clone(),
            Node::Split { children, .. } => {
                children.iter().flat_map(|c| c.windows()).collect()
            }
        }
    }

    pub(crate) fn contains(&self, id: WindowId) -> bool {
        match self {
            Node::Window(w) => *w == id,
            Node::Tabs { windows, .. } => windows.contains(&id),
            Node::Split { children, .. } => children.iter().any(|c| c.contains(id)),
        }
    }

    /// Child-index path from this node down to the node DIRECTLY holding
    /// `id` (a `Window` or `Tabs`). Empty path = this node holds it.
    pub(crate) fn path_to(&self, id: WindowId) -> Option<Vec<usize>> {
        match self {
            Node::Window(w) => (*w == id).then(Vec::new),
            Node::Tabs { windows, .. } => windows.contains(&id).then(Vec::new),
            Node::Split { children, .. } => {
                children.iter().enumerate().find_map(|(idx, ch)| {
                    ch.path_to(id).map(|mut p| {
                        p.insert(0, idx);
                        p
                    })
                })
            }
        }
    }

    pub(crate) fn at(&self, path: &[usize]) -> &Node {
        match path.split_first() {
            None => self,
            Some((&idx, rest)) => match self {
                Node::Split { children, .. } => children[idx].at(rest),
                _ => self,
            },
        }
    }

    pub(crate) fn at_mut(&mut self, path: &[usize]) -> &mut Node {
        match path.split_first() {
            None => self,
            Some((&idx, rest)) => match self {
                Node::Split { children, .. } => children[idx].at_mut(rest),
                _ => self,
            },
        }
    }

    /// Recursively lay this subtree out into `rect`, collecting window
    /// placements and tab-strip segments (plane coordinates).
    pub(crate) fn place(
        &self,
        rect: Rect,
        out: &mut Vec<(WindowId, Rect)>,
        strips: &mut Vec<(Rect, bool)>,
    ) {
        match self {
            Node::Window(w) => out.push((*w, rect)),
            Node::Tabs { windows, active } => {
                let strip_h = TAB_STRIP_H.min(rect.h - 1);
                let count = windows.len() as i32;
                let seg = rect.w / count;
                let mut sx = rect.x;
                for (t, _) in windows.iter().enumerate() {
                    let w = if t as i32 == count - 1 {
                        rect.w - seg * (count - 1)
                    } else {
                        seg
                    };
                    strips.push((Rect::new(sx, rect.y, w, strip_h), t == *active));
                    sx += w;
                }
                out.push((
                    windows[*active],
                    Rect::new(rect.x, rect.y + strip_h, rect.w, rect.h - strip_h),
                ));
            }
            Node::Split { horizontal, children } => {
                let n = children.len() as i32;
                if *horizontal {
                    let base = rect.w / n;
                    let mut x = rect.x;
                    for (k, ch) in children.iter().enumerate() {
                        let w = if k as i32 == n - 1 {
                            rect.w - base * (n - 1)
                        } else {
                            base
                        };
                        ch.place(Rect::new(x, rect.y, w, rect.h), out, strips);
                        x += w;
                    }
                } else {
                    let base = rect.h / n;
                    let mut y = rect.y;
                    for (k, ch) in children.iter().enumerate() {
                        let h = if k as i32 == n - 1 {
                            rect.h - base * (n - 1)
                        } else {
                            base
                        };
                        ch.place(Rect::new(rect.x, y, rect.w, h), out, strips);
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
                if let Some(idx) = children.iter().position(|c| c.contains(id)) {
                    let child_emptied = children[idx].remove(id);
                    if child_emptied {
                        children.remove(idx);
                    }
                    if children.len() == 1 {
                        let only = children.remove(0);
                        *self = only;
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
    /// same-orientation splits nested (they'd skew the equal shares).
    /// No-op for any other shape.
    pub(crate) fn flatten_child(&mut self, idx: usize) {
        let Node::Split { horizontal, children } = self else {
            return;
        };
        let same = matches!(
            children.get(idx),
            Some(Node::Split { horizontal: h, .. }) if h == horizontal
        );
        if same {
            let Node::Split { children: inner, .. } = children.remove(idx) else {
                unreachable!("just matched");
            };
            children.splice(idx..idx, inner);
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
            entry_leaf(child.expect("splits are never empty"), forward)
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
            return Some(entry_leaf(&children[idx + 1], true));
        }
        if !forward && idx > 0 {
            return Some(entry_leaf(&children[idx - 1], false));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(raw: u64) -> Node {
        Node::Window(WindowId::test(raw))
    }
    fn id(raw: u64) -> WindowId {
        WindowId::test(raw)
    }

    #[test]
    fn place_divides_splits_equally_with_remainder_to_the_last() {
        // h-split [1, 2] with a nested v-split [3, 4] as the third child
        let tree = Node::Split {
            horizontal: true,
            children: vec![
                w(1),
                w(2),
                Node::Split { horizontal: false, children: vec![w(3), w(4)] },
            ],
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
            children: vec![
                w(1),
                Node::Tabs { windows: vec![id(2), id(3)], active: 1 },
            ],
        };
        let mut out = Vec::new();
        let mut strips = Vec::new();
        tree.place(Rect::new(0, 0, 200, 100), &mut out, &mut strips);
        assert_eq!(out[0], (id(1), Rect::new(0, 0, 100, 100)));
        assert_eq!(out[1], (id(3), Rect::new(100, 10, 100, 90))); // active tab
        assert_eq!(
            strips,
            vec![
                (Rect::new(100, 0, 50, 10), false),
                (Rect::new(150, 0, 50, 10), true),
            ]
        );
    }

    #[test]
    fn path_to_walks_nested_splits() {
        let tree = Node::Split {
            horizontal: true,
            children: vec![
                w(1),
                Node::Split { horizontal: false, children: vec![w(2), w(3)] },
            ],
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
            children: vec![
                w(1),
                Node::Split { horizontal: false, children: vec![w(2), w(3)] },
            ],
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
            children: vec![
                w(1),
                Node::Split {
                    horizontal: false,
                    children: vec![
                        w(2),
                        Node::Split { horizontal: true, children: vec![w(3), w(4)] },
                    ],
                },
            ],
        };
        tree.remove(id(2));
        let Node::Split { children, .. } = &tree else {
            panic!("root stays a split");
        };
        assert_eq!(children.len(), 3);
        assert_eq!(tree.path_to(id(4)), Some(vec![2]));
    }

    #[test]
    fn remove_collapses_a_two_tab_group_inside_a_split() {
        let mut tree = Node::Split {
            horizontal: true,
            children: vec![
                w(1),
                Node::Tabs { windows: vec![id(2), id(3)], active: 0 },
            ],
        };
        tree.remove(id(2));
        assert!(matches!(tree.at(&[1]), Node::Window(_)));
        assert!(tree.contains(id(3)));
    }
}
