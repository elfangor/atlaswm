//! zwp_pointer_constraints_v1: pointer-lock (mouse-look) + confine. The motion
//! path (lock pins + relative-only, confine clamps) lives in `input.rs`; this
//! module advertises the global, handles constraint creation, and provides the
//! confine clamp.

use smithay::{
    delegate_pointer_constraints,
    input::pointer::PointerHandle,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle},
    wayland::pointer_constraints::PointerConstraintsHandler,
};

use crate::state::AtlasState;

impl PointerConstraintsHandler for AtlasState {
    fn new_constraint(&mut self, _surface: &WlSurface, _pointer: &PointerHandle<Self>) {
        // The constraint activates lazily in `pointer_moved` when the focused
        // surface is hovered (the standard policy); nothing to do on creation.
        if self.trace.is_enabled() {
            self.trace.log("pointer constraint created");
        }
    }

    fn cursor_position_hint(
        &mut self,
        _surface: &WlSurface,
        _pointer: &PointerHandle<Self>,
        _location: Point<f64, Logical>,
    ) {
        // The hint is stored by Smithay on the LockedPointer; no action needed.
    }
}

delegate_pointer_constraints!(AtlasState);

/// Clamp `p` (logical coords) into `rect`. Used to confine the pointer to a
/// surface's rect. A point inside passes through; outside is clamped to the
/// nearest edge. An empty rect returns its origin.
// Consumed by the confine motion path in `input.rs` (a later task); the unit
// tests below exercise it now.
#[allow(dead_code)]
pub fn clamp_point(
    p: Point<f64, Logical>,
    rect: Rectangle<f64, Logical>,
) -> Point<f64, Logical> {
    let max_x = (rect.loc.x + (rect.size.w - 1.0).max(0.0)).max(rect.loc.x);
    let max_y = (rect.loc.y + (rect.size.h - 1.0).max(0.0)).max(rect.loc.y);
    Point::from((p.x.clamp(rect.loc.x, max_x), p.y.clamp(rect.loc.y, max_y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), (w, h).into())
    }

    #[test]
    fn clamp_point_inside_passes_through() {
        let r = rect(10.0, 10.0, 100.0, 100.0);
        assert_eq!(clamp_point(Point::from((50.0, 50.0)), r), Point::from((50.0, 50.0)));
    }

    #[test]
    fn clamp_point_outside_clamps_to_edge() {
        let r = rect(10.0, 10.0, 100.0, 100.0);
        let c = clamp_point(Point::from((999.0, 999.0)), r);
        assert!((c.x - 109.0).abs() < 1.0 && (c.y - 109.0).abs() < 1.0, "got {c:?}");
        assert_eq!(clamp_point(Point::from((-5.0, -5.0)), r), Point::from((10.0, 10.0)));
    }
}
