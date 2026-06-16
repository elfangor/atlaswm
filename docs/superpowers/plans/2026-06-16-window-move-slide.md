# Window Position Slide (3a) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tiled windows slide from their old on-screen position to the new one on move/swap/eject/reflow, instead of jumping.

**Architecture:** A pure `PointAnim` (from→to glide). `sync_layout` detects when a tiled window's position changed and records a per-window glide (`window_anims: HashMap<WindowId, PointAnim>`) from its currently-displayed Space position to the new target. The render driver re-maps each animating window at the eased position before the Space is read, so render AND hit-testing track the slide; the existing `is_animating`/`advance_animations` loop drives + stops it. Floats/fullscreen excluded; disabled = byte-identical.

**Tech Stack:** Rust, the pure `atlas-layout` crate + the `atlaswm` shell/backends. Build/test ONLY via `nix develop -c cargo <cmd>`. NEVER `cargo fmt`. Commit directly to `master`. Trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Reference:** spec at `docs/superpowers/specs/2026-06-16-window-move-slide-design.md`.

---

## File Structure

- **Modify** `atlas-layout/src/anim.rs` — add `PointAnim` + test. (Task 1)
- **Modify** `atlas-layout/src/lib.rs` — re-export `PointAnim`. (Task 1)
- **Modify** `atlaswm/src/state.rs` — `window_anims` field+init; `sync_layout` detection + hidden-tab cleanup; extend `is_animating`/`advance_animations`; add `apply_window_anims`; cleanup in `remove_managed_window`. (Task 2)
- **Modify** `atlaswm/src/winit.rs` + `atlaswm/src/backend/drm/mod.rs` — call `apply_window_anims(now)` before the Space is read. (Task 2)

---

### Task 1: Pure `PointAnim`

**Files:**
- Modify: `atlas-layout/src/anim.rs`
- Modify: `atlas-layout/src/lib.rs`

- [ ] **Step 1: Add `PointAnim` to `anim.rs`**

In `atlas-layout/src/anim.rs`, after the `lerp_f32` function (before `#[cfg(test)] mod tests`), add:

```rust
/// A glide of a point from `from` to `to` over `clock`. Self-contained (unlike
/// the viewport's `ViewAnim`, which reads its settled target off the `Viewport`)
/// — a window has no such holder, so both ends live here. `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointAnim {
    from: Point,
    to: Point,
    clock: AnimClock,
    easing: Easing,
}

impl PointAnim {
    pub fn new(from: Point, to: Point, now: Duration, duration: Duration, easing: Easing) -> Self {
        Self { from, to, clock: AnimClock::new(now, duration), easing }
    }

    /// The eased point at `now` (settles to `to` once finished).
    pub fn current(&self, now: Duration) -> Point {
        if self.clock.finished(now) {
            self.to
        } else {
            lerp_point(self.from, self.to, self.clock.eased(now, self.easing))
        }
    }

    pub fn finished(&self, now: Duration) -> bool {
        self.clock.finished(now)
    }
}
```

- [ ] **Step 2: Add the test** inside `anim.rs`'s `#[cfg(test)] mod tests` (after `lerp_f32_endpoints_and_mid`):

```rust
    #[test]
    fn point_anim_current_from_eased_to() {
        let a = PointAnim::new(
            Point { x: 0, y: 0 },
            Point { x: 200, y: 100 },
            ms(0),
            ms(200),
            Easing::Linear,
        );
        assert_eq!(a.current(ms(0)), Point { x: 0, y: 0 }, "from at start");
        assert_eq!(a.current(ms(100)), Point { x: 100, y: 50 }, "eased mid");
        assert_eq!(a.current(ms(200)), Point { x: 200, y: 100 }, "to at end");
        assert_eq!(a.current(ms(500)), Point { x: 200, y: 100 }, "to past end");
        assert!(!a.finished(ms(100)));
        assert!(a.finished(ms(200)));
    }
```

(The `ms` helper already exists in that test module.)

- [ ] **Step 3: Re-export `PointAnim`** in `atlas-layout/src/lib.rs`. Change:

```rust
pub use anim::{AnimClock, Easing};
```

to:

```rust
pub use anim::{AnimClock, Easing, PointAnim};
```

- [ ] **Step 4: Gate**

- `nix develop -c cargo test -p atlas-layout anim` → the new `point_anim_*` test passes.
- `nix develop -c cargo build -p atlas-layout` → clean. `nix develop -c cargo clippy -p atlas-layout --all-targets` → clean.
- `nix develop -c cargo test -p atlas-layout` → all pass (prior 178 + 1 = 179). (Full workspace still builds here — `PointAnim` is additive, no rename; but it's unused by `atlaswm` until Task 2, which is fine — `pub` re-exported items don't warn.)
- `nix develop -c cargo build` → clean (atlaswm doesn't use PointAnim yet; no warning since it's pub/re-exported).

- [ ] **Step 5: Commit**

```bash
git add atlas-layout/src/anim.rs atlas-layout/src/lib.rs
git commit -m "$(cat <<'EOF'
feat(layout): pure PointAnim (from->to point glide)

Self-contained point glide for window slides (stores both ends, unlike the
viewport ViewAnim). Consumed by the shell's per-window window_anims next.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: Window slide integration

**Files:**
- Modify: `atlaswm/src/state.rs`
- Modify: `atlaswm/src/winit.rs`
- Modify: `atlaswm/src/backend/drm/mod.rs`

- [ ] **Step 1: Add the `window_anims` field + init (`state.rs`)**

In `atlaswm/src/state.rs`, find the `pub window_tags: crate::tags::TagMap,` field and add after it:

```rust
    pub window_tags: crate::tags::TagMap,
    /// In-flight per-window position slides (move/swap/eject/reflow easing),
    /// keyed by window id. Detected in `sync_layout`, applied each frame by
    /// `apply_window_anims`, dropped on finish / close / unmap.
    pub window_anims: std::collections::HashMap<WindowId, atlas_layout::PointAnim>,
```

Find the initializer `window_tags: std::collections::HashMap::new(),` in `AtlasState::new` and add after it:

```rust
            window_tags: std::collections::HashMap::new(),
            window_anims: std::collections::HashMap::new(),
```

- [ ] **Step 2: Detect slides in `sync_layout`'s placement loop**

In `atlaswm/src/state.rs`, the placement loop currently is:

```rust
        for (id, rect) in &placements {
            // The fullscreen window's slot stays reserved, but configuring
            // it to the slot size here would flap against the fullscreen
            // override below on every sync.
            if self.fullscreen == Some(*id) {
                continue;
            }
            let Some(window) = self.window_for(*id).cloned() else {
                continue;
            };
            Self::configure_window(&window, rect.x, rect.y, rect.w, rect.h);
            self.space.map_element(window, (rect.x, rect.y), false);
        }
```

Replace it with (capture the anim config + floating set BEFORE the mutating loop to avoid `&self`/`&mut self` overlap; convert smithay's `Point<i32,Logical>` ↔ `atlas_layout::Point` by field):

```rust
        // Window-slide setup (captured before the mutating loop so the
        // per-window `is_floating`/config reads don't fight the space/
        // window_anims mutations below). `anim` is None when disabled.
        let anim = self.config.animations_enable.then(|| {
            (
                self.config.animation_duration,
                self.config.animation_easing,
                self.start_time.elapsed(),
            )
        });
        let floating: std::collections::HashSet<WindowId> = if anim.is_some() {
            placements
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| self.active_layout().is_floating(*id))
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        for (id, rect) in &placements {
            // The fullscreen window's slot stays reserved, but configuring
            // it to the slot size here would flap against the fullscreen
            // override below on every sync.
            if self.fullscreen == Some(*id) {
                continue;
            }
            let Some(window) = self.window_for(*id).cloned() else {
                continue;
            };
            Self::configure_window(&window, rect.x, rect.y, rect.w, rect.h);
            // Tiled window slide: glide from where it's displayed now to the new
            // position. Floats (drag = direct manipulation) are excluded; a
            // not-yet-mapped window (`None`) just appears at the target.
            if let Some((duration, easing, now)) = anim {
                if !floating.contains(id) {
                    if let Some(old) = self.space.element_location(&window) {
                        let old = atlas_layout::Point { x: old.x, y: old.y };
                        let target = atlas_layout::Point { x: rect.x, y: rect.y };
                        if old != target {
                            self.window_anims.insert(
                                *id,
                                atlas_layout::PointAnim::new(old, target, now, duration, easing),
                            );
                        }
                    }
                }
            }
            self.space.map_element(window, (rect.x, rect.y), false);
        }
