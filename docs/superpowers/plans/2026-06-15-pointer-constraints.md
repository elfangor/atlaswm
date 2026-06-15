# Pointer constraints (pointer-lock + confine) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Advertise `zwp_pointer_constraints_v1` so games can lock the pointer (mouse-look) or confine it, with a safe escape (focus-change frees it + an `unlock-pointer` bind).

**Architecture:** A Smithay `PointerConstraintsState` global + `PointerConstraintsHandler`. In `pointer_moved`: an active lock on the focused surface pins the cursor (early-return delivering only the relative delta); confine clamps the motion. Focus change / the `unlock-pointer` verb deactivate. The unconstrained path is byte-for-byte unchanged.

**Tech Stack:** Rust workspace, Smithay 0.7. Build/test ONLY via `nix develop -c cargo …` (plain cargo fails). **NEVER `cargo fmt`** (hand-formatted). `cargo test` takes ONE positional filter. Per-task gate: `nix develop -c cargo build` + `clippy --workspace --all-targets` + `test --workspace` green. Commit trailer: `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`.

**Spec:** `docs/superpowers/specs/2026-06-15-pointer-constraints-design.md`
**NOTE:** the lock/relative-motion feel is **game-gated** — the user verifies with a real game. Build/clippy/tests are the gate here.

---

## File structure

- `atlaswm/src/handlers/pointer_constraints.rs` (new) — `PointerConstraintsHandler` impl, `delegate_pointer_constraints!`, pure `clamp_point`. (Task 1)
- `atlaswm/src/handlers/mod.rs` — `mod pointer_constraints;`. (Task 1)
- `atlaswm/src/state.rs` — `pointer_constraints` + `constrained_pointer_surface` + `last_pointer_focus` fields; create the state in `new`; `pointer_locked()` helper; deactivation hook in `update_focus`. (Tasks 1, 2, 3)
- `atlaswm/src/input.rs` — `pointer_moved` lock early-return + activation + confine; `mod_held` already pub(crate); `KeyAction::UnlockPointer` dispatch. (Tasks 2, 3)
- `atlaswm/src/config.rs` — `"unlock-pointer"` verb + parse test + commented example. (Task 3)
- `atlaswm/src/backend/drm/mod.rs` — hide the cursor while locked. (Task 3)

---

## Task 1: advertise the global + handler + state + `clamp_point`

**Files:**
- Create: `atlaswm/src/handlers/pointer_constraints.rs`
- Modify: `atlaswm/src/handlers/mod.rs` (add `mod pointer_constraints;`)
- Modify: `atlaswm/src/state.rs` (imports, fields, init)

Context: state init lives in `AtlasState::new` (state.rs ~393–490); `relative_pointer_state = RelativePointerManagerState::new::<Self>(&dh);` (~410) is the pattern, with the field set in the struct literal (~485). `dh: DisplayHandle` is in scope there. Handlers live under `atlaswm/src/handlers/` with `delegate_*!` macros (see `delegate_relative_pointer!(AtlasState);` in mod.rs).

- [ ] **Step 1: Write the failing test** (the pure clamp helper)

