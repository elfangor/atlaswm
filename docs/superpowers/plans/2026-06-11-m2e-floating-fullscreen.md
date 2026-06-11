# M2e — Floating, Fullscreen, Move Grab Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Windows can float above the sheet (lifted in place, panning with the plane), go fullscreen on the output (spec: fullscreen captures the viewport, the slot is kept), and floating windows move by mouse (Alt+drag) — plus the protocol requests clients send for both.

**Architecture:** Floating lives in `atlas-layout` as a parallel `Vec<(WindowId, Rect)>` in plane coordinates — placements append it, the tree never sees it, and `toggle_floating` lifts the focused window in place / re-tiles it at its plane position. Fullscreen is shell-only state (`AtlasState.fullscreen`) that overrides the focused window's mapping in `sync_layout` without touching its layout slot. The move grab is smallvil's `MoveSurfaceGrab` adapted to drive the layout's float rect (floating windows only). Mouse RESIZE grab is deliberately M2e-2 (smallvil's `resize_grab.rs` at the v0.7.0 tag is the reference when it lands).

**Tech Stack:** Rust 2021, smithay 0.7 (`PointerGrab`, xdg fullscreen requests). No new dependencies. All cargo via `nix develop -c`.

---

## Semantics

1. **Lift in place:** `Alt+space` on a tiled window removes it from the tree (normal pruning/collapse) and floats it at exactly its current rect. On a floating window, it re-tiles: a new column in the row containing the float's center, at the column position matching its x, keeping the float's width as the column width.
2. **Floats are plane citizens:** coordinates are plane-space, so they pan with the sheet; they render above tiled windows (raised every sync); they're click-focusable and closable like anything else. `Alt+Shift+h/j/k/l` moves a focused float by 50 px steps. Directional focus (`Alt+hjkl`) is a NO-OP while a float is focused in M2e (click to leave — geometric focus is queued).
3. **Fullscreen captures the output:** the window keeps its layout slot; `sync_layout` maps it at the viewport origin with the output's size, raised above everything, with the xdg Fullscreen state set. `Alt+f` toggles; client `fullscreen_request`/`unfullscreen_request` are honored. Closing or untoggling restores the slot (normal configure path). Exactly one window can be fullscreen.
4. **Alt+LeftClick-drag moves a floating window** (pointer grab; tiled windows ignore it in M2e — lift-to-drag is queued). A client-initiated `move_request` (e.g. Firefox tab-bar drag) is honored for floating windows only.

## File structure

```
atlas-layout/src/layout.rs    floating vec + toggle/move/set rect + dispatches
atlaswm/src/grabs.rs          NEW: MoveFloatingGrab (PointerGrab impl)
atlaswm/src/state.rs          fullscreen field + sync_layout override + raise
atlaswm/src/handlers/xdg_shell.rs  fullscreen/unfullscreen/move_request
atlaswm/src/input.rs          Alt+space, Alt+f, Alt+LeftClick-drag
atlaswm/src/main.rs           mod grabs;
README.md, CLAUDE.md          docs
```

Suite starts at 74 tests.

---

### Task 1: Floating in the layout

**Files:**
- Modify: `atlas-layout/src/layout.rs`

- [ ] **Step 1: Write the failing tests:**

