//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.

pub mod anim;
#[cfg(test)]
mod fuzz;
pub mod geometry;
#[cfg(any(test, debug_assertions))]
mod invariants;
pub mod layout;
mod node;
mod resize;
pub mod viewport;

pub use anim::{AnimClock, Easing, OpenAnim, PointAnim, SizeAnim};
pub use geometry::{rotated_output_size, Point, Rect, Size};
pub use layout::{Dir, Layout, WindowId, MIN_SIZE_FLOOR};
pub use resize::{
    float_edge_segments, float_resize_edges, Axis, ResizeTarget, SeamGrab, SeamTarget, MIN_FLOAT_PX,
};
pub use viewport::Viewport;
