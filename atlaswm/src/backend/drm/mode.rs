//! Display-mode selection (FUNC-01): which of a connector's modes to light,
//! given the optional `outputs { "<name>" mode="WxH@Hz" }` config.
//!
//! Kept pure (plain [`ModeInfo`] rows instead of `drm::control::Mode`) so the
//! choice is unit-testable without a GPU. Both the connector bring-up and the
//! live config-reload path go through [`select_mode`], so startup and reload
//! always agree. Design: `docs/superpowers/specs/2026-12-04-output-mode-design.md`.

use smithay::reexports::drm::control::{Mode, ModeFlags, ModeTypeFlags};

use crate::config::{OutputMode, VrrMode};

/// The facts about one connector mode that selection needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeInfo {
    pub width: u16,
    pub height: u16,
    /// DRM's rounded refresh rate in Hz (`Mode::vrefresh`).
    pub refresh: u32,
    pub preferred: bool,
    pub interlaced: bool,
}

impl From<&Mode> for ModeInfo {
    fn from(m: &Mode) -> Self {
        let (width, height) = m.size();
        ModeInfo {
            width,
            height,
            refresh: m.vrefresh(),
            preferred: m.mode_type().contains(ModeTypeFlags::PREFERRED),
            interlaced: m.flags().contains(ModeFlags::INTERLACE),
        }
    }
}

/// The outcome of [`select_mode`]: an index into the connector's mode list,
/// and why it was picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeChoice {
    /// No `mode=` configured: the connector's preferred mode (else the first).
    Default(usize),
    /// The configured mode was found.
    Configured(usize),
    /// A `mode=` was configured but the connector doesn't offer it; this is
    /// the `Default` index. The caller warns and lists what is available.
    NotFound(usize),
}

impl ModeChoice {
    pub fn index(self) -> usize {
        match self {
            ModeChoice::Default(i) | ModeChoice::Configured(i) | ModeChoice::NotFound(i) => i,
        }
    }
}

/// Pick the mode to light. `None` only when the connector lists no modes.
///
/// - No `want`: the first PREFERRED mode, else the first listed.
/// - `want`: a progressive mode with an exact width/height/refresh match; a
///   preferred match wins, then list order. No match → [`ModeChoice::NotFound`]
///   carrying the default index.
pub fn select_mode(modes: &[ModeInfo], want: Option<OutputMode>) -> Option<ModeChoice> {
    if modes.is_empty() {
        return None;
    }
    let default = modes.iter().position(|m| m.preferred).unwrap_or(0);
    let Some(want) = want else {
        return Some(ModeChoice::Default(default));
    };
    let matches = |m: &ModeInfo| {
        !m.interlaced
            && m.width == want.width
            && m.height == want.height
            && m.refresh == want.refresh
    };
    let found = modes
        .iter()
        .position(|m| matches(m) && m.preferred)
        .or_else(|| modes.iter().position(matches));
    Some(match found {
        Some(i) => ModeChoice::Configured(i),
        None => ModeChoice::NotFound(default),
    })
}

/// Resolve `want` against a connector's DRM `modes` with [`select_mode`] and
/// return the mode to light. When a configured mode isn't offered, warns with
/// the available list and falls back to the preferred mode. `None` when the
/// connector lists no modes.
pub fn pick_mode(connector: &str, modes: &[Mode], want: Option<OutputMode>) -> Option<Mode> {
    let infos: Vec<ModeInfo> = modes.iter().map(ModeInfo::from).collect();
    let choice = select_mode(&infos, want)?;
    if let (ModeChoice::NotFound(_), Some(want)) = (choice, want) {
        tracing::warn!(
            connector,
            %want,
            available = %describe_modes(&infos),
            "configured mode not offered by the connector; using its preferred mode"
        );
    }
    modes.get(choice.index()).copied()
}

