# XWayland input positioning — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make managed XWayland windows receive mouse input wherever they sit on the plane (either monitor, tiled or fullscreen, menus included) by configuring X11 windows at their on-screen position instead of their unbounded plane coordinate.

**Architecture:** Decouple the X11 `configure` position from the plane slot. atlaswm's internal hit-test (`space.map_element` → `surface_under`) stays in plane coords; only the value handed to XWayland changes to the window's **output-local** position via a new pure `Viewport::plane_to_screen` transform. Override-redirect menus move to screen-space (mirroring the shipped fullscreen hit-test fix). The deliberate "all outputs advertised at origin" Phase-3 simplification is left untouched.

**Tech Stack:** Rust, Smithay 0.7 (`X11Wm`, `desktop::Window`), the pure `atlas-layout` crate.

**Spec:** `docs/superpowers/specs/2026-06-24-xwayland-input-positioning-design.md`

**Validation note:** Only Task 1 is unit-testable (pure `atlas-layout`); per the project's norm (`validate-via-daily-use`) the shell tasks (2–7) are gated on `cargo check` + `cargo clippy` and confirmed by the live DRM checks in Task 8. Build/clippy commands run via the flake: `nix develop -c cargo <cmd>`.

---

### Task 1: `Viewport::plane_to_screen` (pure transform, TDD)

**Files:**
- Modify: `atlas-layout/src/viewport.rs`

- [ ] **Step 1: Write the failing tests**

Add to the `#[cfg(test)] mod tests` block in `atlas-layout/src/viewport.rs`:

