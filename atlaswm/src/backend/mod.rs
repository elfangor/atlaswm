//! Backend abstraction: winit (nested dev) and DRM (real session) share
//! the compositor state; only graphics/presentation differs.

pub mod drm;
use drm::DrmBackend;
use smithay::backend::{renderer::gles::GlesRenderer, winit::WinitGraphicsBackend};

// The two variants differ a lot in size (the winit graphics backend is
// ~6.5 KiB, DrmBackend ~136 B), but exactly one `Backend` exists per
// session and it lives behind `Option` in the state — boxing would only
// add an allocation and indirection for no benefit.
#[allow(clippy::large_enum_variant)]
pub enum Backend {
    Winit(WinitGraphicsBackend<GlesRenderer>),
    Drm(DrmBackend),
}

impl Backend {
    /// True for the DRM backend — a standalone session driving the GPU
    /// directly, vs nested under a host compositor (winit). Drives the
    /// backend-aware `Mod` default (Super on a session, Alt nested).
    pub fn is_session(&self) -> bool {
        matches!(self, Backend::Drm(_))
    }

    /// The winit graphics backend, or panic (only valid in the winit path).
    pub fn winit_mut(&mut self) -> &mut WinitGraphicsBackend<GlesRenderer> {
        match self {
            Backend::Winit(b) => b,
            Backend::Drm(_) => panic!("winit_mut() called on the DRM backend"),
        }
    }

    /// Immutable winit graphics backend access (for `window_size()` etc.).
    pub fn winit(&self) -> &WinitGraphicsBackend<GlesRenderer> {
        match self {
            Backend::Winit(b) => b,
            Backend::Drm(_) => panic!("winit() called on the DRM backend"),
        }
    }
}