/// The distinct `WxH@Hz` modes a connector offers (progressive only), in list
/// order, for the not-found warning.
pub fn describe_modes(modes: &[ModeInfo]) -> String {
    let mut seen: Vec<OutputMode> = Vec::new();
    for m in modes.iter().filter(|m| !m.interlaced) {
        let mode = OutputMode { width: m.width, height: m.height, refresh: m.refresh };
        if !seen.contains(&mode) {
            seen.push(mode);
        }
    }
    seen.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

/// Whether an output should run with VRR this frame (FUNC-11): `on-demand` only
/// while a fullscreen window is actually shown on it (not under the lock
/// screen or the overview), so the desktop keeps a fixed refresh.
pub fn vrr_wanted(policy: VrrMode, fullscreen_shown: bool) -> bool {
    match policy {
        VrrMode::Off => false,
        VrrMode::OnDemand => fullscreen_shown,
        VrrMode::Always => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(width: u16, height: u16, refresh: u32) -> ModeInfo {
        ModeInfo { width, height, refresh, preferred: false, interlaced: false }
    }
    fn preferred(mut mode: ModeInfo) -> ModeInfo {
        mode.preferred = true;
        mode
    }
    fn interlaced(mut mode: ModeInfo) -> ModeInfo {
        mode.interlaced = true;
        mode
    }
    fn want(width: u16, height: u16, refresh: u32) -> Option<OutputMode> {
        Some(OutputMode { width, height, refresh })
    }

    /// The owner's AOC 24G2W1G4: 1080p@60 is PREFERRED but listed after
    /// higher refresh rates, so taking the first mode would be wrong too.
    fn aoc() -> Vec<ModeInfo> {
        vec![
            m(1920, 1080, 144),
            m(1920, 1080, 120),
            preferred(m(1920, 1080, 60)),
            interlaced(m(1920, 1080, 60)),
            m(1280, 720, 60),
        ]
    }

    #[test]
    fn no_config_takes_the_preferred_mode() {
        assert_eq!(select_mode(&aoc(), None), Some(ModeChoice::Default(2)));
    }

    #[test]
    fn no_config_and_no_preferred_takes_the_first() {
        let modes = [m(1920, 1080, 75), m(1280, 1024, 60)];
        assert_eq!(select_mode(&modes, None), Some(ModeChoice::Default(0)));
    }

    #[test]
    fn configured_mode_is_found() {
        assert_eq!(select_mode(&aoc(), want(1920, 1080, 144)), Some(ModeChoice::Configured(0)));
        assert_eq!(select_mode(&aoc(), want(1280, 720, 60)), Some(ModeChoice::Configured(4)));
    }

    #[test]
    fn configured_mode_skips_interlaced_variants() {
        let modes = [interlaced(m(1920, 1080, 60)), m(1920, 1080, 60)];
        assert_eq!(select_mode(&modes, want(1920, 1080, 60)), Some(ModeChoice::Configured(1)));
    }

    #[test]
    fn configured_mode_prefers_the_preferred_duplicate() {
        // Same W/H/Hz listed twice (different timings): the preferred one wins.
        let modes = [m(1920, 1080, 60), preferred(m(1920, 1080, 60))];
        assert_eq!(select_mode(&modes, want(1920, 1080, 60)), Some(ModeChoice::Configured(1)));
    }

    #[test]
    fn unknown_configured_mode_falls_back_to_default() {
        assert_eq!(select_mode(&aoc(), want(1920, 1080, 75)), Some(ModeChoice::NotFound(2)));
        // interlaced-only match counts as not found
        let modes = [preferred(m(1280, 720, 60)), interlaced(m(1920, 1080, 60))];
        assert_eq!(select_mode(&modes, want(1920, 1080, 60)), Some(ModeChoice::NotFound(0)));
    }

    #[test]
    fn no_modes_is_none() {
        assert_eq!(select_mode(&[], None), None);
        assert_eq!(select_mode(&[], want(1920, 1080, 60)), None);
    }

    #[test]
    fn describe_lists_distinct_progressive_modes_in_order() {
        assert_eq!(
            describe_modes(&aoc()),
            "1920x1080@144, 1920x1080@120, 1920x1080@60, 1280x720@60"
        );
    }

    #[test]
    fn vrr_follows_the_policy() {
        for fullscreen in [false, true] {
            assert!(!vrr_wanted(VrrMode::Off, fullscreen));
            assert!(vrr_wanted(VrrMode::Always, fullscreen));
        }
        assert!(vrr_wanted(VrrMode::OnDemand, true));
        assert!(!vrr_wanted(VrrMode::OnDemand, false));
    }
}
