//! Window rules: match a window by app-id/title (regex) and override its
//! placement (target plane / tags / float / size / open-as-tab) at map
//! time. Pure — no Smithay, no state. The matcher is reused by the future
//! plane-anchors work. Spec: docs/superpowers/specs/2026-06-13-m4-rules-design.md
//!
//! `evaluate` folds EVERY matching rule in document order (cascade):
//! scalar actions are last-writer-wins, tags union (de-duplicated).

use crate::state::InsertMode;
use atlas_layout::{Point, Rect, Size};
use regex::Regex;

/// A compiled matcher. A `None` field is a wildcard; a `Some` field must
/// match. Both present ⇒ AND.
#[derive(Debug, Clone)]
pub struct RuleMatcher {
    pub app_id: Option<Regex>,
    pub title: Option<Regex>,
}

// `Regex` is not `PartialEq`; compare by source pattern so `Config` (which
// derives `PartialEq`) keeps its derive and rule equality is intuitive.
impl PartialEq for RuleMatcher {
    fn eq(&self, other: &Self) -> bool {
        self.app_id.as_ref().map(Regex::as_str) == other.app_id.as_ref().map(Regex::as_str)
            && self.title.as_ref().map(Regex::as_str) == other.title.as_ref().map(Regex::as_str)
    }
}

impl RuleMatcher {
    /// A `None` field matches anything; a `Some` regex requires the
    /// corresponding window string to be present AND match.
    pub fn matches(&self, app_id: Option<&str>, title: Option<&str>) -> bool {
        let ok = |re: &Option<Regex>, s: Option<&str>| match re {
            None => true,
            Some(re) => s.map(|s| re.is_match(s)).unwrap_or(false),
        };
        ok(&self.app_id, app_id) && ok(&self.title, title)
    }
}

/// The actions a single rule can set. Each is optional (unset = "no
/// opinion"); `tags` accumulate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RuleActions {
    pub plane: Option<i32>,
    pub tags: Vec<String>,
    pub float: Option<bool>,
    pub size: Option<(i32, i32)>,
    pub open_as_tab: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub matcher: RuleMatcher,
    pub actions: RuleActions,
}

/// The cascade result for one window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolvedRule {
    pub plane: Option<i32>,
    pub tags: Vec<String>,
    pub float: Option<bool>,
    pub size: Option<(i32, i32)>,
    pub open_as_tab: Option<bool>,
}

/// Fold every matching rule in document order. Scalars: a later `Some`
/// overrides an earlier value; `None` never clears. Tags: union, keeping
/// first-seen order, de-duplicated.
pub fn evaluate(rules: &[Rule], app_id: Option<&str>, title: Option<&str>) -> ResolvedRule {
    let mut out = ResolvedRule::default();
    for rule in rules {
        if !rule.matcher.matches(app_id, title) {
            continue;
        }
        let a = &rule.actions;
        if a.plane.is_some() {
            out.plane = a.plane;
        }
        if a.float.is_some() {
            out.float = a.float;
        }
        if a.size.is_some() {
            out.size = a.size;
        }
        if a.open_as_tab.is_some() {
            out.open_as_tab = a.open_as_tab;
        }
        for t in &a.tags {
            if !out.tags.iter().any(|x| x == t) {
                out.tags.push(t.clone());
            }
        }
    }
    out
}

/// How a freshly-mapped window should be inserted into its target plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    /// Floating at this size (None = a default centered box).
    Float(Option<(i32, i32)>),
    /// As a tab in the plane's focused container.
    Tab,
    /// Stacked below the focused cell.
    Below,
    /// Split the focused leaf horizontally.
    SplitH,
    /// Split the focused leaf vertically.
    SplitV,
    /// A new column beside the focus (the default).
    Column,
    /// Start a new disconnected group at this plane-coord origin.
    NewGroup(atlas_layout::Point),
}

/// What a client's own hints say about its placement (FUNC-03).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClientHints {
    /// A dialog, transient, splash or fixed-size window: floats unless a
    /// rule says `float #false`.
    pub dialog: bool,
    /// The size the client mapped at. A dialog floats at this size rather
    /// than the default half-view box.
    pub natural_size: Option<(i32, i32)>,
}

