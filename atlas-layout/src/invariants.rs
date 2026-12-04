//! Structural invariant checker for [`Layout`] (TECH-02). Compiled only for
//! tests and debug builds, so the shell can `debug_assert!` it after every
//! action and the op-sequence fuzzer (`fuzz.rs`) can run it after every op.
//!
//! The invariants, as the code actually maintains them:
//!
//! - **Structure.** Every row has a column, every column a cell; rows and
//!   columns are at least 1 px. Splits hold at least 2 children and never
//!   directly nest a split of their own orientation (`flatten_child`'s
//!   contract: collapses re-flatten so shares aren't skewed). Tab groups hold
//!   at least 2 windows and their active index is in range. Every weight is
//!   finite and > 0.
//! - **Groups.** Inactive groups are non-empty, and an empty active group
//!   implies there are no inactive ones (removal and detach promote one).
//! - **Uniqueness.** No window id appears twice across the active group,
//!   inactive groups and floats (tab members included).
//! - **Geometry.** Each cell's windows and tab strips tile the cell's slot
//!   exactly: inside it, non-overlapping, areas summing to the slot. Windows
//!   (tiled and floating) are at least 1x1 px; tab strips are at least 0 px.
//!   `placements()` agrees with that walk, one entry per placed window.
//! - **Focus.** `None` only when the active group is empty. Otherwise it is a
//!   float or a *placed* window of the *active* group: never a hidden tab,
//!   never a member of an inactive group (each `Group` remembers its own
//!   focus, restored by `load_group`).
//!
//! Where these differ from the TECH-02 list, and why:
//!
//! - "`set_focus(x)` ⇒ `focused() == Some(x)` for every `x`" is a
//!   postcondition of a mutation, not a property of a state, so the fuzzer
//!   checks it per `set_focus` call instead. (Stated as a state property it
//!   reduces to "there are no inactive groups", which is false by design.)
//! - "Every id appears exactly once": a layout alone can only show "at most
//!   once". "No window was lost" needs the shell's list of live windows, so
//!   the fuzzer keeps that model and compares it after every op.
//! - "`rect_of(x)` agrees with `placements()`": `rect_of` *is*
//!   `placements().find(x)`, so calling it adds nothing. What `rect_of` and
//!   `placement_map` rely on is that `placements()` names each window at
//!   most once, and the cross-check enforces that.
//! - "Focus is `Some` when any window exists" splits in two: tiled windows
//!   without focus is a hard error; floats without focus is BUG-42.
//! - "Placed rects ≥ 1 px" covers windows only. A tab group narrower than
//!   its tab count has 0-px-wide segments and a 1-px slot a 0-px strip;
//!   BUG-46's own fix only asks for strips ≥ 0.
//! - Rows and columns are checked against 1 px, not `MIN_ROW_PX` /
//!   `MIN_COLUMN_PX`: the ratio and preset verbs floor at 1 px today.
//! - A group's remembered focus may be stale or name a float; `load_group`
//!   filters it, so it is not checked.

use crate::geometry::{Point, Rect};
use crate::layout::{Layout, Row, WindowId};
use crate::node::{share_px, Node};

/// Invariant clauses that open, tracked bugs are known to break.
/// [`Layout::check_invariants`] tolerates them, so a debug-build assert
/// trips on *new* corruption only; tests turn a flag off to reproduce its
/// bug. When a bug is fixed: delete its flag and make the clause
/// unconditional.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KnownBugs {
    /// BUG-42: the grid emptied under a float and focus went to `None`.
    pub(crate) bug42: bool,
    /// BUG-46: a 0-px slot, so a 0-px window or a -1 px tab strip.
    pub(crate) bug46: bool,
}

impl KnownBugs {
    /// Every open bug tolerated: what `check_invariants` uses.
    pub(crate) const OPEN: KnownBugs = KnownBugs { bug42: true, bug46: true };
}

impl Layout {
    /// Check the layout's structural invariants (see the `invariants`
    /// module docs). Returns the first violation found. Clauses broken by
    /// open, tracked bugs (BUG-42, BUG-46) are tolerated. Debug and test
    /// builds only.
    pub fn check_invariants(&self) -> Result<(), String> {
        self.check_invariants_with(KnownBugs::OPEN)
    }

