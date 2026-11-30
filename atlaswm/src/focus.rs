//! Keyboard focus target.
//!
//! atlaswm's keyboard focus must be able to hold BOTH a native Wayland
//! `wl_surface` and an XWayland `X11Surface`, because the X11 side needs
//! special handling: only smithay's `KeyboardTarget for X11Surface` sets the
//! X11 input focus / sends `WM_TAKE_FOCUS`, and it picks the right mechanism
//! per the ICCCM input model (Passive / LocallyActive / GloballyActive).
//!
//! If we instead focused the raw `wl_surface` (the old design — `KeyboardFocus
//! = WlSurface`), that X11 path never runs. A **globally-active** X11 window
//! (WM_HINTS input = False + WM_TAKE_FOCUS — common for games, e.g. Path of
//! Exile 2 under Proton) then never receives keyboard focus: XWayland won't
//! auto-focus it (input = False) and no take-focus message is sent. Pointer
//! events are delivered by position regardless, so the symptom is the classic
//! "mouse works, keyboard dead". Wrapping the `X11Surface` here routes focus
//! through smithay's X11 `KeyboardTarget`, which does the right thing for every
//! input model; native Wayland surfaces are unaffected.

use std::borrow::Cow;

use smithay::{
    backend::input::{InputTime, KeyState},
    desktop::{Window, WindowSurface},
    input::{
        keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
        Seat,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{IsAlive, Serial},
    wayland::seat::WaylandFocus,
    xwayland::X11Surface,
};

use crate::AtlasState;

/// What currently holds the seat's keyboard focus.
///
/// The `X11` variant is the whole point: it dispatches keyboard focus through
/// [`X11Surface`]'s `KeyboardTarget` impl so the X11 input focus /
/// `WM_TAKE_FOCUS` is set. Layer and lock surfaces are plain `wl_surface`s and
/// ride the `Wayland` variant.
#[derive(Debug, Clone, PartialEq)]
// smithay's `X11Surface` carries its atom table inline (~430 B); same allow as
// upstream anvil's focus target. Focus changes are not a hot path.
#[allow(clippy::large_enum_variant)]
pub enum KeyboardFocusTarget {
    /// A native Wayland surface (window toplevel, layer surface, lock surface).
    Wayland(WlSurface),
    /// An XWayland surface — routed through smithay's X11 `KeyboardTarget`.
    X11(X11Surface),
}

impl KeyboardFocusTarget {
    /// Build a focus target from a `Window`, dispatching on its surface kind so
    /// an X11 window is focused as an `X11Surface` (take-focus aware) rather
    /// than via its raw `wl_surface`. Mirrors the old `window.wl_surface()`
    /// focus for the Wayland kind.
    pub fn for_window(window: &Window) -> Option<Self> {
        match window.underlying_surface() {
            WindowSurface::Wayland(toplevel) => Some(Self::Wayland(toplevel.wl_surface().clone())),
            WindowSurface::X11(x11) => Some(Self::X11(x11.clone())),
        }
    }
}

impl From<WlSurface> for KeyboardFocusTarget {
    fn from(surface: WlSurface) -> Self {
        Self::Wayland(surface)
    }
}

/// Required by smithay's popup-grab machinery (`PopupGrab<D>` needs
/// `KeyboardFocus: From<PopupKind>` to move keyboard focus onto the grabbed
/// popup). Popups are always native Wayland surfaces.
impl From<smithay::desktop::PopupKind> for KeyboardFocusTarget {
    fn from(kind: smithay::desktop::PopupKind) -> Self {
        Self::Wayland(kind.wl_surface().clone())
    }
}

/// Required by smithay's popup-grab machinery (`PopupGrab<D>` needs
/// `PointerFocus: From<KeyboardFocus>` for the grab's pointer start-data).
/// Only reachable through that plumbing, whose roots and popups are always
/// the `Wayland` variant (X11 clients don't create xdg popups — see the
/// `grab` handler); a mapped X11 window always has a backing `wl_surface`.
impl From<KeyboardFocusTarget> for WlSurface {
    fn from(target: KeyboardFocusTarget) -> Self {
        match target {
            KeyboardFocusTarget::Wayland(s) => s,
            KeyboardFocusTarget::X11(x) => {
                x.wl_surface().expect("X11 focus target used as a popup-grab root")
            }
        }
    }
}

impl IsAlive for KeyboardFocusTarget {
    fn alive(&self) -> bool {
        match self {
            Self::Wayland(s) => s.alive(),
            Self::X11(s) => s.alive(),
        }
    }
}

impl WaylandFocus for KeyboardFocusTarget {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            Self::Wayland(s) => Some(Cow::Borrowed(s)),
            Self::X11(s) => s.wl_surface().map(Cow::Owned),
        }
    }
}

impl KeyboardTarget<AtlasState> for KeyboardFocusTarget {
    fn enter(
        &self,
        seat: &Seat<AtlasState>,
        data: &mut AtlasState,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        match self {
            Self::Wayland(s) => KeyboardTarget::enter(s, seat, data, keys, serial),
            Self::X11(s) => KeyboardTarget::enter(s, seat, data, keys, serial),
        }
    }

    fn leave(&self, seat: &Seat<AtlasState>, data: &mut AtlasState, serial: Serial) {
        match self {
            Self::Wayland(s) => KeyboardTarget::leave(s, seat, data, serial),
            Self::X11(s) => KeyboardTarget::leave(s, seat, data, serial),
        }
    }

    fn key(
        &self,
        seat: &Seat<AtlasState>,
        data: &mut AtlasState,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: InputTime,
    ) {
        match self {
            Self::Wayland(s) => KeyboardTarget::key(s, seat, data, key, state, serial, time),
            Self::X11(s) => KeyboardTarget::key(s, seat, data, key, state, serial, time),
        }
    }

    fn modifiers(
        &self,
        seat: &Seat<AtlasState>,
        data: &mut AtlasState,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        match self {
            Self::Wayland(s) => KeyboardTarget::modifiers(s, seat, data, modifiers, serial),
            Self::X11(s) => KeyboardTarget::modifiers(s, seat, data, modifiers, serial),
        }
    }
}
