//! Pointer grabs. M2e: moving floating windows (Mod+drag or a client
//! move_request). M3c: resizing floats (Mod+RightClick quadrants or a
//! client resize_request).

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
        // The grab-starting press was never forwarded into smithay's
        // pressed-buttons bookkeeping (the trigger returns early), so
        // checking current_pressed() would release the grab as soon as
        // any OTHER button is tapped mid-drag. Release only when the
        // button that started the drag is released.
        if event.state == smithay::backend::input::ButtonState::Released
            && event.button == self.start_data.button
        {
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

/// Minimum float size while resizing. Mirrors the layout crate's
/// constant of the same name (it's pub(crate) there, so it can't cross
/// the crate boundary).
const MIN_FLOAT_PX: i32 = 50;

/// Mod+RightClick on a float, or a client CSD resize request: resize
/// from the grabbed edge(s)/corner. `edge_x`/`edge_y`: -1 left/top
/// edge, +1 right/bottom, 0 axis not grabbed (pure edge drags from
/// CSD requests).
pub struct ResizeFloatGrab {
    pub start_data: PointerGrabStartData<AtlasState>,
    pub id: WindowId,
    /// The float's plane rect when the grab started.
    pub initial: atlas_layout::Rect,
    pub edge_x: i32,
    pub edge_y: i32,
}

impl PointerGrab<AtlasState> for ResizeFloatGrab {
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
        let (dx, dy) = (delta.x as i32, delta.y as i32);
        let mut rect = self.initial;
        match self.edge_x {
            1 => rect.w = (self.initial.w + dx).max(MIN_FLOAT_PX),
            -1 => {
                rect.w = (self.initial.w - dx).max(MIN_FLOAT_PX);
                rect.x = self.initial.x + self.initial.w - rect.w;
            }
            _ => {}
        }
        match self.edge_y {
            1 => rect.h = (self.initial.h + dy).max(MIN_FLOAT_PX),
            -1 => {
                rect.h = (self.initial.h - dy).max(MIN_FLOAT_PX);
                rect.y = self.initial.y + self.initial.h - rect.h;
            }
            _ => {}
        }
        data.layout.set_float_rect(self.id, rect);
        data.sync_layout();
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
        // The grab-starting press was never forwarded into smithay's
        // pressed-buttons bookkeeping (the trigger returns early), so
        // checking current_pressed() would release the grab as soon as
        // any OTHER button is tapped mid-drag. Release only when the
        // button that started the drag is released.
        if event.state == smithay::backend::input::ButtonState::Released
            && event.button == self.start_data.button
        {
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