    /// [`Layout::check_invariants`] with an explicit set of tolerated bugs.
    ///
    /// Written to stay cheap in debug builds (the fuzzer runs it ~10^5
    /// times): sorted `Vec`s instead of hashing, and error strings built
    /// only on failure.
    pub(crate) fn check_invariants_with(&self, known: KnownBugs) -> Result<(), String> {
        // Structure and uniqueness first: the geometry walk relies on them.
        if self.rows.is_empty() && !self.others.is_empty() {
            return Err(format!("{} inactive group(s) but no active group", self.others.len()));
        }
        // (group index, None = active; its rows; its origin)
        let grids = std::iter::once((None, &self.rows, self.active_origin))
            .chain(self.others.iter().enumerate().map(|(g, grp)| (Some(g), &grp.rows, grp.origin)));
        let mut ids = Vec::new();
        for (g, rows, _) in grids.clone() {
            if let (Some(g), true) = (g, rows.is_empty()) {
                return Err(format!("inactive group {g} has no rows"));
            }
            check_grid(rows, &mut ids).map_err(|e| format!("{}{e}", group_name(g)))?;
        }
        ids.extend(self.floating.iter().map(|(id, _)| *id));
        ids.sort_unstable();
        if let Some(pair) = ids.windows(2).find(|pair| pair[0] == pair[1]) {
            return Err(format!("window {} appears more than once", pair[0].raw()));
        }

        // Geometry: every cell tiles its slot, and `placements()` agrees.
        let mut expected = Vec::new();
        let mut active_placed = 0; // expected[..active_placed] = active group
        for (g, rows, origin) in grids {
            tile_grid(rows, origin, known, &mut expected)
                .map_err(|e| format!("{}{e}", group_name(g)))?;
            if g.is_none() {
                active_placed = expected.len();
            }
        }
        for (id, rect) in &self.floating {
            check_window_size(*rect, known).map_err(|e| format!("float {}: {e}", id.raw()))?;
        }
        let focus_placed =
            self.focus.filter(|f| expected[..active_placed].iter().any(|e| e.0 == *f));
        expected.extend(self.floating.iter().copied());
        expected.sort_unstable_by_key(|(id, _)| *id);
        let mut placed = self.placements();
        placed.sort_unstable_by_key(|(id, _)| *id);
        if placed != expected {
            return Err(format!("placements() is {placed:?}, expected {expected:?}"));
        }

        // Focus.
        match self.focus {
            Some(f) => {
                if !self.is_floating(f) && focus_placed.is_none() {
                    return Err(if self.find(f).is_some() {
                        format!("focus {} is a hidden tab", f.raw())
                    } else if ids.binary_search(&f).is_ok() {
                        format!("focus {} is in an inactive group", f.raw())
                    } else {
                        format!("focus {} is not in this layout", f.raw())
                    });
                }
            }
            None => {
                if !self.rows.is_empty() {
                    return Err("tiled windows but no focus".into());
                }
                if !self.floating.is_empty() && !known.bug42 {
                    return Err(format!(
                        "BUG-42: focus is None while {} float(s) remain",
                        self.floating.len()
                    ));
                }
            }
        }
        Ok(())
    }
}

fn group_name(g: Option<usize>) -> String {
    g.map_or("active group ".into(), |g| format!("inactive group {g} "))
}

fn check_weight(w: f32) -> Result<(), String> {
    if w.is_finite() && w > 0.0 {
        Ok(())
    } else {
        Err(format!("weight {w} is not a finite positive number"))
    }
}

/// Structure of one group's grid; pushes every window id onto `ids`.
fn check_grid(rows: &[Row], ids: &mut Vec<WindowId>) -> Result<(), String> {
    for (r, row) in rows.iter().enumerate() {
        if row.columns.is_empty() {
            return Err(format!("row {r} has no columns"));
        }
        if row.height < 1 {
            return Err(format!("row {r}: row height {} < 1", row.height));
        }
        for (c, col) in row.columns.iter().enumerate() {
            if col.cells.is_empty() {
                return Err(format!("row {r} col {c} has no cells"));
            }
            if col.width < 1 {
                return Err(format!("row {r} col {c}: column width {} < 1", col.width));
            }
            for (i, cell) in col.cells.iter().enumerate() {
                check_weight(cell.w)
                    .and_then(|()| check_node(&cell.node, ids))
                    .map_err(|e| format!("row {r} col {c} cell {i}: {e}"))?;
            }
        }
    }
    Ok(())
}

