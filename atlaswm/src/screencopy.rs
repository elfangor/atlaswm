//! wlr-screencopy-unstable-v1 (shm, full-output): lets a wlroots-style
//! screencast client (xdg-desktop-portal-wlr) capture a monitor. Smithay 0.7
//! has no helper, so the two globals are hand-wired here (the pattern
//! `system_bell.rs` uses). Frames are serviced in the DRM render path.

/// Whether a client's shm buffer geometry matches the advertised capture
/// (the output's full size). Stride may be padded (>=). Format equality is
/// checked separately by the caller against the advertised wl_shm format.
pub fn shm_dims_ok(buf_w: i32, buf_h: i32, buf_stride: i32, out_w: i32, out_h: i32) -> bool {
    out_w > 0 && out_h > 0 && buf_w == out_w && buf_h == out_h && buf_stride >= out_w * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_buffer_ok() {
        assert!(shm_dims_ok(1920, 1080, 1920 * 4, 1920, 1080));
    }

    #[test]
    fn padded_stride_ok() {
        assert!(shm_dims_ok(1920, 1080, 1920 * 4 + 64, 1920, 1080));
    }

    #[test]
    fn wrong_size_rejected() {
        assert!(!shm_dims_ok(1280, 1080, 1280 * 4, 1920, 1080));
        assert!(!shm_dims_ok(1920, 720, 1920 * 4, 1920, 1080));
    }

    #[test]
    fn short_stride_rejected() {
        assert!(!shm_dims_ok(1920, 1080, 1920 * 4 - 4, 1920, 1080));
    }

    #[test]
    fn zero_output_rejected() {
        assert!(!shm_dims_ok(0, 0, 0, 0, 0));
    }
}
