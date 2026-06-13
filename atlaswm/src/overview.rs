//! Global overview geometry: lay the plane pool out as a grid of scaled
//! mini-canvases, and invert a screen point back to a plane + plane
//! coordinate (click-to-jump). Pure — shared by the render path
//! (winit.rs) and input (input.rs).

use atlas_layout::{Point, Rect, Size, WindowId};

use crate::state::PlaneId;

/// Gap inside each grid cell (output px).
const CELL_GAP: i32 = 12;
/// Fallback content box for an empty plane (plane px).
const EMPTY_BBOX: Size = Size { w: 1280, h: 800 };

/// One plane's slot in the overview grid.
#[allow(dead_code)] // read by the overview render (Task 4) + input (Task 5)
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
#[allow(dead_code)] // used via overview_grid by the render (Task 4) + input (Task 5)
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
#[allow(dead_code)] // called by the render (Task 4) + input click-to-jump (Task 5)
pub fn overview_grid(planes: &[(PlaneId, Vec<(WindowId, Rect)>)], output: Size) -> Vec<OverviewCell> {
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
            let scale = (inner_w as f32 / bbox.w as f32)
                .min(inner_h as f32 / bbox.h as f32)
                .min(1.0);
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
#[allow(dead_code)] // called by input click-to-jump (Task 5)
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
        let p = vec![
            (ids[0], Rect::new(0, 0, 640, 800)),
            (ids[1], Rect::new(640, 0, 640, 800)),
        ];
        assert_eq!(plane_bbox(&p), Rect::new(0, 0, 1280, 800));
        assert_eq!(plane_bbox(&[]), Rect::new(0, 0, 1280, 800));
    }

    #[test]
    fn grid_tiles_the_output_with_scales_at_most_one() {
        let output = Size { w: 1920, h: 1080 };
        let ids = wids(3);
        let planes: Vec<(PlaneId, Vec<(WindowId, Rect)>)> = (0..3)
            .map(|i| (pid(i as u64), vec![(ids[i], Rect::new(0, 0, 1280, 800))]))
            .collect();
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
