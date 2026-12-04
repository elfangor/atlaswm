//! On-screen help panels (FUNC-08 discoverability), all shown on demand:
//! - **submap help**: a submap's keys, toggled by `help-toggle` (F1) while
//!   the submap is active;
//! - **cheatsheet**: the root bind table, `help-toggle` (Mod+F1) at root;
//! - **prompt**: the one-line "press a letter" hint of a waiting prompt verb.
//!
//! Each panel is one box: a title, then `key  action` rows with the keys
//! right-aligned against their actions, wrapped into columns that fit the
//! screen. Pure here: the panel text and its layout. The state side
//! (`AtlasState::overlay_badges`) rasterizes it (`FontRenderer::render_panel`)
//! and positions it.

use crate::config::{Bind, Config};
use crate::input::PromptVerb;

/// One on-screen panel: a title line, then `(key, action)` rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    pub title: String,
    pub rows: Vec<(String, String)>,
}

/// The verb that shows/hides a panel; its own rows are left out of a submap
/// panel (the title names its key instead).
const HELP_VERB: &str = "help-toggle";

/// An action text longer than this many chars is cut with an ellipsis, so
/// one long `spawn:` command can't stretch the whole panel.
const MAX_TEXT_CHARS: usize = 40;

/// `s`, cut to [`MAX_TEXT_CHARS`] with a trailing ellipsis.
pub fn clip(s: &str) -> String {
    if s.chars().count() <= MAX_TEXT_CHARS {
        return s.to_string();
    }
    let mut out: String = s.chars().take(MAX_TEXT_CHARS - 1).collect();
    out.push('…');
    out
}

/// The binds as `(key, verb)` rows, one per key as written: a later bind for
/// the same key replaces the earlier one (lookup is last-match-wins), in the
/// earlier one's place so defaults keep their grouping.
fn effective_rows(binds: &[Bind]) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    for b in binds {
        match rows.iter_mut().find(|(k, _)| *k == b.key) {
            Some(row) => row.1 = clip(&b.verb),
            None => rows.push((b.key.clone(), clip(&b.verb))),
        }
    }
    rows
}

/// The key bound to `help-toggle` among `binds`, if any (the last one wins).
fn help_key(binds: &[Bind]) -> Option<&str> {
    binds.iter().rev().find(|b| b.verb == HELP_VERB).map(|b| b.key.as_str())
}

/// The help panel for an active submap. Its Escape and help rows are left
/// out: the title says them (Escape always exits a submap).
pub fn submap_panel(name: &str, binds: &[Bind]) -> Panel {
    let title = match help_key(binds) {
        Some(key) => format!("{name}  ·  {key} hides  ·  Escape exits"),
        None => format!("{name}  ·  Escape exits"),
    };
    let rows = effective_rows(binds)
        .into_iter()
        .filter(|(k, v)| k != "Escape" && v != HELP_VERB)
        .collect();
    Panel { title, rows }
}

/// The title-only panel for a prompt verb waiting for its name key.
pub fn prompt_panel(verb: PromptVerb) -> Panel {
    let name = match verb {
        PromptVerb::MarkSet => "mark-set",
        PromptVerb::MarkJump => "mark-jump",
        PromptVerb::AnchorSet => "anchor-set",
        PromptVerb::AnchorJump => "anchor-jump",
    };
    Panel { title: format!("{name}: press a letter  ·  Escape cancels"), rows: Vec::new() }
}

/// The cheatsheet: a title naming what `Mod` is, then every root bind.
pub fn cheatsheet_panel(cfg: &Config, session: bool) -> Panel {
    let m = match cfg.resolved_mod_for(session) {
        crate::config::ModKey::Super => "Super",
        _ => "Alt",
    };
    Panel {
        title: format!("atlaswm binds  ·  Mod = {m}  ·  Escape closes"),
        rows: effective_rows(&cfg.binds),
    }
}

/// What a laid-out string is, for its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Title,
    Key,
    Text,
}

/// A panel's colours (straight-alpha RGBA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelColors {
    pub bg: [u8; 4],
    pub accent: [u8; 4],
    pub text: [u8; 4],
}

impl PanelColors {
    /// The colour for a laid-out string: title and keys in the accent.
    pub fn ink(&self, ink: Ink) -> [u8; 4] {
        match ink {
            Ink::Title | Ink::Key => self.accent,
            Ink::Text => self.text,
        }
    }
}

/// Panel colours from the two label colours, so a themed config stays
/// coherent: the box is the label text colour, nearly opaque; the accent is
/// the label chip colour; action text is the accent pulled most of the way
/// toward white or black, whichever reads on the box.
pub fn panel_colors(label_fg: [u8; 4], label_bg: [u8; 4]) -> PanelColors {
    let luma = |c: [u8; 4]| 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
    let toward = if luma(label_fg) < 128.0 { 255.0 } else { 0.0 };
    let mix = |v: u8| (v as f32 + (toward - v as f32) * 0.7).round() as u8;
    PanelColors {
        bg: [label_fg[0], label_fg[1], label_fg[2], 235],
        accent: [label_bg[0], label_bg[1], label_bg[2], 255],
        text: [mix(label_bg[0]), mix(label_bg[1]), mix(label_bg[2]), 255],
    }
}

