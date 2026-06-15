//! Pure jump-to-window label assignment: hand label characters to windows in a
//! caller-provided (spatial) order, and resolve a key press back to a window.
//! Rendering + the visible/overview window set live in the shell.
//! Spec: docs/superpowers/specs/2026-06-15-jump-to-window-design.md

use atlas_layout::WindowId;
use smithay::input::keyboard::{xkb, Keysym};

/// One labelled window: the char shown, its keysym, and the window.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelEntry {
    pub label: char,
    pub key: Keysym,
    pub window: WindowId,
}

/// The keysym a label character resolves to (so a press can be matched). The
/// label char IS what's displayed and pressed, so its unicode keysym is what
/// the keyboard reports for that key on any layout.
fn char_keysym(c: char) -> Keysym {
    xkb::utf32_to_keysym(c as u32)
}

/// Zip `windows` (already in the desired spatial order) with label `keys`.
/// Windows past the key set get no label (dropped — the caller logs the count).
pub fn assign_labels(windows: &[WindowId], keys: &[char]) -> Vec<LabelEntry> {
    windows
        .iter()
        .zip(keys.iter())
        .map(|(&window, &label)| LabelEntry { label, key: char_keysym(label), window })
        .collect()
}

/// The window whose label key matches `pressed`, if any.
pub fn label_hit(entries: &[LabelEntry], pressed: Keysym) -> Option<WindowId> {
    entries.iter().find(|e| e.key == pressed).map(|e| e.window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_in_order_and_drops_surplus() {
        let w: Vec<WindowId> = (0..5).map(WindowId::from_raw).collect();
        let keys = ['a', 's', 'd'];
        let got = assign_labels(&w, &keys);
        assert_eq!(got.len(), 3, "surplus windows get no label");
        assert_eq!(
            got[0],
            LabelEntry { label: 'a', key: char_keysym('a'), window: WindowId::from_raw(0) }
        );
        assert_eq!(got[2].window, WindowId::from_raw(2));
    }

    #[test]
    fn hit_matches_key_else_none() {
        let w: Vec<WindowId> = (0..2).map(WindowId::from_raw).collect();
        let entries = assign_labels(&w, &['a', 's']);
        assert_eq!(label_hit(&entries, char_keysym('s')), Some(WindowId::from_raw(1)));
        assert_eq!(label_hit(&entries, char_keysym('z')), None);
    }
}
