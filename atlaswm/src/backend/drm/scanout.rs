//! Per-CRTC direct-scanout state, derived from smithay's `RenderFrameResult`,
//! for the `debug { trace }` observability: does a fullscreen window reach a
//! KMS plane (direct scan-out) or get GPU-composited? Pure — no DRM types.

/// Which planes the last frame used. `primary_scanout` true = a client element
/// was assigned to the primary plane (direct scan-out) instead of being
/// composited via the swapchain.
#[allow(dead_code)] // removed in Task 2 when wired
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanoutState {
    pub primary_scanout: bool,
    pub overlays: usize,
    pub cursor_plane: bool,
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
