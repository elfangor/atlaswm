//! On-screen text panels (FUNC-08 discoverability): the **which-key** panel
//! (a submap's binds while it is active, or the waiting prompt verb) and the
//! **cheatsheet** (the root bind table, `cheatsheet-toggle`). Drawn through the
//! label layer like the config-error banner: one rasterized badge per line,
//! laid out in columns that fit the screen.
//!
//! Pure here: the text of each panel and the column layout. The state side
//! (`AtlasState::overlay_badges`) rasterizes and positions them.

use crate::config::{Bind, Config};
use crate::input::PromptVerb;

/// The which-key lines for an active submap: a header, then `key  verb`.
pub fn which_key_lines(name: &str, binds: &[Bind]) -> Vec<String> {
    std::iter::once(format!("{name} (Escape exits)"))
        .chain(binds.iter().map(|b| format!("{}  {}", b.key, b.verb)))
        .collect()
}

/// The one-line panel for a prompt verb waiting for its name key.
pub fn prompt_line(verb: PromptVerb) -> String {
    let name = match verb {
        PromptVerb::MarkSet => "mark-set",
        PromptVerb::MarkJump => "mark-jump",
        PromptVerb::AnchorSet => "anchor-set",
        PromptVerb::AnchorJump => "anchor-jump",
    };
    format!("{name}: press a letter (Escape cancels)")
}

/// The cheatsheet lines: a header naming what `Mod` is, then every root bind.
pub fn cheatsheet_lines(cfg: &Config, session: bool) -> Vec<String> {
    let m = match cfg.resolved_mod_for(session) {
        crate::config::ModKey::Super => "Super",
        _ => "Alt",
    };
    std::iter::once(format!("atlaswm binds (Mod = {m}, Escape closes)"))
        .chain(cfg.binds.iter().map(|b| format!("{}  {}", b.key, b.verb)))
        .collect()
}

/// Lay lines of `sizes` (w, h) out top-to-bottom in columns no taller than
/// `max_h`, columns `gap` apart. Returns each line's offset from the block's
/// top-left and the block's (w, h).
pub fn column_layout(sizes: &[(i32, i32)], max_h: i32, gap: i32) -> (Vec<(i32, i32)>, (i32, i32)) {
    let mut pos = Vec::with_capacity(sizes.len());
    let (mut col_x, mut col_w, mut y, mut block_h) = (0, 0, 0, 0);
    for &(w, h) in sizes {
        if y > 0 && y + h > max_h {
            col_x += col_w + gap;
            col_w = 0;
            y = 0;
        }
        pos.push((col_x, y));
        y += h;
        col_w = col_w.max(w);
        block_h = block_h.max(y);
    }
    let block_w = if sizes.is_empty() { 0 } else { col_x + col_w };
    (pos, (block_w, block_h))
}

/// What a minimap rectangle draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniKind {
    Background,
    Window,
    Focused,
    Urgent,
    /// One edge of the viewport outline.
    View,
}

/// Lay out the minimap: the plane's windows and the current view (plane
/// coordinates) scaled into a `size` box. Returns box-local rectangles in
/// draw order (background first, view outline last).
pub fn minimap_rects(
    windows: &[(atlas_layout::Rect, MiniKind)],
    view: atlas_layout::Rect,
    size: (i32, i32),
) -> Vec<(atlas_layout::Rect, MiniKind)> {
    use atlas_layout::Rect;
    let mut out = vec![(Rect::new(0, 0, size.0, size.1), MiniKind::Background)];
    // Bounding box of everything drawn, in plane coordinates.
    let (mut x0, mut y0, mut x1, mut y1) = (view.x, view.y, view.x + view.w, view.y + view.h);
    for (r, _) in windows {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    }
    let scale =
        (size.0 as f64 / (x1 - x0).max(1) as f64).min(size.1 as f64 / (y1 - y0).max(1) as f64);
    let map = |r: Rect| {
        let x = ((r.x - x0) as f64 * scale) as i32;
        let y = ((r.y - y0) as f64 * scale) as i32;
        let w = ((r.w as f64 * scale) as i32).max(1);
        let h = ((r.h as f64 * scale) as i32).max(1);
        Rect::new(x, y, w, h)
    };
    out.extend(windows.iter().map(|(r, k)| (map(*r), *k)));
    let v = map(view);
    out.extend([
        (Rect::new(v.x, v.y, v.w, 1), MiniKind::View),
        (Rect::new(v.x, v.y + v.h - 1, v.w, 1), MiniKind::View),
        (Rect::new(v.x, v.y, 1, v.h), MiniKind::View),
        (Rect::new(v.x + v.w - 1, v.y, 1, v.h), MiniKind::View),
    ]);
    out
}

/// How many windows sit wholly off-screen in each direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EdgeCounts {
    pub left: usize,
    pub right: usize,
    pub up: usize,
    pub down: usize,
}

