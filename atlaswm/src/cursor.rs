//! DRM cursor sprite: under winit the host draws the cursor, but the DRM
//! backend must rasterize its own. Loads the system xcursor theme (the
//! "default"/"left_ptr" pointer) into a MemoryRenderBuffer, falling back to
//! a synthesized square so there is ALWAYS a visible cursor.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::utils::{Physical, Point, Transform};
use xcursor::parser::parse_xcursor;
use xcursor::CursorTheme;

/// The loaded cursor: a memory buffer plus its hotspot (px from top-left,
/// in the buffer's NATIVE/raw pixel coords — i.e. the same units as the
/// buffer's `buffer_scale`, `self.scale` below). The DRM render path treats
/// these native pixels as PHYSICAL pixels for the output it draws on, which
/// is only correct while `self.scale` matches that output's scale — see
/// `backend/drm/mod.rs`'s cursor block, which reloads via `load_cursor` when
/// they diverge.
pub struct CursorState {
    pub buffer: MemoryRenderBuffer,
    pub hotspot: Point<i32, Physical>,
    /// The output scale this sprite was loaded for (== the `MemoryRenderBuffer`
    /// buffer_scale passed to `from_slice`). Compared against the current
    /// output's scale by the DRM render path to decide whether to reload.
    pub scale: i32,
}

/// Load the themed pointer (XCURSOR_THEME / XCURSOR_SIZE env, defaults
/// "default" / 24) for a given output `scale`, falling back to a synthesized
/// square cursor. `scale` is clamped to >= 1 (a bad/zero scale must not
/// zero-size the request).
///
/// Scale math: we request a sprite sized `base_size * scale` so
/// `load_themed` (which already picks the closest-matching theme frame)
/// picks a native `scale`x-larger frame instead of upscaling the scale-1
/// one — e.g. base 24 at scale 2 requests 48 and typically gets a real 48px
/// frame. The chosen frame's raw pixels become the `MemoryRenderBuffer` with
/// `buffer_scale = scale`, so the buffer's LOGICAL size is unchanged
/// (`base_size`, `to_logical(scale) == pixel_size / scale`) — it just carries
/// `scale`x the pixels, so it renders crisp on a hi-dpi output instead of
/// being bilinearly upscaled from a scale-1 sprite. At `scale == 1` this is
/// exactly the pre-scale behaviour (requested == base_size, buffer_scale 1).
pub fn load_cursor(scale: i32) -> CursorState {
    let scale = scale.max(1);
    let size: u32 = std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let theme = std::env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".to_string());
    let requested = size.saturating_mul(scale as u32);
    if let Some(cs) = load_themed(&theme, requested, scale) {
        return cs;
    }
    tracing::warn!("cursor: no xcursor theme found; using a synthesized fallback");
    fallback(size, scale)
}

/// `size` is the already-scaled requested pixel size (`base_size * scale`,
/// computed by `load_cursor`); `scale` becomes the buffer's `buffer_scale`.
fn load_themed(theme: &str, size: u32, scale: i32) -> Option<CursorState> {
    let theme = CursorTheme::load(theme);
    let path = theme
        .load_icon("default")
        .or_else(|| theme.load_icon("left_ptr"))?;
    let bytes = std::fs::read(path).ok()?;
    let images = parse_xcursor(&bytes)?;
    // Pick the frame whose width is closest to the requested (scaled) size.
    let image = images
        .into_iter()
        .min_by_key(|img| (img.width as i32 - size as i32).abs())?;
    // buffer_scale = scale: the buffer holds `image.width x image.height`
    // NATIVE pixels but reports a LOGICAL size of pixel_size / scale, i.e.
    // ~base_size — see the `load_cursor` doc comment for the full chain.
    let buffer = MemoryRenderBuffer::from_slice(
        &image.pixels_rgba,
        Fourcc::Abgr8888, // pixels_rgba is [R,G,B,A] = little-endian ABGR8888
        (image.width as i32, image.height as i32),
        scale,
        Transform::Normal,
        None,
    );
    Some(CursorState {
        buffer,
        // xhot/yhot are native pixels of THIS frame, i.e. already in the same
        // `scale`x units as the buffer — no further scaling needed here.
        hotspot: Point::from((image.xhot as i32, image.yhot as i32)),
        scale,
    })
}

/// A guaranteed-visible fallback: an opaque white square with a 1px black
/// border, hotspot at the top-left. Only seen if no xcursor theme loads.
/// `size` is the unscaled base size (env `XCURSOR_SIZE` or its default); the
/// synthesized square's raw pixel dimensions are `size * scale` so it is
/// just as crisp on a hi-dpi output as a themed sprite would be, with
/// `buffer_scale = scale` keeping its LOGICAL footprint at `size`.
fn fallback(size: u32, scale: i32) -> CursorState {
    let logical = size.clamp(8, 64) as i32;
    // Clamp the scaled result: config only validates `scale >= 1` (no upper
    // bound), so a degenerate scale could overflow i32 here and produce a
    // negative w/h → panic in the `vec![...]` allocation below. Mirrors
    // `load_cursor`'s `saturating_mul` guard.
    let s = logical.saturating_mul(scale).clamp(8, 4096);
    let (w, h) = (s, s);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            let (r, g, b) = if border { (0, 0, 0) } else { (255, 255, 255) };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 255;
        }
    }
    let buffer = MemoryRenderBuffer::from_slice(
        &rgba,
        Fourcc::Abgr8888,
        (w, h),
        scale,
        Transform::Normal,
        None,
    );
    CursorState {
        buffer,
        hotspot: Point::from((0, 0)),
        scale,
    }
}
