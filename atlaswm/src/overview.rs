//! Global overview geometry: lay the plane pool out as a grid of scaled
//! mini-canvases, and invert a screen point back to a plane + plane
//! coordinate (click-to-jump). Pure — shared by the render path
//! (winit.rs) and input (input.rs).

use atlas_layout::{Dir, Point, Rect, Size, WindowId};

use crate::state::PlaneId;

/// Gap inside each grid cell (output px).
const CELL_GAP: i32 = 12;
/// Fallback content box for an empty plane (plane px).
const EMPTY_BBOX: Size = Size { w: 1280, h: 800 };

/// One plane's slot in the overview grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverviewCell {
    pub plane: PlaneId,
    /// Outer cell rect in OUTPUT coords.
    pub cell: Rect,
    /// The plane's content bounding box (PLANE coords) shown in the cell.
    pub bbox: Rect,
    /// Scale from plane px to output px (<= 1).
    pub scale: f32,
    /// OUTPUT coord where `bbox`'s top-left maps (scaled content origin).
    pub content_origin: Point,
}

/// Bounding box of a plane's placements (+ no margin here; the cell gap
/// provides spacing). Empty plane → a default box at the origin.
pub fn plane_bbox(placements: &[(WindowId, Rect)]) -> Rect {
    let Some((_, first)) = placements.first() else {
        return Rect::new(0, 0, EMPTY_BBOX.w, EMPTY_BBOX.h);
    };
    let mut x0 = first.x;
    let mut y0 = first.y;
    let mut x1 = first.x + first.w;
    let mut y1 = first.y + first.h;
    for (_, r) in placements {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    }
    Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Grid layout for `planes` (in pool order) on an `output`-sized screen.
///
/// Pure LOGICAL-space math throughout: `output` is the output's LOGICAL size
/// (`AtlasState::output_size`), and every `OverviewCell` field it returns
/// (`cell`, `bbox`, `content_origin`) is a LOGICAL coordinate — this module
/// never sees the output scale. Render sites (winit.rs / backend/drm/mod.rs)
/// convert a cell's positions to PHYSICAL via `crate::render::logical_to_physical`
/// at the point they're handed to the renderer; input sites (input.rs) hit-test
/// directly in logical space against the (also logical) pointer position. Kept
/// this way deliberately — the "logical-canonical, scale applied only at the
/// render boundary" split documented in
/// `docs/superpowers/specs/2026-07-02-output-scale-design.md`.
pub fn overview_grid(
    planes: &[(PlaneId, Vec<(WindowId, Rect)>)],
    output: Size,
) -> Vec<OverviewCell> {
    let n = planes.len();
    if n == 0 {
        return Vec::new();
    }
    let cols = (n as f64).sqrt().ceil() as i32;
    let rows = ((n as i32) + cols - 1) / cols;
    let cell_w = (output.w / cols).max(1);
    let cell_h = (output.h / rows).max(1);
    planes
        .iter()
        .enumerate()
        .map(|(i, (pid, placements))| {
            let gx = (i as i32) % cols;
            let gy = (i as i32) / cols;
            let cell = Rect::new(gx * cell_w, gy * cell_h, cell_w, cell_h);
            let inner_w = (cell_w - 2 * CELL_GAP).max(1);
            let inner_h = (cell_h - 2 * CELL_GAP).max(1);
            let bbox = plane_bbox(placements);
            let scale =
                (inner_w as f32 / bbox.w as f32).min(inner_h as f32 / bbox.h as f32).min(1.0);
            let content_w = (bbox.w as f32 * scale) as i32;
            let content_h = (bbox.h as f32 * scale) as i32;
            let content_origin = Point {
                x: cell.x + CELL_GAP + (inner_w - content_w) / 2,
                y: cell.y + CELL_GAP + (inner_h - content_h) / 2,
            };
            OverviewCell { plane: *pid, cell, bbox, scale, content_origin }
        })
        .collect()
}

/// Invert a screen point to its (plane, plane-coordinate). None if the
/// point is outside every cell.
pub fn overview_hit(grid: &[OverviewCell], screen: Point) -> Option<(PlaneId, Point)> {
    grid.iter().find_map(|c| {
        let in_cell = screen.x >= c.cell.x
            && screen.x < c.cell.x + c.cell.w
            && screen.y >= c.cell.y
            && screen.y < c.cell.y + c.cell.h;
        if !in_cell {
            return None;
        }
        let lx = ((screen.x - c.content_origin.x) as f32 / c.scale) as i32;
        let ly = ((screen.y - c.content_origin.y) as f32 / c.scale) as i32;
        Some((c.plane, Point { x: c.bbox.x + lx, y: c.bbox.y + ly }))
    })
}

/// Screen point (overview coords) where a window's centre is drawn in the
/// grid — for placing a jump-to-window label badge. `plane`/`rect` are the
/// window's home plane and its placement (plane coords). None if that plane
/// has no cell. Forward of `overview_hit`: screen = origin + (plane - bbox)·s.
pub fn overview_label_pos(grid: &[OverviewCell], plane: PlaneId, rect: Rect) -> Option<Point> {
    let c = grid.iter().find(|c| c.plane == plane)?;
    let s = c.scale.min(1.0);
    let cx = rect.x + rect.w / 2;
    let cy = rect.y + rect.h / 2;
    Some(Point {
        x: c.content_origin.x + ((cx - c.bbox.x) as f32 * s) as i32,
        y: c.content_origin.y + ((cy - c.bbox.y) as f32 * s) as i32,
    })
}

/// The normal-view `(pan, zoom)` that reproduces how this cell's plane is
/// drawn in the overview, given the active output's `content_offset`
/// (`usable.loc`). Used to seed a jump-OUT-of-overview glide so the plane
/// appears to zoom up out of the cell it sat in, rather than from the
/// persisted zoom. Inverts the cell's forward map
/// `screen = content_origin + (q - bbox.origin)·scale` against the normal-view
/// map `screen = (q - pan)·zoom + content_offset`:
///   zoom = scale,  pan = bbox.origin - (content_origin - content_offset)/scale
/// (the `content_offset` cancels in the round-trip — the overview renders at
/// the screen origin, the normal view inset by the bar, and `pan` absorbs the
/// difference). `scale` is floored so a degenerate cell can't divide by zero.
pub fn overview_start_view(cell: &OverviewCell, content_offset: Point) -> (Point, f32) {
    let s = cell.scale.max(1e-4);
    let pan = Point {
        x: cell.bbox.x - ((cell.content_origin.x - content_offset.x) as f32 / s) as i32,
        y: cell.bbox.y - ((cell.content_origin.y - content_offset.y) as f32 / s) as i32,
    };
    (pan, cell.scale)
}

/// The plane spatially nearest `current` in direction `dir` within the grid —
/// its cell centre must be in the directional half-plane; nearest by
/// primary-axis distance plus an off-axis penalty (so a same-row/column
/// neighbour wins over a diagonal one). None if nothing lies that way.
pub fn overview_neighbor(grid: &[OverviewCell], current: PlaneId, dir: Dir) -> Option<PlaneId> {
    let cur = grid.iter().find(|c| c.plane == current)?;
    let ccx = cur.cell.x + cur.cell.w / 2;
    let ccy = cur.cell.y + cur.cell.h / 2;
    grid.iter()
        .filter(|c| c.plane != current)
        .filter_map(|c| {
            let dx = (c.cell.x + c.cell.w / 2) - ccx;
            let dy = (c.cell.y + c.cell.h / 2) - ccy;
            let aligned = match dir {
                Dir::Left => dx < 0,
                Dir::Right => dx > 0,
                Dir::Up => dy < 0,
                Dir::Down => dy > 0,
            };
            if !aligned {
                return None;
            }
            let score = match dir {
                Dir::Left | Dir::Right => dx.abs() + 2 * dy.abs(),
                Dir::Up | Dir::Down => dy.abs() + 2 * dx.abs(),
            };
            Some((score, c.plane))
        })
        .min_by_key(|(s, _)| *s)
        .map(|(_, p)| p)
}

/// What a release in overview should do, given the press hit and the
/// release point/hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragOutcome {
    /// Move the dragged window to this plane.
    Move(PlaneId),
    /// Treat as a click: jump to the pressed plane/window.
    Jump,
    /// Do nothing (drag within a cell, or off-grid).
    Cancel,
}