```rust
#[test]
fn plane_to_screen_at_zoom_1_is_offset_by_pan() {
    let mut vp = Viewport::new(Size { w: 1920, h: 1080 });
    vp.pan(100, 40); // pan takes screen px; at zoom 1 pan_point == (100, 40)
    // A window at plane (1920, 0) appears 1920-100 = 1820 px right of the origin.
    let s = vp.plane_to_screen(Point { x: 1920, y: 0 });
    assert_eq!(s, Point { x: 1820, y: -40 });
}

#[test]
fn plane_to_screen_round_trips_screen_to_plane_inverse() {
    // Forward must invert the established input transform:
    //   plane = local / zoom + pan   (with content_offset 0)
    let mut vp = Viewport::new(Size { w: 1920, h: 1080 });
    vp.pan(300, 0);
    let plane = Point { x: 2200, y: 17 };
    let s = vp.plane_to_screen(plane); // == local at content_offset 0
    let pan = vp.pan_point();
    let back = Point { x: s.x + pan.x, y: s.y + pan.y }; // local/1 + pan
    assert_eq!(back, plane);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `nix develop -c cargo test -p atlas-layout plane_to_screen`
Expected: FAIL — `no method named plane_to_screen found for struct Viewport`.

- [ ] **Step 3: Implement the method**

Add to `impl Viewport` in `atlas-layout/src/viewport.rs` (next to `pan_point`/`zoom`):

```rust
/// Output-local pixel position (before the exclusive-zone `content_offset`)
/// where a plane point is drawn. The exact inverse of the screen→plane
/// transform input uses (`(local - content_offset) / zoom + pan`): caller
/// adds its own `content_offset`. At `zoom == 1` this is exactly `plane - pan`;
/// at other zooms it is best-effort (rounded), matching the renderer.
pub fn plane_to_screen(&self, plane: Point) -> Point {
    Point {
        x: (((plane.x - self.pan.x) as f32) * self.zoom).round() as i32,
        y: (((plane.y - self.pan.y) as f32) * self.zoom).round() as i32,
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `nix develop -c cargo test -p atlas-layout plane_to_screen`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/viewport.rs
git commit -m "feat(layout): Viewport::plane_to_screen (inverse of the input transform)"
```

---

### Task 2: `AtlasState::x11_screen_pos` helper

The single place that maps an X11 window's plane slot to the output-local position to hand XWayland (or a park position when its plane is off-screen).

**Files:**
- Modify: `atlaswm/src/state.rs` (add a method near `configure_window`, ~line 2138)

- [ ] **Step 1: Add the helper**

```rust
/// The position to hand XWayland (`x11.configure`) for a managed X11 window
/// whose layout slot is at plane `slot`. Returns its OUTPUT-LOCAL position on
/// the output currently showing the window's plane (active output preferred),
/// so it lands inside the (origin-stacked) X screen and its pointer maps
/// correctly. Parks off the right edge of the screen when no output shows the
/// plane (other plane / hidden tab) — atlaswm never delivers pointer events
/// there, so the exact spot only guards against X-server-side overlap.
/// Wayland windows never call this (their configure ignores the position).
fn x11_screen_pos(&self, id: WindowId, slot: atlas_layout::Point) -> (i32, i32) {
    let plane = self.window_plane.get(&id).copied();
    let out = if plane == Some(self.active) {
        self.outputs.get(self.active_output)
    } else {
        self.outputs.iter().find(|o| Some(o.attached) == plane)
    };
    match out {
        Some(o) => {
            let s = o.viewport.plane_to_screen(slot);
            (s.x + o.usable.loc.x, s.y + o.usable.loc.y)
        }
        None => {
            let w = self
                .outputs
                .get(self.active_output)
                .map(|o| o.viewport.size().w)
                .unwrap_or(1920);
            (w, 0)
        }
    }
}
```

- [ ] **Step 2: Build**

Run: `nix develop -c cargo check`
Expected: compiles. A `dead_code` warning for `x11_screen_pos` is acceptable here (wired up in Tasks 3–5).

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "feat(xwayland): x11_screen_pos — output-local position for X11 configure"
```

---

### Task 3: Configure tiled X11 windows at their output-local position

**Files:**
- Modify: `atlaswm/src/state.rs` — the placement loop in `sync_layout` (~line 2621)

- [ ] **Step 1: Replace the X11 configure position**

Find (in the `for (id, rect) in &placements` loop):

```rust
            Self::configure_window(&window, rect.x, rect.y, rect.w, rect.h);
```

Replace with:

```rust
            // Wayland windows ignore the configure x/y; X11 windows are placed
            // at their OUTPUT-LOCAL position so they fall inside the X screen
            // (the Space mapping below keeps plane coords for hit-testing).
            let (cx, cy) = if window.x11_surface().is_some() {
                self.x11_screen_pos(*id, atlas_layout::Point { x: rect.x, y: rect.y })
            } else {
                (rect.x, rect.y)
            };
            Self::configure_window(&window, cx, cy, rect.w, rect.h);
```

(The `self.space.map_element(window, (rect.x, rect.y), false);` line later in the loop is unchanged — it keeps plane coords.)

- [ ] **Step 2: Build + clippy**

Run: `nix develop -c cargo check && nix develop -c cargo clippy --workspace`
Expected: clean (the `dead_code` warning from Task 2 is now gone).

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "fix(xwayland): configure tiled X11 windows at their output-local position"
```

---

### Task 4: Fullscreen X11 windows configure at the screen origin

**Files:**
- Modify: `atlaswm/src/state.rs` — the fullscreen override in `sync_layout` (~line 2710)

- [ ] **Step 1: Configure fullscreen X11 at (0,0)**

Find:

```rust
                if let Some(((w, h), vp)) = home_geo {
                    // X11 needs a position to configure to (it lives at plane
                    // coords); use the HOME output's viewport origin. Identical
                    // full-output size for both kinds; the Wayland arm only uses
                    // the size.
                    Self::configure_window(&window, vp.x, vp.y, w, h);
                }
```

Replace with:

```rust
                if let Some(((w, h), _vp)) = home_geo {
                    // Fullscreen renders screen-space at the output origin
                    // (`fullscreen_elements`), so configure the X11 window at the
                    // X-screen origin — that places its pointer mapping correctly.
                    // The Wayland arm uses only the size.
                    Self::configure_window(&window, 0, 0, w, h);
                }
```

- [ ] **Step 2: Build**

Run: `nix develop -c cargo check`
Expected: compiles (no unused-variable warning — `_vp` is prefixed).

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "fix(xwayland): configure fullscreen X11 windows at the X-screen origin"
```

---

### Task 5: Route client-driven configures through the helper

A tiled X11 window that requests its own geometry is replied to with its slot. That reply must use the output-local position too, or it re-breaks placement.

**Files:**
- Modify: `atlaswm/src/handlers/xwayland.rs` — `configure_request` (~line 315)

- [ ] **Step 1: Use `x11_screen_pos` for the slot reply**

Find:

```rust
            if let Some(rect) = slot {
                let r = Rectangle::new((rect.x, rect.y).into(), (rect.w, rect.h).into());
                if let Err(e) = surface.configure(Some(r)) {
                    tracing::warn!("X11 configure (slot) failed: {e}");
                }
                return;
            }
```

Replace with:

```rust
            if let Some(rect) = slot {
                // Reply with the OUTPUT-LOCAL position (matching sync_layout) so
                // the client lands inside the X screen, not at plane coords.
                let (cx, cy) =
                    self.x11_screen_pos(id, atlas_layout::Point { x: rect.x, y: rect.y });
                let r = Rectangle::new((cx, cy).into(), (rect.w, rect.h).into());
                if let Err(e) = surface.configure(Some(r)) {
                    tracing::warn!("X11 configure (slot) failed: {e}");
                }
                return;
            }
```

- [ ] **Step 2: Build**

Run: `nix develop -c cargo check`
Expected: compiles. (`x11_screen_pos` is a method on `AtlasState`; `self` is `AtlasState` here.)

- [ ] **Step 3: Commit**

```bash
git add atlaswm/src/handlers/xwayland.rs
git commit -m "fix(xwayland): reply to slot configure-requests in output-local coords"
```

---

### Task 6: Override-redirect menus in screen-space

OR menus (Steam dropdowns/right-click) are positioned by the X client in X-root coords — now **output-local**, not plane. Render and hit-test them screen-space, exactly like the shipped fullscreen path, instead of applying the plane pan/zoom transform.

**Files:**
- Modify: `atlaswm/src/render.rs` — `override_redirect_elements` (~line 544) and its call site (~line 374)
- Modify: `atlaswm/src/state.rs` — the `x11_unmanaged` loop in `surface_under` (~line 2401)

- [ ] **Step 1: Make `override_redirect_elements` screen-space**

Replace the whole function body and signature (`render.rs:544`):

```rust
pub fn override_redirect_elements(
    renderer: &mut GlesRenderer,
    windows: &[(Window, Point<i32, Logical>)],
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));
    let wrap = |e: WaylandSurfaceRenderElement<GlesRenderer>| -> LayerElement {
        RelocateRenderElement::from_element(
            RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0),
            origin,
            Relocate::Relative,
        )
    };
    let mut elements: Vec<LayerElement> = Vec::new();
    for (window, geo_loc) in windows {
        // `geo_loc` is OUTPUT-LOCAL (X-screen) coords now. Draw screen-space at
        // that position minus the window's own geometry().loc (CSD offset),
        // like the fullscreen / layer-surface path — no plane pan/zoom/offset.
        let win_geo = window.geometry().loc;
        let loc = Point::<i32, Physical>::from((geo_loc.x - win_geo.x, geo_loc.y - win_geo.y));
        let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            window.render_elements(renderer, loc, Scale::from(1.0), 1.0);
        elements.extend(win_elems.into_iter().map(wrap));
    }
    elements
}
```

- [ ] **Step 2: Update the call site**

In `render.rs:374` replace:

```rust
    let or_elements = override_redirect_elements(renderer, override_redirect, pan, zoom, content_offset);
```

with:

```rust
    let or_elements = override_redirect_elements(renderer, override_redirect);
```

- [ ] **Step 3: Build to catch unused params**

Run: `nix develop -c cargo check`
Expected: compiles. If `pan` / `zoom` / `content_offset` become unused in `output_elements`, the compiler flags them — they are still used by the plane window/strips path, so no change expected; if a warning appears, leave the binding (it is used elsewhere).

- [ ] **Step 4: Make the OR hit-test screen-space**

In `state.rs` `surface_under`, replace the `x11_unmanaged` loop (~line 2401):

```rust
        for window in self.x11_unmanaged.iter().rev() {
            let Some(x11) = window.x11_surface() else {
                continue;
            };
            let location = x11.geometry().loc - window.geometry().loc;
            if let Some(hit) = window
                .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + location).to_f64()))
            {
                return Some(hit);
            }
        }
```

with:

```rust
        for window in self.x11_unmanaged.iter().rev() {
            let Some(x11) = window.x11_surface() else {
                continue;
            };
            // OR geometry is OUTPUT-LOCAL now → hit-test in `screen` coords and
            // return the surface origin in `pos` space (so `pos - origin` =
            // surface-local), mirroring `layer_hit` and the fullscreen path.
            let location = x11.geometry().loc - window.geometry().loc;
            let local = screen - location.to_f64();
            if let Some((s, sp)) = window.surface_under(local, WindowSurfaceType::ALL) {
                let surface_local = local - sp.to_f64();
                return Some((s, pos - surface_local));
            }
        }
```

- [ ] **Step 5: Build + clippy**

Run: `nix develop -c cargo check && nix develop -c cargo clippy --workspace`
Expected: clean.

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/render.rs atlaswm/src/state.rs
git commit -m "fix(xwayland): render + hit-test override-redirect menus in screen-space"
```

---

### Task 7: Reconfigure X11 positions when the viewport settles

Panning/zooming changes a window's output-local position without a layout change, so X11 positions go stale until the next `sync_layout`. Reconfigure on settle (mid-animation staleness is an accepted non-goal).

**Files:**
- Modify: `atlaswm/src/state.rs` — add `reconfigure_x11_positions`; call it at the end of `sync_layout` and on view-anim settle in `advance_animations` (~line 1099)

- [ ] **Step 1: Add the reconfigure method**

Add near `x11_screen_pos` in `state.rs`:

```rust
/// Re-issue `configure` for every mapped, managed X11 window at its current
/// output-local position. Cheap (X11 windows are few) and idempotent — used
/// after the viewport pans/zooms (which moves on-screen positions without a
/// layout change). No-op for sessions without X11 windows.
fn reconfigure_x11_positions(&mut self) {
    let targets: Vec<(WindowId, Window)> = self
        .windows
        .iter()
        .filter(|(_, w)| w.x11_surface().is_some())
        .map(|(id, w)| (*id, w.clone()))
        .collect();
    for (id, window) in targets {
        // Skip the fullscreen window (pinned to the screen origin in sync_layout).
        if self.fullscreen == Some(id) {
            continue;
        }
        let Some(rect) = self.active_layout().placements().into_iter()
            .find(|(p, _)| *p == id).map(|(_, r)| r)
            .or_else(|| {
                self.window_plane.get(&id)
                    .and_then(|pl| self.planes.iter().find(|p| p.id == *pl))
                    .and_then(|p| p.layout.placements().into_iter().find(|(pp, _)| *pp == id).map(|(_, r)| r))
            })
        else {
            continue;
        };
        let (cx, cy) = self.x11_screen_pos(id, atlas_layout::Point { x: rect.x, y: rect.y });
        Self::configure_window(&window, cx, cy, rect.w, rect.h);
    }
}
```

- [ ] **Step 2: Call it at the end of `sync_layout`**

Add `self.reconfigure_x11_positions();` as the last statement of `sync_layout` (after the focus/event emission block, just before the method returns). This keeps X11 positions correct after every plane switch / output reattach.

- [ ] **Step 3: Reconfigure on view-anim settle**

In `advance_animations` (`state.rs:1099`), detect the animating→settled transition and reconfigure once:

```rust
pub fn advance_animations(&mut self, now: std::time::Duration) {
    let was_animating = self.outputs.iter().any(|o| o.viewport.is_view_animating(now));
    for o in self.outputs.iter_mut() {
        o.viewport.advance_view(now);
    }
    self.window_anims.retain(|_, a| !a.finished(now));
    self.window_size_anims.retain(|_, a| !a.finished(now));
    self.window_open_anims.retain(|_, a| !a.finished(now));
    // A view glide just finished → on-screen positions changed; re-place X11.
    let now_animating = self.outputs.iter().any(|o| o.viewport.is_view_animating(now));
    if was_animating && !now_animating {
        self.reconfigure_x11_positions();
    }
}
```

- [ ] **Step 4: Build + clippy + full test suite**

Run: `nix develop -c cargo check && nix develop -c cargo clippy --workspace && nix develop -c cargo test --workspace`
Expected: clean; all existing tests pass (atlas-layout gains 2).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/state.rs
git commit -m "fix(xwayland): reconfigure X11 positions on viewport settle + sync_layout"
```

---

### Task 8: Live validation on the DRM session

Not a code task — the acceptance pass. Rebuild + relogin (`nix flake update atlaswm` in `/etc/nixos`, then rebuild), then verify:

- [ ] `xrandr -d :0` still reports `1920x1080` (advertisement untouched).
- [ ] Steam as the **second** column (plane-x 1920) on plane 4: hovering highlights buttons, clicking navigates (Store/Library), and right-click / dropdown menus appear and respond **at the cursor**.
- [ ] Steam on the **second monitor**: same.
- [ ] A **fullscreen** X11 app (Steam Big Picture or a game using a free cursor): clicks land under the cursor.
- [ ] **Pan** the plane with Steam on it, release: input is correct after the view settles.
- [ ] Regression: native Wayland windows (Firefox, kitty) — focus, click, drag unaffected.

---

## Self-review notes

- **Spec coverage:** transform (T1), tiled configure (T3), fullscreen (T4), client-configure (T5), parking (T2 `None` arm), OR menus (T6), pan-settle (T7), validation (T8). All spec touch-points mapped.
- **Type consistency:** `x11_screen_pos(&self, id: WindowId, slot: atlas_layout::Point) -> (i32, i32)` used identically in T3/T5/T7; `Viewport::plane_to_screen(Point) -> Point` defined in T1 and consumed in T2.
- **Risk:** T6 is the most delicate (screen-space conversion). It reuses the exact pattern of the already-shipped fullscreen hit-test fix (`9f64b61`), and is gated on the live Steam-menu check in T8.