fn check_node(node: &Node, ids: &mut Vec<WindowId>) -> Result<(), String> {
    match node {
        Node::Window(w) => ids.push(*w),
        Node::Tabs { windows, active } => {
            if windows.len() < 2 {
                return Err(format!("tab group with {} window(s)", windows.len()));
            }
            if *active >= windows.len() {
                return Err(format!("active tab {active} out of range (len {})", windows.len()));
            }
            ids.extend_from_slice(windows);
        }
        Node::Split { horizontal, children } => {
            if children.len() < 2 {
                return Err(format!("split with {} child(ren)", children.len()));
            }
            for (k, ch) in children.iter().enumerate() {
                if matches!(&ch.node, Node::Split { horizontal: h, .. } if h == horizontal) {
                    return Err(format!("split child {k} is a split of the same orientation"));
                }
                check_weight(ch.w)
                    .and_then(|()| check_node(&ch.node, ids))
                    .map_err(|e| format!("split child {k}: {e}"))?;
            }
        }
    }
    Ok(())
}

/// Walk one group's grid from `origin`, check that each cell's contents
/// tile its slot, and push the window rects onto `expected`.
///
/// Deliberately restates the grid rule of `Layout::place_grid` instead of
/// calling it (rows stack down from the origin, columns run right from
/// `origin.x + x_offset`, a column's cells divide the row height by weight
/// with the last taking the remainder), so the `placements()` cross-check
/// compares two statements of the rule.
fn tile_grid(
    rows: &[Row],
    origin: Point,
    known: KnownBugs,
    expected: &mut Vec<(WindowId, Rect)>,
) -> Result<(), String> {
    let (mut windows, mut strips) = (Vec::new(), Vec::new());
    let mut y = origin.y;
    for (r, row) in rows.iter().enumerate() {
        let mut x = origin.x + row.x_offset;
        for (c, col) in row.columns.iter().enumerate() {
            let total: f32 = col.cells.iter().map(|cell| cell.w).sum();
            let mut cy = y;
            for (i, cell) in col.cells.iter().enumerate() {
                let h = if i + 1 == col.cells.len() {
                    y + row.height - cy
                } else {
                    share_px(row.height, cell.w, total)
                };
                let slot = Rect::new(x, cy, col.width, h);
                windows.clear();
                strips.clear();
                cell.node.place(slot, &mut windows, &mut strips);
                check_tiling(slot, &windows, &strips, known)
                    .map_err(|e| format!("row {r} col {c} cell {i}: {e}"))?;
                expected.append(&mut windows);
                cy += h;
            }
            x += col.width;
        }
        y += row.height;
    }
    Ok(())
}

fn check_window_size(r: Rect, known: KnownBugs) -> Result<(), String> {
    if r.w < 0 || r.h < 0 {
        return Err(format!("negative size {r:?}"));
    }
    if (r.w == 0 || r.h == 0) && !known.bug46 {
        return Err(format!("BUG-46: 0-px window {r:?}"));
    }
    Ok(())
}

/// A cell's placed windows and tab strips must tile its slot exactly.
fn check_tiling(
    slot: Rect,
    windows: &[(WindowId, Rect)],
    strips: &[(Rect, bool)],
    known: KnownBugs,
) -> Result<(), String> {
    // A 0-px slot (BUG-46) places a 0-px window, or for a tab group a -1 px
    // strip above a 1-px window. Anything more negative is another bug.
    let negative = slot.h < 0
        || windows.iter().any(|(_, r)| r.w < 0 || r.h < 0)
        || strips.iter().any(|(r, _)| r.w < 0 || r.h < -1);
    if negative {
        return Err(format!("negative size in slot {slot:?}: {windows:?}, strips {strips:?}"));
    }
    let zero_px = slot.h == 0
        || windows.iter().any(|(_, r)| r.w == 0 || r.h == 0)
        || strips.iter().any(|(r, _)| r.h < 0);
    if zero_px {
        return if known.bug46 {
            Ok(())
        } else {
            Err(format!("BUG-46: 0-px slot {slot:?}: {windows:?}, strips {strips:?}"))
        };
    }
    let pieces = || windows.iter().map(|(_, r)| *r).chain(strips.iter().map(|(r, _)| *r));
    if let Some(p) = pieces().find(|p| !slot.contains_rect(p)) {
        return Err(format!("{p:?} pokes out of its slot {slot:?}"));
    }
    for (k, a) in pieces().enumerate() {
        if let Some(b) = pieces().skip(k + 1).find(|b| overlap(&a, b)) {
            return Err(format!("{a:?} overlaps {b:?} in slot {slot:?}"));
        }
    }
    let area: i64 = pieces().map(|p| i64::from(p.w) * i64::from(p.h)).sum();
    if area != i64::from(slot.w) * i64::from(slot.h) {
        return Err(format!("pieces cover {area} px² of slot {slot:?}"));
    }
    Ok(())
}

