use crate::geometry::{Point, Rect, Size};
use crate::node::{distribute_px, mean_w, visible_leaves, Node, Weighted};
use crate::resize::{ResizeTarget, MIN_ROW_PX};

/// The smallest `min-size` accepted: a row of N stacked cells needs N px.
pub const MIN_SIZE_FLOOR: i32 = 20;

/// Opaque handle for a window. Allocated by [`Layout`]; the shell maps it
/// to its Wayland window object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    #[cfg(test)]
    pub(crate) fn test(raw: u64) -> Self {
        WindowId(raw)
    }

    /// The raw id for serialization (IPC). Ids are monotonic and never
    /// reused within a session.
    pub fn raw(self) -> u64 {
        self.0
    }

    /// Build a `WindowId` from a raw id (the inverse of `raw()`). For the shell
    /// to turn an IPC/bind window id back into a `WindowId` (focus-window).
    pub fn from_raw(raw: u64) -> Self {
        WindowId(raw)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// Column width presets as fractions of the reference width, cycled by the
/// resize keybind (niri-style width switcher).
const WIDTH_PRESETS: [f32; 3] = [1.0 / 3.0, 0.5, 2.0 / 3.0];

/// Return type of the combined geometry walk: (placements, tab strips).
type GeometryOut = (Vec<(WindowId, Rect)>, Vec<(Rect, bool, WindowId)>);

/// A column: a horizontal slot in a row holding a vertical stack of cells;
/// a cell is a window or a tabbed group.
#[derive(Debug, Clone)]
pub(crate) struct Column {
    pub(crate) width: i32,
    pub(crate) cells: Vec<Weighted>,
}

/// A row: a horizontal strip of columns. M1 only ever creates one row, but
/// the structure (and placement math) already supports many.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub(crate) height: i32,
    /// Plane px added to this row's left edge — free horizontal placement of
    /// the row within its cluster. `0` = the original left-packed layout.
    pub(crate) x_offset: i32,
    pub(crate) columns: Vec<Column>,
}

/// One disconnected tiled cluster on the plane: a packed grid (`rows`, laid
/// from `origin`) — the same structure as the active grid, but for an INACTIVE
/// group. The active group lives directly on `Layout` (`rows`/`active_origin`)
/// so every existing grid op operates on it unchanged; inactive groups sit in
/// `Layout.others`. `focus` remembers the group's focused window so switching
/// back to it restores focus. See the disconnected-groups spec.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub(crate) origin: Point,
    pub(crate) rows: Vec<Row>,
    pub(crate) focus: Option<WindowId>,
}

/// A group lifted out of one [`Layout`], ready to be attached to another
/// (the bulk-move-group-to-plane primitive). Opaque: the shell holds it
/// between `detach_active_group` and `attach_group` and only reads its window
/// ids (to re-home them in `window_plane` + trace). Window ids are preserved,
/// so tags (keyed by id, shell-side) ride along untouched.
pub struct DetachedGroup(Group);

impl DetachedGroup {
    /// Every window in the detached group, including hidden tab members.
    pub fn window_ids(&self) -> Vec<WindowId> {
        self.0
            .rows
            .iter()
            .flat_map(|row| row.columns.iter())
            .flat_map(|col| col.cells.iter())
            .flat_map(|cell| cell.node.windows())
            .collect()
    }
}

/// One infinite plane's tiled sheet plus focus.
/// All coordinates are logical pixels in plane space; the sheet starts at
/// (0, 0) and grows right/down. The viewport (pan/zoom/at_fit) lives on the
/// shell's `Viewport` type — `Layout` is pure content + focus.
pub struct Layout {
    /// The ACTIVE group's packed grid. Every grid op operates on this; a plane
    /// with one group (the common case) has this and an empty `others`, so the
    /// model is byte-identical to the historical single-grid layout.
    pub(crate) rows: Vec<Row>,
    /// The active group's plane origin (where its grid is laid from). `(0,0)`
    /// for a fresh/single-group plane.
    pub(crate) active_origin: Point,
    /// Inactive disconnected groups on this plane (empty in the common case).
    pub(crate) others: Vec<Group>,
    pub(crate) focus: Option<WindowId>,
    /// Reference size (output size) used only for content defaults: default
    /// column width, new-row height, and column width presets. NOT a viewport.
    pub(crate) reference_size: Size,
    next_id: u64,
    /// Floating windows above the sheet: plane-coordinate rects. They pan
    /// with the plane and never participate in the tree.
    pub(crate) floating: Vec<(WindowId, Rect)>,
    /// Smallest row height / column width the resize and ratio verbs leave
    /// (`layout { min-size N }`, default 100; BUG-46). Never below 1.
    pub(crate) min_px: i32,
}

impl Layout {
    pub fn new(reference_size: Size) -> Self {
        Self::with_id_base(reference_size, 0)
    }

    /// Like `new`, but window ids start at `base`. The shell gives each
    /// plane a disjoint base so `WindowId`s stay globally unique across
    /// planes (base 0 reproduces the historical 0,1,2,… sequence).
    pub fn with_id_base(reference_size: Size, base: u64) -> Self {
        Layout {
            rows: Vec::new(),
            active_origin: Point { x: 0, y: 0 },
            others: Vec::new(),
            focus: None,
            reference_size,
            next_id: base,
            floating: Vec::new(),
            min_px: MIN_ROW_PX,
        }
    }

    fn alloc_id(&mut self) -> WindowId {
        let id = WindowId(self.next_id);
        self.next_id += 1;
        id
    }

    fn default_column_width(&self) -> i32 {
        (self.reference_size.w / 2).max(1)
    }

    pub fn is_floating(&self, id: WindowId) -> bool {
        self.floating.iter().any(|(w, _)| *w == id)
    }

    /// Lift the focused tiled window out of the tree, floating it at its
    /// current rect — or re-tile the focused float as a new column at its
    /// plane position (keeping its width).
    pub fn toggle_floating(&mut self) {
        let Some(f) = self.focus else {
            return;
        };
        if let Some(pos) = self.floating.iter().position(|(w, _)| *w == f) {
            // re-tile at the plane position
            let (id, rect) = self.floating.remove(pos);
            let cx = rect.x + rect.w / 2;
            let cy = rect.y + rect.h / 2;
            if self.rows.is_empty() {
                self.rows.push(Row {
                    height: self.reference_size.h,
                    x_offset: 0,
                    columns: Vec::new(),
                });
            }
            // row whose y-range contains the center (clamped to the sheet).
            // The scan starts at the active group's origin, as `place_grid`
            // does (BUG-40: it assumed (0,0), so in a group elsewhere on the
            // plane a re-tiled float always landed at the end of the last row).
            let mut r = self.rows.len() - 1;
            let mut y = self.active_origin.y;
            for (ri, row) in self.rows.iter().enumerate() {
                if cy < y + row.height {
                    r = ri;
                    break;
                }
                y += row.height;
            }
            let min_px = self.min_px;
            let row = &mut self.rows[r];
            let mut idx = row.columns.len();
            let mut x = self.active_origin.x + row.x_offset;
            for (ci, col) in row.columns.iter().enumerate() {
                if cx < x + col.width {
                    idx = ci;
                    break;
                }
                x += col.width;
            }
            row.columns.insert(
                idx,
                Column {
                    // a 50-px float retiles into a legal column
                    width: rect.w.max(min_px),
                    cells: vec![Weighted::new(Node::Window(id))],
                },
            );
            self.focus = Some(id);
        } else if let Some(rect) = self.rect_of(f) {
            // lift in place: prune from the tree, keep the exact rect
            self.remove_window(f); // moves focus to a neighbor...
            self.floating.push((f, rect));
            self.focus = Some(f); // ...and we take it back
        }
    }

    /// Step-move the focused floating window (keyboard path).
    fn move_floating_step(&mut self, dir: Dir) {
        let Some(f) = self.focus else {
            return;
        };
        const STEP: i32 = 50;
        let (dx, dy) = match dir {
            Dir::Left => (-STEP, 0),
            Dir::Right => (STEP, 0),
            Dir::Up => (0, -STEP),
            Dir::Down => (0, STEP),
        };
        if let Some((_, rect)) = self.floating.iter_mut().find(|(w, _)| *w == f) {
            rect.x = rect.x.saturating_add(dx);
            rect.y = rect.y.saturating_add(dy);
        }
    }

    /// Reposition/resize a float directly (mouse grabs).
    pub fn set_float_rect(&mut self, id: WindowId, new: Rect) {
        if let Some((_, rect)) = self.floating.iter_mut().find(|(w, _)| *w == id) {
            *rect = new;
        }
    }

    pub fn float_rect(&self, id: WindowId) -> Option<Rect> {
        self.floating.iter().find(|(w, _)| *w == id).map(|(_, r)| *r)
    }

    /// Locate the cell holding a window: (row index, column index, cell index).
    pub(crate) fn find(&self, id: WindowId) -> Option<(usize, usize, usize)> {
        Self::find_in(&self.rows, id)
    }

    /// (row, col, cell) of `id` within a specific group's rows, if present.
    fn find_in(rows: &[Row], id: WindowId) -> Option<(usize, usize, usize)> {
        for (r, row) in rows.iter().enumerate() {
            for (c, col) in row.columns.iter().enumerate() {
                if let Some(i) = col.cells.iter().position(|c| c.node.contains(id)) {
                    return Some((r, c, i));
                }
            }
        }
        None
    }

    /// Open a new column holding one window, to the right of the focused
    /// column (ripple: later columns shift right implicitly, because
    /// positions are computed from widths). Focuses the new window.
    /// Start a NEW disconnected group at `origin` holding one fresh window, and
    /// make it the active group (the previously-active group, if any, is stashed
    /// into `others`). Focuses the new window. The "spawn into empty space" path.
    pub fn add_group(&mut self, origin: Point) -> WindowId {
        if !self.rows.is_empty() {
            let rows = std::mem::take(&mut self.rows);
            self.others.push(Group { origin: self.active_origin, rows, focus: self.focus });
        }
        let id = self.alloc_id();
        self.active_origin = origin;
        self.rows = vec![Row {
            height: self.reference_size.h,
            x_offset: 0,
            columns: vec![Column {
                width: self.default_column_width(),
                cells: vec![Weighted::new(Node::Window(id))],
            }],
        }];
        self.focus = Some(id);
        id
    }

    /// Lift the active group out of this layout (the bulk-move source side).
    /// Promotes the next inactive group (`others[0]`) to active, restoring its
    /// focus; if there are none, the plane is left empty (no rows, focus None).
    /// Returns `None` when there is no tiled group (rows already empty).
    pub fn detach_active_group(&mut self) -> Option<DetachedGroup> {
        if self.rows.is_empty() {
            return None;
        }
        let leaving = Group {
            origin: self.active_origin,
            rows: std::mem::take(&mut self.rows),
            focus: self.focus,
        };
        // Focus stays on a focused float; otherwise it goes to the promoted
        // group's, or to the topmost float when no group remains (BUG-42).
        let float_focus = self.float_focus();
        if !self.others.is_empty() {
            let g = self.others.remove(0);
            self.load_group(g);
        } else {
            self.focus = None;
        }
        self.focus = float_focus.or(self.focus).or_else(|| self.topmost_float());
        Some(DetachedGroup(leaving))
    }

    /// Attach a previously detached group, making it the active group laid from
    /// `origin` (the bulk-move target side). Stashes the current active group
    /// into `others` first (if non-empty), mirroring `add_group`. Restores the
    /// detached group's focus (or the first window if it went stale).
    pub fn attach_group(&mut self, group: DetachedGroup, origin: Point) {
        let DetachedGroup(g) = group;
        if !self.rows.is_empty() {
            let rows = std::mem::take(&mut self.rows);
            self.others.push(Group { origin: self.active_origin, rows, focus: self.focus });
        }
        self.active_origin = origin;
        self.rows = g.rows;
        self.focus = g
            .focus
            .filter(|id| self.find(*id).is_some())
            .or_else(|| self.placements().first().map(|(w, _)| *w));
    }

    /// Every window id structurally in the ACTIVE group only (this layout's
    /// `rows`), including hidden tab members; excludes `others` and floats.
    /// Used for group-wide tagging.
    pub fn active_group_window_ids(&self) -> Vec<WindowId> {
        self.rows
            .iter()
            .flat_map(|row| row.columns.iter())
            .flat_map(|col| col.cells.iter())
            .flat_map(|cell| cell.node.windows())
            .collect()
    }

    /// The windows in a resize target's structural scope (active group), for
    /// the resize-target highlight. `RowHeight` → every window in the row;
    /// `ColumnWidth` → the column's windows; `CellShare` → that cell's windows;
    /// `SplitShare` → the focused window's whole cell (coarse but unambiguous);
    /// `Float` → the focused float. Includes hidden tab members.
    pub fn resize_target_windows(&self, target: &ResizeTarget) -> Vec<WindowId> {
        let cell_windows = |r: usize, c: usize, i: usize| -> Vec<WindowId> {
            self.rows
                .get(r)
                .and_then(|row| row.columns.get(c))
                .and_then(|col| col.cells.get(i))
                .map(|cell| cell.node.windows())
                .unwrap_or_default()
        };
        match target {
            ResizeTarget::RowHeight { r, .. } => self
                .rows
                .get(*r)
                .map(|row| {
                    row.columns
                        .iter()
                        .flat_map(|col| col.cells.iter())
                        .flat_map(|cell| cell.node.windows())
                        .collect()
                })
                .unwrap_or_default(),
            ResizeTarget::ColumnWidth { r, c, .. } => self
                .rows
                .get(*r)
                .and_then(|row| row.columns.get(*c))
                .map(|col| col.cells.iter().flat_map(|cell| cell.node.windows()).collect())
                .unwrap_or_default(),
            ResizeTarget::CellShare { r, c, i } => cell_windows(*r, *c, *i),
            ResizeTarget::SplitShare { .. } => self
                .focus
                .and_then(|f| self.find(f))
                .map(|(r, c, i)| cell_windows(r, c, i))
                .unwrap_or_default(),
            ResizeTarget::Float { .. } => {
                self.focus.filter(|f| self.is_floating(*f)).map(|f| vec![f]).unwrap_or_default()
            }
        }
    }

    pub fn insert_window(&mut self) -> WindowId {
        let id = self.alloc_id();
        let column = Column {
            width: self.default_column_width(),
            cells: vec![Weighted::new(Node::Window(id))],
        };
        match self.focus.and_then(|f| self.find(f)) {
            Some((r, c, _)) => self.rows[r].columns.insert(c + 1, column),
            None => {
                if self.rows.is_empty() {
                    self.rows.push(Row {
                        height: self.reference_size.h,
                        x_offset: 0,
                        columns: Vec::new(),
                    });
                }
                self.rows[0].columns.push(column);
            }
        }
        self.focus = Some(id);
        id
    }

