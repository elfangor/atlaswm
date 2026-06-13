//! Gather: a temporary tiled view of every window carrying a tag,
//! across all planes (core-spec §2 scratchpad "gather"). The collector
//! is pure; the transient `Layout` and verbs live in state.rs.

use atlas_layout::WindowId;

use crate::tags::TagMap;

/// Every window carrying `tag`, sorted by id (deterministic view order).
#[allow(dead_code)] // called by gather_toggle in Task 2
pub fn gather_ids(tags: &TagMap, tag: &str) -> Vec<WindowId> {
    let mut ids: Vec<WindowId> = tags
        .iter()
        .filter(|(_, set)| set.contains(tag))
        .map(|(id, _)| *id)
        .collect();
    ids.sort();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    fn wid(layout: &mut atlas_layout::Layout) -> WindowId {
        layout.insert_window()
    }

    #[test]
    fn collects_only_windows_with_the_tag_sorted() {
        // Mint distinct ids the same way ipc.rs tests do.
        let mut l = atlas_layout::Layout::new(atlas_layout::Size { w: 1280, h: 800 });
        let a = wid(&mut l);
        let b = wid(&mut l);
        let c = wid(&mut l);
        let mut tags: TagMap = HashMap::new();
        tags.insert(a, BTreeSet::from(["work".to_string()]));
        tags.insert(c, BTreeSet::from(["work".to_string(), "chat".to_string()]));
        tags.insert(b, BTreeSet::from(["chat".to_string()]));
        assert_eq!(gather_ids(&tags, "work"), vec![a, c]);
        assert_eq!(gather_ids(&tags, "chat"), vec![b, c]);
        assert!(gather_ids(&tags, "none").is_empty());
        assert!(gather_ids(&HashMap::new(), "work").is_empty());
    }
}