```rust
    #[test]
    fn toggle_floating_lifts_in_place() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b], focus b at (640,0,640,720)
        l.toggle_floating();
        assert!(l.is_floating(b));
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720))); // same spot
        assert_eq!(l.rect_of(a), Some(Rect::new(0, 0, 640, 720))); // a reclaims nothing: b left the tree
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn floats_keep_their_rect_while_the_sheet_reflows() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating(); // b floats at (640,0)
        l.set_focus(a);
        let _c = l.insert_window(); // new tiled column where b used to be
        assert_eq!(l.rect_of(b), Some(Rect::new(640, 0, 640, 720))); // unmoved
    }

    #[test]
    fn move_floating_steps_the_focused_float() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating();
        l.move_window_dir(Dir::Left); // floats move by steps, not tree ops
        l.move_window_dir(Dir::Down);
        assert_eq!(l.rect_of(b), Some(Rect::new(590, 50, 640, 720)));
    }

    #[test]
    fn retile_lands_at_the_plane_position() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window(); // [a][b]
        l.toggle_floating(); // b floats at x=640
        for _ in 0..14 {
            l.move_window_dir(Dir::Left); // 14*50 = 700 left -> center x ≈ 280
        }
        l.toggle_floating(); // re-tiles LEFT of a (center in a's half)
        assert!(!l.is_floating(b));
        assert_eq!(l.rect_of(b).unwrap().x, 0);
        assert_eq!(l.rect_of(a).unwrap().x, 640); // b's width became its column width
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn closing_a_float_removes_it() {
        let mut l = layout();
        let a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating();
        l.remove_window(b);
        assert!(l.placements().iter().all(|(w, _)| *w != b));
        assert_eq!(l.focused(), Some(a));
    }

    #[test]
    fn focus_dir_is_a_noop_on_floats() {
        let mut l = layout();
        let _a = l.insert_window();
        let b = l.insert_window();
        l.toggle_floating();
        l.focus_dir(Dir::Left);
        assert_eq!(l.focused(), Some(b)); // M2e: click to leave a float
    }
```