/// Count the windows wholly outside `view`, by the side they are on
/// (horizontal first). Partly visible windows don't count.
pub fn edge_counts(windows: &[atlas_layout::Rect], view: atlas_layout::Rect) -> EdgeCounts {
    let mut c = EdgeCounts::default();
    for r in windows {
        if r.x + r.w <= view.x {
            c.left += 1;
        } else if r.x >= view.x + view.w {
            c.right += 1;
        } else if r.y + r.h <= view.y {
            c.up += 1;
        } else if r.y >= view.y + view.h {
            c.down += 1;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    use atlas_layout::Rect;

    #[test]
    fn minimap_fits_windows_and_view_into_the_box() {
        let wins = [
            (Rect::new(0, 0, 1000, 500), MiniKind::Focused),
            (Rect::new(1000, 0, 1000, 500), MiniKind::Window),
        ];
        let view = Rect::new(0, 0, 1000, 500);
        let rects = minimap_rects(&wins, view, (200, 100));
        // background first, covering the whole box
        assert_eq!(rects[0], (Rect::new(0, 0, 200, 100), MiniKind::Background));
        // 2000x500 plane into 200x100: scale 0.1, so windows are 100x50
        assert!(rects.contains(&(Rect::new(0, 0, 100, 50), MiniKind::Focused)));
        assert!(rects.contains(&(Rect::new(100, 0, 100, 50), MiniKind::Window)));
        // the view outline is four thin edges
        assert_eq!(rects.iter().filter(|(_, k)| *k == MiniKind::View).count(), 4);
    }

    #[test]
    fn tiny_windows_stay_visible_in_the_minimap() {
        let wins = [
            (Rect::new(0, 0, 10, 10), MiniKind::Window),
            (Rect::new(100_000, 0, 10, 10), MiniKind::Window),
        ];
        let rects = minimap_rects(&wins, Rect::new(0, 0, 1000, 500), (200, 100));
        assert!(rects
            .iter()
            .filter(|(_, k)| *k == MiniKind::Window)
            .all(|(r, _)| r.w >= 1 && r.h >= 1));
    }

    #[test]
    fn edge_counts_tally_off_screen_windows_by_direction() {
        let view = Rect::new(0, 0, 1000, 500);
        let wins = [
            Rect::new(-500, 0, 400, 400),   // left
            Rect::new(1200, 0, 400, 400),   // right
            Rect::new(1200, 100, 400, 400), // right
            Rect::new(200, -800, 400, 400), // up
            Rect::new(200, 600, 400, 400),  // down
            Rect::new(900, 400, 400, 400),  // partly visible: not counted
        ];
        assert_eq!(edge_counts(&wins, view), EdgeCounts { left: 1, right: 2, up: 1, down: 1 });
    }

    fn binds(cfg: &str) -> Config {
        Config::parse(cfg).unwrap()
    }

    #[test]
    fn which_key_lists_the_submap_binds_as_written() {
        let c = binds(r#"submaps { demo { "h" "window-width:shrink"; "Escape" "submap-exit" } }"#);
        let lines = which_key_lines("demo", &c.submap("demo").unwrap().binds);
        assert_eq!(lines[0], "demo (Escape exits)");
        assert!(lines.contains(&"h  window-width:shrink".to_string()));
        assert!(lines.contains(&"Escape  submap-exit".to_string()));
    }

    #[test]
    fn prompt_line_says_what_is_awaited() {
        assert_eq!(prompt_line(PromptVerb::MarkSet), "mark-set: press a letter (Escape cancels)");
        assert_eq!(
            prompt_line(PromptVerb::AnchorJump),
            "anchor-jump: press a letter (Escape cancels)"
        );
    }

    #[test]
    fn cheatsheet_names_mod_then_lists_root_binds() {
        let c = binds(r#"mod "super"; binds { "Mod+x" "plane-switch:2" }"#);
        let lines = cheatsheet_lines(&c, true);
        assert_eq!(lines[0], "atlaswm binds (Mod = Super, Escape closes)");
        assert!(lines.contains(&"Mod+x  plane-switch:2".to_string()));
        assert_eq!(
            cheatsheet_lines(&Config::default(), false)[0],
            "atlaswm binds (Mod = Alt, Escape closes)"
        );
    }

    #[test]
    fn lines_wrap_into_columns_that_fit() {
        // four 10-px lines, max height 25 px: two per column
        let (pos, size) = column_layout(&[(30, 10), (50, 10), (20, 10), (40, 10)], 25, 8);
        assert_eq!(pos, vec![(0, 0), (0, 10), (58, 0), (58, 10)]);
        assert_eq!(size, (58 + 40, 20));
    }

    #[test]
    fn one_column_when_it_fits_and_empty_is_empty() {
        let (pos, size) = column_layout(&[(30, 10), (50, 10)], 100, 8);
        assert_eq!(pos, vec![(0, 0), (0, 10)]);
        assert_eq!(size, (50, 20));
        assert_eq!(column_layout(&[], 100, 8), (vec![], (0, 0)));
    }
}
