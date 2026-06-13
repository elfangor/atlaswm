# M5 Phase 0 — Viewport extraction Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the viewport (pan/zoom/at_fit + scroll-to-focus) off `atlas-layout`'s `Layout` into a pure, output-owned `Viewport` type, so a plane no longer stores a viewport (a prerequisite for one plane being shown by several monitors at different pan/zoom in later M5 phases).

**Architecture:** `atlas-layout` gains a pure `Viewport { pan, zoom, at_fit, size }` owning all view math (the M3e zoom ladder, pan, center_on, scroll-to-focus). `Layout` keeps only content + focus, plus a `reference_size` for default column widths/row heights (the *content*-default role `viewport_size` also played). The shell (`AtlasState`) holds one `Viewport` (the single winit output's) and drives render/pointer/zoom/pan from it; scroll-to-focus becomes an explicit shell step after focus-changing ops. **Verified entirely nested in winit — no DRM code here.** Later phases generalize the one shell-held `Viewport` to one per output.

**Tech Stack:** Rust, `atlas-layout` (pure) + `atlaswm` (Smithay shell); `nix develop -c cargo …`.

**Spec:** `docs/superpowers/specs/2026-06-13-m5-drm-backend-design.md` §2.

---

## Refactor shape (read before starting)

This is a **mechanical refactor with real blast radius**, not a feature add. The plan is ordered so the **build stays green at every commit**:

1. **Add** the pure `Viewport` type (additive). 
2. **Add** `Layout::content_bbox()` (additive — feeds `Viewport::zoom_fit`).
3. **Switch the shell over** to `AtlasState.viewport: Viewport` (migrate the ~23 view call sites + render + pointer + zoom/pan/anchor verbs; relocate scroll-to-focus to the shell). Layout's old view methods still exist but go unused.
4. **Strip** the now-dead view state from `Layout`/`zoom.rs` (fields, methods, `scroll_to_focus` + its ~15 internal calls), rename `viewport_size`→`reference_size`, move/rewrite the zoom tests.
5. **Regression-gate** nested.

**The hard gate is the nested manual checklist (Task 5)** — pan, zoom ladder + fit, overview, anchors, gather/summon, tiling must all behave **identically** to today. Tasks 3–4 are contract-driven migrations; the contract + this gate are the specification (every-line pre-writing of a 23-site migration is neither practical nor the right tool — the gate is).

**Gate commands:** `nix develop -c cargo test --workspace`, `nix develop -c cargo clippy --workspace --all-targets`. Baseline: **224 tests pass**, clippy clean.

---

## Task 1: The pure `Viewport` type

**Files:**
- Create: `atlas-layout/src/viewport.rs`
- Modify: `atlas-layout/src/lib.rs` (add `pub mod viewport;` + re-export `Viewport`)

- [ ] **Step 1: Declare the module + re-export**

In `atlas-layout/src/lib.rs`, add `pub mod viewport;` alongside the other `pub mod` lines, and re-export the type next to the existing geometry re-exports (e.g. `pub use viewport::Viewport;`).

- [ ] **Step 2: Write the `Viewport` type with its tests**

Create `atlas-layout/src/viewport.rs`. This ports the existing view math verbatim (from `layout.rs`'s `visible_size`/`pan`/`viewport_center`/`center_on`/`scroll_to_focus` and `zoom.rs`'s ladder), with two changes: it owns its own `pan`/`zoom`/`at_fit`/`size` (no `Layout`), and `zoom_fit`/`zoom_ladder` take the content bbox as a parameter (since focus/content live on the plane now). `zoom_set` drops the trailing scroll-to-focus (the shell composes that).

```rust
//! An output-owned view into a plane: where you're looking (`pan`), how
//! zoomed (`zoom` + `at_fit`), and the output's pixel size. Pure — no
//! plane geometry. The M3e zoom ladder + scroll-to-focus live here now;
//! a plane no longer stores a viewport (so one plane can be shown by
//! several outputs at different pan/zoom). Spec:
//! docs/superpowers/specs/2026-06-13-m5-drm-backend-design.md §2.

use crate::geometry::{Point, Rect, Size};

/// Margin around the fit-plane bounding box, plane px each side.
const FIT_MARGIN: i32 = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pan: Point,
    zoom: f32,
    at_fit: bool,
    /// The output's pixel size — the visible extent at zoom 1.
    size: Size,
}

impl Viewport {
    pub fn new(size: Size) -> Self {
        Viewport { pan: Point { x: 0, y: 0 }, zoom: 1.0, at_fit: false, size }
    }

    pub fn pan_point(&self) -> Point {
        self.pan
    }
    pub fn zoom(&self) -> f32 {
        self.zoom
    }
    pub fn at_fit(&self) -> bool {
        self.at_fit
    }
    pub fn size(&self) -> Size {
        self.size
    }
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
    }

    /// The plane rect visible on screen is `size / zoom` at the pan origin.
    pub fn visible_size(&self) -> Size {
        Size {
            w: (self.size.w as f32 / self.zoom) as i32,
            h: (self.size.h as f32 / self.zoom) as i32,
        }
    }

    /// The plane point at the center of the visible region (anchor-set).
    pub fn viewport_center(&self) -> Point {
        let v = self.visible_size();
        Point { x: self.pan.x + v.w / 2, y: self.pan.y + v.h / 2 }
    }

    /// Free panning (screen px; zoomed out covers more plane). Unbounded.
    pub fn pan(&mut self, dx: i32, dy: i32) {
        let dx = (dx as f32 / self.zoom) as i32;
        let dy = (dy as f32 / self.zoom) as i32;
        self.pan.x = self.pan.x.saturating_add(dx);
        self.pan.y = self.pan.y.saturating_add(dy);
    }

    /// Pan so `p` sits at the center of the visible region (anchor-jump).
    pub fn center_on(&mut self, p: Point) {
        let v = self.visible_size();
        self.pan = Point { x: p.x.saturating_sub(v.w / 2), y: p.y.saturating_sub(v.h / 2) };
    }

    /// Set an absolute zoom factor, keeping the visible center fixed. The
    /// shell calls `scroll_to(focus_rect)` afterward to keep focus in view
    /// (focus lives on the plane now).
    pub fn zoom_set(&mut self, f: f32) {
        let f = f.clamp(0.01, 1.0);
        let old = self.visible_size();
        let cx = self.pan.x + old.w / 2;
        let cy = self.pan.y + old.h / 2;
        self.zoom = f;
        self.at_fit = false;
        let new = self.visible_size();
        self.pan = Point { x: cx - new.w / 2, y: cy - new.h / 2 };
    }

    /// Jump back to 100%.
    pub fn zoom_reset(&mut self) {
        self.zoom_set(1.0);
    }

    /// Zoom to a content bbox (+margin), clamped to <= 1.0, centered on it.
    /// `None` (empty plane) is a no-op. Returns the resulting factor.
    pub fn zoom_fit(&mut self, bbox: Option<Rect>) -> f32 {
        let Some(bbox) = bbox else {
            return self.zoom;
        };
        let w = bbox.w + 2 * FIT_MARGIN;
        let h = bbox.h + 2 * FIT_MARGIN;
        let f = (self.size.w as f32 / w as f32)
            .min(self.size.h as f32 / h as f32)
            .clamp(0.01, 1.0);
        self.zoom = f;
        self.at_fit = true;
        let visible = self.visible_size();
        self.pan = Point {
            x: bbox.x - FIT_MARGIN + (w - visible.w) / 2,
            y: bbox.y - FIT_MARGIN + (h - visible.h) / 2,
        };
        f
    }

    /// Step the ladder: steps[0] → … → steps[last] → fit → steps[0].
    /// `bbox` feeds the fit rung. Returns the resulting factor.
    pub fn zoom_ladder(&mut self, forward: bool, steps: &[f32], bbox: Option<Rect>) -> f32 {
        if steps.is_empty() {
            return self.zoom;
        }
        let n = steps.len(); // 0..n are steps, n is fit
        let pos = if self.at_fit {
            n
        } else {
            let mut nearest = 0;
            for (i, s) in steps.iter().enumerate() {
                if (self.zoom - s).abs() < (self.zoom - steps[nearest]).abs() {
                    nearest = i;
                }
            }
            nearest
        };
        let next = if forward { (pos + 1) % (n + 1) } else { (pos + n) % (n + 1) };
        if next == n {
            self.zoom_fit(bbox)
        } else {
            self.zoom_set(steps[next]);
            self.zoom
        }
    }

    /// Slide the view the minimal distance that makes `target` (a
    /// plane-coord rect, e.g. the focused window) fully visible. Oversized
    /// targets align their top-left. The old `Layout::scroll_to_focus`,
    /// now pure on (viewport, target).
    pub fn scroll_to(&mut self, target: Rect) {
        let visible = self.visible_size();
        let vp = Rect::new(self.pan.x, self.pan.y, visible.w, visible.h);
        if vp.contains_rect(&target) {
            return;
        }
        if target.x < vp.x || target.w >= vp.w {
            self.pan.x = target.x;
        } else if target.right() > vp.right() {
            self.pan.x = target.right() - vp.w;
        }
        if target.y < vp.y || target.h >= vp.h {
            self.pan.y = target.y;
        } else if target.bottom() > vp.bottom() {
            self.pan.y = target.bottom() - vp.h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vp() -> Viewport {
        Viewport::new(Size { w: 1280, h: 800 })
    }

    #[test]
    fn visible_size_and_pan_scale_with_zoom() {
        let mut v = vp();
        assert_eq!(v.visible_size(), Size { w: 1280, h: 800 });
        v.zoom_set(0.5);
        assert_eq!(v.visible_size(), Size { w: 2560, h: 1600 });
        let x0 = v.pan_point().x;
        v.pan(100, 0); // 100 screen px = 200 plane px at 0.5
        assert_eq!(v.pan_point().x - x0, 200);
    }

    #[test]
    fn zoom_keeps_the_visible_center_fixed() {
        let mut v = vp();
        v.pan(-320, 0); // pan (-320, 0)
        v.zoom_set(0.5);
        assert_eq!(v.pan_point(), Point { x: -960, y: -400 }, "center preserved");
        v.zoom_set(1.0);
        assert_eq!(v.pan_point(), Point { x: -320, y: 0 });
    }

    #[test]
    fn center_on_and_viewport_center_round_trip_with_zoom() {
        let mut v = vp();
        v.zoom_set(0.5); // visible 2560x1600
        v.center_on(Point { x: 0, y: 0 });
        assert_eq!(v.pan_point(), Point { x: -1280, y: -800 });
        assert_eq!(v.viewport_center(), Point { x: 0, y: 0 });
    }

    #[test]
    fn fit_covers_bbox_with_margin_and_clamps() {
        let mut v = vp();
        // bbox 0..3280 x 0..800 (the M3e fit test's content)
        let f = v.zoom_fit(Some(Rect::new(0, 0, 3280, 800)));
        let expected = (1280.0_f32 / 3344.0).min(800.0 / 864.0).min(1.0);
        assert!((f - expected).abs() < 1e-3, "got {f}, want {expected}");
        assert!(v.at_fit());
        let visible_w = (1280.0 / f) as i32;
        let bbox_center_x = (-32 + (3280 + 32)) / 2;
        assert_eq!(v.pan_point().x, bbox_center_x - visible_w / 2);
    }

    #[test]
    fn fit_none_bbox_is_a_noop() {
        let mut v = vp();
        let before = v.zoom();
        assert_eq!(v.zoom_fit(None), before);
        assert!(!v.at_fit());
    }

    #[test]
    fn ladder_cycles_steps_then_fit_then_wraps() {
        const STEPS: [f32; 2] = [1.0, 0.5];
        let bbox = Some(Rect::new(0, 0, 640, 800));
        let mut v = vp();
        assert_eq!(v.zoom(), 1.0);
        v.zoom_ladder(true, &STEPS, bbox); // 1.0 -> 0.5
        assert_eq!(v.zoom(), 0.5);
        v.zoom_ladder(true, &STEPS, bbox); // 0.5 -> fit
        assert!(v.at_fit());
        v.zoom_ladder(true, &STEPS, bbox); // fit -> 1.0
        assert_eq!(v.zoom(), 1.0);
        assert!(!v.at_fit());
        v.zoom_ladder(false, &STEPS, bbox); // back: 1.0 -> fit
        assert!(v.at_fit());
        v.zoom_ladder(false, &STEPS, bbox); // fit -> 0.5
        assert_eq!(v.zoom(), 0.5);
    }

    #[test]
    fn scroll_to_brings_an_offscreen_rect_into_view() {
        let mut v = vp(); // pan (0,0), visible 1280x800
        v.scroll_to(Rect::new(2000, 0, 640, 800)); // off to the right
        // right edge 2640 must now be the view's right edge
        assert_eq!(v.pan_point().x, 2640 - 1280);
        v.scroll_to(Rect::new(2100, 0, 100, 100)); // already inside: no move
        assert_eq!(v.pan_point().x, 2640 - 1280);
    }
}
```

- [ ] **Step 3: Run the tests**

Run: `nix develop -c cargo test -p atlas-layout viewport::tests`
Expected: PASS (7 tests).

- [ ] **Step 4: Commit**

```bash
git add atlas-layout/src/viewport.rs atlas-layout/src/lib.rs
git commit -m "atlas-layout: pure Viewport type (pan/zoom ladder/scroll, output-owned)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: `Layout::content_bbox()` (feeds `Viewport::zoom_fit`)

**Files:**
- Modify: `atlas-layout/src/layout.rs` (add the method + a test)

`Viewport::zoom_fit`/`zoom_ladder` need the union of the plane's placements (plane coords). Today `zoom.rs` computes this inline; expose it on `Layout` so the shell can pass it in.

- [ ] **Step 1: Write the failing test** — in `layout.rs` `mod tests`:

```rust
    #[test]
    fn content_bbox_unions_placements() {
        let mut l = layout(); // 1280x720
        assert_eq!(l.content_bbox(), None); // empty
        let _a = l.insert_window(); // col 0: 0..640 x 0..720
        let _b = l.insert_window(); // col 1: 640..1280 x 0..720
        assert_eq!(l.content_bbox(), Some(Rect::new(0, 0, 1280, 720)));
    }
```

- [ ] **Step 2: Run to verify it fails**

Run: `nix develop -c cargo test -p atlas-layout content_bbox_unions_placements`
Expected: FAIL — `no method named content_bbox`.

- [ ] **Step 3: Implement** — add to `impl Layout` (near `placements`):

```rust
    /// The bounding box (plane coords) of every placed window — what
    /// `Viewport::zoom_fit` needs. `None` for an empty plane.
    pub fn content_bbox(&self) -> Option<Rect> {
        let placements = self.placements();
        let first = placements.first().map(|(_, r)| *r)?;
        Some(placements.iter().fold(first, |acc, (_, r)| {
            let x = acc.x.min(r.x);
            let y = acc.y.min(r.y);
            let right = (acc.x + acc.w).max(r.x + r.w);
            let bottom = (acc.y + acc.h).max(r.y + r.h);
            Rect { x, y, w: right - x, h: bottom - y }
        }))
    }
```

- [ ] **Step 4: Run to verify it passes**

Run: `nix develop -c cargo test -p atlas-layout content_bbox_unions_placements`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/layout.rs
git commit -m "atlas-layout: Layout::content_bbox (placements union) for zoom-fit

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: Shell switchover to `AtlasState.viewport: Viewport`

**Files (migration — find exact sites with the greps below):**
- Modify: `atlaswm/src/state.rs` (add the `viewport` field + init; `sync_layout`; scroll helper)
- Modify: `atlaswm/src/input.rs` (pan/zoom/focus/anchor verbs + pointer transform)
- Modify: `atlaswm/src/winit.rs` (render reads `state.viewport`; output resize sets `viewport.set_size`)
- Modify: `atlaswm/src/ipc.rs` (`viewport_json` reads `state.viewport`)

This is the **switchover**: the shell stops reading the `Layout`'s view and reads `AtlasState.viewport` instead. The `Layout`'s view methods still exist (removed in Task 4), so a missed site still compiles — the **nested manual smoke (Step 7) is the real check**.

- [ ] **Step 1: Add the `viewport` field**

In `AtlasState` (state.rs), add `pub viewport: atlas_layout::Viewport`. In the constructor, init it from the first plane's size: `viewport: atlas_layout::Viewport::new(LayoutSize { w: 1280, h: 720 })` (the same placeholder the first `Layout::new` uses; the real output size lands via the winit `Resized` handler, Step 5).

- [ ] **Step 2: Add a scroll-to-focus shell helper**

Add to `impl AtlasState`:

```rust
    /// Scroll the (single, for now) output viewport so the active plane's
    /// focused window is in view. Call after any focus-changing op on the
    /// active output. No-op when nothing is focused.
    pub fn scroll_to_focus(&mut self) {
        let layout = self.active_layout();
        if let Some(id) = layout.focused() {
            if let Some(rect) = layout.rect_of(id) {
                self.viewport.scroll_to(rect);
            }
        }
    }
```

(`active_layout()` returns the gather layout while gathering, else the active plane — the same view the user interacts with; correct here.)

- [ ] **Step 3: Migrate the view-read/write call sites**

Find every shell call into the layout's view API:

```
grep -rn "\.viewport()\|\.viewport_size()\|\.set_viewport_size(\|\.zoom()\|\.visible_size()\|\.viewport_center()\|\.center_on(\|\.pan(\|zoom_set\|zoom_reset\|zoom_ladder\|zoom_fit\|\.at_fit()" atlaswm/src/
```

Transform each per this contract (the active output's viewport is `self.viewport`):

| Old (on a `Layout`) | New |
|---|---|
| `layout.viewport()` | `self.viewport.pan_point()` |
| `layout.zoom()` | `self.viewport.zoom()` |
| `layout.visible_size()` | `self.viewport.visible_size()` |
| `layout.viewport_center()` | `self.viewport.viewport_center()` |
| `layout.at_fit()` | `self.viewport.at_fit()` |
| `layout.pan(dx, dy)` | `self.viewport.pan(dx, dy)` |
| `layout.center_on(p)` | `self.viewport.center_on(p)` |
| `layout.zoom_set(f)` | `self.viewport.zoom_set(f); self.scroll_to_focus();` |
| `layout.zoom_reset()` | `self.viewport.zoom_reset(); self.scroll_to_focus();` |
| `layout.zoom_fit()` | `let bbox = self.active_layout().content_bbox(); self.viewport.zoom_fit(bbox);` |
| `layout.zoom_ladder(fwd, steps)` | `let bbox = self.active_layout().content_bbox(); self.viewport.zoom_ladder(fwd, steps, bbox);` |
| `layout.set_viewport_size(sz)` | `self.viewport.set_size(sz)` (the VIEW size; the content-default `reference_size` is handled in Task 4) |

After every verb that **changes focus or the focused window's geometry** on the active output (focus-dir, move, insert/spawn map, resize, tab-cycle, toggle-float/tab, plane switch), add `self.scroll_to_focus();` — this replaces the `scroll_to_focus()` calls being removed from `Layout` in Task 4. (Spawn maps via `sync_layout`; see Step 4.) Where a verb already ends in `self.sync_layout()`, call `self.scroll_to_focus()` **before** it.

- [ ] **Step 4: Route `sync_layout` + the pointer transform + winit render through `self.viewport`**

- `sync_layout` (state.rs) maps the active plane's placements into the Space at the viewport offset; change its viewport reads (`self.active_layout().viewport()` / `.zoom()`) to `self.viewport.pan_point()` / `.zoom()`. The window-map on first commit should `self.scroll_to_focus()` so a new window scrolls into view (was the layout's internal `scroll_to_focus` on insert).
- The **pointer transform** in `input.rs` (`PointerMotionAbsolute`: screen → unzoom → +viewport → plane) reads `layout.zoom()`/`layout.viewport()` → `self.viewport.zoom()`/`self.viewport.pan_point()`.
- `winit.rs` render: the zoom-expanded region + `RescaleRenderElement` read the layout's zoom/viewport → `self.viewport`. The winit `Resized` event sets `self.viewport.set_size(new_size)` (the output pixel size) in addition to the existing `set_viewport_size_all` (which now feeds only the content `reference_size`).

- [ ] **Step 5: Build + nested smoke**

Run: `nix develop -c cargo build -p atlaswm` → compiles.
Run: `nix develop -c cargo clippy -p atlaswm --all-targets` → no new warnings (the `Layout` view methods are now unused by the shell but still defined — they don't warn until removed in Task 4).
Run: `nix develop -c cargo run` (nested under Hyprland) → quick smoke: tile two terminals, `Mod+Ctrl+hjkl` pan, `Mod+z`/`Mod+Shift+z` zoom ladder + fit, `Mod+w` overview, an `anchor-set`/`anchor-jump`. Everything must look identical to before. (Full checklist is Task 5.)

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/winit.rs atlaswm/src/ipc.rs
git commit -m "atlaswm: drive the view from AtlasState.viewport (output-owned)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 4: Strip the dead view state from `Layout`/`zoom.rs`

**Files:**
- Modify: `atlas-layout/src/layout.rs` (remove view fields/methods + internal scroll calls; rename `viewport_size`→`reference_size`)
- Delete: `atlas-layout/src/zoom.rs` (its logic now lives on `Viewport`); remove its `mod zoom;`
- Modify: `atlas-layout/src/layout.rs` tests (drop/adjust the viewport-coupled cases)

- [ ] **Step 1: Remove the view fields + methods from `Layout`**

Remove the fields `viewport: Point`, `zoom: f32`, `at_fit: bool` from the `Layout` struct and their initializers in `with_id_base`. Remove the methods `viewport()`, `zoom()`, `visible_size()`, `viewport_center()`, `center_on()`, `pan()`, and `scroll_to_focus()`. Remove the **~15 internal `self.scroll_to_focus();` calls** (the grep `grep -n "scroll_to_focus" atlas-layout/src/layout.rs` lists them — delete each call; the shell now scrolls, per Task 3 Step 3).

- [ ] **Step 2: Rename `viewport_size` → `reference_size` (content-default role only)**

`viewport_size` survives ONLY as the reference for `default_column_width` (half it), new-row `height` (full it), and `WIDTH_PRESETS` (× it). Rename the field + `new`/`with_id_base` param + `viewport_size()`/`set_viewport_size()` accessors to `reference_size`/`reference_size()`/`set_reference_size()`. Update those 5 content-default read sites (layout.rs lines ~103, ~124/224/250/1021/1033 row heights, ~595 presets) to `self.reference_size`.

- [ ] **Step 3: Delete `zoom.rs`**

`rm atlas-layout/src/zoom.rs` and remove `mod zoom;` from `atlas-layout/src/lib.rs`. Its ladder logic + tests are now `Viewport`'s (Task 1). Any unique zoom.rs test assertions not covered by Task 1's `viewport::tests` should be re-expressed there if still meaningful (the focus-interaction ones — `zoom_in_keeps_the_focused_window_visible`, `scroll_to_focus_uses_the_visible_rect` — become shell-composition behavior, covered by the Task 5 manual gate, not unit tests).

- [ ] **Step 4: Fix the layout tests**

Build the test crate and fix fallout: `nix develop -c cargo test -p atlas-layout 2>&1 | head -40`. Tests that called `l.viewport()`/`l.zoom()`/`l.pan()`/`l.zoom_set()`/`l.set_viewport_size()` no longer compile — for each, either (a) move it to `viewport::tests` if it tests view math, or (b) drop the viewport assertion if it was incidental to a geometry test, keeping the geometry assertion. The `set_viewport_size` test (layout.rs ~1396) becomes `set_reference_size` and should assert a default column width / row height, not a viewport. Do NOT weaken a geometry test — only remove the view-coupled parts.

- [ ] **Step 5: Gate**

Run: `nix develop -c cargo test --workspace` → all pass (the atlaswm tests are untouched by the rename since the shell uses `Viewport` now; atlas-layout tests are the ones adjusted).
Run: `nix develop -c cargo clippy --workspace --all-targets` → clean (the previously-unused `Layout` view methods are now gone → no dead-code).

- [ ] **Step 6: Commit**

```bash
git add atlas-layout/src/layout.rs atlas-layout/src/lib.rs
git rm atlas-layout/src/zoom.rs
git commit -m "atlas-layout: Layout drops the viewport; reference_size for content only

The viewport (pan/zoom/at_fit + scroll-to-focus) now lives on the pure
Viewport type / the shell. Layout keeps content + focus + reference_size
(default column widths / row heights). zoom.rs deleted (logic on Viewport).

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 5: Nested regression acceptance + docs

**Files:**
- Modify: `CLAUDE.md` (record Phase 0 shipped; next = Phase 1)

- [ ] **Step 1: Run the full gate**

Run: `nix develop -c cargo test --workspace` → all pass.
Run: `nix develop -c cargo clippy --workspace --all-targets` → clean.

- [ ] **Step 2: Update `CLAUDE.md`** — record **M5 Phase 0 (viewport extraction) shipped, pending user acceptance**: the viewport (pan/zoom/at_fit + scroll-to-focus) moved off `atlas-layout` onto a pure `Viewport` type + the shell's single `AtlasState.viewport`; `Layout` keeps content + focus + `reference_size`; `zoom.rs` deleted; **no behavior change nested** (the whole point — it's groundwork for multi-output). Note next = **M5 Phase 1** (backend abstraction + `Vec<OutputState>`, moving the one viewport into per-output state). Add the acceptance checklist below to the Decision queue.