/// A laid-out panel: each string with its line box's top-left (panel-local
/// px) and ink, plus the panel's size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelLayout {
    pub items: Vec<(String, (i32, i32), Ink)>,
    pub size: (i32, i32),
}

/// Lay `panel` out with lines `line_h` px tall, no taller than `max_h` in
/// total: the title on top, then the rows in columns, each column's keys
/// right-aligned against its left-aligned actions. `measure` is a string's
/// width in px. Spacing scales with `line_h`.
pub fn layout_panel(
    panel: &Panel,
    measure: impl Fn(&str) -> i32,
    line_h: i32,
    max_h: i32,
) -> PanelLayout {
    let pad = line_h * 2 / 3;
    let key_gap = line_h;
    let col_gap = line_h * 2;
    let rows_top = pad + line_h + if panel.rows.is_empty() { 0 } else { line_h / 2 };
    let per_col = ((max_h - rows_top - pad) / line_h.max(1)).max(1) as usize;

    let mut items = vec![(panel.title.clone(), (pad, pad), Ink::Title)];
    let mut right = pad + measure(&panel.title);
    let mut col_x = pad;
    for col in panel.rows.chunks(per_col) {
        let key_w = col.iter().map(|(k, _)| measure(k)).max().unwrap_or(0);
        let text_x = col_x + key_w + key_gap;
        let mut col_right = text_x;
        for (i, (key, text)) in col.iter().enumerate() {
            let y = rows_top + i as i32 * line_h;
            items.push((key.clone(), (col_x + key_w - measure(key), y), Ink::Key));
            items.push((text.clone(), (text_x, y), Ink::Text));
            col_right = col_right.max(text_x + measure(text));
        }
        right = right.max(col_right);
        col_x = col_right + col_gap;
    }
    let rows_shown = panel.rows.len().min(per_col) as i32;
    let h = if panel.rows.is_empty() {
        pad + line_h + pad
    } else {
        rows_top + rows_shown * line_h + pad
    };
    PanelLayout { items, size: (right + pad, h) }
}

/// The smallest font size a panel shrinks to; below it, text stops being
/// readable, so a panel that still doesn't fit is cut at the screen edge.
pub const MIN_PANEL_PX: u32 = 10;