```

- [ ] **Step 3: Drop the anim when a window is hidden (unmapped) in the same `sync_layout`**

The "hidden tabs have no placement: unmap them" loop currently is:

```rust
        // Hidden tabs have no placement: unmap them.
        for (id, window) in &self.windows {
            if !placements.iter().any(|(p, _)| p == id) {
                self.space.unmap_elem(window);
            }
        }
```

Replace with (also drop a stale glide so `apply_window_anims` never re-maps an unmapped window):

```rust
        // Hidden tabs have no placement: unmap them (and drop any in-flight
        // slide so it isn't re-mapped while hidden).
        for (id, window) in &self.windows {
            if !placements.iter().any(|(p, _)| p == id) {
                self.space.unmap_elem(window);
                self.window_anims.remove(id);
            }
        }
```

- [ ] **Step 4: Extend `is_animating` / `advance_animations` + add `apply_window_anims` (`state.rs`)**

Replace the current pair:

```rust
    pub fn is_animating(&self, now: std::time::Duration) -> bool {
        self.outputs.iter().any(|o| o.viewport.is_view_animating(now))
    }

    /// Drop finished glides (called once per frame by each backend's render).
    pub fn advance_animations(&mut self, now: std::time::Duration) {
        for o in self.outputs.iter_mut() {
            o.viewport.advance_view(now);
        }
    }
```

with:

```rust
    pub fn is_animating(&self, now: std::time::Duration) -> bool {
        self.outputs.iter().any(|o| o.viewport.is_view_animating(now))
            || self.window_anims.values().any(|a| !a.finished(now))
    }

    /// Drop finished glides (called once per frame by each backend's render).
    pub fn advance_animations(&mut self, now: std::time::Duration) {
        for o in self.outputs.iter_mut() {
            o.viewport.advance_view(now);
        }
        self.window_anims.retain(|_, a| !a.finished(now));
    }

    /// Map each animating window to its eased position for this frame. Call at
    /// the top of the render, BEFORE the Space is read — so the render and
    /// pointer hit-testing both track the sliding window. (Collect first: the
    /// window lookup borrows `self.windows`, the remap borrows `self.space`.)
    pub fn apply_window_anims(&mut self, now: std::time::Duration) {
        let moves: Vec<(smithay::desktop::Window, atlas_layout::Point)> = self
            .window_anims
            .iter()
            .filter_map(|(id, a)| self.window_for(*id).cloned().map(|w| (w, a.current(now))))
            .collect();
        for (w, p) in moves {
            self.space.map_element(w, (p.x, p.y), false);
        }
    }
```

- [ ] **Step 5: Clean up on close (`remove_managed_window`)**

In `remove_managed_window`, next to `self.window_tags.remove(&id);`, add `self.window_anims.remove(&id);`:

```rust
        self.window_plane.remove(&id);
        self.window_tags.remove(&id);
        self.window_anims.remove(&id);
