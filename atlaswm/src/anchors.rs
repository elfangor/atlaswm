//! Pure anchor bookkeeping: per-plane named viewport points. An anchor is
//! a plane coordinate (a bookmark into pan space), stored per plane. Like
//! tags, anchors are shell-side metadata independent of layout geometry.
//! Spec: docs/superpowers/specs/2026-06-13-plane-anchors-design.md

use std::collections::BTreeMap;

use atlas_layout::Point;

/// One plane's anchors: name → plane point, sorted by name.
pub type AnchorMap = BTreeMap<String, Point>;

/// One row of `query anchors`: which plane, the name, and the point.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorRow {
    pub plane: u64,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// Seed config-declared anchors into a plane's map (startup + reload):
/// insert/overwrite each. Additive — never removes a non-config name.
pub fn seed_config_anchors(map: &mut AnchorMap, config_anchors: &[(String, Point)]) {
    for (name, point) in config_anchors {
        map.insert(name.clone(), *point);
    }
}

/// Flatten every plane's anchors into rows for `query anchors`, sorted by
/// (plane, name). `planes` yields `(plane_ordinal, &AnchorMap)`.
pub fn anchors_vec<'a>(
    planes: impl Iterator<Item = (u64, &'a AnchorMap)>,
) -> Vec<AnchorRow> {
    let mut rows: Vec<AnchorRow> = planes
        .flat_map(|(plane, map)| {
            map.iter().map(move |(name, p)| AnchorRow {
                plane,
                name: name.clone(),
                x: p.x,
                y: p.y,
            })
        })
        .collect();
    rows.sort_by(|a, b| (a.plane, &a.name).cmp(&(b.plane, &b.name)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_inserts_and_overwrites() {
        let mut m = AnchorMap::new();
        m.insert("a".into(), Point { x: 1, y: 1 });
        seed_config_anchors(
            &mut m,
            &[("a".into(), Point { x: 9, y: 9 }), ("b".into(), Point { x: 2, y: 2 })],
        );
        assert_eq!(m.get("a"), Some(&Point { x: 9, y: 9 })); // overwritten
        assert_eq!(m.get("b"), Some(&Point { x: 2, y: 2 })); // added
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn anchors_vec_flattens_sorted_skips_empty() {
        let mut p0 = AnchorMap::new();
        p0.insert("mail".into(), Point { x: 10, y: 20 });
        p0.insert("code".into(), Point { x: 0, y: 0 });
        let mut p1 = AnchorMap::new();
        p1.insert("chat".into(), Point { x: 5, y: 5 });
        let empty = AnchorMap::new();
        let rows = anchors_vec([(0u64, &p0), (1u64, &p1), (2u64, &empty)].into_iter());
        assert_eq!(
            rows,
            vec![
                AnchorRow { plane: 0, name: "code".into(), x: 0, y: 0 },
                AnchorRow { plane: 0, name: "mail".into(), x: 10, y: 20 },
                AnchorRow { plane: 1, name: "chat".into(), x: 5, y: 5 },
            ]
        );
    }
}
