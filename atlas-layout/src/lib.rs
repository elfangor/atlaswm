//! Pure layout core for atlaswm. No Wayland or Smithay dependencies.

pub mod geometry;
pub mod layout;
pub mod node;

pub use geometry::{Point, Rect, Size};
pub use layout::{Dir, Layout, WindowId};
