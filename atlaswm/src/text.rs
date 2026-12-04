//! Minimal text rendering: rasterize a short label string into a
//! `MemoryRenderBuffer` (the same buffer/element family the DRM cursor uses),
//! from a configurable font (a config path, else a bundled default). Built as
//! a reusable capability; its only consumer today is the jump-to-window label
//! overlay. Spec: docs/superpowers/specs/2026-06-15-jump-to-window-design.md

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::utils::Transform;

/// A permissively-licensed monospace font baked into the binary (its own
/// license lives at assets/default-font-LICENSE). Used when no config font is
/// set or a configured one fails to load.
static DEFAULT_FONT: &[u8] = include_bytes!("../assets/default-font.ttf");

/// Padding (px) around the glyphs inside a label chip.
const PAD: i32 = 6;

/// Cache key: (text, px size, fg, bg).
type LabelKey = (String, u32, [u8; 4], [u8; 4]);
/// Cache value: the rasterized buffer + its (width, height) px.
type CachedLabel = (MemoryRenderBuffer, i32, i32);

/// Rasterizes label strings into cached `MemoryRenderBuffer`s.
pub struct FontRenderer {
    font: fontdue::Font,
    source: Option<PathBuf>,
    cache: HashMap<LabelKey, CachedLabel>,
}

impl FontRenderer {
    /// Load the font at `path` (TTF/OTF); fall back to the bundled default when
    /// `None`, unreadable, or unparseable (logged).
    pub fn load(path: Option<&Path>) -> Self {
        let (bytes, source) = match path {
            Some(p) => match std::fs::read(p) {
                Ok(b) => (b, Some(p.to_path_buf())),
                Err(e) => {
                    tracing::warn!("font {p:?}: {e}; using the bundled default");
                    (DEFAULT_FONT.to_vec(), None)
                }
            },
            None => (DEFAULT_FONT.to_vec(), None),
        };
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .unwrap_or_else(|e| {
                tracing::warn!("font parse failed ({e}); using the bundled default");
                fontdue::Font::from_bytes(DEFAULT_FONT, fontdue::FontSettings::default())
                    .expect("bundled font parses")
            });
        FontRenderer { font, source, cache: HashMap::new() }
    }

    /// The path this was loaded from (`None` = bundled default) — for reload diffing.
    pub fn source(&self) -> Option<&Path> {
        self.source.as_deref()
    }

