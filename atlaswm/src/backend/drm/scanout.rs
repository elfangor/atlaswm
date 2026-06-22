//! Per-CRTC direct-scanout state, derived from smithay's `RenderFrameResult`,
//! for the `debug { trace }` observability: does a fullscreen window reach a
//! KMS plane (direct scan-out) or get GPU-composited? Pure — no DRM types.

/// Which planes the last frame used. `primary_scanout` true = a client element
/// was assigned to the primary plane (direct scan-out) instead of being
/// composited via the swapchain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanoutState {
    pub primary_scanout: bool,
    pub overlays: usize,
    pub cursor_plane: bool,
}

/// Diagnostic record for why a fullscreen window is NOT being directly
/// scanned out. Read-only; computed on demand for `atlasctl query scanout`.
///
/// Direct scan-out (primary-plane promotion) requires:
/// - The client buffer SPANS the output exactly (`spans` = true).
/// - The surface's opaque region covers its entire logical size (`opaque` = true).
/// - The dmabuf format+modifier is accepted by the KMS plane.
///
/// Any `false` here is a likely gate. `format`/`modifier` let you cross-check
/// the client's dmabuf against the plane's accepted format list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FullscreenDiag {
    /// Fullscreen window id (WindowId::raw()).
    pub id: u64,
    /// Raw client buffer size in pixels, or (0, 0) if no buffer is attached.
    pub buffer: (i32, i32),
    /// Output mode size in pixels the client must match for direct scan-out.
    pub output: (i32, i32),
    /// Buffer covers the output (buffer.w >= output.w && buffer.h >= output.h).
    pub spans: bool,
    /// The surface's opaque region covers its full logical surface size.
    /// False if no opaque region is declared or it does not cover the surface.
    pub opaque: bool,
    /// Dmabuf fourcc name (e.g. "Xrgb8888"), "shm" for a shm buffer, or
    /// "none" when no buffer is currently attached.
    pub format: String,
    /// Dmabuf modifier as hex (e.g. "0x0300000000000001"), or "n/a" for shm /
    /// no buffer.
    pub modifier: String,
}

impl std::fmt::Display for ScanoutState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "primary={} overlays={} cursor={}",
            if self.primary_scanout { "SCANOUT" } else { "composite" },
            self.overlays,
            if self.cursor_plane { "plane" } else { "composite" },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_reports_scanout_vs_composite() {
        let s = ScanoutState { primary_scanout: true, overlays: 2, cursor_plane: true };
        assert_eq!(s.to_string(), "primary=SCANOUT overlays=2 cursor=plane");
        let c = ScanoutState { primary_scanout: false, overlays: 0, cursor_plane: false };
        assert_eq!(c.to_string(), "primary=composite overlays=0 cursor=composite");
    }

    #[test]
    fn change_detection_is_inequality() {
        let a = ScanoutState { primary_scanout: false, overlays: 0, cursor_plane: false };
        let b = ScanoutState { primary_scanout: true, overlays: 0, cursor_plane: false };
        // a transition logs; steady state is silent; the first frame (None) logs.
        assert!(Some(a) != Some(b));
        assert!(Some(a) == Some(a));
        assert_ne!(None, Some(a));
    }
}