```

- [ ] **Step 6: Call `apply_window_anims` before the Space read — winit**

In `atlaswm/src/winit.rs`, the `WinitEvent::Redraw` arm has `let now = state.start_time.elapsed();` near the top (before `if !state.overview {`). Add the apply call right after it:

```rust
                let now = state.start_time.elapsed();
                state.apply_window_anims(now);
```

(At this point nothing borrows `state.space` yet, so the `&mut self` remap is free; the Space is read later by `output_elements`.)

- [ ] **Step 7: Call `apply_window_anims` before the Space read — DRM**

In `atlaswm/src/backend/drm/mod.rs` `render_surface`, the pan/zoom are read off `out_state` here:

```rust
    let now = state.start_time.elapsed();
    let pan = out_state.viewport.animated_pan(now);
    let zoom = out_state.viewport.animated_zoom(now) as f64;
```

The `out_state` borrow (an `&` into `state.outputs`) is still live across those reads, so `apply_window_anims(&mut state)` cannot run until it ends. Add the apply call on the line immediately AFTER the `zoom` read (out_state's last use), before any further `state` use:

```rust
    let now = state.start_time.elapsed();
    let pan = out_state.viewport.animated_pan(now);
    let zoom = out_state.viewport.animated_zoom(now) as f64;
    // Re-map sliding windows to their eased positions before the Space is read
    // by `output_elements` below. (out_state's borrow has ended.)
    state.apply_window_anims(now);
```

NOTE (no action, just so it's understood): this animates the **active output's** Space path only. A non-active output rendering a different plane via the divergent path (`output_elements_for_plane`) draws from the plane's raw layout, not the Space, so its windows don't slide — consistent with the pan/zoom animations being active-output-only. Fine for v1.

- [ ] **Step 8: Gate (full workspace)**

- `nix develop -c cargo build` → clean, no warnings (watch for borrow errors in the sync_layout loop / apply_window_anims — if any, the fix is to ensure the immutable `element_location`/`window_for` borrows end before the `space`/`window_anims` mutations, e.g. the `let old = …; ` copy and the `moves` collect already do this).
- `nix develop -c cargo clippy --workspace --all-targets` → clean.
- `nix develop -c cargo test --workspace` → all pass (prior 348 + 1 PointAnim = 349). Note the count.

- [ ] **Step 9: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/winit.rs atlaswm/src/backend/drm/mod.rs
git commit -m "$(cat <<'EOF'
feat: window position slide on move/swap/eject/reflow (animations 3a)

sync_layout records a per-window glide (window_anims) from a tiled window's
currently-displayed Space position to its new target; the render driver
re-maps animating windows at the eased position before the Space is read, so
render + hit-testing track the slide; is_animating/advance_animations drive
and stop it; cleanup on finish/close/unmap. Floats + fullscreen excluded;
disabled / 0-duration = byte-identical. Active-output Space path only.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## Self-Review

**1. Spec coverage:** pure `PointAnim` (T1) ✓; `window_anims` state (T2.1) ✓; sync_layout detection with displayed-pos capture + float/fullscreen/new-window exclusion + borrow-safe pre-capture (T2.2) ✓; hidden-tab cleanup (T2.3) ✓; `is_animating`/`advance_animations` extension + `apply_window_anims` (T2.4) ✓; close cleanup (T2.5) ✓; render-start apply on both backends with the DRM out_state-borrow ordering (T2.6–7) ✓; disabled byte-identical (the `anim`=None path skips all of it; `apply_window_anims` over an empty map is a no-op) ✓; hit-test-follows-eased (Space remap) ✓; active-output-only noted ✓. No gap.

**2. Placeholder scan:** none; every step has complete code + exact anchors.

**3. Type consistency:** `PointAnim::{new(from,to,now,duration,easing), current(now)->Point, finished(now)->bool}`; `window_anims: HashMap<WindowId, atlas_layout::PointAnim>`; `apply_window_anims(now)`; `is_animating`/`advance_animations` signatures unchanged. The smithay `Point<i32,Logical>` (from `element_location`) → `atlas_layout::Point` conversion is by field (`{x,y}`); `map_element` takes a `(i32,i32)` tuple. `is_floating(id)` is `atlas_layout::Layout`'s. Names match across tasks.

## Acceptance

- T1 unit-gated; T2 compile + unit gated.
- **Display-gated (the user's eyes):** move/swap/eject a tiled window → it slides; close a window → neighbours slide to repack; gather/summon enter/exit slides windows into place (the accepted v1 behavior); a dragged float does NOT animate; fullscreen unaffected; plane switch does not slide; `duration-ms`/`curve`/`enable` tune it (shared); fast repeated moves stay smooth; clicks during a slide land on the moving window; after slides finish the desktop idles.
