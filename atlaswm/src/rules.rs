//! Window rules: match a window by app-id/title (regex) and override its
//! placement (target plane / tags / float / size / open-as-tab) at map
//! time. Pure — no Smithay, no state. The matcher is reused by the future
//! plane-anchors work. Spec: docs/superpowers/specs/2026-06-13-m4-rules-design.md
//!
//! `evaluate` folds EVERY matching rule in document order (cascade):
//! scalar actions are last-writer-wins, tags union (de-duplicated).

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

#[cfg(test)]
mod tests {
    use super::*;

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
            RuleActions { plane: Some(2), tags: vec!["web".into()], float: Some(true), size: Some((480, 270)), open_as_tab: None },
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
            rule(RuleMatcher { app_id: Some(re("^firefox$")), title: None },
                 RuleActions { plane: Some(2), tags: vec!["web".into()], ..Default::default() }),
            rule(RuleMatcher { app_id: None, title: Some(re("JIRA")) },
                 RuleActions { plane: Some(5), tags: vec!["work".into(), "web".into()], ..Default::default() }),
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
}
