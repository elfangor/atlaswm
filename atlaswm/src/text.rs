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
/// One panel string: its text, its line box's top-left, its colour.
pub type PanelItem = (String, (i32, i32), [u8; 4]);
/// The last panel's inputs: items, size, px, bg, corner radius.
type PanelKey = (Vec<PanelItem>, (i32, i32), u32, [u8; 4], i32);

/// `c` (straight alpha) premultiplied, its alpha scaled by `cover` (0..=1).
fn premultiply(c: [u8; 4], cover: f32) -> [u8; 4] {
    let a = c[3] as f32 / 255.0 * cover;
    let ch = |v: u8| (v as f32 * a).round() as u8;
    [ch(c[0]), ch(c[1]), ch(c[2]), (a * 255.0).round() as u8]
}

/// Rasterizes label strings and panels into cached `MemoryRenderBuffer`s.
pub struct FontRenderer {
    font: fontdue::Font,
    source: Option<PathBuf>,
    cache: HashMap<LabelKey, CachedLabel>,
    panel: Option<(PanelKey, MemoryRenderBuffer)>,
    fitted: Option<(FitKey, FitResult)>,
}

/// A `fit_panel` request: the panel, its largest font size, the room.
type FitKey = (crate::overlay::Panel, u32, (i32, i32));
/// A `fit_panel` answer: the layout, the font size, the line height.
type FitResult = (crate::overlay::PanelLayout, u32, i32);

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
        FontRenderer { font, source, cache: HashMap::new(), panel: None, fitted: None }
    }

    /// Lay `panel` out at the largest font size up to `max_px` that fits
    /// `room` (`overlay::fit_panel`); returns the layout, the font size and
    /// its line height. Caches the last answer: the search measures every
    /// string at each size, and a panel's output redraws it every frame.
    pub fn fit_panel(
        &mut self,
        panel: &crate::overlay::Panel,
        max_px: u32,
        room: (i32, i32),
    ) -> FitResult {
        if let Some(((p, m, r), result)) = &self.fitted {
            if p == panel && *m == max_px && *r == room {
                return result.clone();
            }
        }
        let (layout, px) = crate::overlay::fit_panel(
            panel,
            max_px,
            room,
            |px| self.line_height(px),
            |s, px| self.measure(s, px),
        );
        let result = (layout, px, self.line_height(px));
        self.fitted = Some(((panel.clone(), max_px, room), result.clone()));
        result
    }

    /// The path this was loaded from (`None` = bundled default) — for reload diffing.
    pub fn source(&self) -> Option<&Path> {
        self.source.as_deref()
    }

    /// The font's (ascent, descent) at `px`, both positive: the line box
    /// every glyph sits in, on one baseline.
    fn line_box(&self, px: u32) -> (i32, i32) {
        match self.font.horizontal_line_metrics(px as f32) {
            Some(l) => (l.ascent.ceil() as i32, (-l.descent).ceil() as i32),
            None => (px as i32 * 4 / 5, px as i32 / 5),
        }
    }

    /// Extra space between panel lines, split above and below the text.
    fn leading(px: u32) -> i32 {
        px as i32 / 3
    }

    /// The height of one panel line at `px`.
    pub fn line_height(&self, px: u32) -> i32 {
        let (ascent, descent) = self.line_box(px);
        ascent + descent + Self::leading(px)
    }

    /// The width of `text` at `px`: its glyph advances.
    pub fn measure(&self, text: &str, px: u32) -> i32 {
        text.chars().map(|c| self.font.metrics(c, px as f32).advance_width.ceil() as i32).sum()
    }

    /// Draw `text` into premultiplied `rgba` (`w` x `h`), its pen starting at
    /// `x` on the `baseline` row, `fg` (straight alpha) over what's there.
    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &self,
        rgba: &mut [u8],
        (w, h): (i32, i32),
        x: i32,
        baseline: i32,
        text: &str,
        px: u32,
        fg: [u8; 4],
    ) {
        let mut pen_x = x;
        for ch in text.chars() {
            let (m, cov) = self.font.rasterize(ch, px as f32);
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
                    let sa = a * fg[3] as u32 / 255;
                    for c in 0..3 {
                        let dst = rgba[i + c] as u32;
                        rgba[i + c] = ((fg[c] as u32 * sa + dst * (255 - sa)) / 255) as u8;
                    }
                    let da = rgba[i + 3] as u32;
                    rgba[i + 3] = (sa + da * (255 - sa) / 255) as u8;
                }
            }
            pen_x += m.advance_width.ceil() as i32;
        }
    }

    /// Rasterize `text` at `px` with `fg` glyphs over a `bg` chip into raw RGBA
    /// bytes (premultiplied); returns `(width, height, rgba)`. Pure on the
    /// loaded font — the testable core of `render_label`. Colours are
    /// `[r, g, b, a]`, straight alpha.
    fn rasterize_label(
        &self,
        text: &str,
        px: u32,
        fg: [u8; 4],
        bg: [u8; 4],
    ) -> (i32, i32, Vec<u8>) {
        let (ascent, descent) = self.line_box(px);
        let w = (self.measure(text, px) + 2 * PAD).max(1);
        let h = (ascent + descent + 2 * PAD).max(1);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        rgba.as_chunks_mut::<4>().0.fill(premultiply(bg, 1.0));
        self.draw_text(&mut rgba, (w, h), PAD, PAD + ascent, text, px, fg);
        (w, h, rgba)
    }

    /// Rasterize a panel: a `size` box of `bg` with corners rounded to
    /// `radius`, each item's text drawn on its line. Premultiplied RGBA; the
    /// testable core of `render_panel`.
    fn rasterize_panel(
        &self,
        items: &[PanelItem],
        size: (i32, i32),
        px: u32,
        bg: [u8; 4],
        radius: i32,
    ) -> Vec<u8> {
        let (w, h) = (size.0.max(1), size.1.max(1));
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let r = radius.min(w / 2).min(h / 2) as f32;
        let (wf, hf) = (w as f32, h as f32);
        for (i, out) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5);
            // How far into a corner square this pixel is, per axis.
            let cx = (r - x).max(x - (wf - r)).max(0.0);
            let cy = (r - y).max(y - (hf - r)).max(0.0);
            let cover = if cx > 0.0 && cy > 0.0 {
                (r - (cx * cx + cy * cy).sqrt() + 0.5).clamp(0.0, 1.0)
            } else {
                1.0
            };
            *out = premultiply(bg, cover);
        }
        let (ascent, _) = self.line_box(px);
        let top = Self::leading(px) / 2 + ascent;
        for (text, (x, y), fg) in items {
            self.draw_text(&mut rgba, (w, h), *x, y + top, text, px, *fg);
        }
        rgba
    }

    /// Rasterize a panel into a `MemoryRenderBuffer` (see `rasterize_panel`).
    /// Caches the last one: a panel changes only on a toggle or a submap
    /// switch, while every frame of its output redraws it.
    pub fn render_panel(
        &mut self,
        items: Vec<PanelItem>,
        size: (i32, i32),
        px: u32,
        bg: [u8; 4],
        radius: i32,
    ) -> MemoryRenderBuffer {
        let key = (items, size, px, bg, radius);
        if let Some((k, buf)) = &self.panel {
            if *k == key {
                return buf.clone();
            }
        }
        let rgba = self.rasterize_panel(&key.0, size, px, bg, radius);
        let buf = MemoryRenderBuffer::from_slice(
            &rgba,
            Fourcc::Abgr8888, // rgba bytes = little-endian ABGR8888 (matches cursor.rs)
            (size.0.max(1), size.1.max(1)),
            1,
            Transform::Normal,
            None,
        );
        self.panel = Some((key, buf.clone()));
        buf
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
    fn panel_has_round_corners_a_solid_middle_and_its_text() {
        let fr = FontRenderer::load(None);
        let (w, h) = (120, 40);
        let bg = [20, 20, 30, 255];
        let items = vec![("Hi".to_string(), (10, 8), [255, 255, 255, 255])];
        let rgba = fr.rasterize_panel(&items, (w, h), 16, bg, 8);
        let px = |x: i32, y: i32| rgba.as_chunks::<4>().0[(y * w + x) as usize];
        assert_eq!(px(0, 0)[3], 0, "top-left corner is cut");
        assert_eq!(px(w - 1, h - 1)[3], 0, "bottom-right corner is cut");
        assert_eq!(px(w / 2, h - 2), bg, "the bottom middle is solid bg");
        assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 200), "the white text was drawn");
    }

    #[test]
    fn translucent_bg_is_premultiplied() {
        assert_eq!(premultiply([200, 100, 50, 128], 1.0), [100, 50, 25, 128]);
        assert_eq!(premultiply([200, 100, 50, 255], 0.0), [0, 0, 0, 0]);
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
