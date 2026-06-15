# Text rendering + jump-to-window label overlay — Implementation Plan (Spec B)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax.

**Goal:** An easymotion-style label overlay — `jump-to-window` puts a letter badge on every on-screen window (normal view + overview); pressing the letter focuses it via the existing `focus_window`. Requires a minimal text-rendering capability (fontdue) which this plan also builds.

**Architecture:** `text.rs` rasterizes a label string into a `MemoryRenderBuffer` (same buffer/element family as the DRM cursor) from a configurable font (path + bundled default). `labels.rs` is pure (assign keys to windows, hit-test a press). `AtlasState.labels: Option<LabelMode>` holds the active entries; a `jump-to-window` verb fills it; an input guard turns a label press into `focus_window`; both backends draw the badges screen-space, gated on `labels.is_some()` (behaviour-neutral otherwise).

**Tech Stack:** Rust, `fontdue` (new, pure-Rust), Smithay `MemoryRenderBuffer`/`MemoryRenderBufferRenderElement`, the `atlaswm` shell. Build/check ONLY via `nix develop -c cargo …`; **never `cargo fmt`**. Gate each task: `nix develop -c cargo build` + `cargo clippy --workspace --all-targets` + `cargo test --workspace`. Commit to master (project convention); trailer `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-jump-to-window-design.md`

> **Transient dead-code note:** like the marks feature, some pieces are unused until a later task wires them (`labels.rs` helpers until Task 4; `enter_labels` until its verb; the `Label` render path until labels exist). `dead_code` warnings are benign (no `-D warnings`); they clear by the end. Batch commits during inline execution if you want each gate warning-free.

---

## Task 1: `fontdue` + bundled font + `text.rs`

**Files:** `atlaswm/Cargo.toml`; `atlaswm/assets/` (new font + license); create `atlaswm/src/text.rs`; `atlaswm/src/main.rs` (`mod text;`).

- [ ] **Step 1: Add the dependency**

In `atlaswm/Cargo.toml`, under `[dependencies]`, add: `fontdue = "0.9"`.

- [ ] **Step 2: Add the bundled default font asset**

Create `atlaswm/assets/`. Place an OFL/public-domain monospace TTF there as `atlaswm/assets/default-font.ttf`, and its upstream license as `atlaswm/assets/default-font-LICENSE`. On NixOS a convenient permissive source is DejaVu Sans Mono:
```bash
mkdir -p atlaswm/assets
cp "$(fc-match --format=%{file} 'DejaVu Sans Mono')" atlaswm/assets/default-font.ttf
# copy the matching license text (DejaVu is a permissive Bitstream Vera derivative) into:
#   atlaswm/assets/default-font-LICENSE   (state the font name + source + license)
```
If `fc-match` is unavailable, use any OFL/PD monospace TTF (e.g. JetBrains Mono). The font keeps its OWN license (not the project MIT); the LICENSE file documents that.

- [ ] **Step 3: Write the failing smoke test (TDD)**

