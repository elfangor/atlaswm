#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The logical footprint of an output of raw mode size `(mode_w, mode_h)`
/// under a rotation: 90°/270° swap width and height (a portrait monitor),
/// 0°/180° keep them. `rotated_quarter` = true for a quarter-turn (90/270).
/// Pure so it can be unit-tested away from a live Smithay `Output`.
pub fn rotated_output_size(mode_w: i32, mode_h: i32, rotated_quarter: bool) -> Size {
    if rotated_quarter {
        Size { w: mode_h, h: mode_w }
    } else {
        Size { w: mode_w, h: mode_h }
    }
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    /// True if `other` lies entirely inside `self`.
    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_edges() {
        let r = Rect::new(10, 20, 30, 40);
        assert_eq!(r.right(), 40);
        assert_eq!(r.bottom(), 60);
    }

    #[test]
    fn rotated_output_size_swaps_on_quarter_turn() {
        assert_eq!(rotated_output_size(1920, 1080, false), Size { w: 1920, h: 1080 });
        assert_eq!(rotated_output_size(1920, 1080, true), Size { w: 1080, h: 1920 });
    }

    #[test]
    fn rotated_output_combined_width() {
        // A 1920x1080 landscape next to a 1920x1080 portrait (rotated 90):
        // combined logical width = 1920 + 1080, height = max(1080, 1920).
        let a = rotated_output_size(1920, 1080, false);
        let b = rotated_output_size(1920, 1080, true);
        assert_eq!(a.w + b.w, 1920 + 1080);
        assert_eq!(a.h.max(b.h), 1920);
    }

    #[test]
    fn rect_contains_rect() {
        let outer = Rect::new(0, 0, 100, 100);
        assert!(outer.contains_rect(&Rect::new(10, 10, 50, 50)));
        assert!(outer.contains_rect(&outer));
        assert!(!outer.contains_rect(&Rect::new(60, 0, 50, 50)));
        assert!(!outer.contains_rect(&Rect::new(0, -1, 10, 10)));
    }
}