    /// Rasterize `text` at `px` with `fg` glyphs over a `bg` chip into raw RGBA
    /// bytes; returns `(width, height, rgba)`. Pure on the loaded font — the
    /// testable core of `render_label`. Colours are `[r, g, b, a]`.
    fn rasterize_label(
        &self,
        text: &str,
        px: u32,
        fg: [u8; 4],
        bg: [u8; 4],
    ) -> (i32, i32, Vec<u8>) {
        let size = px as f32;
        let glyphs: Vec<(fontdue::Metrics, Vec<u8>)> =
            text.chars().map(|c| self.font.rasterize(c, size)).collect();
        let advance: i32 = glyphs.iter().map(|(m, _)| m.advance_width.ceil() as i32).sum();
        // The line box from the font's own ascent/descent (descent < 0), so
        // every glyph sits on one baseline with room for its tail.
        let (ascent, descent) = match self.font.horizontal_line_metrics(size) {
            Some(l) => (l.ascent.ceil() as i32, (-l.descent).ceil() as i32),
            None => (px as i32 * 4 / 5, px as i32 / 5),
        };
        let w = (advance + 2 * PAD).max(1);
        let h = (ascent + descent + 2 * PAD).max(1);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        rgba.as_chunks_mut::<4>().0.fill(bg);
        let mut pen_x = PAD;
        let baseline = PAD + ascent;
        for (m, cov) in &glyphs {
            for gy in 0..m.height as i32 {
                for gx in 0..m.width as i32 {
                    let a = cov[(gy * m.width as i32 + gx) as usize] as u32;
                    if a == 0 {
                        continue;
                    }
                    let x = pen_x + m.xmin + gx;
                    // fontdue: ymin = the bitmap's bottom edge relative to
                    // the baseline (negative for descenders), y up.
                    let y = baseline - (m.height as i32 + m.ymin) + gy;
                    if x < 0 || y < 0 || x >= w || y >= h {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..3 {
                        let src = fg[c] as u32;
                        let dst = rgba[i + c] as u32;
                        rgba[i + c] = ((src * a + dst * (255 - a)) / 255) as u8;
                    }
                    rgba[i + 3] = 255;
                }
            }
            pen_x += m.advance_width.ceil() as i32;
        }
        (w, h, rgba)
    }

    /// Rasterize `text` into a `MemoryRenderBuffer` plus its `(width, height)`
    /// px (so the caller can centre it), cached by the full key.
    pub fn render_label(
        &mut self,
        text: &str,
        px: u32,
        fg: [u8; 4],
        bg: [u8; 4],
    ) -> (MemoryRenderBuffer, i32, i32) {
        let key = (text.to_string(), px, fg, bg);
        if let Some((buf, w, h)) = self.cache.get(&key) {
            return (buf.clone(), *w, *h);
        }
        let (w, h, rgba) = self.rasterize_label(text, px, fg, bg);
        let buf = MemoryRenderBuffer::from_slice(
            &rgba,
            Fourcc::Abgr8888, // rgba bytes = little-endian ABGR8888 (matches cursor.rs)
            (w, h),
            1,
            Transform::Normal,
            None,
        );
        self.cache.insert(key, (buf.clone(), w, h));
        (buf, w, h)
    }

    #[cfg(test)]
    fn cache_len(&self) -> usize {
        self.cache.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterize_label_has_dims_and_draws_a_glyph() {
        let fr = FontRenderer::load(None); // bundled default
        let (w, h, rgba) = fr.rasterize_label("a", 24, [0, 0, 0, 255], [255, 255, 255, 255]);
        assert!(w > 0 && h > 0, "label has real dimensions");
        assert_eq!(rgba.len(), (w * h * 4) as usize, "buffer is w*h*4 bytes");
        let drew = rgba.as_chunks::<4>().0.iter().any(|p| *p != [255; 4]);
        assert!(drew, "a glyph rasterized (some pixel differs from the bg)");
    }

    /// The (top, bottom) rows holding ink, by comparing against the bg.
    fn ink_rows(w: i32, rgba: &[u8], bg: [u8; 4]) -> (i32, i32) {
        let rows: Vec<i32> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| **p != bg)
            .map(|(i, _)| i as i32 / w)
            .collect();
        (*rows.iter().min().unwrap(), *rows.iter().max().unwrap())
    }

    #[test]
    fn letters_share_one_baseline() {
        // `g` hangs below the baseline (fontdue ymin < 0): its top must line
        // up with `a`'s (both x-height) and its tail reach lower, not float up.
        let fr = FontRenderer::load(None);
        let (bg, fg) = ([0, 0, 0, 255], [255, 255, 255, 255]);
        let (wa, _, a) = fr.rasterize_label("a", 24, fg, bg);
        let (wg, _, g) = fr.rasterize_label("g", 24, fg, bg);
        let (a_top, a_bottom) = ink_rows(wa, &a, bg);
        let (g_top, g_bottom) = ink_rows(wg, &g, bg);
        assert!((a_top - g_top).abs() <= 1, "x-height tops differ: a {a_top}, g {g_top}");
        assert!(g_bottom > a_bottom, "g's tail ({g_bottom}) is not below a ({a_bottom})");
    }

    #[test]
    fn render_label_is_cached() {
        let mut fr = FontRenderer::load(None);
        let _ = fr.render_label("x", 24, [0, 0, 0, 255], [9, 9, 9, 255]);
        assert_eq!(fr.cache_len(), 1);
        let _ = fr.render_label("x", 24, [0, 0, 0, 255], [9, 9, 9, 255]);
        assert_eq!(fr.cache_len(), 1, "same key reuses the cache");
    }
}