Create `atlaswm/src/text.rs` containing only the test first so it fails to compile:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_label_yields_a_nonempty_buffer() {
        let mut fr = FontRenderer::load(None); // bundled default
        let buf = fr.render_label("a", 24, [0, 0, 0, 255], [255, 255, 255, 255]);
        let (w, h) = buf.logical_size().into();
        assert!(w > 0 && h > 0, "label buffer has real dimensions");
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
```

- [ ] **Step 4: Run it (fails to compile — no FontRenderer)**

Run: `nix develop -c cargo test -p atlaswm text::` — expect compile failure.

- [ ] **Step 5: Implement `text.rs`** (above the test module)

```rust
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

/// Rasterizes label strings into cached `MemoryRenderBuffer`s.
pub struct FontRenderer {
    font: fontdue::Font,
    source: Option<PathBuf>,
    cache: HashMap<(String, u32, [u8; 4], [u8; 4]), MemoryRenderBuffer>,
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
        FontRenderer { font, source: path.and(source), cache: HashMap::new() }
    }

    /// The path this was loaded from (None = bundled default) — for reload diffing.
    pub fn source(&self) -> Option<&Path> {
        self.source.as_deref()
    }

    #[cfg(test)]
    fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// Rasterize `text` at `px` with `fg` over a `bg` chip into an RGBA
    /// `MemoryRenderBuffer` (cached by the full key). Colours are [r,g,b,a].
    pub fn render_label(&mut self, text: &str, px: u32, fg: [u8; 4], bg: [u8; 4]) -> MemoryRenderBuffer {
        let key = (text.to_string(), px, fg, bg);
        if let Some(buf) = self.cache.get(&key) {
            return buf.clone();
        }
        const PAD: i32 = 6;
        let size = px as f32;
        // Rasterize each glyph; collect (metrics, coverage) + total advance.
        let glyphs: Vec<(fontdue::Metrics, Vec<u8>)> =
            text.chars().map(|c| self.font.rasterize(c, size)).collect();
        let advance: i32 = glyphs.iter().map(|(m, _)| m.advance_width.ceil() as i32).sum();
        let line = px as i32; // generous line box for a single row of labels
        let w = (advance + 2 * PAD).max(1);
        let h = (line + 2 * PAD).max(1);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        // Fill background.
        for px4 in rgba.chunks_exact_mut(4) {
            px4.copy_from_slice(&bg);
        }
        // Composite glyphs left-to-right, baseline near the bottom of the box.
        let mut pen_x = PAD;
        let baseline = h - PAD - (line / 5); // small descender allowance
        for (m, cov) in &glyphs {
            for gy in 0..m.height as i32 {
                for gx in 0..m.width as i32 {
                    let a = cov[(gy * m.width as i32 + gx) as usize] as u32;
                    if a == 0 {
                        continue;
                    }
                    let x = pen_x + m.xmin + gx;
                    let y = baseline - (m.height as i32 - m.ymin) + gy;
                    if x < 0 || y < 0 || x >= w || y >= h {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    // alpha-blend fg over the existing (bg) pixel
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
        let buf = MemoryRenderBuffer::from_slice(
            &rgba,
            Fourcc::Abgr8888, // rgba bytes = little-endian ABGR8888 (matches cursor.rs)
            (w, h),
            1,
            Transform::Normal,
            None,
        );
        self.cache.insert(key, buf.clone());
        buf
    }
}
```

- [ ] **Step 6: Register the module** — add `mod text;` in `atlaswm/src/main.rs` (alphabetical: after `mod summon;`/`mod system_bell;` area — place near `mod tags;`).

- [ ] **Step 7: Run the tests** — `nix develop -c cargo test -p atlaswm text::` — expect 2 PASS. (`MemoryRenderBuffer::logical_size()` returns a `Size`; if the method name differs, check `cursor.rs`/smithay for the buffer's size accessor and adjust the test to read width/height.)

- [ ] **Step 8: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/Cargo.toml atlaswm/assets atlaswm/src/text.rs atlaswm/src/main.rs Cargo.lock
git commit -m "feat(text): fontdue label rasterizer + bundled default font"
```

---

## Task 2: `labels.rs` pure helpers

**Files:** create `atlaswm/src/labels.rs`; `atlaswm/src/main.rs` (`mod labels;`).

- [ ] **Step 1: Create the module with tests**

```rust
//! Pure jump-to-window label assignment: hand label characters to windows in a
//! caller-provided (spatial) order, and resolve a key press back to a window.
//! Rendering + the visible/overview window set live in the shell.
//! Spec: docs/superpowers/specs/2026-06-15-jump-to-window-design.md

use atlas_layout::WindowId;
use smithay::input::keyboard::Keysym;

/// One labelled window: the char shown, its keysym, and the window.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelEntry {
    pub label: char,
    pub key: Keysym,
    pub window: WindowId,
}

/// Zip `windows` (already in the desired spatial order) with label `keys`.
/// Windows past the key set get no label (dropped — the caller logs the count).
pub fn assign_labels(windows: &[WindowId], keys: &[char]) -> Vec<LabelEntry> {
    windows
        .iter()
        .zip(keys.iter())
        .map(|(&window, &label)| LabelEntry {
            label,
            key: Keysym::from_char(label),
            window,
        })
        .collect()
}

/// The window whose label key matches `pressed`, if any.
pub fn label_hit(entries: &[LabelEntry], pressed: Keysym) -> Option<WindowId> {
    entries.iter().find(|e| e.key == pressed).map(|e| e.window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_in_order_and_drops_surplus() {
        let w: Vec<WindowId> = (0..5).map(WindowId::from_raw).collect();
        let keys = ['a', 's', 'd'];
        let got = assign_labels(&w, &keys);
        assert_eq!(got.len(), 3, "surplus windows get no label");
        assert_eq!(got[0], LabelEntry { label: 'a', key: Keysym::from_char('a'), window: WindowId::from_raw(0) });
        assert_eq!(got[2].window, WindowId::from_raw(2));
    }

    #[test]
    fn hit_matches_key_else_none() {
        let w: Vec<WindowId> = (0..2).map(WindowId::from_raw).collect();
        let entries = assign_labels(&w, &['a', 's']);
        assert_eq!(label_hit(&entries, Keysym::from_char('s')), Some(WindowId::from_raw(1)));
        assert_eq!(label_hit(&entries, Keysym::from_char('z')), None);
    }
}
```

- [ ] **Step 2: Register** — `mod labels;` in `atlaswm/src/main.rs`.

- [ ] **Step 3: Run** — `nix develop -c cargo test -p atlaswm labels::` — expect 2 PASS. (`Keysym::from_char` exists in smithay's xkbcommon re-export; if the constructor differs, check how `config.rs` builds keysyms and mirror it.)

- [ ] **Step 4: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/labels.rs atlaswm/src/main.rs
git commit -m "feat(labels): pure label assignment + hit-test"
```

---

## Task 3: appearance config + FontRenderer on state

**Files:** `atlaswm/src/config.rs` (Config + ScalarOverrides + appearance parse + defaults + tests); `atlaswm/src/state.rs` (FontRenderer field + build in `new` + live-reload rebuild).

- [ ] **Step 1: Add config fields**

In `atlaswm/src/config.rs`, add to the resolved `Config` struct (near `border_*`):
```rust
    /// Label overlay font (TTF/OTF path); empty = the bundled default.
    pub font: String,
    /// Label badge glyph height in px.
    pub label_size: i32,
    /// Label glyph + chip colours (RGBA 0..1, like the other appearance colours).
    pub label_fg: [f32; 4],
    pub label_bg: [f32; 4],
    /// Characters offered as labels, in priority order (azerty-aware default).
    pub label_keys: String,
```
Mirror each in `ScalarOverrides` (as `Option<…>`), in `merged_with`, and in `resolve` with defaults: `font: ""`, `label_size: 24`, `label_fg: parse_color("#1a1b26")`, `label_bg: parse_color("#7aa1f7")`, `label_keys: "qsdfghjklm"` (azerty home row). Follow the EXACT pattern of the existing `border_focus`/`tab_active` fields (look them up and copy their plumbing through all four places).

- [ ] **Step 2: Parse them in the `appearance` block**

In the `"appearance"` section parser (the `match cname` over children), add arms — mirror `border-focus` for colours, `border-width` for the int, and `xkb-layout` for the strings (all via `single_arg`):
```rust
                        "font" => {
                            scalars.font = Some(
                                single_arg(child, "font")?.as_string()
                                    .ok_or("font: expected a string")?.to_owned(),
                            );
                        }
                        "label-size" => {
                            scalars.label_size = Some(parse_non_negative(
                                "label-size", single_arg(child, "label-size")?,
                            )?);
                        }
                        "label-fg" => {
                            scalars.label_fg = Some(parse_color(
                                single_arg(child, "label-fg")?.as_string()
                                    .ok_or("label-fg: expected a string")?,
                            )?);
                        }
                        "label-bg" => {
                            scalars.label_bg = Some(parse_color(
                                single_arg(child, "label-bg")?.as_string()
                                    .ok_or("label-bg: expected a string")?,
                            )?);
                        }
                        "label-keys" => {
                            scalars.label_keys = Some(
                                single_arg(child, "label-keys")?.as_string()
                                    .ok_or("label-keys: expected a string")?.to_owned(),
                            );
                        }
```

- [ ] **Step 3: Test the parse**

Add to `config.rs` tests:
```rust
#[test]
fn appearance_label_keys_parse() {
    let c = Config::parse("appearance { label-size 30  label-keys \"abc\"  font \"/x.ttf\" }").unwrap();
    assert_eq!(c.label_size, 30);
    assert_eq!(c.label_keys, "abc");
    assert_eq!(c.font, "/x.ttf");
    assert_eq!(Config::default().label_keys, "qsdfghjklm");
}
```

- [ ] **Step 4: FontRenderer on AtlasState**

In `atlaswm/src/state.rs`: add field `pub font: crate::text::FontRenderer,`. In `new`, build it from config:
```rust
        let font = crate::text::FontRenderer::load(
            (!config.font.is_empty()).then(|| std::path::Path::new(&config.font)),
        );
```
and add `font,` to the returned `Self { … }`. In the live-reload path (where the new `Config` is applied — find where `self.config = …` happens in `maybe_reload_config`/apply), rebuild the font ONLY when the path changed:
```rust
        let want = (!new_config.font.is_empty()).then(|| std::path::PathBuf::from(&new_config.font));
        if want.as_deref() != self.font.source() {
            self.font = crate::text::FontRenderer::load(want.as_deref());
        }
```
(Place this around the existing config application; use the actual local variable name for the freshly-loaded config.)

- [ ] **Step 5: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/config.rs atlaswm/src/state.rs
git commit -m "feat(text): appearance font/label-* config + FontRenderer on state"
```

---

## Task 4: label mode — state, verb, input guard

**Files:** `atlaswm/src/state.rs` (LabelMode types + `labels` field + `enter_labels`/`exit_labels`); `atlaswm/src/input.rs` (`KeyAction::JumpToWindow` + dispatch + key-path guard).

- [ ] **Step 1: State types + field**

In `atlaswm/src/state.rs` add (near the other mode state like `overview`):
```rust
    /// Active jump-to-window label overlay (None = not labelling).
    pub labels: Option<LabelMode>,
```
```rust
/// The active label overlay: the entries to draw + match against.
pub struct LabelMode {
    pub entries: Vec<crate::labels::LabelEntry>,
}
```
Init `labels: None` in `AtlasState::new`.

- [ ] **Step 2: enter/exit**

```rust
    /// Enter label mode: label the on-screen windows (active-plane visible
    /// windows, or every window in overview) in spatial (y,x) order.
    pub fn enter_labels(&mut self) {
        let keys: Vec<char> = self.config.label_keys.chars().collect();
        if keys.is_empty() {
            return;
        }
        // Collect (window, rect) for the labellable set.
        let mut wins: Vec<(WindowId, atlas_layout::Rect)> = if self.overview {
            self.planes
                .iter()
                .flat_map(|p| p.layout.placements())
                .collect()
        } else {
            let vis = self.viewport().visible_rect(); // pan.. + visible_size (see note)
            self.active_layout()
                .placements()
                .into_iter()
                .filter(|(_, r)| rects_intersect(*r, vis))
                .collect()
        };
        // Spatial order: top-to-bottom, then left-to-right.
        wins.sort_by_key(|(_, r)| (r.y, r.x));
        let ids: Vec<WindowId> = wins.iter().map(|(id, _)| *id).collect();
        let entries = crate::labels::assign_labels(&ids, &keys);
        if entries.len() < ids.len() && self.trace.is_enabled() {
            self.trace.log(&format!("labels: {} windows, {} keys", ids.len(), keys.len()));
        }
        if entries.is_empty() {
            return;
        }
        self.labels = Some(LabelMode { entries });
        self.sync_layout();
    }

    pub fn exit_labels(&mut self) {
        if self.labels.take().is_some() {
            self.sync_layout();
        }
    }
```
Add a small free helper `fn rects_intersect(a: atlas_layout::Rect, b: atlas_layout::Rect) -> bool` (standard AABB overlap) in state.rs, and a `Viewport::visible_rect()` returning `Rect { x: pan.x, y: pan.y, w: visible_size().w, h: visible_size().h }` in `atlas-layout/src/viewport.rs` (with a unit test) — OR compute the visible rect inline from `viewport().pan_point()` + `viewport().visible_size()` if you prefer not to add the method. (Pick one; the inline form avoids touching atlas-layout.)

- [ ] **Step 3: Verb + dispatch (`input.rs`)**

Add `JumpToWindow` to `KeyAction` (near `OverviewToggle`). Dispatch (in `handle_action`) — and it must be allowed to run while in overview (add it to the overview allow-list `matches!` alongside MarkJump/FocusWindow):
```rust
            KeyAction::JumpToWindow => self.enter_labels(),
```

- [ ] **Step 4: Parse the verb (`config.rs`)**

Add to `parse_action`: `"jump-to-window" => KeyAction::JumpToWindow,` (a plain verb, no arg). Add a one-line parse test asserting it maps.

- [ ] **Step 5: Input guard — selection/cancel**

In `atlaswm/src/input.rs`, in the keyboard key-press handling (where the `overview`/submap Escape handling lives, ~where `state.overview && raw == Keysym::Escape` is checked), add a guard that runs BEFORE normal bind dispatch when `self.labels.is_some()`:
```rust
// Jump-to-window label mode swallows all keys: a labelled key jumps, anything
// else (incl. Escape) cancels. Resolve against the press keysym.
if self.labels.is_some() {
    let hit = self
        .labels
        .as_ref()
        .and_then(|m| crate::labels::label_hit(&m.entries, keysym));
    self.exit_labels();
    if let Some(id) = hit {
        self.focus_window(id);
    }
    return; // consume the key either way
}
```
Use the same `keysym` the bind matcher uses (the layout-resolved press symbol). Place it so it intercepts before submap/normal handling but you can keep it after the raw modifier bookkeeping.

- [ ] **Step 6: Gate + commit**

```bash
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
git add atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/config.rs atlas-layout/src/viewport.rs
git commit -m "feat(labels): label mode state + jump-to-window verb + input guard"
```

(If you added `Viewport::visible_rect`, include atlas-layout in the commit; otherwise drop it.)

---

## Task 5: render the badges (both backends)

**Files:** `atlaswm/src/winit.rs` (`AtlasRenderElement::Label` variant + draw); `atlaswm/src/backend/drm/mod.rs` (draw).

This task mirrors the existing **cursor** element construction (`MemoryRenderBufferRenderElement::from_buffer` → wrapped element → prepended), but for each label entry, in BOTH backends, gated on `state.labels`.

- [ ] **Step 1: Add the render-element variant**

In `atlaswm/src/winit.rs`, in the `render_elements!`-style enum defining `AtlasRenderElement` (the block with `Cursor = MemoryRenderBufferRenderElement<R>`), add:
```rust
    Label = MemoryRenderBufferRenderElement<R>,
```

- [ ] **Step 2: A shared helper to build label elements**

Add a function (in `winit.rs`, `pub(crate)`) that turns the active `LabelMode` into screen-space render elements, given each entry's screen-space center. Because positions differ per view/backend, take the already-computed screen center per entry:
```rust
pub(crate) fn label_elements<R>(
    renderer: &mut R,
    font: &mut crate::text::FontRenderer,
    label_size: u32,
    fg: [u8; 4],
    bg: [u8; 4],
    placed: &[(MemoryRenderBuffer, Point<i32, Physical>)],
) -> Vec<AtlasRenderElement<R>>
where R: ImportAll + ImportMem
{ /* MemoryRenderBufferRenderElement::from_buffer(renderer, loc.to_f64(), &buf, None, None, None, Kind::Unspecified) -> AtlasRenderElement::Label, collect */ }
```
Simpler: build the `MemoryRenderBuffer` per entry from `font.render_label(&entry.label.to_string(), label_size, fg, bg)` at the call site, compute its top-left = center − buffer_size/2, and construct the element inline mirroring `drm/mod.rs:933`. Keep whatever shape is cleanest; the key facts: element = `MemoryRenderBufferRenderElement::from_buffer(renderer, top_left_f64_physical, &buf, None, None, None, Kind::Unspecified)` wrapped in `AtlasRenderElement::Label`, then into the backend's `LayerElement` wrapper with an IDENTITY rescale + relocate (screen-space, like the cursor/lock paths use), and **prepended** to the elements vec but **after** the cursor** (cursor stays topmost).

- [ ] **Step 3: winit backend — draw labels**

In the winit render (after `elements` is built at ~line 556, before `render_output`), when `state.labels.is_some()`, compute each entry's screen center and prepend label elements:
- **Normal view:** screen center = `(rect.center − pan) * zoom + content_offset` (the same transform `output_elements` applies to content — derive it from `vp`/`zoom`/`content_offset` already in scope). `rect` is the entry window's plane rect (look up via the active layout `rect_of`).
- **Overview:** use the overview `grid` (already built in the overview branch) to get each window's on-screen cell rect; center = that rect's center. Build labels in the overview branch instead.
Convert colours from the configured `[f32;4]` to `[u8;4]` (`(c*255) as u8`). Borrow note: capture `state.config.label_*` + take `&mut state.font` carefully relative to the `&mut backend` renderer borrow (mirror how `lock` is cloned out before the `&mut backend` borrow in the same function).

- [ ] **Step 4: DRM backend — draw labels**

In `render_surface` (drm/mod.rs), same logic: when `state.labels.is_some()`, build the label elements (normal: viewport transform with that output's `content_offset`/`vp`/`zoom`; overview: the grid) and push them into `cursor_elements` BEFORE the cursor push so the cursor ends up topmost after the `cursor_elements.into_iter().chain(elements)` prepend — i.e. order within the prepended block as `[cursor, labels…]`. Use `&mut device.renderer` like the cursor does.

- [ ] **Step 5: Gate + visual reasoning**

Run the full gate. There are no new unit tests here (render is display-gated). Verify by reasoning: with `labels = None` the new branches are skipped, so **non-label rendering is byte-identical** (state this in the commit). Build + clippy + workspace tests green.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "feat(labels): draw jump-to-window badges (both backends)"
```

---

## Task 6: config docs + drift

**Files:** `atlaswm/src/config.rs` (`DEFAULT_CONFIG`); `docs/config-reference.md`.

- [ ] **Step 1: Document the appearance keys + the verb**

In `DEFAULT_CONFIG`'s `appearance { … }` block, add the new keys with their defaults (so they're visible/tunable), e.g. after `border-float`:
```kdl
    // Jump-to-window label overlay (the "jump-to-window" bind). font "" =
    // bundled default; a path loads a TTF/OTF. label-keys is the alphabet
    // offered, in order (azerty home row by default).
    font ""
    label-size 24
    label-fg "#1a1b26"
    label-bg "#7aa1f7"
    label-keys "qsdfghjklm"
```
And in the `binds { }` comment block add a commented example:
```kdl
    // Jump-to-window: label every on-screen window, press the letter to focus.
    //   "Mod+slash" "jump-to-window"
```

- [ ] **Step 2: Mirror into `docs/config-reference.md`** — the IDENTICAL additions at the identical positions in the ```kdl block (the `config_reference_doc_matches_default_config` drift test compares byte-for-byte).

- [ ] **Step 3: Drift test + gate**

```bash
nix develop -c cargo test -p atlaswm config_reference_doc_matches_default_config
nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace
```

- [ ] **Step 4: Commit**

```bash
git add atlaswm/src/config.rs docs/config-reference.md
git commit -m "docs: document label-overlay appearance keys + jump-to-window bind"
```

---

## Self-review notes

- **Spec coverage:** fontdue + configurable font path + bundled default (Task 1/3); render_label → MemoryRenderBuffer (Task 1); `Label` element + both backends (Task 5); `jump-to-window` verb + transient mode (Task 4); visible/overview scope + spatial order + surplus-unlabelled-logged (Task 4); configurable label-keys/size/colours (Task 3/6); selection via `focus_window`, Escape/other cancels (Task 4); azerty-aware default keys (Task 3); no IPC (omitted by design); badge centred (Task 5). Out-of-scope items (font-by-name, rich text, bar/titles wiring) not built.
- **Type consistency:** `FontRenderer::{load(Option<&Path>), render_label(&str,u32,[u8;4],[u8;4])->MemoryRenderBuffer, source()->Option<&Path>}`; `labels::{LabelEntry{label,key,window}, assign_labels(&[WindowId],&[char]), label_hit(&[LabelEntry],Keysym)}`; `AtlasState.labels: Option<LabelMode{entries}>`, `font: FontRenderer`; `KeyAction::JumpToWindow`; config `font/label_size/label_fg/label_bg/label_keys`. Consistent across tasks.
- **Green at each commit:** transient dead-code (labels helpers until Task 4, enter_labels until its verb, Label path until Task 5) is benign; batch commits if a warning-free gate is wanted.
- **Display-gated:** all on-screen behaviour (badges, positions, font/colours, azerty keys, the jump) needs a real session — only the rasterizer dimensions, label assignment, hit-test, and config parse are unit-tested. The Task 5 render must be reasoned byte-identical when `labels = None`.
- **Risk:** Task 5 (render integration) and Task 1's exact fontdue/MemoryRenderBuffer API calls are the highest-uncertainty; verify method names against `cursor.rs` + the installed `fontdue`/smithay during implementation and adjust (e.g. `logical_size`, `Kind::Unspecified`, `Keysym::from_char`).