    /// Insert an already-allocated window id (moved in from another
    /// plane) as a new column beside the focus, and focus it. Does NOT
    /// allocate — the id keeps its origin plane's value, which stays
    /// globally unique because plane id-bases are disjoint.
    pub fn adopt_window(&mut self, id: WindowId) {
        let column = Column {
            width: self.default_column_width(),
            cells: vec![Weighted::new(Node::Window(id))],
        };
        match self.focus.and_then(|f| self.find(f)) {
            Some((r, c, _)) => self.rows[r].columns.insert(c + 1, column),
            None => {
                if self.rows.is_empty() {
                    self.rows.push(Row {
                        height: self.reference_size.h,
                        x_offset: 0,
                        columns: Vec::new(),
                    });
                }
                self.rows[0].columns.push(column);
            }
        }
        self.focus = Some(id);
    }

    /// Insert an already-allocated window id as a FLOAT at `rect` and
    /// focus it — a moved-in summon window (mirror of `adopt_window`,
    /// floating). Never allocates; the id keeps its origin value.
    /// `remove_window` drops it again.
    pub fn add_float(&mut self, id: WindowId, rect: Rect) {
        self.floating.push((id, rect));
        self.focus = Some(id);
    }

    /// Mint a NEW window id and place it as a focused FLOAT at `rect` — the
    /// new-window analog of [`Layout::add_float`] (which adopts a foreign
    /// id). Used by window rules to open a window floating at a chosen
    /// size. `remove_window` drops it again.
    pub fn insert_float(&mut self, rect: Rect) -> WindowId {
        let id = self.alloc_id();
        self.floating.push((id, rect));
        self.focus = Some(id);
        id
    }