**Trace for `retile_lands_at_the_plane_position`:** b floats at (640,0,640,720); 14 left-steps → x = 640−700 = −60, center x = −60+320 = 260, center y = 360. Row 0 contains y 360. Columns of row 0 at that moment: only a (x 0..640): count of columns with `x_end <= 260` = 0 → insert at index 0, width = 640 (b's float width) → b at x 0, a pushed to 640.

- [ ] **Step 2: Run tests** — COMPILE ERROR (`toggle_floating`/`is_floating` not found).

- [ ] **Step 3: Implement** — in `layout.rs`:

Add the field to `Layout` (after `next_id`):

```rust
    /// Floating windows above the sheet: plane-coordinate rects. They pan
    /// with the plane and never participate in the tree.
    floating: Vec<(WindowId, Rect)>,
```

(init `floating: Vec::new(),` in `Layout::new`.)

Public API + dispatches:

```rust
    pub fn is_floating(&self, id: WindowId) -> bool {
        self.floating.iter().any(|(w, _)| *w == id)
    }

    /// Lift the focused tiled window out of the tree, floating it at its
    /// current rect — or re-tile the focused float as a new column at its
    /// plane position (keeping its width).
    pub fn toggle_floating(&mut self) {
        let Some(f) = self.focus else {
            return;
        };
        if let Some(pos) = self.floating.iter().position(|(w, _)| *w == f) {
            // re-tile at the plane position
            let (id, rect) = self.floating.remove(pos);
            let cx = rect.x + rect.w / 2;
            let cy = rect.y + rect.h / 2;
            if self.rows.is_empty() {
                self.rows.push(Row {
                    height: self.viewport_size.h,
                    columns: Vec::new(),
                });
            }
            // row whose y-range contains the center (clamped to the sheet)
            let mut r = self.rows.len() - 1;
            let mut y = 0;
            for (ri, row) in self.rows.iter().enumerate() {
                if cy < y + row.height {
                    r = ri;
                    break;
                }
                y += row.height;
            }
            let row = &mut self.rows[r];
            let mut idx = row.columns.len();
            let mut x = 0;
            for (ci, col) in row.columns.iter().enumerate() {
                if cx < x + col.width {
                    idx = ci;
                    break;
                }
                x += col.width;
            }
            row.columns.insert(
                idx,
                Column {
                    width: rect.w.max(1),
                    cells: vec![Node::Window(id)],
                },
            );
            self.focus = Some(id);
            self.scroll_to_focus();
        } else if let Some(rect) = self.rect_of(f) {
            // lift in place: prune from the tree, keep the exact rect
            self.remove_window(f); // moves focus to a neighbor...
            self.floating.push((f, rect));
            self.focus = Some(f); // ...and we take it back
        }
    }

    /// Step-move the focused floating window (keyboard path).
    fn move_floating_step(&mut self, dir: Dir) {
        let Some(f) = self.focus else {
            return;
        };
        const STEP: i32 = 50;
        let (dx, dy) = match dir {
            Dir::Left => (-STEP, 0),
            Dir::Right => (STEP, 0),
            Dir::Up => (0, -STEP),
            Dir::Down => (0, STEP),
        };
        if let Some((_, rect)) = self.floating.iter_mut().find(|(w, _)| *w == f) {
            rect.x = rect.x.saturating_add(dx);
            rect.y = rect.y.saturating_add(dy);
        }
    }

    /// Reposition/resize a float directly (mouse grabs).
    pub fn set_float_rect(&mut self, id: WindowId, new: Rect) {
        if let Some((_, rect)) = self.floating.iter_mut().find(|(w, _)| *w == id) {
            *rect = new;
        }
    }

    pub fn float_rect(&self, id: WindowId) -> Option<Rect> {
        self.floating
            .iter()
            .find(|(w, _)| *w == id)
            .map(|(_, r)| *r)
    }
```

Dispatches into existing functions:
- `placements` / `layout_geometry`: after the row loop, append `out.extend(self.floating.iter().map(|(w, r)| (*w, *r)));`
- `move_window_dir`: FIRST line after the focus let-else: `if self.is_floating(id) { self.move_floating_step(dir); return; }`
- `focus_dir`: first line after its focus let-else... it uses `find` which won't match floats — add before it: `if self.focus.map(|f| self.is_floating(f)).unwrap_or(false) { return; }` (place it before the `find` let-else).
- `set_focus`: floats first: `if self.is_floating(id) { self.focus = Some(id); return; }` (before the `find` let-else).
- `remove_window`: floats first: `if let Some(pos) = self.floating.iter().position(|(w, _)| *w == id) { self.floating.remove(pos); if self.focus == Some(id) { self.focus = self.placements().first().map(|(w, _)| *w); } return; }`
- `eject_dir` / `toggle_tabbed` / `cycle_column_width` / `tab_cycle` / `insert_window_below` / `split_spawn`: all start from `find(focus)` which returns `None` for floats → their existing let-else fallbacks make them no-ops or column-spawns; verify `insert_window_below`/`split_spawn` fall back to `insert_window` (they do) — acceptable: spawning while a float is focused opens a normal column.

- [ ] **Step 4: Run tests** — expect `80 passed`. Clippy zero.

- [ ] **Step 5: Commit**

```bash
git add atlas-layout
git commit -m "atlas-layout: floating windows above the sheet

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 2: Shell — float bind and stacking

**Files:**
- Modify: `atlaswm/src/input.rs`, `atlaswm/src/state.rs`

- [ ] **Step 1: Bind** — `KeyAction::ToggleFloat` variant; `action_for` arm `Keysym::space => Some(KeyAction::ToggleFloat),` (plain Alt+space; Hyprland owns only Alt+R); `handle_action` arm calling `self.layout.toggle_floating(); self.sync_layout();`.

- [ ] **Step 2: Stacking** — in `state.rs` `sync_layout`, AFTER the placements loop and unmap pass, raise floats above tiled (before `update_focus`):

```rust
        // Floats stack above the sheet (focused window is raised later
        // by update_focus, which keeps a focused tiled window above
        // unfocused floats only if it was raised last — so raise floats
        // first, then let update_focus put the focused window on top).
        for (id, _) in self.layout.placements() {
            if self.layout.is_floating(id) {
                if let Some(window) = self.window_for(id).cloned() {
                    self.space.raise_element(&window, false);
                }
            }
        }
```

Wait — simpler and deterministic: raise ALL floats with `activate=false`, then `update_focus` raises the focused window (float or tiled) on top as it already does. A focused tiled window above floats is acceptable in M2e (it IS the working window); note it in the commit body as a known simplification.

- [ ] **Step 3: Verify** — check/clippy/tests (80) clean; smoke 0 panics.

- [ ] **Step 4: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: Alt+space toggles floating; floats raised above the sheet

Focused-window raise still wins over float stacking - acceptable while
the focused window is what you're working in; revisit with proper
z-ordering layers.

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 3: Fullscreen

**Files:**
- Modify: `atlaswm/src/state.rs`, `atlaswm/src/handlers/xdg_shell.rs`, `atlaswm/src/input.rs`

- [ ] **Step 1: State + sync override** — `state.rs`:

Field (after `fullscreen` placement: add after `tab_strips`):

```rust
    /// At most one window covers the output; it keeps its layout slot.
    pub fullscreen: Option<WindowId>,
```

(init `fullscreen: None,`.) Add methods:

```rust
    /// Enter/exit fullscreen. The window keeps its layout slot; the
    /// mapping override happens in sync_layout every frame-sync.
    pub fn set_fullscreen(&mut self, target: Option<WindowId>) {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as XdgState;
        if self.fullscreen == target {
            return;
        }
        // clear the old one
        if let Some(old) = self.fullscreen.take() {
            if let Some(window) = self.window_for(old).cloned() {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|s| {
                        s.states.unset(XdgState::Fullscreen);
                    });
                    Self::configure_if_mapped(toplevel);
                }
            }
        }
        if let Some(id) = target {
            if let Some(window) = self.window_for(id).cloned() {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|s| {
                        s.states.set(XdgState::Fullscreen);
                    });
                    Self::configure_if_mapped(toplevel);
                }
                self.fullscreen = Some(id);
                self.layout.set_focus(id);
            }
        }
        self.sync_layout();
    }