/// Positive-area intersection (0-px strips touch nothing).
fn overlap(a: &Rect, b: &Rect) -> bool {
    let solid = |r: &Rect| r.w > 0 && r.h > 0;
    solid(a)
        && solid(b)
        && a.x < b.right()
        && b.x < a.right()
        && a.y < b.bottom()
        && b.y < a.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Size;
    use crate::layout::{Column, Group};
    use crate::node::Weighted;

    const STRICT: KnownBugs = KnownBugs { bug42: false, bug46: false };

    fn layout() -> Layout {
        Layout::new(Size { w: 1280, h: 720 })
    }

    /// `[a b]` with `b` split into a vertical `[b / c]`, plus a float `d`.
    fn busy() -> Layout {
        let mut l = layout();
        l.insert_window();
        l.insert_window();
        l.split_spawn(false);
        l.insert_float(Rect::new(100, 100, 300, 200));
        l
    }

    fn assert_err_contains(l: &Layout, needle: &str) {
        match l.check_invariants_with(STRICT) {
            Ok(()) => panic!("expected an invariant violation mentioning {needle:?}"),
            Err(e) => assert!(e.contains(needle), "error {e:?} should mention {needle:?}"),
        }
    }

    #[test]
    fn empty_layout_is_valid() {
        assert_eq!(layout().check_invariants_with(STRICT), Ok(()));
    }

    #[test]
    fn ordinary_layouts_are_valid() {
        let mut l = busy();
        assert_eq!(l.check_invariants_with(STRICT), Ok(()));
        l.insert_window_below();
        l.toggle_tabbed();
        l.add_group(Point { x: 5000, y: 3000 });
        l.split_spawn(true);
        assert_eq!(l.check_invariants_with(STRICT), Ok(()));
    }

    #[test]
    fn duplicate_window_is_caught() {
        let mut l = busy();
        let a = l.rows[0].columns[0].cells[0].node.visible();
        l.rows[0].columns[1].cells.push(Weighted::new(Node::Window(a)));
        assert_err_contains(&l, "more than once");
    }

    #[test]
    fn window_both_tiled_and_floating_is_caught() {
        let mut l = busy();
        let a = l.rows[0].columns[0].cells[0].node.visible();
        l.add_float(a, Rect::new(0, 0, 100, 100));
        assert_err_contains(&l, "more than once");
    }

    #[test]
    fn empty_containers_are_caught() {
        let mut l = busy();
        l.rows[0].columns.push(Column { width: 100, cells: Vec::new() });
        assert_err_contains(&l, "no cells");

        let mut l = busy();
        l.rows.push(Row { height: 100, x_offset: 0, columns: Vec::new() });
        assert_err_contains(&l, "no columns");

        let mut l = busy();
        l.others.push(Group { origin: Point { x: 0, y: 0 }, rows: Vec::new(), focus: None });
        assert_err_contains(&l, "inactive group 0 has no rows");
    }

    #[test]
    fn inactive_group_without_an_active_one_is_caught() {
        let mut l = busy();
        let rows = std::mem::take(&mut l.rows);
        l.others.push(Group { origin: Point { x: 0, y: 0 }, rows, focus: None });
        assert_err_contains(&l, "no active group");
    }

    #[test]
    fn one_child_split_is_caught() {
        let mut l = busy();
        let Node::Split { children, .. } = &mut l.rows[0].columns[1].cells[0].node else {
            panic!("busy() has a split in column 1");
        };
        children.pop();
        assert_err_contains(&l, "split with 1 child");
    }

    #[test]
    fn same_orientation_nested_split_is_caught() {
        let mut l = busy();
        let Node::Split { children, .. } = &mut l.rows[0].columns[1].cells[0].node else {
            panic!("busy() has a split in column 1");
        };
        let inner = children.remove(1).node;
        let extra = WindowId::test(900);
        children.push(Weighted::new(Node::Split {
            horizontal: false,
            children: vec![Weighted::new(inner), Weighted::new(Node::Window(extra))],
        }));
        assert_err_contains(&l, "same orientation");
    }

    #[test]
    fn bad_tab_groups_are_caught() {
        let mut l = busy();
        let a = l.rows[0].columns[0].cells[0].node.visible();
        l.rows[0].columns[0].cells[0].node = Node::Tabs { windows: vec![a], active: 0 };
        assert_err_contains(&l, "tab group with 1 window");

        let mut l = busy();
        let a = l.rows[0].columns[0].cells[0].node.visible();
        let extra = WindowId::test(900);
        l.rows[0].columns[0].cells[0].node = Node::Tabs { windows: vec![a, extra], active: 2 };
        assert_err_contains(&l, "active tab 2 out of range");
    }

    #[test]
    fn bad_weights_are_caught() {
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let mut l = busy();
            l.insert_window_below();
            l.rows[0].columns[2].cells[0].w = bad;
            assert_err_contains(&l, "weight");
        }
    }

    #[test]
    fn non_positive_row_or_column_size_is_caught() {
        let mut l = busy();
        l.rows[0].height = 0;
        assert_err_contains(&l, "row height");

        let mut l = busy();
        l.rows[0].columns[0].width = 0;
        assert_err_contains(&l, "column width");
    }

    #[test]
    fn focus_on_a_hidden_tab_is_caught() {
        let mut l = busy();
        l.insert_window();
        l.insert_window_below();
        l.toggle_tabbed(); // column 2 = tabs, focus on the active tab
        let Node::Tabs { active, .. } = &mut l.rows[0].columns[2].cells[0].node else {
            panic!("toggle_tabbed made a tab group");
        };
        *active = 1 - *active; // focus now sits on the hidden member
        assert_err_contains(&l, "hidden tab");
    }

    #[test]
    fn focus_in_an_inactive_group_is_caught() {
        let mut l = busy();
        let a = l.rows[0].columns[0].cells[0].node.visible();
        l.add_group(Point { x: 5000, y: 0 });
        l.focus = Some(a);
        assert_err_contains(&l, "inactive group");
    }

    #[test]
    fn unknown_focus_is_caught() {
        let mut l = busy();
        l.focus = Some(WindowId::test(12345));
        assert_err_contains(&l, "not in this layout");
    }

    #[test]
    fn missing_focus_with_tiled_windows_is_caught() {
        let mut l = busy();
        l.focus = None;
        assert_err_contains(&l, "no focus");
    }

    #[test]
    fn focus_lost_with_only_floats_left_is_bug42() {
        // BUG-42 (a): [a] + float b, remove a -> focus None.
        let mut l = layout();
        let a = l.insert_window();
        l.insert_float(Rect::new(0, 0, 200, 200));
        l.set_focus(a);
        l.remove_window(a);
        assert_err_contains(&l, "BUG-42");
        assert_eq!(l.check_invariants(), Ok(()), "tolerated while BUG-42 is open");
    }

    #[test]
    fn zero_px_slot_is_bug46() {
        // BUG-46: a 1-px row split into two cells gives the first a 0-px slot.
        let mut l = layout();
        l.insert_window();
        l.insert_window_below();
        l.rows[0].height = 1;
        assert_err_contains(&l, "BUG-46");
        assert_eq!(l.check_invariants(), Ok(()), "tolerated while BUG-46 is open");
    }

    #[test]
    fn zero_px_tab_slot_is_bug46() {
        // BUG-46: a 0-px tab slot draws a -1 px strip.
        let mut l = layout();
        l.insert_window();
        l.insert_window_below();
        l.insert_window_below();
        l.toggle_tabbed();
        l.set_focus(l.rows[0].columns[0].cells[0].node.visible());
        l.split_spawn(false);
        l.rows[0].height = 1; // the tab group's half of the split gets 0 px
        assert_err_contains(&l, "BUG-46");
    }

    #[test]
    fn negative_size_is_never_tolerated() {
        let mut l = busy();
        let id = l.focused().unwrap();
        l.set_float_rect(id, Rect::new(0, 0, -5, 100));
        assert!(l.check_invariants().is_err());
    }
}
