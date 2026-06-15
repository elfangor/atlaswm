# Text rendering + jump-to-window label overlay — design (Spec B)

**Status:** approved (brainstorm 2026-06-15), pending spec review.

**Context:** Spec B of the "window marks + jump-to-window" pair (Spec A —
window marks — shipped 2026-06-15). The user chose to build both halves; B is
the jump-to-window mechanism: an **easymotion-style label overlay** (press the
trigger → a letter badge on each window → press the letter → focus jumps there).
That needs **text rendering**, which atlaswm does not have (it only draws
solid-colour rects). So B is two layers: a minimal text-rendering capability,
then the overlay that consumes it. The landing reuses Spec A's
`AtlasState::focus_window(id)` (switch to the window's home plane → focus →
center). Text rendering is built as a reusable capability (it later unlocks the
interaction-feedback bar, window titles, a submap indicator) but THIS spec only
consumes it for labels.

## Goal

Bind a key that labels every on-screen window with a letter; pressing a letter
focuses that window (switching plane/exiting overview as needed). Works in
normal view (visible windows) and overview (all windows). The font, label
size/colours, and label key set are configurable.

---

## Layer 1 — Text rendering (`atlaswm/src/text.rs`)

### Rasterizer

Add the pure-Rust **`fontdue`** crate (no C deps — Nix-friendly, no flake
wrapping needed). A `FontRenderer` holds the loaded `fontdue::Font`, the source
path it was loaded from (for reload diffing), and a label cache.

```rust
pub struct FontRenderer {
    font: fontdue::Font,
    source: Option<PathBuf>,   // the config path it came from; None = bundled default
    cache: HashMap<LabelKey, MemoryRenderBuffer>,
}
type LabelKey = (String, u32, [u8; 4], [u8; 4]); // (text, px, fg, bg)
```

### Font source (configurable, with a bundled default)

- `FontRenderer::load(path: Option<&Path>) -> Self`: if `path` is set and the
  file reads + parses, use it; otherwise use a **bundled default font**
  (`include_bytes!`), logging on a failed user path.
- **Bundled default:** one OFL/public-domain monospace TTF (e.g. a single weight
  of DejaVu Sans Mono / JetBrains Mono), committed under `atlaswm/assets/` with
  its upstream license file kept alongside (the font is NOT under the project's
  MIT — its own license travels with it). ~100–700 KB baked into the binary;
  acceptable.
- **Live reload:** `AtlasState` rebuilds the `FontRenderer` when
  `appearance.font` changes (compared against `source` in the config-reload
  path); the label cache is dropped with it.

### Rasterizing a label

```rust
pub fn render_label(&mut self, text: &str, px: u32, fg: [u8; 4], bg: [u8; 4]) -> MemoryRenderBuffer
```

Lay the glyphs left-to-right (fontdue `rasterize` per char + advance), size an
RGBA buffer `= text_width + 2·pad  ×  line_height + 2·pad`, fill it with `bg`,
alpha-composite each glyph's coverage in `fg`, and build a `MemoryRenderBuffer`
(`Fourcc::Abgr8888` from the rgba pixels — the exact mechanism `cursor.rs` uses).
Cache by `LabelKey`; return a clone (cheap — `MemoryRenderBuffer` is cheaply
cloneable). `pad` is a small fixed inset so the chip frames the glyph.

### Render element

A new `AtlasRenderElement::Label = MemoryRenderBufferRenderElement<R>` variant
(same inner type as `Cursor`; added to the element enum in `winit.rs`). Labels
render **screen-space** (no pan/zoom), z-ordered **above content + layer
surfaces, below the cursor**. Both backends append them in their render
selection exactly where the cursor sprite is handled, so DRM + winit both draw
them with no new plumbing.

### Config

`appearance { font ""  label-size 24  label-fg "#1a1b26"  label-bg "#7aa1f7"
label-keys "asdfghjkl" }` — `font ""` = bundled default; sizes/colours parsed
like the existing appearance keys; `label-keys` is the alphabet (see Layer 2).
(Final default colours/size picked in the plan; values above are indicative.)

---

## Layer 2 — Jump-to-window label overlay (`atlaswm/src/labels.rs` + render + input)

### Trigger + mode

A `jump-to-window` bind verb (bindable + `atlasctl action`; **no default bind**
— commented example, like marks/anchors). It enters a transient **label mode**
held on `AtlasState`:

```rust
pub labels: Option<LabelMode>,
pub struct LabelMode { pub entries: Vec<LabelEntry> }
pub struct LabelEntry { pub key: Keysym, pub label: char, pub window: WindowId }
```

(The screen-space draw position per entry is computed at render time from the
same transforms the content/overview already use — not stored, so it stays
correct if a frame's geometry shifts.)

### Which windows get labels (Q2)

- **Normal view:** windows on the active plane whose rect **intersects the
  visible viewport region** (you can't press a badge you can't see; off-screen
  targets are what marks are for).
- **Overview:** **every** window across all planes' mini-canvases (all on
  screen).

The controller builds the ordered window list (normal: filtered active-plane
placements; overview: all planes' placements via the overview grid), sorts it
**spatially (y, then x)**, and hands it to the pure assignment helper.

### Pure helpers (`labels.rs`, unit-tested)

```rust
/// Zip spatially-ordered windows with label chars (from `keys`); windows past
/// the key set get no label (dropped — logged by the caller). Resolves each
/// char to its Keysym.
pub fn assign_labels(windows: &[WindowId], keys: &[char]) -> Vec<LabelEntry>;

/// The window whose label key matches `pressed`, if any.
pub fn label_hit(entries: &[LabelEntry], pressed: Keysym) -> Option<WindowId>;
```

`label-keys` (config, default a home-row set) is the `keys` source. **Default
must be azerty-aware** (the user's layout) — e.g. `"qsdfghjklm"`; configurable so
any layout works. Surplus windows beyond the key count are left unlabelled and
the count is logged (rare in a tiler).

### Badge rendering

For each entry, render `render_label(label, label-size, label-fg, label-bg)`
**centred** on the window — normal view: the window's plane-rect centre run
through the viewport transform (pan/zoom + content_offset) to screen space;
overview: the mini-canvas cell centre (the overview render already computes
these). Drawn via the `Label` render element.

### Selection + mode guard

While `labels` is `Some`, the key path (near the existing submap/overview
handling in `input.rs`) intercepts presses **before** normal bind dispatch:

- a press whose keysym hits a label → `focus_window(id)` (which exits overview
  if set, dismisses scratchpads, switches plane, focuses, centres) then exit
  label mode.
- **Escape** or **any non-label key** → exit label mode (no-op).

Entering label mode is allowed from normal view OR overview. It does not change
focus/geometry by itself (only the eventual jump does), so it's safe to cancel.

### `focus_window` reuse

Landing calls the existing `AtlasState::focus_window(id)` (Spec A) verbatim — no
new jump logic. (Spec A already added it to the overview guard's allow-list and
gave it a `focus-window <id>` trace line.)

---

## IPC

None for the transient label mode (it's sub-second; a bar reacting to it is
unlikely). A `labels` enter/exit event can be added later if the
interaction-feedback bar wants it. (`focus-window:<id>` already exists from Spec A.)

## Testing

- **Pure (unit):** `assign_labels` (spatial zip, surplus dropped, char→keysym),
  `label_hit` (match + miss); the visible-intersection filter helper if factored
  pure.
- **Text smoke (no file IO):** `render_label("a", 24, fg, bg)` with the bundled
  default font returns a buffer with non-zero dimensions (fontdue is
  deterministic).
- **Display-gated (user-confirmed):** badges appear on the right windows in
  normal view + overview; pressing a letter jumps + exits; Escape cancels;
  configured font/size/colours/keys take effect; azerty keys match.
- Gate: build + clippy + workspace tests; no `cargo fmt`.

## Out of scope

- Font-by-name (fontconfig/font-kit) — a path (or `fc-match` output) covers it.
- Rich text / shaping / multi-line.
- Wiring text rendering into the bar, window titles, or a submap indicator —
  this spec only *provides* the capability + the label consumer.
- Multi-character label sequences for >key-count windows (surplus unlabelled).
- An IPC event for label mode.

## Build order (for the plan)

1. `fontdue` dep + `text.rs` `FontRenderer` (bundled default) + `render_label` +
   smoke test.
2. `AtlasRenderElement::Label` variant + both backends draw label elements
   (gated behind `labels.is_some()`, so a no-op until Layer 2 — behaviour-neutral).
3. `labels.rs` pure helpers + tests.
4. State: `labels` field + `enter_labels()` (build entries) + the `jump-to-window`
   verb + input guard (selection/cancel) + render wiring (compute positions).
5. `appearance` config keys (font/label-*), FontRenderer load + live reload,
   DEFAULT_CONFIG + config-reference (+ drift test).
