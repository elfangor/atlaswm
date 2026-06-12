//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.

pub mod geometry;
pub mod layout;
mod node;
mod resize;

pub use geometry::{Point, Rect, Size};
pub use layout::{Dir, Layout, WindowId};
pub use resize::{Axis, SeamGrab, SeamTarget, MIN_FLOAT_PX};