/// Lay `panel` out at the largest font size from `max_px` down to
/// [`MIN_PANEL_PX`] whose layout fits `max.0` wide (rows wrap to fit
/// `max.1` tall). `line_h(px)` and `measure(text, px)` come from the font.
/// Returns the layout and the size it chose.
pub fn fit_panel(
    panel: &Panel,
    max_px: u32,
    max: (i32, i32),
    line_h: impl Fn(u32) -> i32,
    measure: impl Fn(&str, u32) -> i32,
) -> (PanelLayout, u32) {
    let mut px = max_px.max(MIN_PANEL_PX);
    loop {
        let layout = layout_panel(panel, |s| measure(s, px), line_h(px), max.1);
        if layout.size.0 <= max.0 || px == MIN_PANEL_PX {
            return (layout, px);
        }
        px -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(s: &str) -> Config {
        Config::parse(s).unwrap()
    }

    /// 10 px per char: easy arithmetic.
    fn m(s: &str) -> i32 {
        s.chars().count() as i32 * 10
    }

    fn panel(title: &str, rows: &[(&str, &str)]) -> Panel {
        Panel {
            title: title.into(),
            rows: rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }

    #[test]
    fn submap_panel_names_its_help_key_and_drops_the_rows_the_title_says() {
        let c = cfg(r#"submaps { demo {
            "h" "window-width:shrink"; "F1" "help-toggle"; "Escape" "submap-exit"; "Return" "submap-exit"
        } }"#);
        let p = submap_panel("demo", &c.submap("demo").unwrap().binds);
        assert_eq!(p.title, "demo  ·  F1 hides  ·  Escape exits");
        assert_eq!(
            p.rows,
            vec![
                ("h".to_string(), "window-width:shrink".to_string()),
                ("Return".to_string(), "submap-exit".to_string()),
            ]
        );
        let bare = cfg(r#"submaps { bare { "h" "window-width:shrink" } }"#);
        assert_eq!(
            submap_panel("bare", &bare.submap("bare").unwrap().binds).title,
            "bare  ·  Escape exits"
        );
    }

    #[test]
    fn a_rebound_key_shows_once_with_its_last_action_in_its_first_place() {
        let c = cfg(
            r#"binds { "Mod+a" "window-close"; "Mod+b" "plane-next"; "Mod+a" "window-maximize" }"#,
        );
        let rows = effective_rows(&c.binds);
        let a = rows.iter().position(|(k, _)| k == "Mod+a").unwrap();
        let b = rows.iter().position(|(k, _)| k == "Mod+b").unwrap();
        assert!(a < b, "Mod+a keeps its first position");
        assert_eq!(rows.iter().filter(|(k, _)| k == "Mod+a").count(), 1);
        assert_eq!(rows[a].1, "window-maximize");
    }

    #[test]
    fn a_panel_too_wide_for_the_screen_shrinks_its_font_until_it_fits() {
        // half a px per char per px of font size; lines px tall
        let measure = |s: &str, px: u32| s.chars().count() as i32 * px as i32 / 2;
        let p = panel("title", &[("Mod+x", "a fairly long action text")]);
        let (wide, px) = fit_panel(&p, 20, (10_000, 1000), |px| px as i32, measure);
        assert_eq!(px, 20, "fits as is: no shrinking");
        let (fit, px) = fit_panel(&p, 20, (wide.size.0 - 40, 1000), |px| px as i32, measure);
        assert!((MIN_PANEL_PX..20).contains(&px), "{px}");
        assert!(fit.size.0 <= wide.size.0 - 40, "{:?}", fit.size);
        // nothing fits: the floor size, cut at the edge
        let (_, px) = fit_panel(&p, 20, (10, 1000), |px| px as i32, measure);
        assert_eq!(px, MIN_PANEL_PX);
    }

    #[test]
    fn long_actions_are_clipped() {
        let long = "x".repeat(80);
        let cut = clip(&long);
        assert_eq!(cut.chars().count(), MAX_TEXT_CHARS);
        assert!(cut.ends_with('…'));
        assert_eq!(clip("short"), "short");
    }

    #[test]
    fn prompt_panel_is_a_title() {
        let p = prompt_panel(PromptVerb::MarkSet);
        assert_eq!(p.title, "mark-set: press a letter  ·  Escape cancels");
        assert!(p.rows.is_empty());
    }

    #[test]
    fn cheatsheet_names_mod_then_lists_root_binds() {
        let c = cfg(r#"mod "super"; binds { "Mod+x" "plane-switch:2" }"#);
        let p = cheatsheet_panel(&c, true);
        assert_eq!(p.title, "atlaswm binds  ·  Mod = Super  ·  Escape closes");
        assert!(p.rows.contains(&("Mod+x".to_string(), "plane-switch:2".to_string())));
        assert!(cheatsheet_panel(&Config::default(), false).title.contains("Mod = Alt"));
    }

    #[test]
    fn title_only_panel_is_padded_title() {
        // line 10 → pad 6
        let l = layout_panel(&panel("abc", &[]), m, 10, 1000);
        assert_eq!(l.items, vec![("abc".to_string(), (6, 6), Ink::Title)]);
        assert_eq!(l.size, (6 + 30 + 6, 6 + 10 + 6));
    }

    #[test]
    fn keys_right_align_against_left_aligned_actions() {
        let l = layout_panel(&panel("t", &[("h", "grow"), ("Shift+j", "shrink")]), m, 10, 1000);
        // pad 6; rows start under the title + half a line: 6 + 10 + 5
        let key_w = 70; // "Shift+j"
        let text_x = 6 + key_w + 10;
        assert!(l.items.contains(&("h".to_string(), (6 + key_w - 10, 21), Ink::Key)));
        assert!(l.items.contains(&("Shift+j".to_string(), (6, 31), Ink::Key)));
        assert!(l.items.contains(&("grow".to_string(), (text_x, 21), Ink::Text)));
        assert!(l.items.contains(&("shrink".to_string(), (text_x, 31), Ink::Text)));
        assert_eq!(l.size, (text_x + 60 + 6, 21 + 2 * 10 + 6));
    }

    #[test]
    fn rows_wrap_into_columns_that_fit() {
        // max_h 47: rows top 21, pad 6 → 2 rows per column
        let p = panel("t", &[("a", "x"), ("b", "y"), ("c", "z")]);
        let l = layout_panel(&p, m, 10, 47);
        // column 1: key 10 wide, text at 6+10+10 = 26, ends 36; column 2 at 36 + 20
        assert!(l.items.contains(&("c".to_string(), (56, 21), Ink::Key)));
        assert!(l.items.contains(&("z".to_string(), (56 + 10 + 10, 21), Ink::Text)));
        assert_eq!(l.size, (76 + 10 + 6, 21 + 2 * 10 + 6));
    }

    #[test]
    fn panel_colors_invert_the_label_chip_and_keep_text_readable() {
        // default theme: dark label text on a blue chip
        let c = panel_colors([0x1a, 0x1b, 0x26, 255], [0x7a, 0xa1, 0xf7, 255]);
        assert_eq!(c.bg, [0x1a, 0x1b, 0x26, 235]);
        assert_eq!(c.ink(Ink::Key), [0x7a, 0xa1, 0xf7, 255]);
        assert!(c.text.iter().take(3).all(|v| *v > 200), "light text on a dark box: {:?}", c.text);
        // a light theme gets dark text instead
        let light = panel_colors([0xee, 0xee, 0xee, 255], [0x30, 0x60, 0xa0, 255]);
        assert!(light.text.iter().take(3).all(|v| *v < 60), "{:?}", light.text);
    }

    #[test]
    fn a_wide_title_widens_the_panel() {
        let l = layout_panel(&panel("a long title here", &[("a", "b")]), m, 10, 1000);
        assert_eq!(l.size.0, 6 + 170 + 6);
    }
}
