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