/// Decide placement from the resolved rule, the per-spawn insert mode and the
/// client's own hints.
///
/// Precedence:
/// 1. Float, when a rule says `float #true` or, with no float rule, the client
///    is dialog-like. The size is the rule's, else a dialog's natural size,
///    else the default box.
/// 2. An explicit per-spawn chord (mode ≠ Column), which beats the rule's
///    tab/column choice.
/// 3. `open-as-tab`.
/// 4. A plain column.
pub fn placement_for(resolved: &ResolvedRule, mode: InsertMode, hints: ClientHints) -> Placement {
    if resolved.float.unwrap_or(hints.dialog) {
        let natural = if hints.dialog { hints.natural_size } else { None };
        return Placement::Float(resolved.size.or(natural));
    }
    match mode {
        InsertMode::NewGroup { origin } => Placement::NewGroup(origin),
        InsertMode::Below => Placement::Below,
        InsertMode::SplitH => Placement::SplitH,
        InsertMode::SplitV => Placement::SplitV,
        InsertMode::Column => {
            if resolved.open_as_tab == Some(true) {
                Placement::Tab
            } else {
                Placement::Column
            }
        }
    }
}

/// Whether a window's generic hints mark it as a dialog: it has a parent
/// (transient), or the client pinned its size (`min == max`, non-zero), which
/// means it can't fill a tile anyway.
pub fn is_dialog_like(has_parent: bool, min_size: (i32, i32), max_size: (i32, i32)) -> bool {
    has_parent || (min_size == max_size && min_size.0 > 0 && min_size.1 > 0)
}

/// X11 `_NET_WM_WINDOW_TYPE`s that float rather than tile.
pub fn x11_type_floats(t: smithay::xwayland::xwm::WmWindowType) -> bool {
    use smithay::xwayland::xwm::WmWindowType as T;
    matches!(t, T::Dialog | T::Splash | T::Utility | T::Toolbar)
}

/// Read a mapped window's [`ClientHints`]. For Wayland: the xdg parent and
/// the committed min/max size. For X11: the window type, `WM_TRANSIENT_FOR`
/// and the size hints.
pub fn client_hints(window: &smithay::desktop::Window) -> ClientHints {
    let dialog = if let Some(toplevel) = window.toplevel() {
        let (min, max) =
            smithay::wayland::compositor::with_states(toplevel.wl_surface(), |states| {
                let mut cached =
                    states.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>();
                let current = cached.current();
                (current.min_size, current.max_size)
            });
        is_dialog_like(toplevel.parent().is_some(), (min.w, min.h), (max.w, max.h))
    } else if let Some(x11) = window.x11_surface() {
        let size = |s: Option<smithay::utils::Size<i32, smithay::utils::Logical>>| {
            s.map(|s| (s.w, s.h)).unwrap_or((0, 0))
        };
        x11.window_type().is_some_and(x11_type_floats)
            || is_dialog_like(
                x11.is_transient_for().is_some(),
                size(x11.min_size()),
                size(x11.max_size()),
            )
    } else {
        false
    };
    let geo = window.geometry().size;
    let natural_size = (geo.w > 0 && geo.h > 0).then_some((geo.w, geo.h));
    ClientHints { dialog, natural_size }
}

