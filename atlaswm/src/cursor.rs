//! DRM cursor sprite: under winit the host draws the cursor, but the DRM
//! backend must rasterize its own. Loads the system xcursor theme (the
//! "default"/"left_ptr" pointer) into a MemoryRenderBuffer, falling back to
//! a synthesized square so there is ALWAYS a visible cursor.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::utils::{Physical, Point, Transform};
use xcursor::parser::parse_xcursor;
use xcursor::CursorTheme;

/// The loaded cursor: a memory buffer plus its hotspot (px from top-left).
pub struct CursorState {
    pub buffer: MemoryRenderBuffer,
    pub hotspot: Point<i32, Physical>,
}

/// Load the themed pointer (XCURSOR_THEME / XCURSOR_SIZE env, defaults
/// "default" / 24), falling back to a synthesized square cursor.
pub fn load_cursor() -> CursorState {
    let size: u32 = std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let theme = std::env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".to_string());
    if let Some(cs) = load_themed(&theme, size) {
        return cs;
    }
    tracing::warn!("cursor: no xcursor theme found; using a synthesized fallback");
    fallback(size)
}

fn load_themed(theme: &str, size: u32) -> Option<CursorState> {
    let theme = CursorTheme::load(theme);
    let path = theme
        .load_icon("default")
        .or_else(|| theme.load_icon("left_ptr"))?;
    let bytes = std::fs::read(path).ok()?;
    let images = parse_xcursor(&bytes)?;
    // Pick the frame whose width is closest to the requested size.
    let image = images
        .into_iter()
        .min_by_key(|img| (img.width as i32 - size as i32).abs())?;
    let buffer = MemoryRenderBuffer::from_slice(
        &image.pixels_rgba,
        Fourcc::Abgr8888, // pixels_rgba is [R,G,B,A] = little-endian ABGR8888
        (image.width as i32, image.height as i32),
        1,
        Transform::Normal,
        None,
    );
    Some(CursorState {
        buffer,
        hotspot: Point::from((image.xhot as i32, image.yhot as i32)),
    })
}

/// A guaranteed-visible fallback: an opaque white square with a 1px black
/// border, hotspot at the top-left. Only seen if no xcursor theme loads.
fn fallback(size: u32) -> CursorState {
    let s = size.clamp(8, 64) as i32;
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
        1,
        Transform::Normal,
        None,
    );
    CursorState {
        buffer,
        hotspot: Point::from((0, 0)),
    }
}
