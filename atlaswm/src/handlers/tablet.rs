//! zwp_tablet_v2 (FUNC-34): drawing tablets with pressure / tilt for apps
//! (Krita, GIMP, Xournal). The pen maps to the ACTIVE monitor (follows
//! focus); its events are delivered to the surface under it, and the pointer
//! follows the pen. Validate with a real tablet.
//!
//! Ported from smithay's anvil, MIT licence, Copyright (c) 2017 Victor Berger
//! and Victoria Brekenfeld (<https://github.com/Smithay/smithay>).

use smithay::backend::input::TabletToolDescriptor;
use smithay::input::{pointer::CursorImageStatus, tablet::TabletSeatHandler};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

use crate::state::AtlasState;

impl TabletSeatHandler for AtlasState {
    type ToolFocus = WlSurface;

    fn tablet_tool_image(&mut self, _tool: &TabletToolDescriptor, image: CursorImageStatus) {
        // One shared cursor for mouse and pen (as anvil does).
        self.cursor_status = image;
    }
}
