//! Pure tag bookkeeping: a window's tags are a `BTreeSet<String>`
//! (sorted, deduped, deterministic); the whole pool is a
//! `HashMap<WindowId, BTreeSet<String>>`. Tags are labels, independent
//! of layout geometry — so they live here in the shell, not in the
//! pure layout crate. A window with no tags has no map entry.

use std::collections::{BTreeSet, HashMap};

use atlas_layout::WindowId;

/// What a tag mutation did, for events/trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagChange {
    Added,
    Removed,
}

impl TagChange {
    /// The IPC `tag` event's `change` field.
    pub fn as_str(self) -> &'static str {
        match self {
            TagChange::Added => "added",
            TagChange::Removed => "removed",
        }
    }
}

pub type TagMap = HashMap<WindowId, BTreeSet<String>>;

/// A tag mutation the input layer hands to `tag_focused` / `group_tag`.
/// `Toggle`/`Add`/`Remove` carry the (trimmed, non-empty) tag name;
/// `Clear` drops every tag.
pub enum TagVerb {
    Toggle(String),
    Add(String),
    Remove(String),
    Clear,
}

/// Apply `verb` to every window in `ids` at once; returns each change that
/// actually happened (adding a present tag or removing an absent one is no
/// change). Toggle is set-wide: if every window already has the tag it is
/// removed from all, otherwise added where missing. Over a single window
/// that is a plain toggle.
pub fn apply(
    map: &mut TagMap,
    ids: &[WindowId],
    verb: TagVerb,
) -> Vec<(WindowId, String, TagChange)> {
    let mut changes = Vec::new();
    match verb {
        TagVerb::Toggle(name) => {
            if ids.iter().all(|id| has(map, *id, &name)) {
                for id in ids {
                    if remove(map, *id, &name) {
                        changes.push((*id, name.clone(), TagChange::Removed));
                    }
                }
            } else {
                for id in ids {
                    if add(map, *id, &name) {
                        changes.push((*id, name.clone(), TagChange::Added));
                    }
                }
            }
        }
        TagVerb::Add(name) => {
            for id in ids {
                if add(map, *id, &name) {
                    changes.push((*id, name.clone(), TagChange::Added));
                }
            }
        }
        TagVerb::Remove(name) => {
            for id in ids {
                if remove(map, *id, &name) {
                    changes.push((*id, name.clone(), TagChange::Removed));
                }
            }
        }
        TagVerb::Clear => {
            for id in ids {
                for t in clear(map, *id) {
                    changes.push((*id, t, TagChange::Removed));
                }
            }
        }
    }
    changes
}

/// Add `name`; true if it was newly added.
pub fn add(map: &mut TagMap, id: WindowId, name: &str) -> bool {
    map.entry(id).or_default().insert(name.to_string())
}

/// Remove `name`; true if it was present. Prunes an emptied entry.
pub fn remove(map: &mut TagMap, id: WindowId, name: &str) -> bool {
    let Some(set) = map.get_mut(&id) else {
        return false;
    };
    let had = set.remove(name);
    if set.is_empty() {
        map.remove(&id);
    }
    had
}

/// Whether `id` carries `name`.
pub fn has(map: &TagMap, id: WindowId, name: &str) -> bool {
    map.get(&id).is_some_and(|s| s.contains(name))
}

/// Remove every tag on `id`; returns them sorted. Prunes the entry.
pub fn clear(map: &mut TagMap, id: WindowId) -> Vec<String> {
    map.remove(&id).map(|s| s.into_iter().collect()).unwrap_or_default()
}

/// A window's tags, sorted (empty for untagged).
pub fn window_tags_vec(map: &TagMap, id: WindowId) -> Vec<String> {
    map.get(&id).map(|s| s.iter().cloned().collect()).unwrap_or_default()
}

