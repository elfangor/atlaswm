//! Backend abstraction: winit (nested dev) and DRM (real session) share
//! the compositor state; only graphics/presentation differs. The DRM
//! variant lands in a later M5 task.

pub mod drm;
use smithay::backend::{renderer::gles::GlesRenderer, winit::WinitGraphicsBackend};

pub enum Backend {
    Winit(WinitGraphicsBackend<GlesRenderer>),
}

impl Backend {
    /// The winit graphics backend, or panic (only valid in the winit path).
    pub fn winit_mut(&mut self) -> &mut WinitGraphicsBackend<GlesRenderer> {
        match self {
            Backend::Winit(b) => b,
        }
    }

    /// Immutable winit graphics backend access (for `window_size()` etc.).
    pub fn winit(&self) -> &WinitGraphicsBackend<GlesRenderer> {
        match self {
            Backend::Winit(b) => b,
        }
    }
}
