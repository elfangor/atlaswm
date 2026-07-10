//! Pure window-mark bookkeeping: vim-style local/global marks pointing at a
//! window id. Local marks live per-plane; global marks in one session table.
//! Scope is decided by name case (all-uppercase letters = global). Shell-side
//! metadata, independent of layout geometry (like tags/anchors).
//! Spec: docs/superpowers/specs/2026-06-15-window-marks-design.md

use std::collections::BTreeMap;

use atlas_layout::WindowId;

/// One scope's marks: name → window id, sorted by name.
pub type MarkMap = BTreeMap<String, WindowId>;

/// True iff `name` is a GLOBAL mark: it has at least one letter and all its
/// letters are uppercase (vim's `mA`). Anything with a lowercase letter, or no
/// letters at all, is LOCAL (`ma`, `work`, `1`).
pub fn mark_is_global(name: &str) -> bool {
    name.chars().any(|c| c.is_uppercase()) && !name.chars().any(|c| c.is_lowercase())
}

/// One row of `query marks`.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkRow {
    pub scope: String,
    pub name: String,
    pub window: u64,
    pub plane: u64,
}

/// Flatten the global table + every plane's local table into `query marks`
/// rows, sorted by (scope, name, plane). `local` yields `(plane_ordinal,
/// &MarkMap)`; `home_plane` resolves a global mark's current plane.
pub fn marks_vec<'a>(
    global: &MarkMap,
    local: impl Iterator<Item = (u64, &'a MarkMap)>,
    home_plane: impl Fn(WindowId) -> u64,
) -> Vec<MarkRow> {
    let mut rows: Vec<MarkRow> = Vec::new();
    for (name, &id) in global {
        rows.push(MarkRow {
            scope: "global".into(),
            name: name.clone(),
            window: id.raw(),
            plane: home_plane(id),
        });
    }
    for (plane, map) in local {
        for (name, &id) in map {
            rows.push(MarkRow {
                scope: "local".into(),
                name: name.clone(),
                window: id.raw(),
                plane,
            });
        }
    }
    rows.sort_by(|a, b| (&a.scope, &a.name, a.plane).cmp(&(&b.scope, &b.name, b.plane)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_by_name_case() {
        assert!(mark_is_global("A"));
        assert!(mark_is_global("WORK"));
        assert!(!mark_is_global("a"));
        assert!(!mark_is_global("work"));
        assert!(!mark_is_global("Work")); // mixed -> local
        assert!(!mark_is_global("1")); // no letters -> local
        assert!(!mark_is_global(""));
    }

    #[test]
    fn marks_vec_flattens_sorted() {
        let mut global = MarkMap::new();
        global.insert("A".into(), WindowId::from_raw(7));
        let mut p0 = MarkMap::new();
        p0.insert("b".into(), WindowId::from_raw(1));
        p0.insert("a".into(), WindowId::from_raw(2));
        let mut p1 = MarkMap::new();
        p1.insert("a".into(), WindowId::from_raw(3));
        let rows = marks_vec(&global, [(0u64, &p0), (1u64, &p1)].into_iter(), |id| {
            if id == WindowId::from_raw(7) {
                2
            } else {
                0
            }
        });
        assert_eq!(
            rows,
            vec![
                MarkRow { scope: "global".into(), name: "A".into(), window: 7, plane: 2 },
                MarkRow { scope: "local".into(), name: "a".into(), window: 2, plane: 0 },
                MarkRow { scope: "local".into(), name: "a".into(), window: 3, plane: 1 },
                MarkRow { scope: "local".into(), name: "b".into(), window: 1, plane: 0 },
            ]
        );
    }
}