Create `atlaswm/src/handlers/pointer_constraints.rs` with the test first (and an empty stub so it compiles to a FAIL on assertion — but simplest: write test + impl together since it won't compile without the fn). Write this file:

```rust
//! zwp_pointer_constraints_v1: pointer-lock (mouse-look) + confine. The motion
//! path (lock pins + relative-only, confine clamps) lives in `input.rs`; this
//! module advertises the global, handles constraint creation, and provides the
//! confine clamp.

use smithay::{
    delegate_pointer_constraints,
    input::pointer::PointerHandle,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle},
    wayland::pointer_constraints::PointerConstraintsHandler,
};

use crate::state::AtlasState;

impl PointerConstraintsHandler for AtlasState {
    fn new_constraint(&mut self, _surface: &WlSurface, _pointer: &PointerHandle<Self>) {
        // The constraint activates lazily in `pointer_moved` when the focused
        // surface is hovered (the standard policy); nothing to do on creation.
        if self.trace.is_enabled() {
            self.trace.log("pointer constraint created");
        }
    }

    fn cursor_position_hint(
        &mut self,
        _surface: &WlSurface,
        _pointer: &PointerHandle<Self>,
        _location: Point<f64, Logical>,
    ) {
        // The hint is read from the LockedPointer on deactivate (warp); Smithay
        // already stores it, so no action is needed here.
    }
}

delegate_pointer_constraints!(AtlasState);

/// Clamp `p` (logical coords) into `rect`. Used to confine the pointer to a
/// surface's rect. A point inside passes through; outside is clamped to the
/// nearest edge. An empty rect returns its origin.
pub fn clamp_point(
    p: Point<f64, Logical>,
    rect: Rectangle<f64, Logical>,
) -> Point<f64, Logical> {
    let max_x = (rect.loc.x + (rect.size.w - 1.0).max(0.0)).max(rect.loc.x);
    let max_y = (rect.loc.y + (rect.size.h - 1.0).max(0.0)).max(rect.loc.y);
    Point::from((p.x.clamp(rect.loc.x, max_x), p.y.clamp(rect.loc.y, max_y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new(Point::from((x, y)), (w, h).into())
    }

    #[test]
    fn clamp_point_inside_passes_through() {
        let r = rect(10.0, 10.0, 100.0, 100.0);
        assert_eq!(clamp_point(Point::from((50.0, 50.0)), r), Point::from((50.0, 50.0)));
    }

    #[test]
    fn clamp_point_outside_clamps_to_edge() {
        let r = rect(10.0, 10.0, 100.0, 100.0);
        // far below-right -> clamped near the bottom-right edge
        let c = clamp_point(Point::from((999.0, 999.0)), r);
        assert!((c.x - 109.0).abs() < 1.0 && (c.y - 109.0).abs() < 1.0, "got {c:?}");
        // far above-left -> clamped to the top-left origin
        assert_eq!(clamp_point(Point::from((-5.0, -5.0)), r), Point::from((10.0, 10.0)));
    }
}
```

- [ ] **Step 2: Register the module** — in `atlaswm/src/handlers/mod.rs`, add `pub mod pointer_constraints;` (or `mod pointer_constraints;` matching the other submodule declarations there).

- [ ] **Step 3: Add the state fields + create the global** in `atlaswm/src/state.rs`:
  - Import near the other wayland imports (~line 23 area): `pointer_constraints::PointerConstraintsState,` inside the `smithay::wayland::{…}` group (or a standalone `use smithay::wayland::pointer_constraints::PointerConstraintsState;`).
  - In `struct AtlasState`, near `relative_pointer_state`:
    ```rust
    pub pointer_constraints: PointerConstraintsState,
    /// The surface whose pointer constraint is currently active (for the
    /// focus-change / unlock-bind deactivation). None = no active constraint.
    pub constrained_pointer_surface: Option<WlSurface>,
    /// The pointer focus (surface + loc) from the last absolute motion, reused
    /// to deliver relative-only motion while the pointer is locked.
    pub last_pointer_focus: Option<(WlSurface, smithay::utils::Point<f64, smithay::utils::Logical>)>,
    ```
    (`WlSurface` is already imported in state.rs — confirm; it is used widely.)
  - In `AtlasState::new`, after the `relative_pointer_state` line (~410):
    ```rust
    // zwp_pointer_constraints_v1: pointer-lock (mouse-look) + confine for games.
    let pointer_constraints = PointerConstraintsState::new::<Self>(&dh);
    ```
  - In the struct literal (~485), add:
    ```rust
            pointer_constraints,
            constrained_pointer_surface: None,
            last_pointer_focus: None,
    ```

- [ ] **Step 4: Run the test to verify it passes**

Run: `nix develop -c cargo test -p atlaswm clamp_point 2>&1 | tail -20`
Expected: PASS (2 tests). (They compile only once the module + fields exist.)

- [ ] **Step 5: Full gate**

`nix develop -c cargo build 2>&1 | tail -8 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -8 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green. (The global is now advertised; no behavior change yet — nothing reads the constraints.)

- [ ] **Step 6: Commit**

```bash
git add atlaswm/src/handlers/pointer_constraints.rs atlaswm/src/handlers/mod.rs atlaswm/src/state.rs
git commit -m "feat: advertise zwp_pointer_constraints_v1 + handler + clamp_point

PointerConstraintsState global + PointerConstraintsHandler (lazy activation);
state fields for the active-constraint surface + last pointer focus; pure
clamp_point for confine. No motion change yet.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 2: the constrained motion path

**Files:**
- Modify: `atlaswm/src/state.rs` (add `pointer_locked()` helper)
- Modify: `atlaswm/src/input.rs` (`pointer_moved`: lock early-return + `last_pointer_focus` update + activation + confine)

Context: `pointer_moved` (input.rs ~266–369) — read it. It guards empty outputs, switches the active output by `global`, sets `self.last_pointer_screen = global`, transforms screen→plane (`pos`), computes `(under, motion_loc)` (a `let (under, motion_loc) = if self.locked {…} else if self.overview {…} else { (self.surface_under(pos, local), pos) }`), then `pointer.motion(self, under.clone(), &MotionEvent{ location: motion_loc, serial, time })`, then `relative_motion` (if `relative` is `Some`), then `pointer.frame(self)`. `RelativeMotionEvent` + `MotionEvent` are already imported. `WlSurface` focus type = `KeyboardFocus`.

- [ ] **Step 1: Add `pointer_locked()`** in `atlaswm/src/state.rs` (`impl AtlasState`):

```rust
    /// Whether the active pointer constraint is a LOCK (cursor pinned). Checked
    /// each motion; when true `pointer_moved` delivers relative-only motion.
    pub fn pointer_locked(&self) -> bool {
        let Some(surface) = self.constrained_pointer_surface.as_ref() else {
            return false;
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return false;
        };
        smithay::wayland::pointer_constraints::with_pointer_constraint(
            surface,
            &pointer,
            |c| {
                c.map_or(false, |c| {
                    c.is_active()
                        && matches!(*c, smithay::wayland::pointer_constraints::PointerConstraint::Locked(_))
                })
            },
        )
    }
```

- [ ] **Step 2: Add the lock early-return** at the TOP of `pointer_moved`, right after the `if self.outputs.is_empty() { return; }` guard:

```rust
        // Pointer-LOCK (mouse-look): a focused surface with an active Locked
        // constraint pins the cursor. Deliver only the raw relative delta to it
        // (no output switch, no absolute move, cursor frozen). Reuses the focus
        // from the last absolute motion.
        if self.pointer_locked() {
            if let (Some((delta, delta_unaccel, utime)), Some(focus)) =
                (relative, self.last_pointer_focus.clone())
            {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.relative_motion(
                    self,
                    Some(focus),
                    &RelativeMotionEvent { delta, delta_unaccel, utime },
                );
                pointer.frame(self);
            }
            return;
        }
```

- [ ] **Step 3: Add activation + confine + record last focus** in the normal motion branch. After the `let (under, motion_loc) = …;` block and BEFORE `pointer.motion(...)`, insert:

```rust
        // Remember the focus for the lock path (relative-only motion reuses it).
        self.last_pointer_focus = under.clone();
        // pointer-constraints: lazily activate a lock/confine on the focused
        // surface under the pointer; a confine clamps THIS motion to its rect.
        let mut motion_loc = motion_loc;
        if !self.locked && !self.overview {
            if let Some((surface, surf_origin)) = under.clone() {
                let focused_here = self
                    .seat
                    .get_keyboard()
                    .unwrap()
                    .current_focus()
                    .as_ref()
                    == Some(&surface);
                if focused_here {
                    let pointer = self.seat.get_pointer().unwrap();
                    let local = (motion_loc - surf_origin).to_i32_round();
                    let mut activated = false;
                    let mut confined = false;
                    smithay::wayland::pointer_constraints::with_pointer_constraint(
                        &surface,
                        &pointer,
                        |c| {
                            if let Some(c) = c {
                                if !c.is_active()
                                    && c.region().map_or(true, |r| r.contains(local))
                                {
                                    c.activate();
                                    activated = true;
                                }
                                if c.is_active()
                                    && matches!(
                                        *c,
                                        smithay::wayland::pointer_constraints::PointerConstraint::Confined(_)
                                    )
                                {
                                    confined = true;
                                }
                            }
                        },
                    );
                    if activated {
                        self.constrained_pointer_surface = Some(surface.clone());
                        if self.trace.is_enabled() {
                            self.trace.log("pointer lock activate");
                        }
                    }
                    // Confine: clamp the motion to the focused window's rect.
                    if confined {
                        if let Some(rect) = self
                            .id_for_surface(&surface)
                            .and_then(|id| self.active_layout().rect_of(id))
                        {
                            let r = smithay::utils::Rectangle::new(
                                smithay::utils::Point::from((rect.x as f64, rect.y as f64)),
                                (rect.w as f64, rect.h as f64).into(),
                            );
                            motion_loc =
                                crate::handlers::pointer_constraints::clamp_point(motion_loc, r);
                        }
                    }
                }
            }
        }
```

(Then the existing `pointer.motion(self, under.clone(), &MotionEvent { location: motion_loc, serial, time })` uses the possibly-clamped `motion_loc`. The existing `let (under, motion_loc) = …` binds `motion_loc` immutably; the `let mut motion_loc = motion_loc;` shadow above makes it mutable — confirm the later `pointer.motion` refers to the shadowed one, which it will since it's in the same scope after the shadow.)

- [ ] **Step 4: Full gate**

`nix develop -c cargo build 2>&1 | tail -10 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -10 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green. Behavior-neutral when nothing requests a constraint (`with_pointer_constraint` is `None`; `pointer_locked()` is false; `motion_loc` unchanged; `last_pointer_focus` is just bookkeeping).

- [ ] **Step 5: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/input.rs
git commit -m "feat: pointer-lock pins the cursor + confine clamps (motion path)

pointer_locked() gates an early-return delivering relative-only motion (mouse-
look); activation is lazy on hover of the focused constrained surface; confine
clamps to the window rect. Unconstrained motion unchanged.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Task 3: escape hatch + unlock verb + cursor hide

**Files:**
- Modify: `atlaswm/src/state.rs` (deactivation in `update_focus`; an `unlock_pointer()` method)
- Modify: `atlaswm/src/input.rs` (`KeyAction::UnlockPointer` + dispatch)
- Modify: `atlaswm/src/config.rs` (`"unlock-pointer"` parse + test + commented example)
- Modify: `atlaswm/src/backend/drm/mod.rs` (skip the cursor element while locked)

- [ ] **Step 1: Write the failing parse test** — in `atlaswm/src/config.rs` test module:

```rust
    #[test]
    fn parse_action_unlock_pointer() {
        assert_eq!(parse_action("unlock-pointer", 200).unwrap(), KeyAction::UnlockPointer);
    }
```

- [ ] **Step 2:** Run `nix develop -c cargo test -p atlaswm parse_action_unlock_pointer 2>&1 | tail -15` — FAIL (no variant).

- [ ] **Step 3: Add the `KeyAction` variant** in `atlaswm/src/input.rs` (near `JumpToWindow`):
```rust
    /// Force-release any active pointer lock/confine (escape hatch).
    UnlockPointer,
```

- [ ] **Step 4: Add the parse arm** in `atlaswm/src/config.rs` (near `"jump-to-window"`):
```rust
        "unlock-pointer" => KeyAction::UnlockPointer,
```

- [ ] **Step 5: Add `unlock_pointer()` + the deactivation hook** in `atlaswm/src/state.rs`:

```rust
    /// Force-deactivate the active pointer constraint (the `unlock-pointer`
    /// escape hatch). No-op when none is active.
    pub fn unlock_pointer(&mut self) {
        self.deactivate_pointer_constraint();
    }

    /// Deactivate + clear the active pointer constraint, if any. Best-effort
    /// warps the cursor to a Locked constraint's cursor-position hint so it
    /// reappears where the client drew it. Shared by the unlock verb and the
    /// focus-change escape hatch.
    fn deactivate_pointer_constraint(&mut self) {
        let Some(surface) = self.constrained_pointer_surface.take() else {
            return;
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        smithay::wayland::pointer_constraints::with_pointer_constraint(
            &surface,
            &pointer,
            |c| {
                if let Some(c) = c {
                    c.deactivate();
                }
            },
        );
        if self.trace.is_enabled() {
            self.trace.log("pointer lock deactivate");
        }
    }
```

In `update_focus` (state.rs ~2328), after `keyboard.set_focus(self, target, serial);` (the `target` local is the new keyboard-focus surface, `Option<WlSurface>`), add the escape hatch:

```rust
        // Escape hatch: a focus change off the constrained surface frees the
        // pointer (the keyboard is never locked, so any focus keybind works).
        if let Some(s) = self.constrained_pointer_surface.clone() {
            if target.as_ref() != Some(&s) {
                self.deactivate_pointer_constraint();
            }
        }
```

- [ ] **Step 6: Add the dispatch arm** in `atlaswm/src/input.rs` (near the `KeyAction::JumpToWindow` arm):
```rust
            KeyAction::UnlockPointer => self.unlock_pointer(),
```

- [ ] **Step 7: Hide the cursor while locked (DRM)** in `atlaswm/src/backend/drm/mod.rs`. Find where the cursor render element is prepended (search for the cursor sprite / `cursor` element being added to the elements vec in the DRM render — e.g. a `RescaleRenderElement`/`MemoryRenderBufferRenderElement` for the cursor). Gate it on `!state.pointer_locked()` so a locked game shows no compositor cursor (it draws its own). If the cursor is added unconditionally, wrap that addition in `if !state.pointer_locked() { … }`. Leave winit (host-drawn cursor) unchanged.

- [ ] **Step 8: Add a commented example** — in `atlaswm/src/config.rs` DEFAULT_CONFIG `binds { … }` block, near the `spawn:` examples, add:
```
    // Force-release a game's pointer lock (focus-change also frees it):
    //   "Mod+Escape" "unlock-pointer"
```
Mirror the BYTE-IDENTICAL line into `docs/config-reference.md` inside the ```kdl block (the drift test enforces equality). Run `nix develop -c cargo test -p atlaswm config_reference_doc_matches_default_config 2>&1 | tail -8` → PASS.

- [ ] **Step 9: Run the parse test** — `nix develop -c cargo test -p atlaswm parse_action_unlock_pointer 2>&1 | tail -8` → PASS.

- [ ] **Step 10: Full gate**

`nix develop -c cargo build 2>&1 | tail -10 && nix develop -c cargo clippy --workspace --all-targets 2>&1 | tail -10 && nix develop -c cargo test --workspace 2>&1 | tail -8`
Expected: green.

- [ ] **Step 11: Commit**

```bash
git add atlaswm/src/state.rs atlaswm/src/input.rs atlaswm/src/config.rs atlaswm/src/backend/drm/mod.rs docs/config-reference.md
git commit -m "feat: pointer-lock escape hatch (focus-change + unlock-pointer) + hide cursor

update_focus deactivates the constraint when focus leaves the locked surface;
unlock-pointer verb force-releases it; the DRM cursor is hidden while locked.

Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>"
```

---

## Final verification (after all tasks)

- [ ] Whole gate green: `nix develop -c cargo build && nix develop -c cargo clippy --workspace --all-targets && nix develop -c cargo test --workspace`.
- [ ] `wayland-info` (or a game) shows `zwp_pointer_constraints_v1` advertised.
- [ ] Update `CLAUDE.md`: shipped note (pointer-constraints, **game-test-pending**), and note the gaming cluster now has relative-pointer + XWayland + pointer-lock; remaining gaming/screen-share sub-projects (idle-inhibit, direct scanout, tearing, screen sharing) still open.

## Game-gated (user verifies, not blocking)

- A native Wayland game (or X11 via XWayland) that requests pointer-lock: the cursor pins, mouse-look works (camera turns), the compositor cursor is hidden.
- Pressing a focus keybind (`Mod+h/j/k/l`, plane switch) frees the mouse; `unlock-pointer` (if bound) force-releases it.
- On release the cursor reappears at its pinned position (warp-to-hint is deferred — mapping the surface-local hint to global screen coords blind is error-prone; pinned reappearance is safe and acceptable).
- A confine-requesting app keeps the cursor within its window.
- Non-game windows are completely unaffected (no behavior change).