    /// Stack a new window into the focused column, just below the focused
    /// cell. Cells share the column's height equally in M1. Falls back to
    /// [`Layout::insert_window`] when nothing is focused. When the focused
    /// cell is a tab group the new window joins the group as the next tab.
    pub fn insert_window_below(&mut self) -> WindowId {
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return self.insert_window();
        };
        let id = self.alloc_id();
        // if-let/else (not match): the scrutinee's &mut borrow must be dead
        // in the else branch so the Vec can be re-borrowed for insert.
        if let Node::Tabs { windows, active } = &mut self.rows[r].columns[c].cells[i].node {
            windows.insert(*active + 1, id);
            *active += 1;
        } else {
            let w = mean_w(&self.rows[r].columns[c].cells);
            self.rows[r].columns[c].cells.insert(i + 1, Weighted { w, node: Node::Window(id) });
        }
        self.focus = Some(id);
        id
    }

    /// Open a new window in place, splitting the focused leaf: i3-style.
    /// If the leaf's parent split already has this orientation the window
    /// joins as a sibling; otherwise the leaf (window or whole tab group)
    /// is wrapped in a new split. Without focus, falls back to a column.
    pub fn split_spawn(&mut self, horizontal: bool) -> WindowId {
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return self.insert_window();
        };
        let f = self.focus.unwrap();
        let id = self.alloc_id();
        let root = &mut self.rows[r].columns[c].cells[i].node;
        let path = root.path_to(f).expect("focus is in this cell");
        let (parent_path, leaf_idx) = match path.split_last() {
            Some((&last, rest)) => (rest, Some(last)),
            None => (&path[..], None),
        };
        match leaf_idx {
            None => {
                // the leaf IS the cell root: wrap it
                let old = std::mem::replace(root, Node::Split { horizontal, children: Vec::new() });
                let Node::Split { children, .. } = root else { unreachable!() };
                children.push(Weighted::new(old));
                children.push(Weighted::new(Node::Window(id)));
            }
            Some(idx) => {
                let parent = root.at_mut(parent_path);
                let Node::Split { horizontal: ph, children } = parent else {
                    unreachable!("paths descend through splits");
                };
                if *ph == horizontal {
                    let w = mean_w(children);
                    children.insert(idx + 1, Weighted { w, node: Node::Window(id) });
                } else {
                    // wrap only the leaf's node: the wrapper keeps the
                    // leaf's outer weight for the new split
                    let old = std::mem::replace(
                        &mut children[idx].node,
                        Node::Split { horizontal, children: Vec::new() },
                    );
                    let Node::Split { children: inner, .. } = &mut children[idx].node else {
                        unreachable!()
                    };
                    inner.push(Weighted::new(old));
                    inner.push(Weighted::new(Node::Window(id)));
                }
            }
        }
        self.focus = Some(id);
        id
    }

    pub fn focused(&self) -> Option<WindowId> {
        self.focus
    }

    /// Focus a window by id (used by the shell for click-to-focus and by
    /// tab navigation). Focusing a hidden tab activates it at any depth.
    /// Ignored for unknown ids; never scrolls.
    pub fn set_focus(&mut self, id: WindowId) {
        if self.is_floating(id) {
            self.focus = Some(id);
            return;
        }
        if self.find(id).is_none() {
            self.promote_group_of(id);
        }
        let Some((r, c, i)) = self.find(id) else {
            return;
        };
        let root = &mut self.rows[r].columns[c].cells[i].node;
        if let Some(path) = root.path_to(id) {
            if let Node::Tabs { windows, active } = root.at_mut(&path) {
                *active = windows.iter().position(|w| *w == id).unwrap();
            }
        }
        self.focus = Some(id);
    }

    /// One walk computing both window placements and tab strips.
    fn layout_geometry(&self) -> GeometryOut {
        let mut out = Vec::new();
        let mut strips = Vec::new();
        // Active group first (so its windows/strips come first, as before), then
        // every inactive group — each laid from its own plane origin. With one
        // group at (0,0) and no others, this is identical to the old single-grid
        // accumulation.
        Self::place_grid(&self.rows, self.active_origin, &mut out, &mut strips);
        for g in &self.others {
            Self::place_grid(&g.rows, g.origin, &mut out, &mut strips);
        }
        out.extend(self.floating.iter().map(|(w, r)| (*w, *r)));
        (out, strips)
    }

    /// Accumulate one group's packed grid (`rows`, laid from `origin`) into the
    /// placement + tab-strip lists. Rows stack down from `origin.y`, columns run
    /// right from `origin.x`; a column's cells split its row height by weight.
    fn place_grid(
        rows: &[Row],
        origin: Point,
        out: &mut Vec<(WindowId, Rect)>,
        strips: &mut Vec<(Rect, bool, WindowId)>,
    ) {
        let mut y = origin.y;
        for row in rows {
            let mut x = origin.x + row.x_offset;
            for col in &row.columns {
                let n = col.cells.len();
                if n == 0 {
                    continue;
                }
                let weights: Vec<f32> = col.cells.iter().map(|c| c.w).collect();
                let mut cy = y;
                for (cell, h) in col.cells.iter().zip(distribute_px(row.height, &weights)) {
                    cell.node.place(Rect::new(x, cy, col.width, h), out, strips);
                    cy += h;
                }
                x += col.width;
            }
            y += row.height;
        }
    }

    /// Every window's rectangle in plane coordinates. Rows stack from
    /// y = 0 downward; columns run from x = 0 rightward; a column's cells
    /// split its row's height by weight (equal until resized); within a
    /// cell, the container tree divides its rectangle recursively the
    /// same way (last child takes the remainder). Hidden tabs have no
    /// placement.
    pub fn placements(&self) -> Vec<(WindowId, Rect)> {
        self.layout_geometry().0
    }

    /// The bounding box (plane coords) of every placed window — what
    /// `Viewport::zoom_fit` needs. `None` for an empty plane.
    pub fn content_bbox(&self) -> Option<Rect> {
        let placements = self.placements();
        let first = placements.first().map(|(_, r)| *r)?;
        Some(placements.iter().fold(first, |acc, (_, r)| {
            let x = acc.x.min(r.x);
            let y = acc.y.min(r.y);
            let right = (acc.x + acc.w).max(r.x + r.w);
            let bottom = (acc.y + acc.h).max(r.y + r.h);
            Rect { x, y, w: right - x, h: bottom - y }
        }))
    }

    pub fn rect_of(&self, id: WindowId) -> Option<Rect> {
        self.placements().into_iter().find(|(w, _)| *w == id).map(|(_, r)| r)
    }

    /// One placement walk → a `WindowId`→`Rect` map for O(1) repeated lookups.
    /// Prefer this over calling `rect_of` in a loop. Equivalent to `rect_of` per
    /// id because `placements()` places each window at most once (a window lives
    /// in exactly one tiled node or floats; hidden tabs aren't placed) — so the
    /// map has no key collisions to disagree with `rect_of`'s first-match.
    pub fn placement_map(&self) -> std::collections::HashMap<WindowId, Rect> {
        self.placements().into_iter().collect()
    }

    /// Bounding box (plane coords) of the placed windows in `ids`, computed in a
    /// single placement walk. `None` if none of the ids are currently placed
    /// (e.g. all hidden tabs). O(N + k) vs. O(N·k) for `rect_of` per id.
    pub fn union_rect(&self, ids: &[WindowId]) -> Option<Rect> {
        let map = self.placement_map();
        ids.iter().filter_map(|id| map.get(id).copied()).reduce(|acc, r| {
            let x = acc.x.min(r.x);
            let y = acc.y.min(r.y);
            let right = (acc.x + acc.w).max(r.x + r.w);
            let bottom = (acc.y + acc.h).max(r.y + r.h);
            Rect { x, y, w: right - x, h: bottom - y }
        })
    }

    /// Id of the window at clamped structural position (r, c, i), if any.
    fn window_at_clamped(&self, r: usize, c: usize, i: usize) -> Option<WindowId> {
        let row = self.rows.get(r.min(self.rows.len().checked_sub(1)?))?;
        let col = row.columns.get(c.min(row.columns.len().checked_sub(1)?))?;
        col.cells.get(i.min(col.cells.len().checked_sub(1)?)).map(|c| c.node.visible())
    }

    /// Remove a window from the sheet, pruning its tree: splits collapse
    /// when one child remains, 1-window tab groups become bare windows,
    /// emptied cells/columns/rows collapse. Focus moves to the nearest
    /// survivor when the removed window was focused.
    pub fn remove_window(&mut self, id: WindowId) {
        if let Some(pos) = self.floating.iter().position(|(w, _)| *w == id) {
            self.floating.remove(pos);
            if self.focus == Some(id) {
                self.focus = self.placements().first().map(|(w, _)| *w);
            }
            return;
        }
        let Some((r, c, i)) = self.find(id) else {
            // Not in the active group — it may belong to an inactive group.
            self.remove_from_others(id);
            return;
        };
        if self.rows[r].columns[c].cells[i].node.remove(id) {
            self.rows[r].columns[c].cells.remove(i);
            if self.rows[r].columns[c].cells.is_empty() {
                self.rows[r].columns.remove(c);
            }
            if self.rows[r].columns.is_empty() {
                self.rows.remove(r);
            }
        }
        if self.focus == Some(id) {
            self.focus = self
                .rows
                .get(r)
                .and_then(|row| row.columns.get(c.min(row.columns.len().saturating_sub(1))))
                .and_then(|col| col.cells.get(i.min(col.cells.len().saturating_sub(1))))
                .map(|c| c.node.visible())
                .or_else(|| self.window_at_clamped(r, c, i))
                // The last tiled window closed under a float (BUG-42).
                .or_else(|| self.topmost_float());
        }
        // If the active group just emptied but other groups remain, promote one
        // so the plane isn't "empty" while a group still exists. A focused float
        // keeps focus (BUG-42): the promoted group's remembered focus mustn't
        // steal it.
        if self.rows.is_empty() && !self.others.is_empty() {
            let float_focus = self.float_focus();
            let g = self.others.remove(0);
            self.load_group(g);
            self.focus = float_focus.or(self.focus);
        }
    }

    /// The focused window if it is a float.
    fn float_focus(&self) -> Option<WindowId> {
        self.focus.filter(|f| self.is_floating(*f))
    }

    /// The float drawn on top (last in stacking order), if any.
    fn topmost_float(&self) -> Option<WindowId> {
        self.floating.last().map(|(w, _)| *w)
    }

    /// Make `g` the active group, restoring its remembered focus (or the first
    /// window if that's stale). Assumes the current active grid was already
    /// taken/stashed.
    fn load_group(&mut self, g: Group) {
        self.active_origin = g.origin;
        self.rows = g.rows;
        self.focus = g
            .focus
            .filter(|id| self.find(*id).is_some())
            .or_else(|| self.placements().first().map(|(w, _)| *w));
    }

    /// Set the minimum row height / column width the resize and ratio verbs
    /// leave (`layout { min-size N }`; BUG-46). Clamped to at least
    /// [`MIN_SIZE_FLOOR`] px, so cells keep real pixels in practice.
    pub fn set_min_size(&mut self, px: i32) {
        self.min_px = px.max(MIN_SIZE_FLOOR);
    }

    /// Make the inactive group holding `id` the active one (BUG-24: focusing a
    /// window in the other cluster). The current active group takes its slot
    /// in `others`, so creation order stays stable for `group_next`. An empty
    /// active grid is dropped, never stashed as a group. No-op when no
    /// inactive group holds `id`.
    fn promote_group_of(&mut self, id: WindowId) {
        let Some(gi) = self.others.iter().position(|g| Self::find_in(&g.rows, id).is_some()) else {
            return;
        };
        let target = if self.rows.is_empty() {
            self.others.remove(gi)
        } else {
            let active = Group {
                origin: self.active_origin,
                rows: std::mem::take(&mut self.rows),
                focus: self.focus,
            };
            std::mem::replace(&mut self.others[gi], active)
        };
        self.load_group(target);
    }

    /// Switch the active group to the next/prev disconnected group (creation
    /// order, wrapping), restoring that group's focus. No-op with 0–1 groups.
    pub fn group_next(&mut self, forward: bool) {
        if self.others.is_empty() {
            return;
        }
        let active = Group {
            origin: self.active_origin,
            rows: std::mem::take(&mut self.rows),
            focus: self.focus,
        };
        if forward {
            self.others.push(active);
            let next = self.others.remove(0);
            self.load_group(next);
        } else {
            let next = self.others.pop().expect("others non-empty");
            self.others.insert(0, active);
            self.load_group(next);
        }
    }

    /// Remove `id` from whichever INACTIVE group holds it, collapsing emptied
    /// cells/columns/rows and dropping the group if it empties. (The active
    /// group is handled inline in `remove_window`.)
    fn remove_from_others(&mut self, id: WindowId) {
        let Some(gi) = self.others.iter().position(|g| Self::find_in(&g.rows, id).is_some()) else {
            return;
        };
        if let Some((r, c, i)) = Self::find_in(&self.others[gi].rows, id) {
            let rows = &mut self.others[gi].rows;
            if rows[r].columns[c].cells[i].node.remove(id) {
                rows[r].columns[c].cells.remove(i);
                if rows[r].columns[c].cells.is_empty() {
                    rows[r].columns.remove(c);
                }
                if rows[r].columns.is_empty() {
                    rows.remove(r);
                }
            }
        }
        if self.others[gi].rows.is_empty() {
            self.others.remove(gi);
        }
    }

    /// Move focus one step in a direction. Left/Right cross columns in the
    /// same row (landing on the clamped cell index); Up/Down walk cells in
    /// the column, then spill into the adjacent row (M2 creates those; the
    /// math is already row-aware). At the sheet's edge: no-op.
    pub fn focus_dir(&mut self, dir: Dir) {
        if self.focus.map(|f| self.is_floating(f)).unwrap_or(false) {
            return;
        }
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let horizontal_axis = matches!(dir, Dir::Left | Dir::Right);
        let forward = matches!(dir, Dir::Right | Dir::Down);
        let root = &self.rows[r].columns[c].cells[i].node;
        if let Some(path) = root.path_to(self.focus.unwrap()) {
            if let Some(target) = crate::node::tree_neighbor(root, &path, horizontal_axis, forward)
            {
                self.set_focus(target); // activates tab chains
                return;
            }
        }
        // Where the window we're leaving sits, so cross-cell entry can align
        // to it geometrically instead of always landing on the first leaf.
        let cursor = self
            .rect_of(self.focus.unwrap())
            .map(|r| Point { x: r.x + r.w / 2, y: r.y + r.h / 2 })
            .unwrap_or(Point { x: 0, y: 0 });
        let target = match dir {
            Dir::Left => {
                if c > 0 {
                    let col = &self.rows[r].columns[c - 1];
                    let node = &col.cells[i.min(col.cells.len() - 1)].node;
                    Some(self.entry_leaf_for(node, dir, cursor))
                } else {
                    None
                }
            }
            Dir::Right => {
                if let Some(col) = self.rows[r].columns.get(c + 1) {
                    let node = &col.cells[i.min(col.cells.len() - 1)].node;
                    Some(self.entry_leaf_for(node, dir, cursor))
                } else {
                    None
                }
            }
            Dir::Up => {
                if i > 0 {
                    let node = &self.rows[r].columns[c].cells[i - 1].node;
                    Some(self.entry_leaf_for(node, dir, cursor))
                } else if r > 0 {
                    // cross rows geometrically: land in the column that
                    // contains this column's x-center, not the same index
                    let x = self.column_center_x(r, c);
                    let row = &self.rows[r - 1];
                    let tc = Self::column_at_x(row, x).min(row.columns.len() - 1);
                    // entering from below -> the last (bottom) cell of that column
                    let node = &row.columns[tc].cells.last().unwrap().node;
                    Some(self.entry_leaf_for(node, dir, cursor))
                } else {
                    None
                }
            }
            Dir::Down => {
                let col = &self.rows[r].columns[c];
                if i + 1 < col.cells.len() {
                    let node = &col.cells[i + 1].node;
                    Some(self.entry_leaf_for(node, dir, cursor))
                } else if let Some(row) = self.rows.get(r + 1) {
                    let x = self.column_center_x(r, c);
                    let tc = Self::column_at_x(row, x).min(row.columns.len() - 1);
                    // entering from above -> the first (top) cell of that column
                    let node = &row.columns[tc].cells[0].node;
                    Some(self.entry_leaf_for(node, dir, cursor))
                } else {
                    None
                }
            }
        };
        if let Some(t) = target {
            self.focus = Some(t);
        }
    }

    /// Focus the leftmost column of the focused window's row (its top cell's
    /// first visible leaf). No-op if nothing tiled is focused.
    pub fn focus_row_first(&mut self) {
        self.focus_row_edge(true);
    }

    /// Focus the rightmost column of the focused window's row.
    pub fn focus_row_last(&mut self) {
        self.focus_row_edge(false);
    }

    fn focus_row_edge(&mut self, first: bool) {
        let Some(id) = self.focus else { return };
        let Some((r, _, _)) = self.find(id) else { return };
        if self.rows[r].columns.is_empty() {
            return;
        }
        let c = if first { 0 } else { self.rows[r].columns.len() - 1 };
        let Some(cell) = self.rows[r].columns[c].cells.first() else { return };
        let mut leaves = Vec::new();
        visible_leaves(&cell.node, &mut leaves);
        if let Some(&w) = leaves.first() {
            self.focus = Some(w);
        }
    }

    /// The leaf to focus when entering `node`'s tree moving in `dir`, coming
    /// from a window centered at `cursor`. Lands on the leaf touching the
    /// entry edge (the side of the cell we cross into) that is nearest the
    /// cursor on the cross axis — instead of always the first leaf
    /// (`Node::visible`). So moving Right into a `[top / bottom]` split from a
    /// low window lands on the bottom pane, not the top. Geometry is read from
    /// the global placement, so `node` must be a currently-placed cell tree.
    fn entry_leaf_for(&self, node: &Node, dir: Dir, cursor: Point) -> WindowId {
        let horizontal = matches!(dir, Dir::Left | Dir::Right);
        let mut leaves = Vec::new();
        visible_leaves(node, &mut leaves);
        let map = self.placement_map();
        leaves
            .into_iter()
            .min_by_key(|&id| {
                let r = map.get(&id).copied().unwrap_or(Rect::new(0, 0, 0, 0));
                // Primary: how flush the leaf is against the entry edge along
                // the move axis (smaller = closer). Secondary: cross-axis
                // distance from the cursor. Leaves sharing the entry edge tie
                // on the primary key, so the cursor breaks the tie.
                let edge = match dir {
                    Dir::Right => r.x,         // entering from the left
                    Dir::Left => -(r.x + r.w), // entering from the right
                    Dir::Down => r.y,          // entering from the top
                    Dir::Up => -(r.y + r.h),   // entering from the bottom
                };
                let cross = if horizontal {
                    (r.y + r.h / 2 - cursor.y).abs()
                } else {
                    (r.x + r.w / 2 - cursor.x).abs()
                };
                (edge, cross)
            })
            .unwrap_or_else(|| node.visible())
    }

    /// Cycle the focused window's column through the width presets
    /// (forward or backward from the preset nearest the current width).
    /// Later columns in the row slide over — the plane absorbs growth.
    pub fn cycle_column_width(&mut self, forward: bool) {
        let Some((r, c, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let presets: Vec<i32> = WIDTH_PRESETS
            .iter()
            .map(|f| ((self.reference_size.w as f32 * f) as i32).max(self.min_px))
            .collect();
        let col = &mut self.rows[r].columns[c];
        let mut nearest = 0;
        for (idx, p) in presets.iter().enumerate() {
            if (col.width - p).abs() < (col.width - presets[nearest]).abs() {
                nearest = idx;
            }
        }
        let next = if forward {
            (nearest + 1) % presets.len()
        } else {
            (nearest + presets.len() - 1) % presets.len()
        };
        col.width = presets[next];
    }

    /// Set the focused window's column width to `ratio` × the reference width,
    /// floored at the minimum size. No-op when nothing tiled is focused (a float
    /// or empty plane is ignored, like `cycle_column_width`). Later columns
    /// slide over — the plane absorbs the change.
    pub fn set_column_width_ratio(&mut self, ratio: f32) {
        let Some((r, c, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        self.rows[r].columns[c].width =
            ((self.reference_size.w as f32 * ratio) as i32).max(self.min_px);
    }

    /// Cycle the focused window's column width through `ratios` (each a fraction
    /// of the reference width): pick the rung nearest the current width, then
    /// step forward (wrapping). Empty list or no tiled focus → no-op.
    pub fn cycle_column_width_ratios(&mut self, ratios: &[f32]) {
        if ratios.is_empty() {
            return;
        }
        let Some((r, c, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let presets: Vec<i32> = ratios
            .iter()
            .map(|f| ((self.reference_size.w as f32 * f) as i32).max(self.min_px))
            .collect();
        let col = &mut self.rows[r].columns[c];
        let mut nearest = 0;
        for (idx, p) in presets.iter().enumerate() {
            if (col.width - p).abs() < (col.width - presets[nearest]).abs() {
                nearest = idx;
            }
        }
        col.width = presets[(nearest + 1) % presets.len()];
    }

    /// Set the focused window's row height to `ratio` × the reference height,
    /// floored at 1px. No-op when nothing tiled is focused. Rows below slide
    /// down — the plane absorbs the change.
    pub fn set_row_height_ratio(&mut self, ratio: f32) {
        let Some((r, _, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        self.rows[r].height = ((self.reference_size.h as f32 * ratio) as i32).max(self.min_px);
    }

    /// Cycle the focused window's row height through `ratios` (each a fraction
    /// of the reference height): nearest rung → next (forward, wrapping). Empty
    /// list or no tiled focus → no-op.
    pub fn cycle_row_height_ratios(&mut self, ratios: &[f32]) {
        if ratios.is_empty() {
            return;
        }
        let Some((r, _, _)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let presets: Vec<i32> = ratios
            .iter()
            .map(|f| ((self.reference_size.h as f32 * f) as i32).max(self.min_px))
            .collect();
        let h = self.rows[r].height;
        let mut nearest = 0;
        for (idx, p) in presets.iter().enumerate() {
            if (h - p).abs() < (h - presets[nearest]).abs() {
                nearest = idx;
            }
        }
        self.rows[r].height = presets[(nearest + 1) % presets.len()];
    }

    /// Move the focused window one step through the sheet, reflowing it.
    /// Horizontal: a solo window moves its whole column; a stacked window
    /// extracts into its own new column. Vertical: reorder within the
    /// column, then cross into the adjacent row — creating a new row at
    /// the sheet's edge.
    pub fn move_window_dir(&mut self, dir: Dir) {
        let Some(id) = self.focus else {
            return;
        };
        if self.is_floating(id) {
            self.move_floating_step(dir);
            return;
        }
        let Some((r, c, i)) = self.find(id) else {
            return;
        };
        let horizontal_axis = matches!(dir, Dir::Left | Dir::Right);
        let forward = matches!(dir, Dir::Right | Dir::Down);
        let path =
            self.rows[r].columns[c].cells[i].node.path_to(id).expect("focus is in this cell");

        // 1) The node directly holding the focus is a tab group (any
        // depth): the M2c strip grammar applies.
        if matches!(self.rows[r].columns[c].cells[i].node.at(&path), Node::Tabs { .. }) {
            self.move_within_tabs(r, c, i, &path, dir);
            return;
        }

        // 2) Inside a split: swap with the sibling on this axis, or eject
        // one level at the container's edge.
        if !path.is_empty() {
            let root = &mut self.rows[r].columns[c].cells[i].node;
            for depth in (0..path.len()).rev() {
                let Node::Split { horizontal, children } = root.at(&path[..depth]) else {
                    continue;
                };
                if *horizontal != horizontal_axis {
                    continue;
                }
                let idx = path[depth];
                let len = children.len();
                let Node::Split { children, .. } = root.at_mut(&path[..depth]) else {
                    unreachable!();
                };
                if forward && idx + 1 < len {
                    children.swap(idx, idx + 1);
                    return;
                }
                if !forward && idx > 0 {
                    children.swap(idx, idx - 1);
                    return;
                }
            }
            // no sibling anywhere on this axis: eject one level
            self.eject_one_level(r, c, i, &path, dir);
            return;
        }

        // 3) Cell root: the existing cell/column/row machinery, unchanged.
        match dir {
            Dir::Left | Dir::Right => self.move_horizontal(r, c, i, dir),
            Dir::Up | Dir::Down => self.move_vertical(r, c, i, dir),
        }
    }

    fn move_within_tabs(&mut self, r: usize, c: usize, i: usize, path: &[usize], dir: Dir) {
        let root = &mut self.rows[r].columns[c].cells[i].node;
        let Node::Tabs { windows, active } = root.at_mut(path) else {
            unreachable!();
        };
        match dir {
            Dir::Left => {
                if *active > 0 {
                    windows.swap(*active, *active - 1);
                    *active -= 1;
                } else {
                    let w = windows.remove(0);
                    windows.push(w);
                    *active = windows.len() - 1;
                }
            }
            Dir::Right => {
                if *active + 1 < windows.len() {
                    windows.swap(*active, *active + 1);
                    *active += 1;
                } else {
                    let w = windows.pop().expect("groups hold >= 2 windows");
                    windows.insert(0, w);
                    *active = 0;
                }
            }
            Dir::Up | Dir::Down => {
                let w = windows.remove(*active);
                *active = (*active).min(windows.len() - 1);
                if windows.len() == 1 {
                    let survivor = windows[0];
                    *root.at_mut(path) = Node::Window(survivor);
                }
                if path.is_empty() {
                    // group at cell root: new cell beside it (M2c behavior)
                    let at = if dir == Dir::Down { i + 1 } else { i };
                    let wt = mean_w(&self.rows[r].columns[c].cells);
                    self.rows[r].columns[c]
                        .cells
                        .insert(at, Weighted { w: wt, node: Node::Window(w) });
                } else {
                    // nested group: become a sibling in the parent split
                    let (parent_path, idx) = (&path[..path.len() - 1], path[path.len() - 1]);
                    let Node::Split { children, .. } =
                        self.rows[r].columns[c].cells[i].node.at_mut(parent_path)
                    else {
                        unreachable!();
                    };
                    let at = if dir == Dir::Down { idx + 1 } else { idx };
                    let wt = mean_w(children);
                    children.insert(at, Weighted { w: wt, node: Node::Window(w) });
                }
            }
        }
    }

    /// Eject the focused leaf out of its innermost split in direction `dir`,
    /// landing it on the press AXIS so the key direction matches the spatial
    /// result. If the split's parent (the grandparent) runs along the press
    /// axis, the leaf pops one level into it on the directional side (the
    /// natural same-axis eject). Otherwise — the parent is the wrong axis, or
    /// the split was the cell root — the leaf leaves the cell tree entirely:
    /// a new cell above/below for Up/Down, a new column left/right for
    /// Left/Right. The vacated split collapses (and re-flattens) if one child
    /// remains.
    fn eject_one_level(&mut self, r: usize, c: usize, i: usize, path: &[usize], dir: Dir) {
        debug_assert!(!path.is_empty());
        let forward = matches!(dir, Dir::Right | Dir::Down);
        let press_horizontal = matches!(dir, Dir::Left | Dir::Right);
        let (parent_path, idx) = (&path[..path.len() - 1], path[path.len() - 1]);

        // Does the grandparent split run along the press axis? (When the
        // innermost parent is the cell root there is no grandparent split.)
        let grandparent_on_axis = !parent_path.is_empty()
            && matches!(
                self.rows[r].columns[c].cells[i]
                    .node
                    .at(&parent_path[..parent_path.len() - 1]),
                Node::Split { horizontal, .. } if *horizontal == press_horizontal
            );

        // Remove the leaf from its innermost parent split; collapse the
        // parent to its sole survivor if one child remains.
        let (leaf, parent_collapsed) = {
            let root = &mut self.rows[r].columns[c].cells[i].node;
            let Node::Split { children, .. } = root.at_mut(parent_path) else {
                unreachable!("paths descend through splits");
            };
            let leaf = children.remove(idx); // keeps its weight wherever it lands
            let collapsed = children.len() == 1;
            if collapsed {
                let only = children.remove(0);
                *root.at_mut(parent_path) = only.node;
            }
            (leaf, collapsed)
        };

        if grandparent_on_axis {
            // Same-axis: pop one level into the grandparent, directional side.
            let (gp_path, pidx) =
                (&parent_path[..parent_path.len() - 1], parent_path[parent_path.len() - 1]);
            let Node::Split { children, .. } =
                self.rows[r].columns[c].cells[i].node.at_mut(gp_path)
            else {
                unreachable!();
            };
            let at = if forward { pidx + 1 } else { pidx };
            children.insert(at, leaf);
            if parent_collapsed {
                // The collapsed parent may now nest a split of the
                // grandparent's own orientation — merge it back in. The
                // insert shifted the collapsed node when it landed before it.
                let collapsed_idx = if at <= pidx { pidx + 1 } else { pidx };
                self.rows[r].columns[c].cells[i].node.at_mut(gp_path).flatten_child(collapsed_idx);
            }
            return;
        }

        // Cross-axis (or the innermost parent was the cell root): the leaf
        // leaves the cell tree to land in the pressed direction. First keep
        // the vacated tree well-formed if the parent collapsed.
        if parent_collapsed && !parent_path.is_empty() {
            let (gp_path, survivor_idx) =
                (&parent_path[..parent_path.len() - 1], parent_path[parent_path.len() - 1]);
            self.rows[r].columns[c].cells[i].node.at_mut(gp_path).flatten_child(survivor_idx);
        }
        if press_horizontal {
            // New column beside, on the pressed side (sole cell -> weight 1.0).
            let width = self.default_column_width();
            let at_col = if forward { c + 1 } else { c };
            self.rows[r]
                .columns
                .insert(at_col, Column { width, cells: vec![Weighted::new(leaf.node)] });
        } else {
            // New cell above/below, on the pressed side (keeps the leaf weight).
            let at = if forward { i + 1 } else { i };
            self.rows[r].columns[c].cells.insert(at, leaf);
        }
    }

    /// Slide the whole offset row `r` so it snaps to the previous/next column
    /// edge of a reference row (the row above if any, else below). The row's
    /// left edge lands on a reference column's left edge; for a multi-column row
    /// the landing is clamped so all of its columns stay within the reference
    /// span (the row never slides off the side). No-op when there is no
    /// reference row (the top/main strip) — preserving the old edge no-op.
    ///
    /// A single-column row is the K=1 case: every reference column edge is a
    /// valid stop, identical to the original behaviour. A multi-column row
    /// (e.g. a second row `E F` under `A B C D`) slides as a unit — the windows
    /// stay adjacent; this is what `move` does at the row's edge. (`eject`
    /// instead breaks a window out into its own row — see `eject_to_own_row`.)
    fn snap_row_offset(&mut self, r: usize, dir: Dir) {
        let reference = if r > 0 {
            Some(r - 1)
        } else if r + 1 < self.rows.len() {
            Some(r + 1)
        } else {
            None
        };
        let Some(ref_r) = reference else { return };
        // Stops = absolute left edges of the reference row's columns.
        let mut stops = Vec::new();
        let mut x = self.rows[ref_r].x_offset;
        for col in &self.rows[ref_r].columns {
            stops.push(x);
            x += col.width;
        }
        if stops.is_empty() {
            return;
        }
        // The sliding row's left edge may land on stops[0 ..= N-K], so all K of
        // its columns stay within the reference's N columns. K=1 ⇒ every stop is
        // valid (the original single-column behaviour).
        let k = self.rows[r].columns.len();
        let max_i = stops.len().saturating_sub(k).min(stops.len() - 1);
        let valid = &stops[..=max_i];
        let cur = self.rows[r].x_offset; // the row's left edge (= its leftmost window's)
        let target = match dir {
            Dir::Left => valid.iter().rev().find(|&&s| s < cur).copied(),
            Dir::Right => valid.iter().find(|&&s| s > cur).copied(),
            _ => None,
        };
        if let Some(t) = target {
            self.rows[r].x_offset = t;
        }
    }

    fn move_horizontal(&mut self, r: usize, c: usize, i: usize, dir: Dir) {
        if self.rows[r].columns[c].cells.len() == 1 {
            // solo: the cell IS its column — swap with the neighbour, or, at the
            // row's edge with no neighbour, snap-slide the whole row's offset.
            let len = self.rows[r].columns.len();
            match dir {
                Dir::Left if c > 0 => self.rows[r].columns.swap(c, c - 1),
                Dir::Right if c + 1 < len => self.rows[r].columns.swap(c, c + 1),
                Dir::Left | Dir::Right => self.snap_row_offset(r, dir),
                _ => {}
            }
        } else {
            // stacked: extract the node into a fresh column beside this one
            // (sole cell of a fresh column: weight resets to 1.0)
            let width = self.default_column_width();
            let cell = self.rows[r].columns[c].cells.remove(i);
            let new_c = if dir == Dir::Left { c } else { c + 1 };
            self.rows[r]
                .columns
                .insert(new_c, Column { width, cells: vec![Weighted::new(cell.node)] });
        }
    }

    /// Force the focused window out of its tab group in any direction:
    /// Left/Right into its own column beside the group, Up/Down into a
    /// cell above/below it. For a bare window this is just a move.
    /// Inside a split, pops one level; for a nested tab group, extracts
    /// the active tab into the parent split.
    pub fn eject_dir(&mut self, dir: Dir) {
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        let path = self.rows[r].columns[c].cells[i]
            .node
            .path_to(self.focus.unwrap())
            .expect("focus is in this cell");
        let holder_is_tabs =
            matches!(self.rows[r].columns[c].cells[i].node.at(&path), Node::Tabs { .. });
        if holder_is_tabs && path.is_empty() {
            // cell-root tab group: existing full-pop logic
            let width = self.default_column_width();
            let Node::Tabs { windows, active } = &mut self.rows[r].columns[c].cells[i].node else {
                unreachable!("checked above");
            };
            let w = windows.remove(*active);
            *active = (*active).min(windows.len() - 1);
            if windows.len() == 1 {
                let survivor = windows[0];
                self.rows[r].columns[c].cells[i].node = Node::Window(survivor);
            }
            match dir {
                Dir::Left | Dir::Right => {
                    let new_c = if dir == Dir::Left { c } else { c + 1 };
                    self.rows[r].columns.insert(
                        new_c,
                        Column { width, cells: vec![Weighted::new(Node::Window(w))] },
                    );
                }
                Dir::Up | Dir::Down => {
                    let at = if dir == Dir::Down { i + 1 } else { i };
                    let wt = mean_w(&self.rows[r].columns[c].cells);
                    self.rows[r].columns[c]
                        .cells
                        .insert(at, Weighted { w: wt, node: Node::Window(w) });
                }
            }
        } else if holder_is_tabs {
            // nested group: pop the active tab into the parent split
            let forward = matches!(dir, Dir::Right | Dir::Down);
            self.move_within_tabs_extract_to_parent(r, c, i, &path, forward);
        } else if !path.is_empty() {
            // split leaf: eject in the pressed direction (axis-aware)
            self.eject_one_level(r, c, i, &path, dir);
        } else {
            // bare cell-root window: join an adjacent group, break out of a
            // shared offset row, or plain move.
            if let Some((tc, ti, as_first)) = self.adjacent_group(r, c, i, dir) {
                self.force_join(r, c, i, tc, ti, as_first);
            } else if matches!(dir, Dir::Left | Dir::Right)
                && self.rows.len() > 1
                && self.rows[r].columns.len() > 1
                && self.rows[r].columns[c].cells.len() == 1
            {
                // The window shares a multi-column secondary row (e.g. `E F`
                // under `A B C D`): eject it into its own row so it can be
                // positioned independently, rather than sliding the pair (that
                // is what `move` does). Single-row `[a b]` keeps the old
                // swap/move (guarded by `rows.len() > 1`).
                self.eject_to_own_row(r, c, dir);
            } else {
                self.move_window_dir(dir);
            }
        }
    }

    /// Pop the active tab of a NESTED group out into the group's parent
    /// split, as a sibling before/after the group.
    fn move_within_tabs_extract_to_parent(
        &mut self,
        r: usize,
        c: usize,
        i: usize,
        path: &[usize],
        forward: bool,
    ) {
        let root = &mut self.rows[r].columns[c].cells[i].node;
        let Node::Tabs { windows, active } = root.at_mut(path) else {
            unreachable!();
        };
        let w = windows.remove(*active);
        *active = (*active).min(windows.len() - 1);
        if windows.len() == 1 {
            let survivor = windows[0];
            *root.at_mut(path) = Node::Window(survivor);
        }
        let (parent_path, idx) = (&path[..path.len() - 1], path[path.len() - 1]);
        let Node::Split { children, .. } =
            self.rows[r].columns[c].cells[i].node.at_mut(parent_path)
        else {
            unreachable!("nested tabs live inside splits");
        };
        let at = if forward { idx + 1 } else { idx };
        let wt = mean_w(children);
        children.insert(at, Weighted { w: wt, node: Node::Window(w) });
    }

    /// Pop a bare window that shares a multi-column offset row out into its own
    /// new single-column row, inserted directly above the source row (which
    /// drops down), then snap that fresh row one column toward `dir`. The
    /// companion to `move`'s slide-as-a-unit: `eject` *separates* a window from
    /// the row it shares so it can be placed independently (the now-single-column
    /// row then slides via the normal `snap_row_offset` path). Caller guarantees
    /// the window owns its column (solo cell) and the row has another column.
    fn eject_to_own_row(&mut self, r: usize, c: usize, dir: Dir) {
        let src_left = self.column_left_x(r, c);
        let width = self.rows[r].columns[c].width;
        // The window owns its column (solo cell) — take the whole column.
        let col = self.rows[r].columns.remove(c);
        let node = col.cells.into_iter().next().expect("solo column has one cell").node;
        // Its own new row directly above the source row; the source row (still
        // holding its other columns) shifts to r+1.
        self.rows.insert(
            r,
            Row {
                height: self.reference_size.h,
                x_offset: src_left,
                columns: vec![Column { width, cells: vec![Weighted::new(node)] }],
            },
        );
        // Snap the fresh single-column row one column toward the press direction.
        self.snap_row_offset(r, dir);
    }

    /// If the cell adjacent to (r, c, i) in `dir` is a tab group, return
    /// its (column, cell) position and whether a window entering it lands
    /// as the first tab (entering from the top or left edge) or the last.
    fn adjacent_group(
        &self,
        r: usize,
        c: usize,
        i: usize,
        dir: Dir,
    ) -> Option<(usize, usize, bool)> {
        let row = &self.rows[r];
        let (tc, ti, as_first) = match dir {
            Dir::Up if i > 0 => (c, i - 1, false),
            Dir::Down if i + 1 < row.columns[c].cells.len() => (c, i + 1, true),
            Dir::Left if c > 0 => {
                let col = &row.columns[c - 1];
                (c - 1, i.min(col.cells.len() - 1), false)
            }
            Dir::Right if c + 1 < row.columns.len() => {
                let col = &row.columns[c + 1];
                (c + 1, i.min(col.cells.len() - 1), true)
            }
            _ => return None,
        };
        matches!(row.columns[tc].cells[ti].node, Node::Tabs { .. }).then_some((tc, ti, as_first))
    }

    /// A bare window at cell (c, i) is absorbed into the tab group at
    /// (tc, ti) in the same row. The emptied source column collapses; the
    /// window becomes the active tab and keeps focus.
    fn force_join(&mut self, r: usize, c: usize, i: usize, tc: usize, ti: usize, as_first: bool) {
        let Node::Window(w) = self.rows[r].columns[c].cells.remove(i).node else {
            unreachable!("caller ensures the moving cell is a bare window");
        };
        let (tc, ti) = if tc == c {
            (tc, if i < ti { ti - 1 } else { ti })
        } else if self.rows[r].columns[c].cells.is_empty() {
            self.rows[r].columns.remove(c);
            (if tc > c { tc - 1 } else { tc }, ti)
        } else {
            (tc, ti)
        };
        if let Node::Tabs { windows, active } = &mut self.rows[r].columns[tc].cells[ti].node {
            if as_first {
                windows.insert(0, w);
                *active = 0;
            } else {
                windows.push(w);
                *active = windows.len() - 1;
            }
        }
    }

    fn move_vertical(&mut self, r: usize, c: usize, i: usize, dir: Dir) {
        let cells_len = self.rows[r].columns[c].cells.len();
        // 1) Within the column: swap with the neighbor cell — or, when the
        // neighbor is a tab group, get absorbed into it (move toward a
        // group = join it; the extract arm in move_window_dir is the way
        // back out).
        match dir {
            Dir::Up if i > 0 => {
                if matches!(self.rows[r].columns[c].cells[i - 1].node, Node::Tabs { .. }) {
                    self.force_join(r, c, i, c, i - 1, false);
                } else {
                    self.rows[r].columns[c].cells.swap(i, i - 1);
                }
                return;
            }
            Dir::Down if i + 1 < cells_len => {
                if matches!(self.rows[r].columns[c].cells[i + 1].node, Node::Tabs { .. }) {
                    self.force_join(r, c, i, c, i + 1, true);
                } else {
                    self.rows[r].columns[c].cells.swap(i, i + 1);
                }
                return;
            }
            _ => {}
        }
        // 2) At the column's edge: cross into the adjacent row. A window
        // that owned its column keeps that column's width (so a resized
        // solo column survives the trip, same as horizontal swaps).
        let width = if cells_len == 1 {
            self.rows[r].columns[c].width
        } else {
            self.default_column_width()
        };
        let sole_in_row = self.rows[r].columns.len() == 1 && cells_len == 1;
        let at_top = dir == Dir::Up && r == 0;
        let at_bottom = dir == Dir::Down && r + 1 == self.rows.len();
        if (at_top || at_bottom) && sole_in_row {
            // creating an edge row would just recreate this one
            return;
        }
        // Where the window sits horizontally — captured before the detach
        // so the row crossing can keep it in the same column position.
        let src_x = self.column_center_x(r, c);
        let src_left = self.column_left_x(r, c);
        // Detach the node; collapse what it leaves behind.
        let cell = self.rows[r].columns[c].cells.remove(i);
        if self.rows[r].columns[c].cells.is_empty() {
            self.rows[r].columns.remove(c);
        }
        let row_removed = self.rows[r].columns.is_empty();
        if row_removed {
            self.rows.remove(r);
        }
        // Pick the target row in post-collapse indices.
        let target = match dir {
            Dir::Up => {
                if at_top {
                    self.rows.insert(
                        0,
                        Row {
                            height: self.reference_size.h,
                            x_offset: src_left,
                            columns: Vec::new(),
                        },
                    );
                    0
                } else {
                    r - 1 // rows above r are unaffected by the collapse
                }
            }
            Dir::Down => {
                if at_bottom {
                    self.rows.push(Row {
                        height: self.reference_size.h,
                        x_offset: src_left,
                        columns: Vec::new(),
                    });
                    self.rows.len() - 1
                } else if row_removed {
                    r // the old r+1 slid up into r
                } else {
                    r + 1
                }
            }
            _ => unreachable!("horizontal dirs handled in move_horizontal"),
        };
        // Join the target row at the column position matching the source
        // x — moving straight down/up keeps the window in "its" column.
        let pos = Self::column_at_x(&self.rows[target], src_x);
        self.rows[target]
            .columns
            .insert(pos, Column { width, cells: vec![Weighted::new(cell.node)] });
    }

    /// X-center of column `c` in row `r`, in plane coordinates.
    fn column_center_x(&self, r: usize, c: usize) -> i32 {
        let row = &self.rows[r];
        let x: i32 = row.x_offset + row.columns[..c].iter().map(|col| col.width).sum::<i32>();
        x + row.columns[c].width / 2
    }

    /// Absolute left x (plane coords) of column `c` in row `r`, including the
    /// row's horizontal offset.
    fn column_left_x(&self, r: usize, c: usize) -> i32 {
        let row = &self.rows[r];
        row.x_offset + row.columns[..c].iter().map(|col| col.width).sum::<i32>()
    }

    /// Index of the column in `row` whose x-range contains `x`; when `x`
    /// lies past the last column, the append index (== columns.len()).
    fn column_at_x(row: &Row, x: i32) -> usize {
        let mut cx = row.x_offset;
        for (idx, col) in row.columns.iter().enumerate() {
            cx += col.width;
            if x < cx {
                return idx;
            }
        }
        row.columns.len()
    }

    /// The reference size (output size) used for content defaults: default
    /// column widths, new-row heights, and width presets. NOT a viewport.
    pub fn reference_size(&self) -> Size {
        self.reference_size
    }

    /// Update the reference size when the output size changes. Affects
    /// default sizes of future columns/rows and width presets; existing
    /// geometry is not rewritten.
    pub fn set_reference_size(&mut self, size: Size) {
        self.reference_size = size;
    }

    /// Collapse the focused column's cells into one tabbed group (the
    /// focused window becomes the active tab), or explode the focused
    /// tabbed cell back into a stack. A single bare window is left alone.
    pub fn toggle_tabbed(&mut self) {
        let Some(f) = self.focus else {
            return;
        };
        let Some((r, c, i)) = self.find(f) else {
            return;
        };
        let col = &mut self.rows[r].columns[c];
        if let Node::Tabs { windows, .. } = &col.cells[i].node {
            // explode back into a stack of bare windows, in tab order,
            // splitting the cell's weight equally among them
            let windows = windows.clone();
            let w = col.cells[i].w / windows.len() as f32;
            col.cells.splice(
                i..=i,
                windows.into_iter().map(|win| Weighted { w, node: Node::Window(win) }),
            );
            return;
        }
        let windows: Vec<WindowId> = col.cells.iter().flat_map(|c| c.node.windows()).collect();
        if windows.len() < 2 {
            return;
        }
        let active = windows.iter().position(|w| *w == f).unwrap();
        col.cells = vec![Weighted::new(Node::Tabs { windows, active })];
    }

    /// True when the focused window's cell is a tab group (`Node::Tabs`).
    /// Lets the shell decide whether opening a window "as a tab" needs to
    /// collapse the column into tabs or just join an existing group.
    pub fn focused_is_tabbed(&self) -> bool {
        self.focus
            .and_then(|f| self.find(f))
            .map(|(r, c, i)| matches!(self.rows[r].columns[c].cells[i].node, Node::Tabs { .. }))
            .unwrap_or(false)
    }

    /// Every tab segment on the plane: (rect in plane coordinates,
    /// is_active), at any tree depth.
    pub fn tab_strips(&self) -> Vec<(Rect, bool)> {
        self.layout_geometry().1.into_iter().map(|(r, active, _)| (r, active)).collect()
    }

    /// [`Self::tab_strips`], plus the window each segment's group shows (its
    /// active tab), so a renderer can stack the strip with that window.
    pub fn tab_strips_with_owner(&self) -> Vec<(Rect, bool, WindowId)> {
        self.layout_geometry().1
    }

    /// Cycle the focused tab group's active tab (forward or backward,
    /// wrapping). No-op when the focused cell isn't tabbed.
    pub fn tab_cycle(&mut self, forward: bool) {
        let Some((r, c, i)) = self.focus.and_then(|f| self.find(f)) else {
            return;
        };
        if let Node::Tabs { windows, active } = &mut self.rows[r].columns[c].cells[i].node {
            let len = windows.len();
            *active = if forward { (*active + 1) % len } else { (*active + len - 1) % len };
            self.focus = Some(windows[*active]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resize::MIN_COLUMN_PX;

    #[test]
    fn window_id_from_raw_round_trips() {
        assert_eq!(WindowId::from_raw(42).raw(), 42);
    }

    fn layout() -> Layout {
        Layout::new(Size { w: 1280, h: 720 })
    }

    #[test]
    fn row_x_offset_defaults_to_zero_and_geometry_unchanged() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b]
        assert!(l.rows.iter().all(|row| row.x_offset == 0), "offsets default to 0");
        // geometry identical to pre-offset: a at x=0, b at x=640
        assert_eq!(l.rect_of(a).unwrap().x, 0);
        assert_eq!(l.rect_of(b).unwrap().x, 640);
    }

    #[test]
    fn content_bbox_unions_placements() {
        let mut l = layout(); // 1280x720
        assert_eq!(l.content_bbox(), None); // empty
        let _a = l.insert_window(); // col 0: 0..640 x 0..720
        let _b = l.insert_window(); // col 1: 640..1280 x 0..720
        assert_eq!(l.content_bbox(), Some(Rect::new(0, 0, 1280, 720)));
    }

    #[test]
    fn placement_map_matches_rect_of() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        let map = l.placement_map();
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&a).copied(), l.rect_of(a));
        assert_eq!(map.get(&b).copied(), l.rect_of(b));
    }

    #[test]
    fn union_rect_bounds_a_two_window_row() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(l.union_rect(&[a, b]), Some(Rect::new(0, 0, 1280, 720)));
    }

    #[test]
    fn union_rect_single_id_is_that_rect() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(l.union_rect(&[b]), l.rect_of(b));
    }

    #[test]
    fn union_rect_empty_slice_is_none() {
        let mut l = layout();
        l.insert_window();
        assert_eq!(l.union_rect(&[]), None);
    }

    #[test]
    fn union_rect_skips_unplaced_ids() {
        let mut l = layout();
        let a = l.insert_window();
        let ghost = WindowId::from_raw(999_999);
        assert_eq!(l.union_rect(&[a, ghost]), l.rect_of(a));
        assert_eq!(l.union_rect(&[ghost]), None);
    }

    #[test]
    fn first_window_fills_first_column() {
        let mut l = layout();
        let id = l.insert_window();
        assert_eq!(l.focused(), Some(id));
        // default column width = half the viewport, row height = viewport height
        assert_eq!(l.placements(), vec![(id, Rect::new(0, 0, 640, 720))]);
    }

    #[test]
    fn sequential_inserts_append_columns_rightward() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720)));
    }

    #[test]
    fn set_focus_changes_focus_only_for_known_windows() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window();
        l.set_focus(a);
        assert_eq!(l.focused(), Some(a));
        l.set_focus(WindowId::test(999)); // unknown id: ignored
        assert_eq!(l.focused(), Some(a));
    }

    #[test]
    fn insert_after_focused_pushes_following_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // sheet: [a][b]
        l.set_focus(a);
        let c = l.insert_window(); // sheet: [a][c][b]
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert_eq!(l.rect_of(c), Some(Rect::new(640, 0, 640, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(1280, 0, 640, 720)));
    }

    #[test]
    fn insert_below_stacks_in_focused_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 360)));
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 360, 640, 360)));
    }

    #[test]
    fn odd_heights_assign_remainder_to_last_cell() {
        let mut l = Layout::new(Size { w: 1280, h: 725 });
        let a = l.insert_window();
        let b = l.insert_window_below();
        let c = l.insert_window_below();
        // 725 / 3 = 241 with remainder 2 -> last cell gets 243
        assert_eq!(l.rect_of(a).unwrap().h, 241);
        assert_eq!(l.rect_of(b).unwrap().h, 241);
        assert_eq!(l.rect_of(c).unwrap().h, 243);
        assert_eq!(l.rect_of(a).unwrap().y, 0);
        assert_eq!(l.rect_of(b).unwrap().y, 241);
        assert_eq!(l.rect_of(c).unwrap().y, 482);
        let total: i32 = [a, b, c].iter().map(|w| l.rect_of(*w).unwrap().h).sum();
        assert_eq!(total, 725);
    }

    #[test]
    fn insert_below_without_focus_opens_a_column() {
        let mut l = layout();
        let a = l.insert_window_below();
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn insert_below_lands_directly_below_focused_cell() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // column: [a, b]
        l.set_focus(a);
        let c = l.insert_window_below(); // column: [a, c, b]
        assert_eq!(l.rect_of(a).unwrap().y, 0);
        assert_eq!(l.rect_of(c).unwrap().y, 240);
        assert_eq!(l.rect_of(b).unwrap().y, 480);
    }

    #[test]
    fn removing_focused_window_moves_focus_to_a_neighbor() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        let c = l.insert_window(); // [a][b][c], focus c
        l.remove_window(c);
        assert_eq!(l.focused(), Some(b));
        // b's column is still where it was; the sheet just lost its last column
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720)));
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn removing_a_cell_lets_siblings_reclaim_the_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // one column, two cells
        l.set_focus(a); // removal of the FOCUSED cell must hand focus to b
        l.remove_window(a);
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn removing_the_last_window_empties_the_layout() {
        let mut l = layout();
        let a = l.insert_window();
        l.remove_window(a);
        assert_eq!(l.focused(), None);
        assert!(l.placements().is_empty());
    }

    #[test]
    fn removing_unfocused_window_keeps_focus() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.remove_window(a);
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn focus_moves_left_and_right_across_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Left); // at the edge: no-op
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Right);
        assert_eq!(l.focused(), Some(b));
        l.focus_dir(Dir::Right); // at the edge: no-op
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn focus_moves_up_and_down_within_a_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.focus_dir(Dir::Up);
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Down);
        assert_eq!(l.focused(), Some(b));
        l.focus_dir(Dir::Down); // single row: no-op at the bottom
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn focus_right_lands_on_nearest_cell_index() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window_below(); // column 0: [a, b], focus b (index 1)
        let c = l.insert_window(); // column 1: [c]
        l.set_focus(b);
        l.focus_dir(Dir::Right); // column 1 has one cell: clamp index 1 -> 0
        assert_eq!(l.focused(), Some(c));
    }

    #[test]
    fn reference_size_updates_future_layout_math() {
        let mut l = layout();
        l.set_reference_size(Size { w: 2000, h: 1000 });
        let a = l.insert_window();
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 1000, 1000)));
    }

    #[test]
    fn width_cycle_steps_through_presets_with_ripple() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b]
        l.set_focus(a);
        l.cycle_column_width(true); // 640 (1/2 of 1280) -> 2/3 = 853
        assert_eq!(l.rect_of(a).unwrap().w, 853);
        assert_eq!(l.rect_of(b).unwrap().x, 853); // ripple: b slides over
        l.cycle_column_width(true); // 2/3 -> 1/3 = 426
        assert_eq!(l.rect_of(a).unwrap().w, 426);
        l.cycle_column_width(true); // 1/3 -> 1/2 = 640
        assert_eq!(l.rect_of(a).unwrap().w, 640);
    }

    #[test]
    fn width_cycle_reverse_steps_backward() {
        let mut l = layout();
        let a = l.insert_window();
        l.cycle_column_width(false); // 1/2 -> 1/3 = 426
        assert_eq!(l.rect_of(a).unwrap().w, 426);
    }

    #[test]
    fn width_cycle_without_focus_is_a_noop() {
        let mut l = layout();
        l.cycle_column_width(true); // no windows: must not panic
        assert!(l.placements().is_empty());
    }

    #[test]
    fn set_column_width_ratio_sets_fraction_of_reference() {
        let mut l = Layout::new(Size { w: 1200, h: 800 });
        let _a = l.insert_window();
        l.set_column_width_ratio(1.0 / 3.0);
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 400);
        l.set_column_width_ratio(1.0); // full = tiled 100%
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 1200);
    }

    #[test]
    fn set_column_width_ratio_floors_at_min() {
        let mut l = Layout::new(Size { w: 1200, h: 800 });
        let _a = l.insert_window();
        l.set_column_width_ratio(0.001); // ~1px -> floored
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, MIN_COLUMN_PX);
    }

    #[test]
    fn set_column_width_ratio_noop_without_focus() {
        let mut l = Layout::new(Size { w: 1200, h: 800 });
        l.set_column_width_ratio(0.5); // empty plane: must not panic
    }

    #[test]
    fn cycle_column_width_ratios_steps_and_wraps() {
        let mut l = Layout::new(Size { w: 1200, h: 800 });
        let _a = l.insert_window(); // default column width = 600 (1/2)
        let ratios = [1.0 / 3.0, 2.0 / 3.0, 1.0]; // 400, 800, 1200
                                                  // nearest to 600 ties 400/800 (|200| each); tie keeps the first (400) -> next 800
        l.cycle_column_width_ratios(&ratios);
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 800);
        l.cycle_column_width_ratios(&ratios); // 800 -> next 1200
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 1200);
        l.cycle_column_width_ratios(&ratios); // 1200 -> wrap 400
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, 400);
    }

    #[test]
    fn cycle_column_width_ratios_empty_is_noop() {
        let mut l = Layout::new(Size { w: 1200, h: 800 });
        let _a = l.insert_window();
        let before = l.rect_of(l.focused().unwrap()).unwrap().w;
        l.cycle_column_width_ratios(&[]);
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().w, before);
    }

    #[test]
    fn set_row_height_ratio_sets_fraction_of_reference() {
        let mut l = Layout::new(Size { w: 1200, h: 900 });
        let _a = l.insert_window();
        l.set_row_height_ratio(0.5);
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 450);
        l.set_row_height_ratio(1.0); // full-height row
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 900);
    }

    #[test]
    fn set_row_height_ratio_noop_without_focus() {
        let mut l = Layout::new(Size { w: 1200, h: 900 });
        l.set_row_height_ratio(0.5); // empty plane: must not panic
    }

    #[test]
    fn cycle_row_height_ratios_steps_and_wraps() {
        let mut l = Layout::new(Size { w: 1200, h: 900 });
        let _a = l.insert_window(); // default row height = reference h = 900
        let ratios = [0.5, 1.0]; // 450, 900
                                 // nearest to 900 is 900 (idx 1) -> next wraps to 450
        l.cycle_row_height_ratios(&ratios);
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 450);
        l.cycle_row_height_ratios(&ratios); // 450 (idx0) -> next 900
        assert_eq!(l.rect_of(l.focused().unwrap()).unwrap().h, 900);
    }

    #[test]
    fn add_group_places_at_origin_and_focuses() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // group at (0,0)
        let b = l.add_group(Point { x: 2000, y: 0 }); // new group at x=2000, active
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.rect_of(a).map(|r| r.x), Some(0));
        assert_eq!(l.rect_of(b).map(|r| r.x), Some(2000));
        assert_eq!(l.placements().len(), 2);
    }

    #[test]
    fn closing_active_group_promotes_another() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.add_group(Point { x: 2000, y: 0 }); // b active, a's group in others
        l.remove_window(b); // active group empties -> promote a's group
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.placements().len(), 1);
        assert_eq!(l.rect_of(a).map(|r| r.x), Some(0));
    }

    #[test]
    fn ratio_verbs_honour_the_configurable_minimum() {
        // BUG-46: ratios floored at 1 px, so height-set:0.01 made a 7-px row
        // and stacked cells collapsed to 0 px.
        let mut l = Layout::new(Size { w: 1000, h: 700 });
        l.insert_window();
        l.set_row_height_ratio(0.01);
        assert_eq!(l.placements()[0].1.h, MIN_ROW_PX, "default minimum");
        l.set_column_width_ratio(0.01);
        assert_eq!(l.placements()[0].1.w, MIN_COLUMN_PX);
        l.set_min_size(40);
        l.set_row_height_ratio(0.01);
        l.set_column_width_ratio(0.01);
        assert_eq!((l.placements()[0].1.w, l.placements()[0].1.h), (40, 40));
        l.set_min_size(0); // clamped to MIN_SIZE_FLOOR
        l.set_row_height_ratio(0.0001);
        assert!(l.placements()[0].1.h >= 1);
    }

    #[test]
    fn set_focus_into_an_inactive_group_promotes_it() {
        // BUG-24: click / focus-window on a window in the other cluster.
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // group A at (0,0)
        let b = l.add_group(Point { x: 2000, y: 0 }); // B active, A in others
        l.set_focus(a);
        assert_eq!(l.focused(), Some(a));
        // both groups keep their place; focusing B again goes back
        assert_eq!(l.rect_of(a).map(|r| r.x), Some(0));
        assert_eq!(l.rect_of(b).map(|r| r.x), Some(2000));
        l.set_focus(b);
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.placements().len(), 2);
    }

    #[test]
    fn group_next_cycles_and_restores_focus() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.add_group(Point { x: 2000, y: 0 }); // B active, A in others
        assert_eq!(l.focused(), Some(b));
        l.group_next(true); // -> A
        assert_eq!(l.focused(), Some(a));
        l.group_next(true); // wrap -> B
        assert_eq!(l.focused(), Some(b));
        l.group_next(false); // prev -> A
        assert_eq!(l.focused(), Some(a));
        l.group_next(true); // single-cycle sanity: -> B
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn detach_active_group_returns_its_windows_and_promotes_another() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // group A at (0,0)
        let b = l.add_group(Point { x: 2000, y: 0 }); // B active, A in others
        let detached = l.detach_active_group().expect("active group present");
        assert_eq!(detached.window_ids(), vec![b]);
        // A was promoted to active; the plane is not empty.
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.placements().len(), 1);
        assert_eq!(l.rect_of(a).map(|r| r.x), Some(0));
        assert!(l.rect_of(b).is_none());
    }

    #[test]
    fn detach_active_group_empties_plane_when_no_others() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let detached = l.detach_active_group().expect("active group present");
        assert_eq!(detached.window_ids(), vec![a]);
        assert_eq!(l.focused(), None);
        assert!(l.placements().is_empty());
    }

    #[test]
    fn detach_active_group_none_on_empty() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        assert!(l.detach_active_group().is_none());
    }

    #[test]
    fn attach_group_injects_at_origin_and_preserves_structure() {
        // Source: a column of two stacked windows (one column, two cells).
        let mut src = Layout::new(Size { w: 1000, h: 800 });
        let a = src.insert_window();
        let b = src.insert_window_below(); // column [a, b]
        let detached = src.detach_active_group().expect("group");

        // Target already has its own window at x=0.
        let mut dst = Layout::with_id_base(Size { w: 1000, h: 800 }, 1000);
        let existing = dst.insert_window();
        let bbox = dst.content_bbox().expect("target has content");
        let origin = Point { x: bbox.x + bbox.w, y: bbox.y };
        dst.attach_group(detached, origin);

        // The moved group is active; its focus (b) is restored.
        assert_eq!(dst.focused(), Some(b));
        // Both moved windows land at/after the origin, stacked (same x).
        let ra = dst.rect_of(a).expect("a present");
        let rb = dst.rect_of(b).expect("b present");
        assert_eq!(ra.x, origin.x);
        assert_eq!(rb.x, origin.x);
        assert!(rb.y > ra.y, "still a vertical stack");
        // The pre-existing target window is stashed but still placed.
        assert!(dst.rect_of(existing).is_some());
        assert_eq!(dst.placements().len(), 3);
    }

    #[test]
    fn active_group_window_ids_only_lists_the_active_group() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below(); // active group: a, b
        let c = l.add_group(Point { x: 3000, y: 0 }); // new active group: c; a,b in others
        assert_eq!(l.active_group_window_ids(), vec![c]);
        l.group_next(true); // switch back to the a/b group
        let ids = l.active_group_window_ids();
        assert!(ids.contains(&a) && ids.contains(&b) && !ids.contains(&c));
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn resize_target_windows_row_spans_the_whole_row() {
        // Two columns in one row; RowHeight should span both.
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b] in row 0
        let t = ResizeTarget::RowHeight { r: 0, px: 800 };
        let ws = l.resize_target_windows(&t);
        assert!(ws.contains(&a) && ws.contains(&b), "row spans both columns");
        assert_eq!(ws.len(), 2);
    }

    #[test]
    fn resize_target_windows_column_and_cell() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below(); // column 0 has cells [a, b]
        let _c = l.insert_window(); // column 1 has [c]
        let col = ResizeTarget::ColumnWidth { r: 0, c: 0, px: 500 };
        let mut cws = l.resize_target_windows(&col);
        cws.sort();
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(cws, want, "column scope = its cells");
        let cell = ResizeTarget::CellShare { r: 0, c: 0, i: 0 };
        assert_eq!(l.resize_target_windows(&cell), vec![a], "cell scope = that cell");
    }

    #[test]
    fn resize_target_windows_split_uses_focused_cell() {
        // A horizontal split in one cell; focus inside it; SplitShare -> the cell.
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        let b = l.split_spawn(true); // a|b share a cell (h-split), focus b
        let t = ResizeTarget::SplitShare { horizontal: true, child: 0 };
        let mut ws = l.resize_target_windows(&t);
        ws.sort();
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(ws, want, "split scope = the focused window's cell");
    }

    #[test]
    fn resize_target_windows_float_is_the_focused_float() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window();
        l.toggle_floating(); // a becomes a focused float
        let t = ResizeTarget::Float { w: 100, h: 100 };
        assert_eq!(l.resize_target_windows(&t), vec![a]);
    }

    #[test]
    fn closing_a_window_in_an_inactive_group_drops_it() {
        let mut l = Layout::new(Size { w: 1000, h: 800 });
        let a = l.insert_window(); // a's group
        let b = l.add_group(Point { x: 2000, y: 0 }); // b active, a's group inactive
        l.remove_window(a); // a is in an inactive group -> removed, group dropped
        assert!(l.rect_of(a).is_none());
        assert_eq!(l.placements().len(), 1);
        assert_eq!(l.focused(), Some(b), "active focus unchanged");
    }

    #[test]
    fn moving_a_solo_window_swaps_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b], focus b
        l.move_window_dir(Dir::Left); // [b][a]
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 640);
        assert_eq!(l.focused(), Some(b));
        l.move_window_dir(Dir::Left); // at the edge: no-op
        assert_eq!(l.rect_of(b).unwrap().x, 0);
    }

    #[test]
    fn moving_a_stacked_window_extracts_it_into_its_own_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // one column [a, b], focus b
        l.move_window_dir(Dir::Right); // [a][b]
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720)));
    }

    #[test]
    fn extracting_left_lands_left_of_the_old_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // focus b
        l.move_window_dir(Dir::Left); // [b][a]
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 640);
    }

    #[test]
    fn moving_within_a_column_swaps_cells() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window_below();
        let c = l.insert_window_below(); // column [a, b, c], focus c
        l.move_window_dir(Dir::Up); // [a, c, b]
        assert_eq!(l.rect_of(c).unwrap().y, 240);
        assert_eq!(l.rect_of(b).unwrap().y, 480);
        l.move_window_dir(Dir::Up); // [c, a, b]
        assert_eq!(l.rect_of(c).unwrap().y, 0);
        l.move_window_dir(Dir::Down); // [a, c, b]
        assert_eq!(l.rect_of(c).unwrap().y, 240);
    }

    #[test]
    fn moving_down_past_the_bottom_creates_a_row() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // column [a, b], focus b (bottom)
        l.move_window_dir(Dir::Down);
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720))); // reclaims the column
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 720, 640, 720))); // new row below
    }

    #[test]
    fn moving_up_past_the_top_creates_a_row() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.set_focus(a); // a is the top cell
        l.move_window_dir(Dir::Up);
        assert_eq!(l.rect_of(a).unwrap().y, 0); // new top row
        assert_eq!(l.rect_of(b).unwrap().y, 720); // old row pushed down
    }

    #[test]
    fn moving_into_an_existing_row_joins_it_as_a_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.move_window_dir(Dir::Down); // b alone in row 1
        l.set_focus(a);
        l.move_window_dir(Dir::Down); // a joins row 1; empty row 0 collapses
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720)));
    }

    #[test]
    fn a_sole_window_cannot_create_rows() {
        let mut l = layout();
        let a = l.insert_window();
        l.move_window_dir(Dir::Down);
        l.move_window_dir(Dir::Up);
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn focus_crosses_row_boundaries() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.move_window_dir(Dir::Down); // b in its own row below, focus b
        l.focus_dir(Dir::Up);
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Down);
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn moving_between_rows_follows_the_x_position() {
        let mut l = layout();
        // row 0: five default columns; push two down to build row 1
        let _w1 = l.insert_window();
        let _w2 = l.insert_window();
        let w3 = l.insert_window();
        let w4 = l.insert_window();
        let w5 = l.insert_window();
        l.set_focus(w4);
        l.move_window_dir(Dir::Down); // row 1: [w4]
        l.set_focus(w5);
        l.move_window_dir(Dir::Down); // row 1: [w4, w5]
                                      // widen row 1's columns, narrow row 0's left side
        l.set_focus(w4);
        l.cycle_column_width(true); // 640 -> 853
        l.set_focus(w5);
        l.cycle_column_width(true); // 640 -> 853
        l.set_focus(_w1);
        l.cycle_column_width(false); // 640 -> 426
        l.set_focus(_w2);
        l.cycle_column_width(false); // 640 -> 426
                                     // row 0: w1 0..426, w2 426..852, w3 852..1492 (center 1172)
                                     // row 1: w4 0..853, w5 853..1706
        l.set_focus(w3);
        l.move_window_dir(Dir::Down);
        // Offset rows: row 1 carries w4's original left edge (3 * 640 = 1920)
        // as its x-offset, so it sits under where w4 was. w3's centre is left of
        // the whole offset row, so it joins at the row's LEFT edge (x = 1920),
        // in the same row as w4/w5. (Exact column ORDER within a multi-window
        // offset row is a documented non-goal — windows pack from the offset;
        // this asserts the cross-row landing + shared row, which is what matters.)
        let r3 = l.rect_of(w3).unwrap();
        assert_eq!(
            r3,
            Rect::new(1920, 720, 640, 720),
            "w3 joins row 1 at its offset (w4's old left)"
        );
        assert_eq!(l.rect_of(w4).unwrap().y, r3.y, "w4 shares row 1");
        assert_eq!(l.rect_of(w5).unwrap().y, r3.y, "w5 shares row 1");
    }

    #[test]
    fn focus_across_rows_follows_the_x_position() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.set_focus(a);
        l.cycle_column_width(true); // a: 853
        l.set_focus(b);
        l.cycle_column_width(true); // b: 853 -> row 0: a 0..853, b 853..1706
        let c = l.insert_window(); // column right of b...
        l.move_window_dir(Dir::Down); // row 1: [c 640]
        let d = l.insert_window(); // row 1: [c, d]
        let e = l.insert_window(); // row 1: [c, d, e]
        l.set_focus(c);
        l.cycle_column_width(false); // 426
        l.set_focus(d);
        l.cycle_column_width(false); // 426
        l.set_focus(e);
        l.cycle_column_width(false); // 426
                                     // row 1 carries c's original left edge (1706) as its x-offset, so its
                                     // three 426-px columns pack from x=1706 (right of b), not from 0.
        l.set_focus(b);
        l.focus_dir(Dir::Down);
        // Offset rows: row 1 starts to the RIGHT of b. b is left of the whole
        // offset row, so down-focus lands on its nearest (leftmost) window, c
        // — not e.
        assert_eq!(l.focused(), Some(c));
    }

    #[test]
    fn vertical_move_preserves_a_solo_columns_width() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window(); // [a][b]
        l.set_focus(a);
        l.cycle_column_width(true); // a's column: 640 -> 853
        l.move_window_dir(Dir::Down); // a drops into a new row below
        assert_eq!(l.rect_of(a).unwrap().y, 720);
        assert_eq!(l.rect_of(a).unwrap().w, 853); // width survived the trip
    }

    #[test]
    fn tabify_collapses_a_stack_into_tabs() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below(); // column [a, b], focus b
        l.toggle_tabbed();
        // only the active tab (b, since it was focused) is placed,
        // below the strip
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 10, 640, 710)));
        assert_eq!(l.rect_of(a), None); // hidden behind the tab
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn tab_strip_segments_belong_to_the_visible_tab() {
        // The renderer draws a group's strip just above the window the group
        // shows, so each segment names that window, whichever tab it labels.
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed(); // [a, b], active b
        let owners: Vec<WindowId> = l.tab_strips_with_owner().iter().map(|s| s.2).collect();
        assert_eq!(owners, vec![b, b]);
        l.tab_cycle(true); // active a
        let segs = l.tab_strips_with_owner();
        assert_eq!(segs.iter().map(|s| s.2).collect::<Vec<_>>(), vec![a, a]);
        // Same segments, same order as `tab_strips`.
        let plain: Vec<(Rect, bool)> = segs.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(plain, l.tab_strips());
    }

    #[test]
    fn tab_strips_report_segments() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed();
        let strips = l.tab_strips();
        assert_eq!(
            strips,
            vec![
                (Rect::new(0, 0, 320, 10), false),  // a: inactive
                (Rect::new(320, 0, 320, 10), true), // b: active
            ]
        );
    }

    #[test]
    fn untabify_restores_the_stack() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed();
        l.toggle_tabbed(); // back to a stack, in tab order
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 360)));
        assert_eq!(l.rect_of(b), Some(Rect::new(0, 360, 640, 360)));
        assert!(l.tab_strips().is_empty());
    }

    #[test]
    fn tabify_a_single_window_is_a_noop() {
        let mut l = layout();
        let a = l.insert_window();
        l.toggle_tabbed(); // 1-window groups don't exist
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
        assert!(l.tab_strips().is_empty());
    }

    #[test]
    fn focusing_a_hidden_tab_activates_it() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed(); // active: b
        l.set_focus(a);
        assert_eq!(l.focused(), Some(a));
        assert!(l.rect_of(a).is_some()); // a is the visible tab now
        assert_eq!(l.rect_of(b), None);
    }

    #[test]
    fn focus_entering_a_tabbed_cell_lands_on_the_active_tab() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed(); // active: b... then activate a:
        l.set_focus(a);
        let c = l.insert_window(); // new column right, focus c
        assert_eq!(l.focused(), Some(c));
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(a)); // the ACTIVE tab, not b
    }

    #[test]
    fn tab_cycle_wraps_both_ways() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        let c = l.insert_window_below();
        l.toggle_tabbed(); // [a, b, c], active c
        l.tab_cycle(true); // wraps to a
        assert_eq!(l.focused(), Some(a));
        l.tab_cycle(true);
        assert_eq!(l.focused(), Some(b));
        l.tab_cycle(false);
        assert_eq!(l.focused(), Some(a));
        l.tab_cycle(false); // wraps to c
        assert_eq!(l.focused(), Some(c));
    }

    #[test]
    fn tab_cycle_outside_a_group_is_a_noop() {
        let mut l = layout();
        let a = l.insert_window();
        l.tab_cycle(true);
        assert_eq!(l.focused(), Some(a));
    }

    #[test]
    fn removing_the_active_tab_activates_a_neighbor() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window_below();
        let c = l.insert_window_below();
        l.toggle_tabbed(); // tabs [a, b, c], active c
        l.remove_window(c);
        // group shrank to [a, b]; b (the new last) is active and focused
        assert_eq!(l.focused(), Some(b));
        assert!(l.rect_of(b).is_some());
        assert_eq!(l.tab_strips().len(), 2);
    }

    #[test]
    fn a_two_tab_group_collapses_to_a_bare_window() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed();
        l.remove_window(a);
        assert!(l.tab_strips().is_empty()); // no group left
                                            // the survivor fills the whole cell again (no strip inset)
        let b_rect = l.placements()[0].1;
        assert_eq!(b_rect, Rect::new(0, 0, 640, 720));
    }

    #[test]
    fn removing_a_hidden_tab_keeps_the_active_one() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed(); // active b
        l.remove_window(a); // hidden tab goes
        assert_eq!(l.focused(), Some(b));
        assert!(l.rect_of(b).is_some());
    }

    #[test]
    fn spawning_below_a_tabbed_cell_joins_the_group() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed();
        l.set_focus(a); // active tab: a
        let c = l.insert_window_below(); // joins as a tab after a
        assert_eq!(l.focused(), Some(c));
        assert!(l.rect_of(c).is_some()); // c is the visible tab
        assert_eq!(l.rect_of(a), None);
        assert_eq!(l.tab_strips().len(), 3); // three segments now
    }

    #[test]
    fn moving_horizontally_reorders_tabs() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed(); // [a, b], active b
        l.move_window_dir(Dir::Left); // [b, a]
        let strips = l.tab_strips();
        assert_eq!(strips[0], (Rect::new(0, 0, 320, 10), true)); // b first, active
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn tab_reorder_wraps_around_the_strip() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed(); // [a, b], active b (last)
        l.move_window_dir(Dir::Right); // wraps: b moves to the front
        assert_eq!(l.tab_strips()[0], (Rect::new(0, 0, 320, 10), true));
        assert_eq!(l.focused(), Some(b));
        l.move_window_dir(Dir::Left); // wraps back: b to the end
        assert_eq!(l.tab_strips()[1], (Rect::new(320, 0, 320, 10), true));
    }

    #[test]
    fn eject_pops_a_tab_out_to_the_side() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window_below();
        let c = l.insert_window_below();
        l.toggle_tabbed(); // [a, b, c], active c
        l.eject_dir(Dir::Right);
        assert_eq!(l.tab_strips().len(), 2); // group [a, b] survives
        assert_eq!(l.rect_of(c), Some(Rect::new(640, 0, 640, 720))); // own column
        assert_eq!(l.focused(), Some(c));
        l.set_focus(a);
        l.eject_dir(Dir::Left); // a pops out left; group collapses to bare b
        assert_eq!(l.rect_of(a).unwrap().x, 0);
        assert!(l.tab_strips().is_empty());
    }

    #[test]
    fn eject_toward_a_group_in_the_next_column_joins_it() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed(); // group [a, b] in column 0
        let c = l.insert_window(); // own column to the right, focused
        l.eject_dir(Dir::Left); // force c INTO the group
        assert_eq!(l.tab_strips().len(), 3);
        assert_eq!(l.focused(), Some(c));
        assert!(l.rect_of(c).is_some()); // c is the active tab
                                         // entered from the right edge -> last segment, active; and the
                                         // source column collapsed, so the group sits alone at x = 0
        assert_eq!(l.tab_strips()[2], (Rect::new(426, 0, 214, 10), true));
    }

    #[test]
    fn eject_on_a_bare_window_is_a_plain_move() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.eject_dir(Dir::Left); // delegates to move: columns swap
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 640);
    }

    #[test]
    fn moving_a_window_onto_a_group_joins_it() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window_below();
        let c = l.insert_window_below();
        l.toggle_tabbed(); // [a, b, c], active c
        l.move_window_dir(Dir::Down); // c extracted below the group
        assert_eq!(l.tab_strips().len(), 2);
        l.move_window_dir(Dir::Up); // c rejoins the group as a tab
        assert_eq!(l.tab_strips().len(), 3);
        assert_eq!(l.focused(), Some(c));
        assert!(l.rect_of(c).is_some()); // c is the active tab again
    }

    #[test]
    fn moving_vertically_extracts_the_active_tab() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window_below();
        let c = l.insert_window_below();
        l.toggle_tabbed(); // [a, b, c], active c
        l.move_window_dir(Dir::Down); // c leaves the group, cell below
        assert_eq!(l.focused(), Some(c));
        assert!(l.rect_of(c).is_some());
        assert_eq!(l.tab_strips().len(), 2); // group shrank to [a, b]
                                             // group cell on top (b active again), c below it
        assert!(l.rect_of(c).unwrap().y > 0);
    }

    #[test]
    fn split_spawn_wraps_the_focused_window() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // h-split in place
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 320, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(320, 0, 320, 720)));
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn same_orientation_spawn_inserts_a_sibling() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.split_spawn(true);
        let _c = l.split_spawn(true); // flatten: 3 siblings, not nested
        let widths: Vec<i32> = l.placements().iter().map(|(_, r)| r.w).collect();
        assert_eq!(widths, vec![213, 213, 214]);
    }

    #[test]
    fn cross_orientation_spawn_nests() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // [a | b]
        let c = l.split_spawn(false); // b wraps into a v-split: [a | [b / c]]
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 320, 720)));
        assert_eq!(l.rect_of(b), Some(Rect::new(320, 0, 320, 360)));
        assert_eq!(l.rect_of(c), Some(Rect::new(320, 360, 320, 360)));
    }

    #[test]
    fn split_spawn_wraps_a_whole_tab_group() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed(); // group at cell root
        let c = l.split_spawn(true); // [group | c]
        assert_eq!(l.rect_of(c), Some(Rect::new(320, 0, 320, 720)));
        assert_eq!(l.tab_strips().len(), 2);
        assert_eq!(l.tab_strips()[0].0.w, 160); // strip shrank with the group
    }

    #[test]
    fn moving_swaps_split_siblings() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // [a | b], focus b
        l.move_window_dir(Dir::Left); // [b | a]
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 320);
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn moving_at_the_split_edge_ejects_one_level() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true);
        let c = l.split_spawn(false); // [a | [b / c]], focus c
        l.move_window_dir(Dir::Right); // v-split edge? no - Right axis: the
                                       // inner v-split has no h-sibling beyond, outer h-split: c's subtree
                                       // is at index 1, no right sibling -> eject one level: c pops out of
                                       // the v-split, joining the OUTER h-split: [a | b | c]
        let xs: Vec<i32> = l.placements().iter().map(|(_, r)| r.x).collect();
        assert_eq!(xs, vec![0, 213, 426]);
        assert_eq!(l.focused(), Some(c));
        let _ = (a, b);
    }

    #[test]
    fn moving_a_nested_window_into_a_tab_group_still_works_at_cell_level() {
        // regression guard: cell-level join (M2c) is untouched by the tree
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window_below();
        let c = l.insert_window_below();
        l.toggle_tabbed();
        l.move_window_dir(Dir::Down); // extract c below the group
        l.move_window_dir(Dir::Up); // rejoin
        assert_eq!(l.tab_strips().len(), 3);
        assert_eq!(l.focused(), Some(c));
    }

    #[test]
    fn focus_moves_between_split_siblings() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // [a | b] in one cell
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Right);
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn focus_enters_a_subtree_at_the_nearest_edge() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true);
        let _c = l.split_spawn(false); // [a | [b / c]], focus c
        l.focus_dir(Dir::Left); // into a
        assert_eq!(l.focused(), Some(a));
        l.focus_dir(Dir::Right); // back into the v-split: first (top) leaf
        assert_eq!(l.focused(), Some(b));
    }

    /// Crossing a CELL boundary (column to column) now enters the neighbour's
    /// tree geometrically: a `[top / bottom]` split is entered at the pane
    /// nearest where you came from, not always the first (top) leaf.
    #[test]
    fn focus_crosses_into_a_column_at_the_aligned_pane() {
        let mut l = layout();
        let a = l.insert_window(); // col0: a (focus a)
        let d = l.split_spawn(false); // col0 v-split [a(top) / d(bottom)], focus d
        let b = l.insert_window(); // col1: b (inserted right of col0)
        let c = l.split_spawn(false); // col1 v-split [b(top) / c(bottom)], focus c

        // Sanity: the geometry is two stacked panes per column.
        assert_eq!(l.rect_of(a).unwrap().y, 0);
        assert_eq!(l.rect_of(d).unwrap().y, 360);
        assert_eq!(l.rect_of(b).unwrap().y, 0);
        assert_eq!(l.rect_of(c).unwrap().y, 360);

        // From the BOTTOM-left pane, moving Right lands on the BOTTOM-right
        // pane (c) — not the top one (b), which the old first-leaf entry gave.
        l.set_focus(d);
        l.focus_dir(Dir::Right);
        assert_eq!(l.focused(), Some(c));

        // From the TOP-left pane, Right lands on the TOP-right pane (b).
        l.set_focus(a);
        l.focus_dir(Dir::Right);
        assert_eq!(l.focused(), Some(b));

        // Symmetric: Left from the bottom-right pane lands on the bottom-left.
        l.set_focus(c);
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(d));
    }

    /// Entering a column whose cell is split along the MOVE axis lands on the
    /// pane flush against the entry edge (leftmost when moving Right),
    /// regardless of the cross-axis cursor.
    #[test]
    fn focus_crosses_into_a_horizontal_split_at_the_entry_edge() {
        let mut l = layout();
        let a = l.insert_window(); // col0: a
        let b = l.insert_window(); // col1: b (focus b)
        let c = l.split_spawn(true); // col1 h-split [b(left) | c(right)], focus c

        assert!(l.rect_of(b).unwrap().x < l.rect_of(c).unwrap().x);

        // Moving Right from col0 enters col1 from the left -> b (the left
        // pane), never the far one (c).
        l.set_focus(a);
        l.focus_dir(Dir::Right);
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn eject_pops_a_split_leaf_one_level() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.split_spawn(true);
        let c = l.split_spawn(false); // [a | [b / c]], focus c
        l.eject_dir(Dir::Left); // one level out: [a | b | c]? No: eject
                                // inserts as sibling of the inner split in the OUTER split,
                                // before it (backward): [a | c | b]
        let xs: Vec<(WindowId, i32)> = l.placements().iter().map(|(w, r)| (*w, r.x)).collect();
        assert_eq!(l.focused(), Some(c));
        assert_eq!(xs[1].0, c);
        assert_eq!(xs[1].1, 213);
    }

    #[test]
    fn remove_reflattens_through_the_layout() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.split_spawn(true);
        let _c = l.split_spawn(false);
        let _d = l.split_spawn(true); // [a | [b / [c|d]]]
        l.remove_window(b); // v collapses; inner h merges: [a | c | d]
        let widths: Vec<i32> = l.placements().iter().map(|(_, r)| r.w).collect();
        // flatten is geometry-preserving: merged-in children keep their
        // pre-collapse sizes (a stays 1/2; c, d keep 1/4 each).
        assert_eq!(widths, vec![320, 160, 160]);
    }

    #[test]
    fn eject_collapse_reflattens() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.split_spawn(true);
        let _c = l.split_spawn(false);
        let _d = l.split_spawn(true); // [a | [b / [c|d]]], focus d
        l.set_focus(b);
        l.eject_dir(Dir::Left); // b pops out; v collapses; h merges
        let widths: Vec<i32> = l.placements().iter().map(|(_, r)| r.w).collect();
        // flatten is geometry-preserving: after b joins the outer split
        // (a, b, collapsed-h each 1/3), c and d keep their halves of the
        // collapsed slot — 1/6 each, modulo the trunc-and-remainder pixels.
        assert_eq!(widths, vec![213, 213, 106, 108]); // [a|b|c|d]
    }

    /// Cross-axis eject: the key direction decides the spatial result, even
    /// when the containing split runs the OTHER way. (Tree backlog #2.)
    #[test]
    fn eject_cross_axis_lands_in_the_pressed_direction() {
        // [a | [b / c]] — cell-root h-split, nested v-split holding b (top), c.
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.split_spawn(true);
        let c = l.split_spawn(false); // focus c (bottom of the inner v-split)

        // Eject UP: press axis is vertical but the grandparent is the
        // horizontal cell root -> c must leave the cell and land ABOVE it as
        // a full-width cell, NOT "beside" inside the h-split.
        l.eject_dir(Dir::Up);
        assert_eq!(l.focused(), Some(c));
        let cr = l.rect_of(c).unwrap();
        let ar = l.rect_of(a).unwrap();
        assert!(cr.y < ar.y, "c sits above the former group (got c.y={}, a.y={})", cr.y, ar.y);
        assert_eq!(cr.x, 0, "c spans from the left edge");
        assert_eq!(cr.w, 640, "c is a full-width cell, not a half-width split pane");
    }

    /// Cell-root split, horizontal eject: lands in a new COLUMN beside (not a
    /// cell stacked below, which the old axis-blind eject produced).
    #[test]
    fn eject_horizontal_from_cell_root_makes_a_column() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // [a | b] cell-root h-split, focus b

        l.eject_dir(Dir::Right); // b -> its own column to the right
        assert_eq!(l.focused(), Some(b));
        let ar = l.rect_of(a).unwrap();
        let br = l.rect_of(b).unwrap();
        assert!(br.x > ar.x, "b is to the right of a");
        assert_eq!(br.h, 720, "b fills the column height (a column, not a cell)");
    }

    /// Symmetric to the Up case: a horizontal split nested in a vertical cell
    /// root, eject Left -> a new column on the left.
    #[test]
    fn eject_cross_axis_horizontal_lands_left() {
        // [a / [b | c]] — cell-root v-split, nested h-split holding b, c (right).
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.split_spawn(false);
        let c = l.split_spawn(true); // focus c (right of the inner h-split)

        l.eject_dir(Dir::Left); // press horizontal, grandparent vertical -> column left
        assert_eq!(l.focused(), Some(c));
        let cr = l.rect_of(c).unwrap();
        assert_eq!(cr.h, 720, "c fills a full column height, not a split pane");
        assert!(cr.x < l.rect_of(a).unwrap().x, "c's column is left of a's");
    }

    #[test]
    fn focusing_a_tab_nested_in_a_split_activates_it() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window_below();
        l.toggle_tabbed(); // group [a, b] at cell root, active b
        let _c = l.split_spawn(true); // [group | c] — group now nested
        l.set_focus(a); // a is a hidden tab of the nested group
        assert_eq!(l.focused(), Some(a));
        assert!(l.rect_of(a).is_some()); // activated despite nesting
    }

    #[test]
    fn removing_a_split_leaf_collapses_the_split() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true);
        let c = l.split_spawn(false); // [a | [b / c]]
        l.remove_window(b); // inner split collapses: [a | c]
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 320, 720)));
        assert_eq!(l.rect_of(c), Some(Rect::new(320, 0, 320, 720)));
        l.remove_window(c); // outer collapses: a fills the cell
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720)));
    }

    #[test]
    fn removing_the_focused_split_leaf_refocuses_a_survivor() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.split_spawn(true); // focus b
        l.remove_window(b);
        assert_eq!(l.focused(), Some(a));
    }

    #[test]
    fn toggle_floating_lifts_in_place() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b], focus b at (640,0,640,720)
        l.toggle_floating();
        assert!(l.is_floating(b));
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720))); // same spot
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720))); // a reclaims nothing: b left the tree
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn floats_keep_their_rect_while_the_sheet_reflows() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating(); // b floats at (640,0)
        l.set_focus(a);
        let _c = l.insert_window(); // new tiled column where b used to be
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720))); // unmoved
    }

    #[test]
    fn move_floating_steps_the_focused_float() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating();
        l.move_window_dir(Dir::Left); // floats move by steps, not tree ops
        l.move_window_dir(Dir::Down);
        assert_eq!(l.rect_of(b), Some(Rect::new(590, 50, 640, 720)));
    }

    #[test]
    fn retile_lands_at_the_plane_position() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b]
        l.toggle_floating(); // b floats at x=640
        for _ in 0..14 {
            l.move_window_dir(Dir::Left); // 14*50 = 700 left -> center x ≈ 280
        }
        l.toggle_floating(); // re-tiles LEFT of a (center in a's half)
        assert!(!l.is_floating(b));
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 640); // b's width became its column width
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn closing_a_float_removes_it() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating();
        l.remove_window(b);
        assert!(l.placements().iter().all(|(w, _)| *w != b));
        assert_eq!(l.focused(), Some(a));
    }

    #[test]
    fn focus_dir_is_a_noop_on_floats() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating();
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(b)); // M2e: click to leave a float
    }

    #[test]
    fn id_base_zero_reproduces_todays_sequence() {
        let mut l = Layout::new(Size { w: 1280, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window();
        assert_eq!(a.raw(), 0);
        assert_eq!(b.raw(), 1);
    }

    #[test]
    fn distinct_bases_give_disjoint_ids() {
        let mut p0 = Layout::with_id_base(Size { w: 1280, h: 800 }, 0);
        let mut p1 = Layout::with_id_base(Size { w: 1280, h: 800 }, 1 << 40);
        let a = p0.insert_window();
        let b = p1.insert_window();
        assert_eq!(a.raw(), 0);
        assert_eq!(b.raw(), 1 << 40);
        assert_ne!(a, b);
    }

    #[test]
    fn adopt_window_inserts_a_foreign_id_as_a_new_column() {
        let mut target = Layout::with_id_base(Size { w: 1280, h: 800 }, 1 << 40);
        let _local = target.insert_window(); // id = 1<<40, occupies col 0
        let foreign = WindowId::test(0); // came from plane 0
        target.adopt_window(foreign);
        // foreign is focused and placed in its own column to the right
        assert_eq!(target.focused(), Some(foreign));
        assert!(target.rect_of(foreign).is_some());
        // adopting does not perturb the local id counter
        let next = target.insert_window();
        assert_eq!(next.raw(), (1 << 40) + 1);
    }

    #[test]
    fn add_float_inserts_a_foreign_id_as_a_focused_float() {
        let mut l = Layout::with_id_base(Size { w: 1280, h: 800 }, 1 << 40);
        let _local = l.insert_window(); // id 1<<40, tiled
        let foreign = WindowId::test(7); // from another plane
        l.add_float(foreign, Rect::new(100, 100, 640, 400));
        assert!(l.is_floating(foreign));
        assert_eq!(l.rect_of(foreign), Some(Rect::new(100, 100, 640, 400)));
        assert_eq!(l.focused(), Some(foreign));
        // does not perturb the local id counter
        assert_eq!(l.insert_window().raw(), (1 << 40) + 1);
        // remove_window drops the float again
        l.remove_window(foreign);
        assert!(!l.is_floating(foreign));
    }

    #[test]
    fn insert_float_mints_a_new_focused_float_at_rect() {
        let mut l = layout(); // 1280x720, id base 0
        let a = l.insert_window(); // id 0, tiled
        let f = l.insert_float(Rect::new(100, 80, 480, 270));
        assert_ne!(f, a);
        assert!(l.is_floating(f));
        assert_eq!(l.rect_of(f), Some(Rect::new(100, 80, 480, 270)));
        assert_eq!(l.focused(), Some(f));
        // the float consumed an id slot from the shared counter
        let c = l.insert_window();
        assert!(c.raw() > f.raw());
        // remove drops the float again
        l.remove_window(f);
        assert!(!l.is_floating(f));
    }

    #[test]
    fn move_down_new_row_keeps_horizontal_offset() {
        let mut l = layout();
        let _a = l.insert_window(); // col 0
        let _b = l.insert_window(); // col 1
        let c = l.insert_window(); // col 2, focused
        let c_left = l.rect_of(c).unwrap().x; // 1280 (two 640 columns to the left)
        assert!(c_left > 0, "C is not the leftmost column");
        l.move_window_dir(Dir::Down);
        let rc = l.rect_of(c).unwrap();
        assert_eq!(rc.x, c_left, "C drops STRAIGHT down, not to x=0");
        assert!(rc.y > 0, "C is in a lower row");
        assert_eq!(l.rows.len(), 2, "a new row was created");
        assert_eq!(l.rows[1].x_offset, c_left, "the new row carries C's left edge");
    }

    #[test]
    fn move_up_new_top_row_keeps_horizontal_offset() {
        let mut l = layout();
        let _a = l.insert_window(); // col 0
        let _b = l.insert_window(); // col 1
        let c = l.insert_window(); // col 2, focused
        let c_left = l.rect_of(c).unwrap().x;
        l.move_window_dir(Dir::Up);
        let rc = l.rect_of(c).unwrap();
        assert_eq!(rc.x, c_left, "C rises STRAIGHT up, not to x=0");
        assert_eq!(rc.y, 0, "C is in the new top row");
    }

    #[test]
    fn move_up_re_merges_an_offset_row_into_the_row_above() {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window();
        let c = l.insert_window(); // A B C, focus C
        l.move_window_dir(Dir::Down); // C -> offset row 1
        assert_eq!(l.rows.len(), 2);
        l.move_window_dir(Dir::Up); // C re-merges into the row above
        assert_eq!(l.rows.len(), 1, "the emptied offset row collapsed");
        assert_eq!(l.rect_of(c).unwrap().y, 0, "C is back in the single row");
    }

    #[test]
    fn focused_is_tabbed_reflects_the_focused_cell() {
        let mut l = layout();
        assert!(!l.focused_is_tabbed()); // nothing focused
        let _a = l.insert_window();
        assert!(!l.focused_is_tabbed()); // single tiled window
        let _b = l.insert_window_below(); // column [a, b], focus b
        assert!(!l.focused_is_tabbed()); // a plain stack is not tabbed
        l.toggle_tabbed(); // collapse the column into Tabs{a, b}
        assert!(l.focused_is_tabbed());
        // a focused FLOAT is not in the tiled tree → not tabbed
        let _float = l.insert_float(Rect::new(10, 10, 100, 100));
        assert!(!l.focused_is_tabbed());
    }

    #[test]
    fn snap_slides_an_offset_row_under_adjacent_columns() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        let c = l.insert_window(); // row0: A B C, focus C
        l.move_window_dir(Dir::Down); // C -> offset row1 at C's old left (right of B)
        let ax = l.rect_of(a).unwrap().x; // 0
        let bx = l.rect_of(b).unwrap().x; // 640
                                          // reference row0 now = [A, B]; stops = [ax, bx]
        l.move_window_dir(Dir::Left); // snap under B
        assert_eq!(l.rect_of(c).unwrap().x, bx, "C snaps under B");
        l.move_window_dir(Dir::Left); // snap under A
        assert_eq!(l.rect_of(c).unwrap().x, ax, "C snaps under A");
        l.move_window_dir(Dir::Left); // clamped at the first column
        assert_eq!(l.rect_of(c).unwrap().x, ax, "C clamped under A");
        l.move_window_dir(Dir::Right); // back under B
        assert_eq!(l.rect_of(c).unwrap().x, bx, "C snaps back under B");
        l.move_window_dir(Dir::Right); // clamped at the last column
        assert_eq!(l.rect_of(c).unwrap().x, bx, "C clamped under B");
    }

    #[test]
    fn single_row_edge_move_is_still_a_noop() {
        // Guard: with no adjacent row to snap against, an edge move stays a no-op.
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window(); // [a][b], focus b
        l.move_window_dir(Dir::Left); // [b][a]
        l.move_window_dir(Dir::Left); // edge, no reference row -> no-op
        assert_eq!(l.rect_of(b).unwrap().x, 0);
    }

    /// Build row 0 = [a b c] and a second row holding two columns (push d then e
    /// down). Helper for the multi-column-second-row move/eject tests below.
    fn two_column_second_row() -> (Layout, WindowId, WindowId) {
        let mut l = layout();
        let _a = l.insert_window();
        let _b = l.insert_window();
        let _c = l.insert_window(); // row 0: a b c (stops 0, 640, 1280)
        let d = l.insert_window();
        let e = l.insert_window();
        l.set_focus(d);
        l.move_window_dir(Dir::Down); // row 1: [d]
        l.set_focus(e);
        l.move_window_dir(Dir::Down); // row 1: [d, e] — two columns
        assert_eq!(l.rows.len(), 2);
        assert_eq!(l.rows[1].columns.len(), 2, "second row has two columns");
        // Return the LEFT and RIGHT windows of the second row (column order vs
        // x is left-to-right; join order within the row is otherwise a non-goal).
        if l.rect_of(d).unwrap().x <= l.rect_of(e).unwrap().x {
            (l, d, e)
        } else {
            (l, e, d)
        }
    }

    #[test]
    fn move_slides_a_multi_column_second_row_as_a_unit() {
        // The reported bug: with two windows in a second row, moving an edge
        // window outward used to be a no-op (snap_row_offset bailed on
        // multi-column rows). It now slides the whole row under the reference
        // columns, the pair staying adjacent.
        let (mut l, left, right) = two_column_second_row();
        let gap = l.rect_of(right).unwrap().x - l.rect_of(left).unwrap().x;
        let y = l.rect_of(left).unwrap().y;
        l.set_focus(left);

        let before = l.rect_of(left).unwrap().x;
        l.move_window_dir(Dir::Left);
        let after = l.rect_of(left).unwrap().x;
        assert!(after < before, "the multi-column row slides left (was a no-op before)");
        assert_eq!(
            l.rect_of(right).unwrap().x - l.rect_of(left).unwrap().x,
            gap,
            "the two windows stay adjacent — the row slides as a unit"
        );
        assert_eq!(l.rect_of(left).unwrap().y, y, "still one row (no vertical change)");
        assert_eq!(l.rect_of(right).unwrap().y, y, "right window stays on the same row");

        // Slide to the left clamp: the left window lands under the first
        // reference column and goes no further (the row never slides off).
        l.move_window_dir(Dir::Left);
        l.move_window_dir(Dir::Left);
        l.move_window_dir(Dir::Left);
        assert_eq!(l.rect_of(left).unwrap().x, 0, "clamped under the first column");
        assert_eq!(l.rect_of(right).unwrap().x, 640, "right still adjacent, under the 2nd column");

        // Now slide the other way via the RIGHT edge window: it reaches the last
        // reference column and clamps there — the row can't slide off the right
        // (the analog of "F can't go past the last column").
        l.set_focus(right);
        l.move_window_dir(Dir::Right);
        assert_eq!(l.rect_of(right).unwrap().x, 1280, "right window slides under the last column");
        assert_eq!(l.rect_of(left).unwrap().x, 640, "left follows, still adjacent");
        l.move_window_dir(Dir::Right); // clamp
        assert_eq!(l.rect_of(right).unwrap().x, 1280, "clamped under the last column");
    }

    #[test]
    fn eject_pops_a_shared_second_row_window_into_its_own_row() {
        // The companion: `eject` (force) on an edge window of a shared second
        // row breaks it OUT into its own row (vs `move`, which slides the pair).
        let (mut l, left, right) = two_column_second_row();
        let left_x0 = l.rect_of(left).unwrap().x;
        let shared_y = l.rect_of(left).unwrap().y;
        l.set_focus(left);

        l.eject_dir(Dir::Left);

        assert_eq!(l.rows.len(), 3, "a new row was created for the ejected window");
        assert_ne!(
            l.rect_of(left).unwrap().y,
            l.rect_of(right).unwrap().y,
            "the ejected window is on its own row, not beside the other"
        );
        assert!(
            l.rect_of(right).unwrap().y > shared_y,
            "the other window dropped to its own row below"
        );
        assert!(
            l.rect_of(left).unwrap().x < left_x0,
            "the ejected window snapped toward the press direction (left)"
        );
    }

    #[test]
    fn eject_on_a_single_row_pair_still_swaps() {
        // Guard: the break-out only applies to a shared SECONDARY row. A plain
        // single-row [a b] keeps the old eject-is-a-move (swap) behaviour.
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b], focus b
        l.eject_dir(Dir::Left); // single row -> swap, not break-out
        assert_eq!(l.rows.len(), 1, "no new row on a single-row eject");
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 640);
    }

    #[test]
    fn focus_row_first_and_last_jump_to_row_edges() {
        let mut l = layout();
        let a = l.insert_window();
        let _b = l.insert_window();
        let c = l.insert_window(); // A B C, focus C
        l.focus_row_first();
        assert_eq!(l.focused(), Some(a));
        l.focus_row_last();
        assert_eq!(l.focused(), Some(c));
    }
}