- [ ] **Step 3: Commit**

```bash
git add CLAUDE.md
git commit -m "Complete M5 Phase 0: viewport extraction (no behavior change nested)

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

- [ ] **Step 4: Manual acceptance (the hard gate — run nested under Hyprland, azerty/fr, kitty)**

Everything must behave **identically to before** — Phase 0 is pure groundwork:
1. Spawn/tile terminals into columns; `Mod+Shift+hjkl` move; focus `Mod+hjkl` — focus scrolls offscreen windows into view (the relocated scroll-to-focus).
2. `Mod+Ctrl+hjkl` pan; pan covers more plane when zoomed out.
3. `Mod+z` / `Mod+Shift+z` step the zoom ladder → 50% → fit; `Mod+scroll` zoom; zoom keeps the focused window visible; `zoom-reset` to 100%; pixel-identical at 100%.
4. `Mod+w` overview (per-plane fit) + the global overview (past fit) render correctly — they read the viewport.
5. `anchor-set:a`, pan away, `anchor-jump:a` re-centers (anchors use the moved `viewport_center`/`center_on`).
6. gather/summon toggle and interact normally; resize submap; floats move/resize.
7. `atlasctl query viewport | jq` reports the right `zoom`/pan.
8. Window resize, new-window-scrolls-into-view, tab cycle — all scroll correctly.

---

## Self-Review

**1. Spec coverage (§2 of the M5 spec):**
- Pure `Viewport` type with the view math → Task 1. ✓
- `Layout` reduced to content + focus; `reference_size` kept for content defaults → Task 4. ✓
- Scroll-to-focus relocated to an explicit shell step → Task 2 helper + Task 3 call-site additions + Task 4 removal of the internal calls. ✓
- `zoom_fit` takes the content bbox → Task 1 (`zoom_fit(Option<Rect>)`) + Task 2 (`content_bbox`). ✓
- Single shell-held `Viewport` (phase 0), generalized later → Task 3 (`AtlasState.viewport`). ✓
- Pointer transform on the `Viewport` → Task 3 Step 4. ✓
- Verified nested, no behavior change → Task 5 manual gate. ✓

**2. Placeholder scan:** The pure pieces (Task 1 `Viewport`, Task 2 `content_bbox`, Task 2/3 helpers) have complete code. Tasks 3–4 are deliberately **contract + procedure + grep + gate** (a mechanical migration across ~23 sites — the contract table is the spec, the nested manual checklist is the verification; pre-writing every line is not the right tool). This is called out in "Refactor shape." No TBD/TODO.

**3. Type consistency:** `Viewport::new(Size)`, `pan_point()`, `zoom()`, `at_fit()`, `size()`/`set_size()`, `visible_size()`, `viewport_center()`, `pan()`, `center_on()`, `zoom_set()`, `zoom_reset()`, `zoom_fit(Option<Rect>)`, `zoom_ladder(bool,&[f32],Option<Rect>)`, `scroll_to(Rect)` — defined in Task 1, used identically in Task 3's contract table. `Layout::content_bbox() -> Option<Rect>` defined Task 2, consumed Task 3. `reference_size` rename consistent in Task 4. `AtlasState.viewport` + `scroll_to_focus()` helper consistent across Tasks 2–4. ✓
