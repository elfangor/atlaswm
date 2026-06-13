//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.

pub mod geometry;
pub mod layout;
mod node;
mod resize;
mod zoom;
pub mod viewport;

pub use geometry::{Point, Rect, Size};
pub use layout::{Dir, Layout, WindowId};
pub use resize::{Axis, ResizeTarget, SeamGrab, SeamTarget, MIN_FLOAT_PX};
pub use viewport::Viewport;