```

And in `sync_layout`, AFTER the float-raise block (so fullscreen wins), add the override:

```rust
        // Fullscreen override: cover the viewport with the output's size,
        // above everything. The layout slot underneath is untouched.
        if let Some(fs) = self.fullscreen {
            if let (Some(window), Some(output)) =
                (self.window_for(fs).cloned(), self.output.clone())
            {
                if let Some(mode) = output.current_mode() {
                    let toplevel = window.toplevel().unwrap().clone();
                    let size: smithay::utils::Size<i32, smithay::utils::Logical> =
                        (mode.size.w, mode.size.h).into();
                    let changed = toplevel.with_pending_state(|s| {
                        let changed = s.size != Some(size);
                        s.size = Some(size);
                        changed
                    });
                    if changed {
                        Self::configure_if_mapped(&toplevel);
                    }
                    let vp = self.layout.viewport();
                    self.space.map_element(window.clone(), (vp.x, vp.y), false);
                    self.space.raise_element(&window, false);
                }
            }
        }
```

Cleanup hooks: in `shutdown` nothing needed; in `toplevel_destroyed` (xdg_shell.rs), before the layout removal add `if self.fullscreen == Some(id) { self.fullscreen = None; }`.

- [ ] **Step 2: Honor client requests** — in `handlers/xdg_shell.rs`, replace the `fullscreen_request`/add `unfullscreen_request` overrides inside `impl XdgShellHandler`:

```rust
    fn fullscreen_request(
        &mut self,
        surface: ToplevelSurface,
        _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            self.set_fullscreen(Some(id));
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if self
            .id_for_surface(surface.wl_surface())
            .is_some_and(|id| self.fullscreen == Some(id))
        {
            self.set_fullscreen(None);
        }
    }
```

- [ ] **Step 3: Bind** — `KeyAction::ToggleFullscreen`; arm `Keysym::f => Some(KeyAction::ToggleFullscreen),`; handler:

```rust
            KeyAction::ToggleFullscreen => {
                let target = match self.fullscreen {
                    Some(_) => None,
                    None => self.layout.focused(),
                };
                self.set_fullscreen(target);
            }