/// A float rect of `size` (or a default half-view box) centered in the
/// plane's current view (`viewport` = view top-left, `visible` = its
/// extent), in plane coordinates.
pub fn centered_float_rect(size: Option<(i32, i32)>, viewport: Point, visible: Size) -> Rect {
    let (w, h) = size.unwrap_or(((visible.w / 2).max(1), (visible.h / 2).max(1)));
    let x = viewport.x + (visible.w - w).max(0) / 2;
    let y = viewport.y + (visible.h - h).max(0) / 2;
    Rect::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InsertMode;
    use atlas_layout::{Point, Rect, Size};

    fn re(s: &str) -> Regex {
        Regex::new(s).unwrap()
    }

    fn rule(m: RuleMatcher, a: RuleActions) -> Rule {
        Rule { matcher: m, actions: a }
    }

    #[test]
    fn matcher_app_id_and_title_and_wildcard() {
        let both = RuleMatcher { app_id: Some(re("^firefox$")), title: Some(re("Private")) };
        assert!(both.matches(Some("firefox"), Some("Private Browsing")));
        assert!(!both.matches(Some("firefox"), Some("Normal"))); // title misses
        assert!(!both.matches(Some("chromium"), Some("Private"))); // app-id misses

        let app_only = RuleMatcher { app_id: Some(re("^firefox$")), title: None };
        assert!(app_only.matches(Some("firefox"), None)); // title wildcard

        let none_field_vs_regex = RuleMatcher { app_id: Some(re(".*")), title: None };
        assert!(!none_field_vs_regex.matches(None, None)); // a regex field needs the string present
    }

    #[test]
    fn evaluate_no_rules_is_default() {
        assert_eq!(evaluate(&[], Some("firefox"), None), ResolvedRule::default());
    }

    #[test]
    fn evaluate_single_match_maps_actions() {
        let rules = vec![rule(
            RuleMatcher { app_id: Some(re("^firefox$")), title: None },
            RuleActions {
                plane: Some(2),
                tags: vec!["web".into()],
                float: Some(true),
                size: Some((480, 270)),
                open_as_tab: None,
            },
        )];
        let r = evaluate(&rules, Some("firefox"), None);
        assert_eq!(r.plane, Some(2));
        assert_eq!(r.tags, vec!["web".to_string()]);
        assert_eq!(r.float, Some(true));
        assert_eq!(r.size, Some((480, 270)));
        assert_eq!(r.open_as_tab, None);
    }

    #[test]
    fn evaluate_cascades_last_wins_and_unions_tags() {
        let rules = vec![
            rule(
                RuleMatcher { app_id: Some(re("^firefox$")), title: None },
                RuleActions { plane: Some(2), tags: vec!["web".into()], ..Default::default() },
            ),
            rule(
                RuleMatcher { app_id: None, title: Some(re("JIRA")) },
                RuleActions {
                    plane: Some(5),
                    tags: vec!["work".into(), "web".into()],
                    ..Default::default()
                },
            ),
        ];
        let r = evaluate(&rules, Some("firefox"), Some("JIRA board"));
        assert_eq!(r.plane, Some(5)); // later rule wins the scalar
        assert_eq!(r.tags, vec!["web".to_string(), "work".to_string()]); // union, de-duped, order kept
    }

    #[test]
    fn evaluate_skips_non_matching_rules() {
        let rules = vec![rule(
            RuleMatcher { app_id: Some(re("^chromium$")), title: None },
            RuleActions { plane: Some(9), ..Default::default() },
        )];
        assert_eq!(evaluate(&rules, Some("firefox"), None), ResolvedRule::default());
    }

    fn resolved(float: Option<bool>, tab: Option<bool>) -> ResolvedRule {
        ResolvedRule { float, open_as_tab: tab, ..Default::default() }
    }

    #[test]
    fn placement_float_wins_over_everything() {
        let r = ResolvedRule {
            float: Some(true),
            open_as_tab: Some(true),
            size: Some((640, 480)),
            ..Default::default()
        };
        // even an explicit split chord cannot beat float
        assert_eq!(
            placement_for(&r, InsertMode::SplitH, ClientHints::default()),
            Placement::Float(Some((640, 480)))
        );
    }

    #[test]
    fn placement_explicit_chord_beats_open_as_tab() {
        let r = resolved(None, Some(true));
        assert_eq!(
            placement_for(&r, InsertMode::SplitV, ClientHints::default()),
            Placement::SplitV
        );
        assert_eq!(placement_for(&r, InsertMode::Below, ClientHints::default()), Placement::Below);
        assert_eq!(
            placement_for(&r, InsertMode::SplitH, ClientHints::default()),
            Placement::SplitH
        );
    }

    #[test]
    fn placement_open_as_tab_when_no_chord() {
        assert_eq!(
            placement_for(&resolved(None, Some(true)), InsertMode::Column, ClientHints::default()),
            Placement::Tab
        );
    }

    #[test]
    fn placement_defaults_to_column() {
        assert_eq!(
            placement_for(&ResolvedRule::default(), InsertMode::Column, ClientHints::default()),
            Placement::Column
        );
        // float #false is not float
        assert_eq!(
            placement_for(&resolved(Some(false), None), InsertMode::Column, ClientHints::default()),
            Placement::Column
        );
    }

    fn dialog(natural: Option<(i32, i32)>) -> ClientHints {
        ClientHints { dialog: true, natural_size: natural }
    }

    #[test]
    fn dialog_floats_at_its_natural_size() {
        let p =
            placement_for(&ResolvedRule::default(), InsertMode::Column, dialog(Some((500, 300))));
        assert_eq!(p, Placement::Float(Some((500, 300))));
        // no known size yet: the default centered box
        let p = placement_for(&ResolvedRule::default(), InsertMode::Column, dialog(None));
        assert_eq!(p, Placement::Float(None));
    }

    #[test]
    fn dialog_float_yields_to_rules() {
        // `float #false` keeps a dialog tiled
        let p =
            placement_for(&resolved(Some(false), None), InsertMode::Column, dialog(Some((1, 1))));
        assert_eq!(p, Placement::Column);
        // a rule size beats the natural size
        let r = ResolvedRule { size: Some((800, 600)), ..Default::default() };
        let p = placement_for(&r, InsertMode::Column, dialog(Some((500, 300))));
        assert_eq!(p, Placement::Float(Some((800, 600))));
    }

    #[test]
    fn natural_size_is_ignored_for_ordinary_windows() {
        let hints = ClientHints { dialog: false, natural_size: Some((500, 300)) };
        assert_eq!(
            placement_for(&ResolvedRule::default(), InsertMode::Column, hints),
            Placement::Column
        );
        let r = resolved(Some(true), None); // rule float, no size: default box as before
        assert_eq!(placement_for(&r, InsertMode::Column, hints), Placement::Float(None));
    }

    #[test]
    fn dialog_like_from_parent_or_fixed_size() {
        assert!(is_dialog_like(true, (0, 0), (0, 0))); // transient
        assert!(is_dialog_like(false, (400, 300), (400, 300))); // fixed size
        assert!(!is_dialog_like(false, (0, 0), (0, 0))); // unconstrained
        assert!(!is_dialog_like(false, (400, 300), (0, 0))); // min only
        assert!(!is_dialog_like(false, (400, 300), (800, 600))); // a range
    }

    #[test]
    fn x11_dialog_types_float() {
        use smithay::xwayland::xwm::WmWindowType as T;
        for t in [T::Dialog, T::Splash, T::Utility, T::Toolbar] {
            assert!(x11_type_floats(t), "{t:?}");
        }
        for t in [T::Normal, T::Desktop, T::Dock] {
            assert!(!x11_type_floats(t), "{t:?}");
        }
    }

    #[test]
    fn centered_float_rect_centers_given_size() {
        let r = centered_float_rect(
            Some((400, 200)),
            Point { x: 1000, y: 500 },
            Size { w: 1280, h: 720 },
        );
        assert_eq!(r, Rect::new(1000 + (1280 - 400) / 2, 500 + (720 - 200) / 2, 400, 200));
    }

    #[test]
    fn centered_float_rect_defaults_to_half_view() {
        let r = centered_float_rect(None, Point { x: 0, y: 0 }, Size { w: 1280, h: 720 });
        assert_eq!(r, Rect::new(1280 / 4, 720 / 4, 640, 360));
    }

    #[test]
    fn centered_float_rect_clamps_oversized_to_origin() {
        // a float bigger than the view must not produce a negative offset
        let r = centered_float_rect(
            Some((2000, 1000)),
            Point { x: 300, y: 100 },
            Size { w: 1280, h: 720 },
        );
        assert_eq!(r, Rect::new(300, 100, 2000, 1000));
    }
}
