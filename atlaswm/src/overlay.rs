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

#[cfg(test)]
mod tests {
    use super::*;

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