```

- [ ] **Step 4: Verify** — gates clean (still 80 layout tests — fullscreen is shell-only, verified manually in Task 5's checklist); smoke 0 panics.

- [ ] **Step 5: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: fullscreen on Alt+f and via client requests

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 4: The move grab (floating only)

**Files:**
- Create: `atlaswm/src/grabs.rs`
- Modify: `atlaswm/src/main.rs` (`mod grabs;`)
- Modify: `atlaswm/src/input.rs`, `atlaswm/src/handlers/xdg_shell.rs`

- [ ] **Step 1: Create `atlaswm/src/grabs.rs`** — smallvil's `MoveSurfaceGrab` adapted to drive the layout float rect (the long tail of trait methods is mandatory `PointerGrab` boilerplate, forwarded verbatim):

```rust
//! Pointer grabs. M2e: moving floating windows (Alt+drag or a client
//! move_request). Resize grabs arrive with M2e-2 — smallvil's
//! resize_grab.rs at the smithay v0.7.0 tag is the reference.

use atlas_layout::WindowId;
use smithay::{
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent,
        GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
        GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent,
        GrabStartData as PointerGrabStartData, MotionEvent, PointerGrab,
        PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
};

use crate::AtlasState;

pub struct MoveFloatingGrab {
    pub start_data: PointerGrabStartData<AtlasState>,
    pub id: WindowId,
    /// The float's plane-coordinate origin when the grab started.
    pub initial: Point<i32, Logical>,
}

impl PointerGrab<AtlasState> for MoveFloatingGrab {
    fn motion(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        // While the grab is active, no client has pointer focus.
        handle.motion(data, None, event);

        let delta = event.location - self.start_data.location;
        let new = self.initial.to_f64() + delta;
        if let Some(mut rect) = data.layout.float_rect(self.id) {
            rect.x = new.x as i32;
            rect.y = new.y as i32;
            data.layout.set_float_rect(self.id, rect);
            data.sync_layout();
        }
    }

    fn relative_motion(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        const BTN_LEFT: u32 = 0x110;
        if !handle.current_pressed().contains(&BTN_LEFT) {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        details: AxisFrame,
    ) {
        handle.axis(data, details)
    }

    fn frame(&mut self, data: &mut AtlasState, handle: &mut PointerInnerHandle<'_, AtlasState>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event)
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event)
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event)
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event)
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event)
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event)
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event)
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut AtlasState,
        handle: &mut PointerInnerHandle<'_, AtlasState>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event)
    }

    fn start_data(&self) -> &PointerGrabStartData<AtlasState> {
        &self.start_data
    }

    fn unset(&mut self, _data: &mut AtlasState) {}
}
```

Add `mod grabs;` to `main.rs` (after `mod handlers;`).

- [ ] **Step 2: Alt+LeftClick-drag trigger** — in `input.rs` `InputEvent::PointerButton`, inside the `if ButtonState::Pressed == button_state && !pointer.is_grabbed()` block, BEFORE the existing window-focus logic:

```rust
                    let alt_held = keyboard.modifier_state().alt;
                    if alt_held {
                        if let Some((window, _)) = self
                            .space
                            .element_under(pointer.current_location())
                            .map(|(w, l)| (w.clone(), l))
                        {
                            if let Some(id) = self
                                .id_for_surface(window.toplevel().unwrap().wl_surface())
                                .filter(|id| self.layout.is_floating(*id))
                            {
                                self.layout.set_focus(id);
                                self.sync_layout();
                                let rect = self.layout.float_rect(id).unwrap();
                                let start_data = smithay::input::pointer::GrabStartData {
                                    focus: None,
                                    button: event.button_code(),
                                    location: pointer.current_location(),
                                };
                                let grab = crate::grabs::MoveFloatingGrab {
                                    start_data,
                                    id,
                                    initial: (rect.x, rect.y).into(),
                                };
                                pointer.set_grab(
                                    self,
                                    grab,
                                    serial,
                                    smithay::input::pointer::Focus::Clear,
                                );
                                return;
                            }
                        }
                    }
