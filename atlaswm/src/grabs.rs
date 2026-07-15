//! Pointer grabs. One grab type, [`PlaneDragGrab`], drives every
//! compositor-side drag; [`DragMode`] says what motion does — move a
//! float, resize a float, or drag tiled seams.
//! Grabs start from Mod+click in input.rs or from client CSD
//! move/resize requests in handlers/xdg_shell.rs.

use atlas_layout::{WindowId, MIN_FLOAT_PX};
use smithay::{
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent,
        GestureSwipeEndEvent, GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData,
        MotionEvent, PointerGrab, PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point},
};

use crate::AtlasState;

/// What a [`PlaneDragGrab`] does with pointer motion.
#[derive(Debug, Clone, Copy)]
pub enum DragMode {
    /// Mod+LeftClick on a float, or a client CSD move request: drag the
    /// float around the plane. `initial` is the float's plane origin
    /// when the grab started.
    MoveFloat { id: WindowId, initial: atlas_layout::Point },
    /// Mod+RightClick on a float, or a client CSD resize request:
    /// resize from the grabbed edge(s)/corner. `initial` is the float's
    /// plane rect when the grab started. `edge_x`/`edge_y`: -1 left/top
    /// edge, +1 right/bottom, 0 axis not grabbed (pure edge drags from
    /// CSD requests).
    ResizeFloat { id: WindowId, initial: atlas_layout::Rect, edge_x: i32, edge_y: i32 },
    /// Mod+RightClick on a tiled window: drag the two seams nearest the
    /// button-down point, resolved innermost-first by the layout at
    /// grab time. Deltas are absolute since button-down; the layout
    /// re-validates indices and identity anchors on every event, so
    /// windows closing mid-drag degrade to a no-op.
    Seam(atlas_layout::SeamGrab),
}

/// What the active resize drag is moving, for the seam highlight overlay
/// (stashed on `AtlasState.drag_resize`; the line geometry is recomputed from
/// the live layout each frame). `MoveFloat` sets none (move isn't a resize).
#[derive(Debug, Clone, Copy)]
pub enum DragResizeViz {
    Seam(atlas_layout::SeamGrab),
    Float { id: WindowId, edge_x: i32, edge_y: i32 },
}

/// Pending reposition for a left/top-edge float resize, applied on the
/// client's next commit (see `handle_commit`). Motion only stages the
/// new SIZE for anchored axes: moving the origin before the client has
/// committed a buffer at that size makes the anchored far edge wobble.
/// We skip smallvil's xdg `Resizing` state machinery but keep its
/// commit-anchored repositioning.
#[derive(Debug, Clone, Copy)]
pub struct FloatAnchor {
    pub id: WindowId,
    /// Plane x the float's right edge stays glued to (left-edge drags).
    pub right: Option<i32>,
    /// Plane y the float's bottom edge stays glued to (top-edge drags).
    pub bottom: Option<i32>,
}

/// The one pointer grab for compositor-side drags on the plane.
pub struct PlaneDragGrab {
    pub start_data: PointerGrabStartData<AtlasState>,
    pub mode: DragMode,
}

impl PointerGrab<AtlasState> for PlaneDragGrab {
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
        match self.mode {
            DragMode::MoveFloat { id, initial } => {
                let Some(mut rect) = data.active_layout().float_rect(id) else {
                    return; // float vanished mid-drag
                };
                rect.x = initial.x + delta.x as i32;
                rect.y = initial.y + delta.y as i32;
                data.active_layout_mut().set_float_rect(id, rect);
                data.sync_layout();
            }
            DragMode::ResizeFloat { id, initial, edge_x, edge_y } => {
                let Some(mut rect) = data.active_layout().float_rect(id) else {
                    return; // float vanished mid-drag
                };
                let (dx, dy) = (delta.x as i32, delta.y as i32);
                match edge_x {
                    1 => rect.w = (initial.w + dx).max(MIN_FLOAT_PX),
                    -1 => rect.w = (initial.w - dx).max(MIN_FLOAT_PX),
                    _ => {}
                }
                match edge_y {
                    1 => rect.h = (initial.h + dy).max(MIN_FLOAT_PX),
                    -1 => rect.h = (initial.h - dy).max(MIN_FLOAT_PX),
                    _ => {}
                }
                // Anchored (left/top) edges: stage only the size and
                // leave the origin where it is — handle_commit moves it
                // once the client commits the matching buffer, keeping
                // the far edge glued to where it started.
                if edge_x < 0 || edge_y < 0 {
                    data.pending_float_anchor = Some(FloatAnchor {
                        id,
                        right: (edge_x < 0).then_some(initial.x + initial.w),
                        bottom: (edge_y < 0).then_some(initial.y + initial.h),
                    });
                }
                data.active_layout_mut().set_float_rect(id, rect);
                data.sync_layout();
            }
            DragMode::Seam(seams) => {
                if let Some(t) = &seams.x {
                    data.active_layout_mut().drag_seam(t, delta.x as i32);
                }
                if let Some(t) = &seams.y {
                    data.active_layout_mut().drag_seam(t, delta.y as i32);
                }
                data.sync_layout();
            }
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
        // Whether the grab-starting press reached smithay's
        // pressed-buttons bookkeeping depends on how the grab began:
        // the input.rs Mod+click trigger returns before forwarding the
        // press, while the CSD move/resize requests start from a press
        // the client saw via normal dispatch. current_pressed() is
        // therefore unreliable here (it would end the grab as soon as
        // any OTHER button is tapped mid-drag on the first path) —
        // release the grab only when the button that started the drag
        // is released.
        if event.state == smithay::backend::input::ButtonState::Released
            && event.button == self.start_data.button
        {
            // unset_grab() invokes unset(), which clears drag_resize.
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

    fn unset(&mut self, data: &mut AtlasState) {
        data.trace.log("grab end");
        // A stale anchor must not outlive its drag: the next unrelated
        // commit from that window would teleport it.
        data.pending_float_anchor = None;
        // Clear the resize/seam flag on EVERY teardown, not just button
        // release: session_lock forcibly ends the grab via unset_grab (which
        // runs this, not the button() path), so a lock mid-drag would leave
        // drag_resize stuck Some — disabling all move/size animations
        // (sync_layout gates them on drag_resize.is_none()) and leaving a
        // stale seam highlight rendered for the rest of the session. (BUG-16.)
        data.drag_resize = None;
    }
}