/// `has_window`: a window was under the press. `from_plane`: where it was.
/// `start`/`end`: raw screen press/release points. `release_hit`: the
/// (plane, _) under the release, if any. `threshold`: px to count as moved.
pub fn drag_outcome(
    has_window: bool,
    from_plane: PlaneId,
    start: Point,
    end: Point,
    release_hit: Option<(PlaneId, Point)>,
    threshold: i32,
) -> DragOutcome {
    let moved = (start.x - end.x).abs() > threshold || (start.y - end.y).abs() > threshold;
    if !moved {
        return DragOutcome::Jump;
    }
    if has_window {
        if let Some((to, _)) = release_hit {
            if to != from_plane {
                return DragOutcome::Move(to);
            }
        }
    }
    DragOutcome::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_layout::Layout;

    fn pid(n: u64) -> PlaneId {
        PlaneId(n)
    }

    /// Mint `n` distinct `WindowId`s. `WindowId::test` is `pub(crate)` in
    /// atlas-layout and thus invisible from atlaswm, so — matching the
    /// `gather.rs`/`tags.rs` test pattern — we allocate them from a real
    /// `Layout`: each `insert_window()` yields a fresh monotonic id.
    fn wids(n: usize) -> Vec<WindowId> {
        let mut l = Layout::new(Size { w: 1280, h: 800 });
        (0..n).map(|_| l.insert_window()).collect()
    }

    #[test]
    fn bbox_unions_placements_and_defaults_when_empty() {
        let ids = wids(2);
        let p = vec![(ids[0], Rect::new(0, 0, 640, 800)), (ids[1], Rect::new(640, 0, 640, 800))];
        assert_eq!(plane_bbox(&p), Rect::new(0, 0, 1280, 800));
        assert_eq!(plane_bbox(&[]), Rect::new(0, 0, 1280, 800));
    }

    #[test]
    fn label_pos_lands_in_cell_and_roundtrips_via_hit() {
        let output = Size { w: 1920, h: 1080 };
        let ids = wids(2);
        let planes: Vec<(PlaneId, Vec<(WindowId, Rect)>)> = vec![
            (pid(0), vec![(ids[0], Rect::new(0, 0, 1280, 800))]),
            (pid(1), vec![(ids[1], Rect::new(0, 0, 1280, 800))]),
        ];
        let g = overview_grid(&planes, output);
        let rect = Rect::new(0, 0, 1280, 800);
        let pos = overview_label_pos(&g, pid(1), rect).expect("plane 1 has a cell");
        // The badge point is inside plane 1's cell...
        let cell = g.iter().find(|c| c.plane == pid(1)).unwrap().cell;
        assert!(pos.x >= cell.x && pos.x < cell.x + cell.w);
        assert!(pos.y >= cell.y && pos.y < cell.y + cell.h);
        // ...and inverts (via overview_hit) back to ~the window centre (640,400),
        // within the scale's rounding.
        let (hp, hc) = overview_hit(&g, pos).expect("hits a cell");
        assert_eq!(hp, pid(1));
        let s = g.iter().find(|c| c.plane == pid(1)).unwrap().scale.max(1e-3);
        let tol = (2.0 / s) as i32 + 2;
        assert!((hc.x - 640).abs() <= tol, "x {} ~ 640 (tol {tol})", hc.x);
        assert!((hc.y - 400).abs() <= tol, "y {} ~ 400 (tol {tol})", hc.y);
        // Unknown plane → None.
        assert_eq!(overview_label_pos(&g, pid(99), rect), None);
    }

    #[test]
    fn start_view_reproduces_the_overview_screen_position() {
        let output = Size { w: 1920, h: 1080 };
        let ids = wids(1);
        let wrect = Rect::new(100, 50, 1280, 800);
        let planes = vec![(pid(0), vec![(ids[0], wrect)])];
        let g = overview_grid(&planes, output);
        let c = g[0];
        let center = Point { x: wrect.x + wrect.w / 2, y: wrect.y + wrect.h / 2 };
        let overview_screen = overview_label_pos(&g, pid(0), wrect).unwrap();
        // For ANY content offset, rendering the window centre normally at the
        // derived (pan, zoom) — screen = (q - pan)·zoom + offset — must land
        // where the overview drew it (the offset cancels). Within rounding.
        for off in [Point { x: 0, y: 0 }, Point { x: 24, y: 40 }] {
            let (pan, zoom) = overview_start_view(&c, off);
            assert!((zoom - c.scale).abs() < 1e-6, "zoom matches the cell scale");
            let nx = ((center.x - pan.x) as f32 * zoom) as i32 + off.x;
            let ny = ((center.y - pan.y) as f32 * zoom) as i32 + off.y;
            assert!((nx - overview_screen.x).abs() <= 3, "x {nx} ~ {}", overview_screen.x);
            assert!((ny - overview_screen.y).abs() <= 3, "y {ny} ~ {}", overview_screen.y);
        }
    }

    #[test]
    fn neighbor_moves_in_the_pressed_direction() {
        let output = Size { w: 1920, h: 1080 };
        let ids = wids(4);
        let planes: Vec<(PlaneId, Vec<(WindowId, Rect)>)> =
            (0..4).map(|i| (pid(i as u64), vec![(ids[i], Rect::new(0, 0, 1280, 800))])).collect();
        let g = overview_grid(&planes, output); // 4 planes -> 2x2
        let cell = |p: PlaneId| g.iter().find(|c| c.plane == p).unwrap().cell;
        // Top-left plane (min y, then x) — don't assume which id lands there.
        let tl = g.iter().min_by_key(|c| (c.cell.y, c.cell.x)).unwrap().plane;
        let right = overview_neighbor(&g, tl, Dir::Right).expect("a plane to the right");
        assert!(cell(right).x > cell(tl).x);
        let down = overview_neighbor(&g, tl, Dir::Down).expect("a plane below");
        assert!(cell(down).y > cell(tl).y);
        // Nothing left of / above the top-left.
        assert_eq!(overview_neighbor(&g, tl, Dir::Left), None);
        assert_eq!(overview_neighbor(&g, tl, Dir::Up), None);
        // Right then Left returns to the top-left.
        assert_eq!(overview_neighbor(&g, right, Dir::Left), Some(tl));
    }

    #[test]
    fn grid_tiles_the_output_with_scales_at_most_one() {
        let output = Size { w: 1920, h: 1080 };
        let ids = wids(3);
        let planes: Vec<(PlaneId, Vec<(WindowId, Rect)>)> =
            (0..3).map(|i| (pid(i as u64), vec![(ids[i], Rect::new(0, 0, 1280, 800))])).collect();
        let g = overview_grid(&planes, output);
        assert_eq!(g.len(), 3);
        // 3 planes → cols=2, rows=2
        for c in &g {
            assert!(c.scale <= 1.0);
            assert!(c.cell.x >= 0 && c.cell.x + c.cell.w <= output.w + c.cell.w); // within grid
            assert!(c.content_origin.x >= c.cell.x && c.content_origin.y >= c.cell.y);
        }
    }

    #[test]
    fn drag_outcome_decides_click_move_cancel() {
        let from = PlaneId(0);
        let to = PlaneId(1);
        let p = |x, y| Point { x, y };
        // no movement → jump (click)
        assert_eq!(
            drag_outcome(true, from, p(100, 100), p(103, 102), Some((to, p(0, 0))), 10),
            DragOutcome::Jump
        );
        // moved to a different plane's cell with a window → move
        assert_eq!(
            drag_outcome(true, from, p(100, 100), p(800, 100), Some((to, p(0, 0))), 10),
            DragOutcome::Move(to)
        );
        // moved within the same plane → cancel
        assert_eq!(
            drag_outcome(true, from, p(100, 100), p(800, 100), Some((from, p(0, 0))), 10),
            DragOutcome::Cancel
        );
        // moved with no window under the press → cancel
        assert_eq!(
            drag_outcome(false, from, p(100, 100), p(800, 100), Some((to, p(0, 0))), 10),
            DragOutcome::Cancel
        );
        // moved off all cells → cancel
        assert_eq!(
            drag_outcome(true, from, p(100, 100), p(800, 100), None, 10),
            DragOutcome::Cancel
        );
    }

    #[test]
    fn hit_inverts_content_origin_and_center() {
        let output = Size { w: 1920, h: 1080 };
        let ids = wids(1);
        let planes = vec![(pid(0), vec![(ids[0], Rect::new(100, 50, 1280, 800))])];
        let g = overview_grid(&planes, output);
        let c = g[0];
        // a click AT the content origin maps to the bbox top-left
        let (p, coord) = overview_hit(&g, c.content_origin).unwrap();
        assert_eq!(p, pid(0));
        assert_eq!(coord, Point { x: c.bbox.x, y: c.bbox.y });
        // a click outside any cell → None
        assert!(overview_hit(&g, Point { x: output.w + 10, y: 0 }).is_none());
    }
}
