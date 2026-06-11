//! Configuration: parsed from `~/.config/atlaswm/config.kdl`. The
//! compiled-in defaults are themselves a KDL document (DEFAULT_CONFIG),
//! so the defaults and the documentation can never drift apart.

use atlas_layout::Dir;
use smithay::input::keyboard::{xkb, Keysym};

use crate::input::KeyAction;
use crate::state::InsertMode;

/// Which physical modifier `Mod` means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKey {
    /// Alt while running nested (the host owns Super), Super on a real session.
    Auto,
    Alt,
    Super,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPattern {
    pub use_mod: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_: bool,
    /// Base keysym, matched against the RAW (unshifted) sym.
    pub sym: Keysym,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bind {
    pub pattern: KeyPattern,
    pub action: KeyAction,
}

pub(crate) fn parse_color(s: &str) -> Result<[f32; 4], String> {
    let hex = s
        .strip_prefix('#')
        .ok_or_else(|| format!("color must look like #rrggbb, got {s:?}"))?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("color must look like #rrggbb, got {s:?}"));
    }
    let chan = |i: usize| {
        u8::from_str_radix(&hex[i..i + 2], 16).expect("validated hex") as f32 / 255.0
    };
    Ok([chan(0), chan(2), chan(4), 1.0])
}

pub(crate) fn parse_key_pattern(s: &str) -> Result<KeyPattern, String> {
    let mut p = KeyPattern {
        use_mod: false,
        shift: false,
        ctrl: false,
        alt: false,
        super_: false,
        sym: Keysym::NoSymbol,
    };
    let tokens: Vec<&str> = s.split('+').collect();
    let (key, mods) = tokens
        .split_last()
        .ok_or_else(|| format!("empty key pattern {s:?}"))?;
    for m in mods {
        match m.to_ascii_lowercase().as_str() {
            "mod" => p.use_mod = true,
            "shift" => p.shift = true,
            "ctrl" | "control" => p.ctrl = true,
            "alt" => p.alt = true,
            "super" | "logo" => p.super_ = true,
            other => return Err(format!("unknown modifier {other:?} in {s:?}")),
        }
    }
    if key.is_empty() {
        return Err(format!("missing key in pattern {s:?}"));
    }
    p.sym = xkb::keysym_from_name(key, xkb::KEYSYM_CASE_INSENSITIVE);
    if p.sym == Keysym::NoSymbol {
        return Err(format!("unknown key {key:?} in {s:?}"));
    }
    // reject modifiers appearing after the key ("h+Mod")
    if matches!(
        key.to_ascii_lowercase().as_str(),
        "mod" | "shift" | "ctrl" | "control" | "alt" | "super" | "logo"
    ) {
        return Err(format!("the key must come last in {s:?}"));
    }
    Ok(p)
}

pub(crate) fn parse_action(s: &str, pan_step: i32) -> Result<KeyAction, String> {
    Ok(match s {
        "spawn-column" => KeyAction::Spawn { mode: InsertMode::Column },
        "spawn-below" => KeyAction::Spawn { mode: InsertMode::Below },
        "spawn-split-h" => KeyAction::Spawn { mode: InsertMode::SplitH },
        "spawn-split-v" => KeyAction::Spawn { mode: InsertMode::SplitV },
        "focus-left" => KeyAction::Focus(Dir::Left),
        "focus-down" => KeyAction::Focus(Dir::Down),
        "focus-up" => KeyAction::Focus(Dir::Up),
        "focus-right" => KeyAction::Focus(Dir::Right),
        "move-left" => KeyAction::Move(Dir::Left),
        "move-down" => KeyAction::Move(Dir::Down),
        "move-up" => KeyAction::Move(Dir::Up),
        "move-right" => KeyAction::Move(Dir::Right),
        "pan-left" => KeyAction::Pan(-pan_step, 0),
        "pan-down" => KeyAction::Pan(0, pan_step),
        "pan-up" => KeyAction::Pan(0, -pan_step),
        "pan-right" => KeyAction::Pan(pan_step, 0),
        "eject-left" => KeyAction::Eject(Dir::Left),
        "eject-down" => KeyAction::Eject(Dir::Down),
        "eject-up" => KeyAction::Eject(Dir::Up),
        "eject-right" => KeyAction::Eject(Dir::Right),
        "cycle-width" => KeyAction::CycleWidth(true),
        "cycle-width-back" => KeyAction::CycleWidth(false),
        "toggle-tabs" => KeyAction::ToggleTabs,
        "tab-next" => KeyAction::TabCycle(true),
        "tab-prev" => KeyAction::TabCycle(false),
        "toggle-float" => KeyAction::ToggleFloat,
        "fullscreen" => KeyAction::ToggleFullscreen,
        "close" => KeyAction::Close,
        "quit" => KeyAction::Quit,
        other => return Err(format!("unknown action {other:?}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_layout::Dir;
    use smithay::input::keyboard::Keysym;

    #[test]
    fn colors_parse_from_hex() {
        assert_eq!(parse_color("#ff0000").unwrap(), [1.0, 0.0, 0.0, 1.0]);
        let c = parse_color("#7aa1f7").unwrap();
        assert!((c[0] - 0.478).abs() < 0.01 && c[3] == 1.0);
        assert!(parse_color("red").is_err());
        assert!(parse_color("#12345").is_err());
    }

    #[test]
    fn key_patterns_parse() {
        let p = parse_key_pattern("Mod+Shift+h").unwrap();
        assert!(p.use_mod && p.shift && !p.ctrl);
        assert_eq!(p.sym, Keysym::h);
        let p = parse_key_pattern("Mod+Tab").unwrap();
        assert_eq!(p.sym, Keysym::Tab);
        let p = parse_key_pattern("Mod+Ctrl+Shift+Return").unwrap();
        assert!(p.use_mod && p.shift && p.ctrl);
        assert!(parse_key_pattern("Mod+").is_err());
        assert!(parse_key_pattern("Mod+NoSuchKey").is_err());
        assert!(parse_key_pattern("h+Mod").is_err()); // key must be last
    }

    #[test]
    fn actions_parse() {
        use crate::input::KeyAction;
        assert_eq!(parse_action("focus-left", 200).unwrap(), KeyAction::Focus(Dir::Left));
        assert_eq!(parse_action("pan-down", 150).unwrap(), KeyAction::Pan(0, 150));
        assert_eq!(parse_action("quit", 200).unwrap(), KeyAction::Quit);
        assert!(parse_action("frobnicate", 200).is_err());
    }
}