/// Every tag in use and how many windows carry it, sorted by name.
pub fn aggregate(map: &TagMap) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for set in map.values() {
        for t in set {
            *counts.entry(t.clone()).or_insert(0) += 1;
        }
    }
    counts.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_layout::{Layout, Size};

    /// A distinct `WindowId` for tests. `WindowId::test` is `pub(crate)`
    /// in atlas-layout and thus invisible here (atlaswm is a different
    /// crate), so — matching the `ipc.rs` test pattern — we mint ids from
    /// a real `Layout`: allocate `n` windows from a fresh layout and take
    /// the last, so distinct `n` yield distinct ids.
    fn wid(n: u64) -> WindowId {
        let mut l = Layout::new(Size { w: 1280, h: 800 });
        let mut id = l.insert_window();
        for _ in 1..n {
            id = l.insert_window();
        }
        id
    }

    #[test]
    fn apply_on_one_window_is_a_plain_toggle_and_reports_real_changes_only() {
        let mut m: TagMap = HashMap::new();
        let a = wid(1);
        let toggle = || TagVerb::Toggle("x".into());
        assert_eq!(apply(&mut m, &[a], toggle()), vec![(a, "x".into(), TagChange::Added)]);
        assert_eq!(apply(&mut m, &[a], TagVerb::Add("x".into())), vec![]); // already there
        assert_eq!(apply(&mut m, &[a], toggle()), vec![(a, "x".into(), TagChange::Removed)]);
        assert_eq!(apply(&mut m, &[a], TagVerb::Remove("x".into())), vec![]); // absent
        add(&mut m, a, "p");
        add(&mut m, a, "q");
        assert_eq!(apply(&mut m, &[a], TagVerb::Clear).len(), 2);
        assert!(m.is_empty());
    }

    #[test]
    fn apply_toggle_on_a_group_removes_only_when_every_window_has_it() {
        let mut m: TagMap = HashMap::new();
        let (a, b) = (wid(1), wid(2));
        add(&mut m, a, "work");
        let toggle = || TagVerb::Toggle("work".into());
        // Not all have it: add it where it's missing.
        assert_eq!(apply(&mut m, &[a, b], toggle()), vec![(b, "work".into(), TagChange::Added)]);
        // Now all have it: remove it from all.
        assert_eq!(apply(&mut m, &[a, b], toggle()).len(), 2);
        assert!(m.is_empty());
    }

    #[test]
    fn add_and_remove_report_whether_changed() {
        let mut m: TagMap = HashMap::new();
        assert!(add(&mut m, wid(1), "a"));
        assert!(!add(&mut m, wid(1), "a"), "already present");
        assert!(remove(&mut m, wid(1), "a"));
        assert!(!remove(&mut m, wid(1), "a"), "already absent");
        assert!(!m.contains_key(&wid(1)));
    }

    #[test]
    fn clear_returns_sorted_removed_tags_and_prunes() {
        let mut m: TagMap = HashMap::new();
        add(&mut m, wid(1), "z");
        add(&mut m, wid(1), "a");
        add(&mut m, wid(1), "m");
        assert_eq!(clear(&mut m, wid(1)), vec!["a", "m", "z"]);
        assert!(!m.contains_key(&wid(1)));
        assert!(clear(&mut m, wid(1)).is_empty(), "already empty");
    }

    #[test]
    fn window_tags_vec_is_sorted_and_empty_for_untagged() {
        let mut m: TagMap = HashMap::new();
        add(&mut m, wid(1), "b");
        add(&mut m, wid(1), "a");
        assert_eq!(window_tags_vec(&m, wid(1)), vec!["a", "b"]);
        assert!(window_tags_vec(&m, wid(2)).is_empty());
    }

    #[test]
    fn has_reports_membership() {
        let mut m: TagMap = HashMap::new();
        assert!(!has(&m, wid(1), "work"));
        add(&mut m, wid(1), "work");
        assert!(has(&m, wid(1), "work"));
        assert!(!has(&m, wid(1), "other"));
    }

    #[test]
    fn aggregate_counts_tags_across_windows_sorted() {
        let mut m: TagMap = HashMap::new();
        add(&mut m, wid(1), "work");
        add(&mut m, wid(2), "work");
        add(&mut m, wid(2), "chat");
        assert_eq!(aggregate(&m), vec![("chat".to_string(), 1usize), ("work".to_string(), 2usize)]);
        assert!(aggregate(&HashMap::new()).is_empty());
    }
}
