//! Keyboard output addressing (FUNC-05): which monitor `focus-output:<t>` /
//! `window-to-output:<t>` mean.
//!
//! `<t>` is a 1-based number counted **spatially** (left to right, then top
//! to bottom, by each output's global position), a connector name (`DP-1`),
//! or a direction from the active output (`left|right|up|down`). Spatial
//! numbering replaces the old bring-up order, which a replug could silently
//! reshuffle. Pure so the resolution is unit-testable.

use atlas_layout::Dir;

/// A verb's output argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputTarget {
    /// The n-th output (1-based), counted left→right then top→bottom.
    Nth(usize),
    /// The output in this direction from the active one (nearest).
    Toward(Dir),
    /// The output with this connector name.
    Name(String),
}

impl OutputTarget {
    /// Parse the part after `focus-output:` / `window-to-output:`.
    pub fn parse(arg: &str) -> Result<Self, String> {
        match arg {
            "" => Err("expected a screen number, left/right/up/down, or a connector name".into()),
            "left" => Ok(OutputTarget::Toward(Dir::Left)),
            "right" => Ok(OutputTarget::Toward(Dir::Right)),
            "up" => Ok(OutputTarget::Toward(Dir::Up)),
            "down" => Ok(OutputTarget::Toward(Dir::Down)),
            _ => match arg.parse::<usize>() {
                Ok(0) => Err("screens are 1-based (use :1 …)".into()),
                Ok(n) => Ok(OutputTarget::Nth(n)),
                Err(_) => Ok(OutputTarget::Name(arg.to_owned())),
            },
        }
    }
}

/// One output as the resolver sees it: its name and its rectangle in the
/// combined (global) screen space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputPlace<'a> {
    pub name: &'a str,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Resolve `target` to an index into `outputs`. `active` is the index of the
/// active output (the origin for directions). `None` when nothing matches.
pub fn resolve(outputs: &[OutputPlace], active: usize, target: &OutputTarget) -> Option<usize> {
    match target {
        OutputTarget::Nth(n) => {
            let mut order: Vec<usize> = (0..outputs.len()).collect();
            order.sort_by_key(|&i| (outputs[i].x, outputs[i].y));
            order.get(n.checked_sub(1)?).copied()
        }
        OutputTarget::Name(name) => outputs.iter().position(|o| o.name == name),
        OutputTarget::Toward(dir) => {
            let center = |o: &OutputPlace| (o.x + o.w / 2, o.y + o.h / 2);
            let (ax, ay) = center(outputs.get(active)?);
            // (distance along `dir`, sideways offset) for outputs strictly that way.
            let score = |o: &OutputPlace| {
                let (cx, cy) = center(o);
                let (along, across) = match dir {
                    Dir::Left => (ax - cx, cy - ay),
                    Dir::Right => (cx - ax, cy - ay),
                    Dir::Up => (ay - cy, cx - ax),
                    Dir::Down => (cy - ay, cx - ax),
                };
                (along > 0).then_some((along, across.abs()))
            };
            (0..outputs.len())
                .filter(|&i| i != active)
                .filter_map(|i| score(&outputs[i]).map(|s| (s, i)))
                .min()
                .map(|(_, i)| i)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, x: i32, y: i32) -> OutputPlace<'_> {
        OutputPlace { name, x, y, w: 1920, h: 1080 }
    }

    #[test]
    fn parses_numbers_directions_and_names() {
        assert_eq!(OutputTarget::parse("2"), Ok(OutputTarget::Nth(2)));
        assert_eq!(OutputTarget::parse("left"), Ok(OutputTarget::Toward(Dir::Left)));
        assert_eq!(OutputTarget::parse("right"), Ok(OutputTarget::Toward(Dir::Right)));
        assert_eq!(OutputTarget::parse("up"), Ok(OutputTarget::Toward(Dir::Up)));
        assert_eq!(OutputTarget::parse("down"), Ok(OutputTarget::Toward(Dir::Down)));
        assert_eq!(OutputTarget::parse("HDMI-A-1"), Ok(OutputTarget::Name("HDMI-A-1".into())));
        assert!(OutputTarget::parse("0").is_err()); // 1-based
        assert!(OutputTarget::parse("").is_err());
    }

    #[test]
    fn numbers_count_left_to_right_not_bring_up_order() {
        // The owner's desk: HDMI-A-1 (right) is brought up before DP-1 (left).
        let outs = [place("HDMI-A-1", 1920, 0), place("DP-1", 0, 0)];
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(1)), Some(1)); // DP-1
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(2)), Some(0)); // HDMI-A-1
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(3)), None);
    }

    #[test]
    fn numbers_break_column_ties_top_to_bottom() {
        let outs = [place("B", 0, 1080), place("A", 0, 0), place("C", 1920, 0)];
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(1)), Some(1)); // A (top-left)
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(2)), Some(0)); // B (below A)
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(3)), Some(2)); // C
    }

    #[test]
    fn names_match_exactly() {
        let outs = [place("HDMI-A-1", 1920, 0), place("DP-1", 0, 0)];
        assert_eq!(resolve(&outs, 0, &OutputTarget::Name("DP-1".into())), Some(1));
        assert_eq!(resolve(&outs, 0, &OutputTarget::Name("dp-1".into())), None);
    }

    #[test]
    fn directions_pick_the_nearest_output_that_way() {
        // Three in a row plus one above the middle.
        let outs =
            [place("L", 0, 0), place("M", 1920, 0), place("R", 3840, 0), place("T", 1920, -1080)];
        let from_m = |d| resolve(&outs, 1, &OutputTarget::Toward(d));
        assert_eq!(from_m(Dir::Left), Some(0));
        assert_eq!(from_m(Dir::Right), Some(2));
        assert_eq!(from_m(Dir::Up), Some(3));
        assert_eq!(from_m(Dir::Down), None);
        // from L, "right" is M (nearest), not R
        assert_eq!(resolve(&outs, 0, &OutputTarget::Toward(Dir::Right)), Some(1));
    }

    #[test]
    fn single_output_resolves_only_itself() {
        let outs = [place("eDP-1", 0, 0)];
        assert_eq!(resolve(&outs, 0, &OutputTarget::Nth(1)), Some(0));
        assert_eq!(resolve(&outs, 0, &OutputTarget::Toward(Dir::Right)), None);
        assert_eq!(resolve(&[], 0, &OutputTarget::Nth(1)), None);
    }
}