```

(`return` skips the click-to-focus path and still skips the trailing `pointer.button` forward — intentional: the click that starts a drag isn't delivered to the client. If the borrow checker objects to `keyboard.modifier_state()` placement, hoist `let alt_held = ...` to just after the `keyboard` binding.)

- [ ] **Step 3: Honor client move_request for floats** — in `handlers/xdg_shell.rs`, replace the no-op `move_request` with smallvil's check_grab pattern, gated on floating:

```rust
    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        use smithay::input::Seat;
        let Some(seat) = Seat::<AtlasState>::from_resource(&seat) else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        if !pointer.has_grab(serial) {
            return;
        }
        let Some(start_data) = pointer.grab_start_data() else {
            return;
        };
        let Some(id) = self
            .id_for_surface(surface.wl_surface())
            .filter(|id| self.layout.is_floating(*id))
        else {
            return; // tiled windows don't move by mouse in M2e
        };
        let Some(rect) = self.layout.float_rect(id) else {
            return;
        };
        let grab = crate::grabs::MoveFloatingGrab {
            start_data,
            id,
            initial: (rect.x, rect.y).into(),
        };
        pointer.set_grab(self, grab, serial, smithay::input::pointer::Focus::Clear);
    }
```

(Required imports: `smithay::input::pointer::Focus` may be pathed inline as shown; `Seat::from_resource` needs `use smithay::input::Seat;` — placed function-local above to keep the file's import block untouched, or hoist to the top imports; either way zero warnings.)

- [ ] **Step 4: Verify** — gates clean (80 tests), smoke 0 panics.

- [ ] **Step 5: Commit**

```bash
git add atlaswm
git commit -m "atlaswm: Alt+drag and client move requests move floating windows

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

### Task 5: Docs + verification

- [ ] **Step 1: README** — add rows:

```markdown
| `Alt+space` | float / re-tile the focused window |
| `Alt+f` | fullscreen toggle |
| `Alt+LeftClick drag` | move a floating window |
```

- [ ] **Step 2: CLAUDE.md** — update "## Next step" lead: M2e shipped pending acceptance; next M2e-2 (mouse resize grab) or M3 (config: $mod, submaps, keybinding redesign).

- [ ] **Step 3: Gates** — workspace tests (80), clippy zero, smoke 0.

- [ ] **Step 4: USER acceptance checklist:**

1. `Alt+space` on a tiled window — it stays put visually but the sheet reflows beneath; pan (`Alt+Ctrl+hjkl`) — the float pans WITH the plane
2. `Alt+Shift+hjkl` — the float steps around; `Alt+LeftClick-drag` — smooth mouse moves
3. Click between float and tiled windows — focus follows clicks both ways
4. `Alt+space` again — it re-tiles as a column where its center is
5. `Alt+f` on a terminal — covers the window edge-to-edge; `Alt+f` again — back in its slot
6. YouTube fullscreen (`f` in the player) in Firefox — compositor honors it; Esc restores
7. `Alt+q` a float and a fullscreen window — clean removal both ways
8. Regression sweep: splits, tabs, rows, widths, quit

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "Complete M2e: floating, fullscreen, move grab

Co-Authored-By: Claude Fable 5 <noreply@anthropic.com>"
```

---

## Out of scope (resist)

- Mouse RESIZE grab (M2e-2; smallvil resize_grab.rs is the reference)
- Lift-tiled-by-drag, drop-to-reslot (spec's mod+drag — needs seam hit-testing)
- Geometric focus including floats; float z-ordering layers
- Fullscreen on a specific requested output (single-output M2e)
