use std::{ffi::OsString, sync::Arc};

use atlas_layout::{Layout, Size as LayoutSize, WindowId};
use smithay::wayland::seat::WaylandFocus;
use smithay::{
    backend::renderer::{element::solid::SolidColorBuffer, sync::SyncPoint},
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{Seat, SeatState},
    output::Output,
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle, Resource as _,
        },
    },
    utils::{Logical, Point, Rectangle},
    wayland::{
        compositor::{get_parent, CompositorClientState, CompositorState},
        dmabuf::{DmabufGlobal, DmabufState},
        drm_syncobj::DrmSyncobjState,
        idle_inhibit::IdleInhibitManagerState,
        idle_notify::IdleNotifierState,
        output::OutputManagerState,
        pointer_constraints::PointerConstraintsState,
        relative_pointer::RelativePointerManagerState,
        selection::data_device::DataDeviceState,
        selection::primary_selection::PrimarySelectionState,
        selection::wlr_data_control::DataControlState,
        session_lock::{LockSurface, SessionLockManagerState},
        shell::wlr_layer::WlrLayerShellState,
        shell::xdg::{decoration::XdgDecorationState, ToplevelSurface, XdgShellState},
        shm::ShmState,
        viewporter::ViewporterState,
        xdg_activation::XdgActivationState,
        xwayland_shell::XWaylandShellState,
    },
    xwayland::X11Wm,
};

/// 2^40 windows per plane before bases could overlap — far beyond any
/// real session; 2^24 planes fit under u64 with that stride.
const ID_STRIDE_SHIFT: u64 = 40;

/// Upper bound on plane count / requested plane index. Far above any real
/// use, but small enough that `ensure_plane` can't be driven to allocate a
/// runaway number of planes by a typo'd `plane-switch:99999999` or rule
/// `plane` value (issue #2), and `ordinal << ID_STRIDE_SHIFT` stays well
/// clear of u64 overflow. Enforced at parse (config/IPC) and clamped
/// defensively in `ensure_plane`.
pub const MAX_PLANES: usize = 256;

/// Stable id for a plane in the pool; allocated from a monotonic
/// counter, never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlaneId(pub u64);

/// Stable identity for a camera (`OutputState`). Replaces `Vec`-index
/// identity so removing a camera on unplug is not an index-shift hazard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputId(pub u64);

/// Allocate the next OutputId from a monotonic counter, advancing it.
/// Pure (counter in, id out) so the allocation invariant is unit-testable
/// without constructing an AtlasState.
pub(crate) fn alloc_output_id(counter: &mut u64) -> OutputId {
    let id = OutputId(*counter);
    *counter += 1;
    id
}

/// The view a connector was last showing, stored on unplug so the same plane
/// and pan/zoom can be restored when the monitor is reconnected (Tasks 5–6).
#[derive(Debug, Clone, Copy)]
pub struct RememberedView {
    pub attached: PlaneId,
    pub viewport: atlas_layout::Viewport,
}

/// The transform an output should carry after a config reload. `transform` is
/// a DRM-session setting; the nested (winit) output keeps the `Flipped180` its
/// backend set at creation to undo the flipped framebuffer, so resetting it to
/// the config's default (`Normal`) would turn the window upside down.
pub(crate) fn reload_transform(
    is_session: bool,
    configured: smithay::utils::Transform,
    current: smithay::utils::Transform,
) -> smithay::utils::Transform {
    if is_session {
        configured
    } else {
        current
    }
}

/// Return the lowest-id surviving output after removing `removed`.
/// Pure fn (testable without AtlasState).
pub(crate) fn pick_survivor(ids: &[OutputId], removed: OutputId) -> Option<OutputId> {
    ids.iter().copied().filter(|&id| id != removed).min_by_key(|id| id.0)
}

/// Re-point one plane reference after a plane was destroyed: a reference still
/// showing `dead` (a non-active output mirroring the closed plane, or a
/// `RememberedView` for a disconnected monitor) follows to `replacement` (the
/// plane the active output moved to); any other reference is left untouched.
/// Pure fn (testable without AtlasState) — see `close_active_plane`. Missing
/// this leaves a stale `PlaneId` that a later `self.active = output.attached`
/// selects, panicking in `active_plane_layout`.
pub(crate) fn repoint_plane(current: PlaneId, dead: PlaneId, replacement: PlaneId) -> PlaneId {
    if current == dead {
        replacement
    } else {
        current
    }
}

/// One output (monitor): its Smithay `Output`, and the view (pan/zoom)
/// INTO whatever plane it shows. Output-owned viewport (M5). Phase 3 adds
/// `attached: PlaneId` + `global_pos`; the DRM backend keys its
/// per-output `DrmCompositor` by the output's name/crtc separately.
pub struct OutputState {
    pub output: Output,
    /// The wl_output global's id, kept so `teardown_camera` can `remove_global`
    /// it on unplug. Dropping this id — or the whole OutputState — does NOT
    /// retire the global: smithay's global user-data holds a strong `Output`
    /// clone, so the global (and everything clients bind through it) would
    /// otherwise leak, and a replug would advertise a duplicate. (BUG-03.)
    pub global: smithay::reexports::wayland_server::backend::GlobalId,
    /// Stable identity (see OutputId). Set once at camera creation.
    pub id: OutputId,
    pub viewport: atlas_layout::Viewport,
    /// The screen-space rect left for tiling after layer-shell exclusive
    /// zones (e.g. a top bar shrinks the top). Origin = `content_offset`
    /// applied to windows/strips; size = the viewport's visible extent and
    /// the layout `reference_size`. Initialised to the full output rect
    /// (no bar) at output creation; recomputed by
    /// [`AtlasState::recompute_usable_area_for`] after every `arrange()`.
    pub usable: Rectangle<i32, Logical>,
    /// This output's origin in the COMBINED screen space (M5 Phase 3): the
    /// pointer roams the union of all output rects, and each output renders
    /// its cursor at `global - global_pos`. Outputs are laid out
    /// left-to-right at creation. winit has one output at (0,0).
    pub global_pos: Point<i32, Logical>,
    /// The plane this output shows (M5 Phase 3d). Set at creation from the
    /// config (`outputs { "<name>" plane=N }`) or the active plane. Phase
    /// 3d-1 only TRACKS it (render still follows the global active plane);
    /// 3d-2 makes a non-active output render its own attached plane.
    pub attached: PlaneId,
    /// Set when a client whose surface is shown on THIS output commits — the
    /// per-output replacement for the old global `client_committed_since_render`.
    /// `render_surface` reads + clears it to decide whether an empty (no-damage)
    /// frame paces a `wl_surface.frame` repaint (a callback-driven client like
    /// Firefox/WebRender) or goes idle. Per-output so a chatty client on one
    /// monitor doesn't drive every monitor into a 60 fps empty-frame loop.
    pub committed_since_render: bool,
}

/// One plane in the pool: its own layout (sheet/floats/focus — the
/// viewport is output-owned now, see `OutputState.viewport`), id, anchors,
/// and optional name.
pub struct Plane {
    pub id: PlaneId,
    pub layout: Layout,
    pub name: Option<String>,
    pub anchors: crate::anchors::AnchorMap,
    /// Per-plane local window marks (name → window id). Global marks live on
    /// `AtlasState.global_marks`. See marks.rs / the window-marks spec.
    pub marks: crate::marks::MarkMap,
}

/// A live "gather" view: a transient layout that adopts every window
/// carrying `tag` (by id, without moving them from their home planes).
/// Dropping it restores the underlying plane view untouched.
pub struct Gather {
    pub tag: String,
    pub layout: Layout,
}

/// A live "summon" overlay: the tag's off-active-plane windows added as
/// floats on the active plane. `ids` is the exact set floated (for a
/// clean dismiss). Mutually exclusive with `gather`.
pub struct Summon {
    pub tag: String,
    pub ids: Vec<WindowId>,
}

/// An in-progress overview drag: the hit captured at press, used to
/// decide click-vs-move at release.
#[derive(Debug, Clone, Copy)]
pub struct OverviewDrag {
    /// The window under the press point (None = pressed empty cell area).
    pub window: Option<WindowId>,
    pub from_plane: PlaneId,
    /// Plane coordinate of the press (for the click-jump focus).
    pub coord: atlas_layout::Point,
    /// Raw screen press position (for the move threshold).
    pub start_screen: atlas_layout::Point,
}

pub struct AtlasState {
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,

    pub space: Space<Window>,
    pub loop_signal: LoopSignal,

    // Smithay state
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub xdg_activation_state: XdgActivationState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<AtlasState>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub data_control_state: DataControlState,
    pub viewporter_state: ViewporterState,
    pub relative_pointer_state: RelativePointerManagerState,
    pub pointer_constraints: PointerConstraintsState,
    /// The surface whose pointer constraint is currently active (for the
    /// focus-change / unlock-bind deactivation). None = no active constraint.
    pub constrained_pointer_surface: Option<WlSurface>,
    /// The pointer focus (surface + loc) from the last absolute motion, reused
    /// to deliver relative-only motion while the pointer is locked.
    pub last_pointer_focus:
        Option<(WlSurface, smithay::utils::Point<f64, smithay::utils::Logical>)>,
    pub session_lock_state: SessionLockManagerState,
    /// True while an ext-session-lock client holds the session locked: render
    /// shows only the lock surfaces (or black), input goes only to them.
    pub locked: bool,
    /// Lock surfaces by output connector name (one per output the locker
    /// covers). Cleared on unlock.
    pub lock_surfaces: Vec<(String, LockSurface)>,
    /// The active xdg popup grab, retained so `lock()` can dismiss the popup
    /// chain server-side: smithay's `PopupKeyboardGrab` IGNORES `set_focus`
    /// while active, so without ending the grab first the lock handler's
    /// focus clearing would be silently swallowed and keys typed at the lock
    /// screen would keep flowing to the pre-lock popup client. Stale entries
    /// (grab already ended by dismissal) are harmless — `ungrab` no-ops.
    pub active_popup_grab: Option<smithay::desktop::PopupGrab<AtlasState>>,
    /// Deferred ext-session-lock acknowledgment: the protocol's `locked` event
    /// may only be sent once a locked frame (blank or lock surface) has been
    /// PRESENTED on every output, so the `SessionLocker` is held here with the
    /// outputs that still owe one. Drained by the backend presentation paths
    /// (DRM vblank / winit submit) and by output teardown; dropping it un-acked
    /// sends `finished`. `None` = no lock waiting.
    pub pending_lock_ack: Option<crate::handlers::session_lock::PendingLockAck>,
    /// The `ext_session_lock_v1` instance currently entitled to draw the lock
    /// screen (accepted by `lock`, cleared by `unlock`). Only ITS lock surfaces
    /// are shown and get the keyboard; a second lock is refused while it is
    /// alive (SEC-07). May be a dead resource while locked (crashed locker).
    pub current_lock: Option<
        smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
    >,
    /// wlr-layer-shell: the protocol global state. Layer surfaces (bars /
    /// panels / launchers) live in per-output `LayerMap`s (Smithay's
    /// `layer_map_for_output`), not on the infinite plane — they belong to
    /// the screen. See handlers/layer_shell.rs.
    pub layer_shell_state: WlrLayerShellState,
    pub popups: PopupManager,

    /// xwayland-shell-v1 protocol state (modern XWayland associates an X11
    /// window with its wl_surface through it). `AtlasState` impls
    /// `XWaylandShellHandler` returning THIS state. See handlers/xwayland.rs.
    pub xwayland_shell_state: XWaylandShellState,
    /// The X11 window manager, present once the XWayland server reports
    /// `Ready` and `X11Wm::start_wm` succeeds. `None` until then (or if
    /// XWayland fails to start — native Wayland is unaffected).
    pub xwm: Option<X11Wm>,
    /// The XWayland `Client`, captured at spawn. `X11Wm::start_wm` needs it on
    /// the `Ready` event (which only carries the socket), so we stash it here.
    /// The `XWayland` server handle itself is owned by the calloop loop (the
    /// inserted event source), which keeps it alive for the session.
    pub xwayland_client: Option<smithay::reexports::wayland_server::Client>,
    /// The X server's `DISPLAY` value (`:N`), recorded once XWayland reports
    /// `Ready`. Passed to spawned children via `Command::env` so X11 apps find
    /// the server — we deliberately never `std::env::set_var` it mid-session
    /// (that's UB in a process with driver background threads).
    pub xdisplay: Option<String>,
    /// The abstract socket name of XWayland's display, bound (never
    /// listening) for the whole session so no other user can take it after
    /// XWayland dies (SEC-15, `handlers::xwayland::reserve_abstract_x11_name`).
    pub x11_abstract_name: Option<std::os::fd::OwnedFd>,
    /// The calloop loop handle, kept so handlers that need to register async
    /// transfers can reach it — notably `X11Wm::send_selection` (clipboard
    /// X11→Wayland), which drives the copy on the event loop.
    pub loop_handle: smithay::reexports::calloop::LoopHandle<'static, AtlasState>,
    /// ext-idle-notify-v1: idle detection for an external daemon (swayidle /
    /// hypridle). Input activity resets it (`notify_activity` in input.rs).
    pub idle_notifier: IdleNotifierState<AtlasState>,
    /// zwp_idle_inhibit_manager_v1: a video/game can suppress the idle
    /// countdown while it holds an inhibitor.
    pub idle_inhibit_manager: IdleInhibitManagerState,
    /// Surfaces currently holding an idle inhibitor; any present suppresses idle.
    pub idle_inhibitors: std::collections::HashSet<WlSurface>,
    /// zwp_keyboard_shortcuts_inhibit_manager_v1 (FUNC-33): VMs / remote
    /// desktops can take Mod+keys while focused.
    pub keyboard_shortcuts_inhibit_state:
        smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState,
    /// Override-redirect X11 windows (menus, tooltips, popups). NOT tiled and
    /// never toplevel-focusable. Kept OUT of the `Space` (issue #20): a
    /// dedicated render pass (`render::override_redirect_elements`) draws them
    /// screen-space (output-local, no pan/zoom) above normal windows, and `surface_under`
    /// hit-tests them before the Space — both re-deriving the position from the
    /// X11 surface geometry each frame. Kept apart from `windows` (the
    /// managed/tiled list) so the layout never sees them.
    pub x11_unmanaged: Vec<Window>,

    pub seat: Seat<Self>,

    /// All outputs (monitors). winit = exactly 1; DRM = one per connected
    /// connector. Non-empty after backend init.
    pub outputs: Vec<OutputState>,
    /// `OutputId` of the active output (keyboard focus / verb target).
    /// A live camera after init, except when headless (every monitor
    /// unplugged): see [`Self::active_output_state`].
    pub active_output: OutputId,
    /// Monotonic source of `OutputId`s. Never reused within a session.
    pub next_output_id: u64,
    /// Per-connector view memory: the plane + viewport a connector was showing
    /// at unplug time. Keyed by connector name (e.g. "HDMI-A-1"). Populated by
    /// the hotplug teardown path (Task 5); read by the replug path (Task 6).
    pub remembered: std::collections::HashMap<String, RememberedView>,

    // Plane pool: an ordered Vec (pool order drives next/prev and
    // numbering); the active plane is the one the viewport shows.
    pub planes: Vec<Plane>,
    pub active: PlaneId,
    /// Monotonic plane-creation ordinal: PlaneId(ordinal) and the
    /// layout id-base (ordinal << ID_STRIDE_SHIFT) both derive from it.
    next_plane_ordinal: u64,
    /// Routes a window to its home plane (close/move/query).
    pub window_plane: std::collections::HashMap<WindowId, PlaneId>,
    /// Free-form labels per window (M4b). A window with no tags has no
    /// entry. Independent of planes/geometry — tags ride with the id.
    pub window_tags: crate::tags::TagMap,
    /// In-flight per-window position slides (move/swap/eject/reflow easing),
    /// keyed by window id. Detected in `sync_layout`, applied each frame by
    /// `apply_window_anims`, dropped on finish / close / unmap.
    pub window_anims: std::collections::HashMap<WindowId, atlas_layout::PointAnim>,
    /// In-flight per-window SIZE-scale animations (3b): a window whose slot size
    /// changed (resize ratio / column resize / reflow) scales its render
    /// elements per-axis from the old size to the new. Sibling of `window_anims`
    /// (position is a Space remap; size is render-only — see `window_size_scales`).
    /// Detected in `sync_layout`, dropped on finish / close / unmap.
    pub window_size_anims: std::collections::HashMap<WindowId, atlas_layout::SizeAnim>,
    /// Per-window "pop in" (open) animation: a fade+scale started in
    /// `map_window`, read by the per-window render path, dropped on finish /
    /// close / unmap. Mirrors `window_size_anims`.
    pub window_open_anims: std::collections::HashMap<WindowId, atlas_layout::OpenAnim>,
    /// Last slot size `(w, h)` assigned to each placed window, captured every
    /// `sync_layout`. The size-scale anim (`window_size_anims`) fires only when
    /// THIS changes between syncs — i.e. the layout actually resized the slot.
    /// We can't compare against the window's live `space` geometry like the
    /// position slide does (the Space honours our mapped position exactly), because
    /// an X11 client may clamp to its own size and ignore part of our `configure`
    /// (Steam does): that mismatch is PERMANENT, so a live-vs-slot test would
    /// re-fire the scale on every focus change. Dropped on close / unmap.
    pub prev_slot_size: std::collections::HashMap<WindowId, (i32, i32)>,
    /// Global window marks (name → window id), shared across all planes.
    pub global_marks: crate::marks::MarkMap,
    /// Active gather view (M4c): a transient layout adopting a tag's
    /// windows across all planes. `None` = viewing the active plane.
    pub gather: Option<Gather>,
    /// Active summon overlay (M4c-2): the tag's off-active-plane windows
    /// floated over the active plane. `None` = nothing summoned. Mutually
    /// exclusive with `gather`.
    pub summon: Option<Summon>,
    /// Global overview (M4d-1): when true, the render path draws every
    /// plane as a scaled mini-canvas and input is navigation-only. A pure
    /// view — the layout/planes are untouched.
    pub overview: bool,
    /// Active jump-to-window label overlay (`None` = not labelling). Holds the
    /// key→window entries the render path badges and the input path matches.
    pub labels: Option<LabelMode>,
    /// Last RAW pointer position in OUTPUT/SCREEN coords (px, before the
    /// per-plane unzoom/viewport transform). `PointerMotionAbsolute`
    /// stores `event.position_transformed(output)` here; the overview
    /// click-to-jump hit-tests against the grid (also in screen coords),
    /// because `pointer.current_location()` is active-plane PLANE coords
    /// (viewport + raw/zoom) and would be wrong for the overview grid.
    pub last_pointer_screen: Point<f64, Logical>,
    /// The client/compositor cursor image to draw. Set by the
    /// `SeatHandler::cursor_image` callback. Read by the DRM render path
    /// (winit lets the host draw the cursor, so it ignores this).
    pub cursor_status: smithay::input::pointer::CursorImageStatus,
    /// The themed (xcursor) fallback cursor sprite for the named cursor,
    /// loaded at DRM-backend startup and reloaded by the render path whenever
    /// the active output's scale differs from the sprite's (`CursorState.scale`)
    /// so it stays crisp on a hi-dpi output (`None` under winit — the host
    /// draws the cursor there).
    pub cursor: Option<crate::cursor::CursorState>,
    /// Loaded label font (jump-to-window overlay), built from `config.font` at
    /// startup and rebuilt on live reload when the configured path changes.
    pub font: crate::text::FontRenderer,
    /// The one-line banner at the top of every output: a config error
    /// (FUNC-02) or a cancelled quit. Cleared by the 1 Hz tick once expired;
    /// a config error also by the next good reload.
    pub banner: Option<Banner>,
    /// The window focused before the current one (`focus-back`, FUNC-12).
    /// Updated where focus changes are diffed for IPC in `sync_layout`.
    pub prev_focus: Option<WindowId>,
    /// The plane active before the last `switch_plane` (`plane-back`).
    pub prev_plane: Option<PlaneId>,
    /// keysym -> physical key for the configured layout (FUNC-07); binds
    /// match through it. Rebuilt when the xkb settings change.
    pub key_table: crate::config::KeyTable,
    /// A bare `mark-set`/`mark-jump`/`anchor-*` waiting for its name key.
    pub key_prompt: Option<crate::input::PromptVerb>,
    /// Help is shown (`help-toggle`): the active submap's keys, or the
    /// cheatsheet at root. Reset on every submap switch.
    pub help: bool,
    /// Recently focused windows, most recent first (`window-jump-recent`).
    pub recent: Vec<WindowId>,
    /// The touchpad gesture in progress and what it does (FUNC-09), decided at
    /// its begin event; `None` between gestures.
    pub gesture: Option<crate::gestures::GestureMode>,
    /// Sub-pixel remainder of a gesture pan, so slow swipes don't lose motion.
    pub gesture_rem: (f64, f64),
    /// zwp_pointer_gestures_v1: unclaimed gestures (two-finger pinch, …) are
    /// forwarded to the client under the pointer.
    pub pointer_gestures_state: smithay::wayland::pointer_gestures::PointerGesturesState,
    /// zwp_tablet_manager_v2: drawing tablets (FUNC-34).
    pub tablet_manager_state: smithay::wayland::tablet_manager::TabletManagerState,
    /// Windows that asked for attention (FUNC-04: a bell, a stale or foreign
    /// activation request), oldest first. Cleared on focus or close. Drawn
    /// with `border-urgent`; `focus-urgent` jumps to the oldest.
    pub urgent: Vec<WindowId>,
    /// In-progress overview drag (M4d-2): the hit captured at press, used
    /// to decide click-vs-move at release. `None` = no drag in flight.
    pub overview_drag: Option<OverviewDrag>,
    pub windows: Vec<(WindowId, Window)>,
    /// O(1) id→window index paralleling `windows` (which stays for ordered
    /// iteration). Maintained at the two `windows` mutation sites; makes
    /// `window_for` — hit per-window per-frame by the animation helpers — O(1)
    /// instead of a linear scan (PERF-04 / SMELL-B).
    pub windows_by_id: std::collections::HashMap<WindowId, Window>,
    /// Toplevels created but not yet mapped: placement waits for the first
    /// post-configure commit (where app-id/title exist and rules run). The
    /// snapshotted `InsertMode` keeps a per-spawn chord bound to THIS
    /// window across a racing spawn. See handlers/xdg_shell.rs.
    pub unmapped: Vec<(Window, InsertMode, PlaneId)>,
    pub backend: Option<crate::backend::Backend>,
    pub dmabuf_state: Option<(DmabufState, DmabufGlobal)>,
    /// Explicit-sync (`linux-drm-syncobj-v1`). Required ALONGSIDE the dmabuf
    /// global on NVIDIA — nvidia's egl-wayland reads its device from
    /// linux-dmabuf and then uses the dmabuf + explicit-sync path; advertising
    /// dmabuf WITHOUT this makes nvidia client EGL init fail (EGL_BAD_ALLOC).
    /// Created on the DRM backend only when the device supports syncobj eventfd.
    pub syncobj_state: Option<DrmSyncobjState>,
    /// Explicit-sync **release** timing (`handlers::syncobj::commit_buffer`):
    /// most-recent GL render out-fence per output — a buffer sampled by an
    /// output's render is safe to release once that render finishes. Updated on
    /// every successful render, INCLUDING frames whose page flip failed (the
    /// GPU still sampled the buffers, so their release must gate on it); the
    /// fence reaches on GPU completion regardless of any flip.
    /// See `handlers::syncobj`.
    pub last_render_fence: std::collections::HashMap<OutputId, SyncPoint>,
    /// Surfaces whose CURRENT renderer buffer carries explicit-sync points —
    /// only those buffers are release-gated when replaced. Dropped on destroy.
    pub explicit_buffer_surfaces: std::collections::HashSet<WlSurface>,
    /// Replaced explicit-sync renderer `Buffer`s, each held until the render
    /// fences captured at replacement are reached; dropping one is what
    /// signals its release (smithay `InnerBuffer::drop`). Drained on vblank
    /// (`frame_finished`) and before every render.
    pub release_gate: crate::release_gate::ReleaseGate<
        smithay::backend::renderer::utils::Buffer,
        SyncPoint,
    >,
    pub next_insert: InsertMode,
    pub children: Vec<std::process::Child>,
    /// Set while a `quit` waits for the windows to close: when it gives up.
    pub quit_deadline: Option<std::time::Instant>,
    /// Compositor-drawn solids (tab strips, borders) in plane coordinates,
    /// each stacked with its window (`render::stack_strips`), rebuilt by
    /// sync_layout.
    pub tab_strips: Vec<crate::render::Strip>,
    /// Decorations (placed windows + strip buffers) for planes shown on a
    /// NON-active output, so the DRM render of a divergent monitor reuses a
    /// prebuilt result instead of re-running `decorate` every frame (PERF-03).
    /// Rebuilt each `sync_layout`, keyed by `PlaneId` — same invalidation as
    /// `tab_strips`.
    pub plane_decorations: std::collections::HashMap<PlaneId, Decoration>,
    /// Per-output global rects, cached so the per-motion pointer path
    /// (`global_bounds` / `output_at_global`) doesn't re-lock every Output's
    /// mode/transform/scale mutex on each event. Index-aligned with `outputs`,
    /// rebuilt by `sync_layout` (PERF-11); read only when its length matches
    /// `outputs`, else the live computation is used.
    pub output_rects_cache: Vec<Rectangle<i32, Logical>>,
    /// At most one window covers the output; it keeps its layout slot.
    pub fullscreen: Option<WindowId>,
    /// Live left/top-edge float resize: the far edge to glue the float
    /// back to on the client's next commit (see `handle_commit`). Set
    /// by the resize drag's motion, cleared when the grab ends.
    pub pending_float_anchor: Option<crate::grabs::FloatAnchor>,
    /// What the active resize drag is moving (for the seam highlight); set when
    /// a seam/float-resize grab starts, cleared when it ends. None = no drag
    /// (the hover preview source is used instead; see `active_seam_strips`).
    pub drag_resize: Option<crate::grabs::DragResizeViz>,
    /// The windows told the xdg `Resizing` state by the current resize drag
    /// (see `resizing_now`); `end_resizing` clears it when the drag ends.
    pub resizing: std::collections::HashSet<WindowId>,
    /// The output a drag on the plane started on, while it lasts: pointer
    /// motion stays on it (see `motion_output` in input.rs).
    pub plane_drag_output: Option<OutputId>,
    /// The layer surface a click gave the keyboard (on-demand), if it still
    /// holds it; see `update_focus`.
    pub layer_focus: Option<crate::handlers::layer_shell::LayerFocus>,

    // Config
    pub config: crate::config::Config,
    pub config_mtime: Option<std::time::SystemTime>,

    /// Built-in auto-lock idle clock: wall-clock of the last input activity.
    /// Reset on every input event and on unlock; pushed forward each tick
    /// while an idle inhibitor is held. See `crate::autolock`.
    pub last_activity: std::time::Instant,
    /// True once auto-lock fired for the current idle stretch, so the 1 Hz
    /// tick doesn't re-spawn the locker each second before it grabs the
    /// session. Cleared on any activity and on unlock.
    pub autolock_fired: bool,

    /// Active touchscreen points (output-local), to count fingers and run
    /// atlaswm's touch gestures (`gestures::classify_touch`). Tracked only in
    /// normal view.
    pub touch_points: std::collections::HashMap<
        smithay::backend::input::TouchSlot,
        smithay::utils::Point<f64, smithay::utils::Logical>,
    >,
    /// Touch gesture baseline; `Some` while a gesture runs with >=2 fingers.
    pub touch_gesture: Option<crate::input::TouchGesture>,
    /// Which touch gesture runs (picked by finger count when one lands);
    /// `None` while latched means the touch is inert until every finger lifts.
    pub touch_kind: Option<crate::gestures::TouchKind>,
    /// Latched once atlaswm takes a touch gesture (the app's sequence is
    /// cancelled), cleared when all fingers lift — so no finger goes back to
    /// the app in the gesture's aftermath (one finger of a pinch still down).
    pub touch_latched: bool,

    /// Per-session action trace (no-op unless `debug { trace #true }`).
    pub trace: crate::trace::Trace,

    /// IPC socket state: subscriber registry + bound path.
    pub ipc: crate::ipc::Ipc,

    // Input mode
    pub active_submap: Option<String>,

    /// The resize-target highlight while a resize submap is active. `None` while
    /// a resize submap is active = highlight the focused window (the entry
    /// state); `Some(t)` = highlight the region of the last resize. Rendered
    /// only when `is_resize_submap_active()` (see `active_highlight_strips`).
    pub resize_highlight: Option<atlas_layout::ResizeTarget>,

    /// wlr-screencopy captures awaiting the next render of their output.
    /// Serviced + drained in the DRM render path. See `crate::screencopy`.
    pub screencopy_pending: Vec<crate::screencopy::PendingScreencopy>,
    /// GPU-hang resilience tracker (DRM only; inert under winit). When rendering
    /// fails continuously the compositor exits cleanly to greetd.
    pub gpu_health: crate::backend::drm::GpuHealth,
}

/// How long a banner stays up (unless something clears it sooner).
const BANNER_SECS: u64 = 10;
/// The banner is one line; longer messages are cut with an ellipsis.
const BANNER_MAX_CHARS: usize = 140;

/// What a banner reports: decides its colour and what clears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerKind {
    /// A config error (FUNC-02), red; the next good reload clears it.
    ConfigError,
    /// A quit cancelled because windows stayed open; quitting again while
    /// it shows forces the quit.
    QuitCancelled,
}

/// A banner on screen: its line, when it expires (relative to
/// `start_time`), and its kind.
pub struct Banner {
    pub line: String,
    pub until: std::time::Duration,
    pub kind: BannerKind,
}

/// `text` as a banner line: newlines become " / ", and a line over
/// `BANNER_MAX_CHARS` is cut with an ellipsis.
fn one_line(text: &str) -> String {
    let line = text.replace('\n', " / ");
    if line.chars().count() <= BANNER_MAX_CHARS {
        return line;
    }
    let mut cut: String = line.chars().take(BANNER_MAX_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// The banner's single line of text for a config error message.
fn banner_text(message: &str) -> String {
    one_line(&format!("config error: {message}"))
}

/// The banner line for a cancelled quit: the apps whose windows stayed
/// open, each named once.
fn quit_cancelled_line(apps: &[String]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for app in apps {
        if !names.contains(&app.as_str()) {
            names.push(app);
        }
    }
    let who = if names.is_empty() { "a window".to_string() } else { names.join(", ") };
    one_line(&format!("quit cancelled: {who} did not close. Quit again now to force it."))
}

/// Reorder a plane's placements into front-to-back draw order for the
/// divergent-output render (BUG-62, TECH-04 step 2), matching the stacking
/// the active output's Space path ends up with:
/// 1. the focused window (`update_focus` raises it);
/// 2. floats, last-placed on top (`sync_layout` raises them in placement
///    order);
/// 3. tiles.
pub(crate) fn stack_front_to_back(
    placed: &mut [(WindowId, atlas_layout::Rect)],
    is_floating: impl Fn(WindowId) -> bool,
    focused: Option<WindowId>,
) {
    let rank = |id: WindowId| {
        if Some(id) == focused {
            0
        } else if is_floating(id) {
            1
        } else {
            2
        }
    };
    let mut indexed: Vec<(usize, (WindowId, atlas_layout::Rect))> =
        placed.iter().copied().enumerate().collect();
    indexed.sort_by_key(|(i, (id, _))| (rank(*id), std::cmp::Reverse(*i)));
    for (slot, (_, p)) in placed.iter_mut().zip(indexed) {
        *slot = p;
    }
}

/// A plane's placed windows (gap-inset) plus the decoration strip buffers
/// (gapped tab strips + border rects), as returned by [`decorate`].
pub(crate) type Decoration = (Vec<(WindowId, atlas_layout::Rect)>, Vec<crate::render::Strip>);

/// A tiled slot as drawn: inset by half the gap on each side, never below
/// 1 px. Floats are never inset. `decorate` and every X11 configure use this,
/// so an X11 window's size and position match the rect the Space draws it in
/// (BUG-63).
pub(crate) fn gap_inset(rect: atlas_layout::Rect, gap: i32) -> atlas_layout::Rect {
    if gap <= 0 {
        return rect;
    }
    let half = gap / 2;
    atlas_layout::Rect {
        x: rect.x + half,
        y: rect.y + half,
        w: (rect.w - gap).max(1),
        h: (rect.h - gap).max(1),
    }
}

/// Decorate a plane's geometry: apply `gaps` (inset each TILED tile by gaps/2
/// so packed tiles end up `gaps` apart) and build the strip buffers (gapped
/// tab strips + focus/float border rects). Used by BOTH the active-plane path
/// (`sync_layout`) and the divergent-output path (the DRM render of a monitor
/// showing a non-active plane), so a monitor looks identical whether or not it
/// is the active one — otherwise its windows would shift (and lose borders)
/// when the pointer crosses to/from it. Returns the gap-inset placements (same
/// coordinate space as `layout.placements()`) and the strips.
pub(crate) fn decorate(
    layout: &Layout,
    cfg: &crate::config::Config,
    fullscreen: Option<WindowId>,
    urgent: &[WindowId],
) -> Decoration {
    let gap = cfg.gaps;
    let border_width = cfg.border_width;
    let (tab_active, tab_inactive) = (cfg.tab_active, cfg.tab_inactive);
    let half = gap / 2;
    let mut placements = layout.placements();
    for (id, rect) in placements.iter_mut() {
        if !layout.is_floating(*id) {
            *rect = gap_inset(*rect, gap);
        }
    }

    let mut strips: Vec<crate::render::Strip> = Vec::new();
    // Tab strips, inset to match their gapped windows below (height unchanged
    // so the strip stays flush atop its tile). Tab groups are always tiled.
    for (rect, active, owner) in layout.tab_strips_with_owner() {
        let color = if active { tab_active } else { tab_inactive };
        let (x, y, w) = if gap > 0 {
            (rect.x + half, rect.y + half, (rect.w - gap).max(1))
        } else {
            (rect.x, rect.y, rect.w)
        };
        strips.push(crate::render::Strip {
            owner,
            tiled: true,
            pos: atlas_layout::Point { x, y },
            buffer: SolidColorBuffer::new((w, rect.h), color),
        });
    }

    // Borders around the (gapped) tiles: the focused window gets the focus
    // colour, an unfocused window that wants attention the urgent colour
    // (FUNC-04), an unfocused float the float colour, an unfocused tiled
    // window the unfocused colour. The fullscreen tile is drawn full-output by
    // its own path → skip.
    if border_width > 0 {
        let focused = layout.focused();
        let b = border_width;
        for (id, rect) in &placements {
            if fullscreen == Some(*id) {
                continue;
            }
            let color = if focused == Some(*id) {
                cfg.border_focus
            } else if urgent.contains(id) {
                cfg.border_urgent
            } else if layout.is_floating(*id) {
                cfg.border_float
            } else {
                cfg.border_unfocused
            };
            let edges = [
                (rect.x - b, rect.y - b, rect.w + 2 * b, b),      // top
                (rect.x - b, rect.y + rect.h, rect.w + 2 * b, b), // bottom
                (rect.x - b, rect.y, b, rect.h),                  // left
                (rect.x + rect.w, rect.y, b, rect.h),             // right
            ];
            let tiled = !layout.is_floating(*id);
            for (x, y, w, h) in edges {
                strips.push(crate::render::Strip {
                    owner: *id,
                    tiled,
                    pos: atlas_layout::Point { x, y },
                    buffer: SolidColorBuffer::new((w, h), color),
                });
            }
        }
    }

    (placements, strips)
}

impl AtlasState {
    pub fn new(
        event_loop: &mut EventLoop<'static, AtlasState>,
        display: Display<Self>,
        config: crate::config::Config,
    ) -> Self {
        let start_time = std::time::Instant::now();

        let dh = display.handle();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
        let xdg_activation_state = XdgActivationState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let primary_selection_state = PrimarySelectionState::new::<Self>(&dh);
        // The privileged globals below (data-control, layer-shell,
        // session-lock, screencopy, security-context) are hidden from
        // sandboxed clients (SEC-11, `handlers::security_context`).
        use crate::handlers::security_context::may_use_privileged;
        // Clipboard-manager access (cliphist/clipman, wl-clip-persist): any
        // unsandboxed client may read/write the selection at any time.
        let data_control_state = DataControlState::new::<Self, _>(
            &dh,
            Some(&primary_selection_state),
            may_use_privileged,
        );
        let layer_shell_state =
            WlrLayerShellState::new_with_filter::<Self, _>(&dh, may_use_privileged);
        // xwayland-shell-v1: advertise the global so XWayland can associate
        // X11 windows with their wl_surfaces. The X11Wm itself is started
        // later, when the XWayland server reports Ready (see main / spawn).
        let xwayland_shell_state = XWaylandShellState::new::<Self>(&dh);
        // wp_viewporter: clients crop/scale their surfaces (mpv, video, some
        // GTK/SDL apps). Handler-free — Smithay's surface render applies the
        // viewport automatically once the global is advertised.
        let viewporter_state = ViewporterState::new::<Self>(&dh);
        // zwp_relative_pointer_v1: raw mouse deltas for games / 3D apps
        // (mouse-look). Handler-free; the motion path emits the relative event
        // alongside the absolute one.
        let relative_pointer_state = RelativePointerManagerState::new::<Self>(&dh);
        // zwp_pointer_constraints_v1: pointer-lock (mouse-look) + confine for games.
        let pointer_constraints = PointerConstraintsState::new::<Self>(&dh);
        // zwp_pointer_gestures_v1: lets clients receive the touchpad gestures
        // the compositor doesn't claim (FUNC-09).
        let pointer_gestures_state =
            smithay::wayland::pointer_gestures::PointerGesturesState::new::<Self>(&dh);
        // zwp_tablet_manager_v2: pen pressure / tilt for drawing apps (FUNC-34).
        let tablet_manager_state =
            smithay::wayland::tablet_manager::TabletManagerState::new::<Self>(&dh);
        // ext-session-lock-v1: secure screen lock (swaylock/hyprlock/gtklock).
        let session_lock_state = SessionLockManagerState::new::<Self, _>(&dh, may_use_privileged);
        // wp_security_context_v1: lets Flatpak tag its apps' connections. The
        // global keeps itself alive; nothing needs the returned handle.
        smithay::wayland::security_context::SecurityContextState::new::<Self, _>(
            &dh,
            may_use_privileged,
        );
        // ext-idle-notify-v1: advertise the global so an external idle daemon
        // (swayidle/hypridle) can arm timeouts; input activity resets it.
        let idle_notifier = IdleNotifierState::new(&dh, event_loop.handle());
        // zwp_idle_inhibit_manager_v1: advertise it so a fullscreen video/game
        // can pause the idle countdown while it holds an inhibitor.
        let idle_inhibit_manager = IdleInhibitManagerState::new::<Self>(&dh);
        // zwp_keyboard_shortcuts_inhibit_manager_v1: a VM viewer / remote
        // desktop can take every key while focused (FUNC-33).
        let keyboard_shortcuts_inhibit_state =
            smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState::new::<Self>(
                &dh,
            );
        let popups = PopupManager::default();

        // xdg-system-bell-v1: advertise it so clients defer their bell to us
        // (stops kitty's audible double-bell). Hand-wired in `system_bell`.
        crate::system_bell::init(&dh);
        // zwlr_screencopy_manager_v1: screen capture for xdg-desktop-portal-wlr.
        // Hand-wired (no Smithay helper); frames serviced in the DRM render path.
        crate::screencopy::init(&dh);

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "winit");
        let xkb = smithay::input::keyboard::XkbConfig {
            layout: &config.xkb_layout,
            variant: &config.xkb_variant,
            options: if config.xkb_options.is_empty() {
                None
            } else {
                Some(config.xkb_options.clone())
            },
            ..Default::default()
        };
        // A layout that doesn't compile must not take the login down (BUG-20):
        // fall back to the default keymap. `main` reports it on screen via
        // `Config::check_xkb` / `config_failed`.
        if let Err(e) = seat.add_keyboard(xkb, config.repeat_delay, config.repeat_rate) {
            tracing::error!("configured xkb keymap failed ({e:?}); using the default layout");
            seat.add_keyboard(Default::default(), config.repeat_delay, config.repeat_rate)
                .expect("the default xkb keymap must compile");
        }
        seat.add_pointer();
        // Touchscreen: advertise wl_touch so clients see the capability and
        // touch events route (Phase 1: touch acts as a first-class pointer).
        seat.add_touch();

        let space = Space::default();

        let socket_name = Self::init_wayland_listener(display, event_loop);

        let loop_signal = event_loop.get_signal();

        // Startup enable: a trace requested by the loaded config must not
        // need a live reload to start writing.
        let mut trace = crate::trace::Trace::new();
        if config.debug_trace {
            trace.enable();
        }

        // First plane: ordinal 0 → PlaneId(0), id-base 0 (so the very
        // first window is id 0, exactly as the single-plane world). The
        // real output size lands later via set_reference_size_all on the
        // first winit Resized; the placeholder matches the old default.
        let mut first = Plane {
            id: PlaneId(0),
            layout: Layout::new(LayoutSize { w: 1280, h: 720 }),
            name: None,
            anchors: crate::anchors::AnchorMap::new(),
            marks: crate::marks::MarkMap::new(),
        };
        crate::anchors::seed_config_anchors(&mut first.anchors, &config.anchors);
        first.layout.set_min_size(config.min_size);

        // Label-overlay font: a config path, else the bundled default.
        let key_table = crate::config::KeyTable::for_config(&config);
        let font = crate::text::FontRenderer::load(
            (!config.font.is_empty()).then(|| std::path::Path::new(&config.font)),
        );

        Self {
            start_time,
            display_handle: dh,

            space,
            loop_signal,
            socket_name,

            compositor_state,
            xdg_shell_state,
            xdg_decoration_state,
            xdg_activation_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            primary_selection_state,
            data_control_state,
            viewporter_state,
            relative_pointer_state,
            pointer_constraints,
            constrained_pointer_surface: None,
            last_pointer_focus: None,
            session_lock_state,
            locked: false,
            lock_surfaces: Vec::new(),
            active_popup_grab: None,
            pending_lock_ack: None,
            current_lock: None,
            layer_shell_state,
            popups,
            xwayland_shell_state,
            xwm: None,
            xwayland_client: None,
            xdisplay: None,
            x11_abstract_name: None,
            loop_handle: event_loop.handle(),
            idle_notifier,
            idle_inhibit_manager,
            keyboard_shortcuts_inhibit_state,
            idle_inhibitors: std::collections::HashSet::new(),
            x11_unmanaged: Vec::new(),
            seat,

            // outputs is empty until the backend pushes an OutputState
            // (winit: one push in init_winit; DRM: one per connector).
            outputs: Vec::new(),
            active_output: OutputId(0),
            next_output_id: 0,
            remembered: std::collections::HashMap::new(),

            planes: vec![first],
            active: PlaneId(0),
            next_plane_ordinal: 1,
            window_plane: std::collections::HashMap::new(),
            window_tags: std::collections::HashMap::new(),
            window_anims: std::collections::HashMap::new(),
            window_size_anims: std::collections::HashMap::new(),
            window_open_anims: std::collections::HashMap::new(),
            prev_slot_size: std::collections::HashMap::new(),
            global_marks: crate::marks::MarkMap::new(),
            gather: None,
            summon: None,
            overview: false,
            labels: None,
            last_pointer_screen: Point::from((0.0, 0.0)),
            cursor_status: smithay::input::pointer::CursorImageStatus::default_named(),
            cursor: None,
            font,
            banner: None,
            prev_focus: None,
            prev_plane: None,
            key_table,
            key_prompt: None,
            help: false,
            recent: Vec::new(),
            gesture: None,
            gesture_rem: (0.0, 0.0),
            pointer_gestures_state,
            tablet_manager_state,
            urgent: Vec::new(),
            overview_drag: None,
            windows: Vec::new(),
            windows_by_id: std::collections::HashMap::new(),
            unmapped: Vec::new(),
            backend: None,
            dmabuf_state: None,
            syncobj_state: None,
            last_render_fence: std::collections::HashMap::new(),
            explicit_buffer_surfaces: std::collections::HashSet::new(),
            release_gate: crate::release_gate::ReleaseGate::new(),
            next_insert: InsertMode::default(),
            children: Vec::new(),
            quit_deadline: None,
            tab_strips: Vec::new(),
            plane_decorations: std::collections::HashMap::new(),
            output_rects_cache: Vec::new(),
            fullscreen: None,
            pending_float_anchor: None,
            drag_resize: None,
            resizing: std::collections::HashSet::new(),
            plane_drag_output: None,
            layer_focus: None,

            config,
            config_mtime: None,
            last_activity: std::time::Instant::now(),
            autolock_fired: false,
            touch_points: std::collections::HashMap::new(),
            touch_gesture: None,
            touch_kind: None,
            touch_latched: false,

            trace,

            ipc: crate::ipc::Ipc::new(),

            active_submap: None,
            resize_highlight: None,
            screencopy_pending: Vec::new(),
            gpu_health: crate::backend::drm::GpuHealth::new(),
        }
    }

    fn init_wayland_listener(
        display: Display<AtlasState>,
        event_loop: &mut EventLoop<AtlasState>,
    ) -> OsString {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        use smithay::reexports::calloop::RegistrationToken;
        use std::{cell::Cell, rc::Rc, time::Duration};

        let socket = smithay::reexports::wayland_server::ListeningSocket::bind_auto("wayland", 1..33)
            .unwrap_or_else(|err| {
                eprintln!(
                    "atlaswm: cannot create the Wayland socket: {err}.\n\
                     XDG_RUNTIME_DIR is likely unset (no logind session — common over SSH, \
                     `su`, or in a VM/container). Point it at a writable, user-owned dir and retry:\n\
                     \texport XDG_RUNTIME_DIR=/run/user/$(id -u)\n\
                     (or `export XDG_RUNTIME_DIR=$(mktemp -d)` if that path doesn't exist)."
                );
                std::process::exit(1);
            });
        let socket_name =
            socket.socket_name().expect("bind_auto always names its socket").to_os_string();
        let loop_handle = event_loop.handle();

        // Our own source instead of smithay's `ListeningSocketSource`, which
        // returns `accept()` errors to calloop: that ends the event loop, and
        // fd exhaustion (EMFILE) froze the whole session (SEC-10). Here an
        // accept error is logged, the source disabled, and accept retried
        // after 1 s, as the IPC listener does (BUG-17). The callback learns its
        // own token from `accept_token`, set right after `insert_source`.
        let accept_token: Rc<Cell<Option<RegistrationToken>>> = Rc::new(Cell::new(None));
        let token_for_cb = accept_token.clone();
        let token = loop_handle
            .insert_source(
                Generic::new(socket, Interest::READ, Mode::Level),
                move |_, socket, state| {
                    loop {
                        match socket.accept() {
                            Ok(Some(stream)) => {
                                // A stream that fails to register (a half-closed
                                // one) must not take anyone else down.
                                if let Err(err) = state
                                    .display_handle
                                    .insert_client(stream, Arc::new(ClientState::default()))
                                {
                                    tracing::warn!("failed to accept a Wayland client: {err}");
                                }
                            }
                            Ok(None) => return Ok(PostAction::Continue),
                            Err(err) => {
                                tracing::warn!(
                                    "Wayland socket accept failed, retrying in 1 s: {err}"
                                );
                                let Some(token) = token_for_cb.get() else {
                                    return Ok(PostAction::Continue);
                                };
                                let retry = state.loop_handle.insert_source(
                                    Timer::from_duration(Duration::from_secs(1)),
                                    move |_, _, state: &mut AtlasState| {
                                        let _ = state.loop_handle.enable(&token);
                                        TimeoutAction::Drop
                                    },
                                );
                                // Without the retry timer, stay enabled rather
                                // than stop accepting for good.
                                return Ok(if retry.is_ok() {
                                    PostAction::Disable
                                } else {
                                    PostAction::Continue
                                });
                            }
                        }
                    }
                },
            )
            .expect("Failed to init the wayland event source.");
        accept_token.set(Some(token));

        loop_handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                |_, display, state| {
                    // Safety: we don't drop the display
                    let res = unsafe { display.get_mut().dispatch_clients(state) };
                    if let Err(err) = res {
                        // A dispatch failure means the Wayland display itself is
                        // broken — unrecoverable. Logging and continuing would
                        // spin at 100% CPU (Level mode re-fires while the fd
                        // stays readable), so tear down cleanly rather than
                        // panicking or busy-looping.
                        tracing::error!("fatal Wayland dispatch error, shutting down: {err}");
                        crate::trace::dump_recent("fatal Wayland dispatch error");
                        state.shutdown();
                        return Ok(PostAction::Remove);
                    }
                    Ok(PostAction::Continue)
                },
            )
            .unwrap();

        socket_name
    }

    // ── Output accessors ──────────────────────────────────────────────

    /// True when running as a real session (DRM backend); false nested
    /// (winit) or before a backend is set. Drives the backend-aware `Mod`
    /// default.
    pub fn is_session(&self) -> bool {
        self.backend.as_ref().is_some_and(|b| b.is_session())
    }

    /// `Mod` resolved for the running backend (Super on a real session,
    /// Alt nested), honouring an explicit `mod` config override.
    pub fn resolved_mod(&self) -> crate::config::ModKey {
        self.config.resolved_mod_for(self.is_session())
    }

    /// Returns the state for the active output.
    ///
    /// Returns `None` when headless (the last monitor was unplugged and
    /// not yet re-plugged). Callers must handle `None` as a no-op — the
    /// compiler enforces it. In every normal (non-headless) scenario
    /// `active_output` is a live id so this returns `Some`.
    pub fn active_output_state(&self) -> Option<&OutputState> {
        self.output_by_id(self.active_output)
    }

    pub fn active_output_state_mut(&mut self) -> Option<&mut OutputState> {
        let i = self.index_of_output(self.active_output)?;
        Some(&mut self.outputs[i])
    }

    /// The active output's view. Returns `None` when headless.
    pub fn viewport(&self) -> Option<&atlas_layout::Viewport> {
        Some(&self.active_output_state()?.viewport)
    }

    pub fn viewport_mut(&mut self) -> Option<&mut atlas_layout::Viewport> {
        Some(&mut self.active_output_state_mut()?.viewport)
    }

    pub fn next_output_id(&mut self) -> OutputId {
        alloc_output_id(&mut self.next_output_id)
    }

    pub fn output_by_id(&self, id: OutputId) -> Option<&OutputState> {
        self.outputs.iter().find(|o| o.id == id)
    }

    pub fn index_of_output(&self, id: OutputId) -> Option<usize> {
        self.outputs.iter().position(|o| o.id == id)
    }

    // ── Remembered-view store (hotplug, Tasks 5–6) ────────────────────

    /// Look up the saved view for a connector by name. Returns `None` if the
    /// connector has never been seen or was never unplugged cleanly.
    pub fn view_for_new_camera(&self, name: &str) -> Option<RememberedView> {
        self.remembered.get(name).copied()
    }

    /// The lowest-id surviving output after `removed` is gone. Used by the
    /// hotplug teardown path to elect a new active output.
    pub fn survivor_after_removing(&self, removed: OutputId) -> Option<OutputId> {
        let ids: Vec<OutputId> = self.outputs.iter().map(|o| o.id).collect();
        pick_survivor(&ids, removed)
    }

    // ── Multi-output screen layout (M5 Phase 3) ───────────────────────

    /// An output's LOGICAL size: the raw mode rotated by the output transform
    /// (a 90/270 transform makes it H×W — a portrait monitor) and divided by
    /// the output scale. This is what the combined-screen layout, the pointer
    /// clamp, and the viewport all use — never the raw mode. Normal/180 +
    /// scale 1 = the raw mode (byte-identical).
    pub fn output_size(&self, idx: usize) -> smithay::utils::Size<i32, Logical> {
        let Some(o) = self.outputs.get(idx) else {
            return (0, 0).into();
        };
        let Some(m) = o.output.current_mode() else {
            return (0, 0).into();
        };
        let t = o.output.current_transform();
        use smithay::utils::Transform;
        let quarter = matches!(
            t,
            Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
        );
        let s = atlas_layout::rotated_output_size(m.size.w, m.size.h, quarter);
        let scale = o.output.current_scale().integer_scale();
        // Truncating division: expected modes are even multiples of the
        // configured scale, so no runtime guard for a non-exact remainder.
        // Floor each dimension at 1: an absurd configured scale larger than the
        // mode would otherwise yield a 0-sized logical canvas (never valid), so
        // clamp rather than propagate a degenerate size into the layout.
        ((s.w / scale).max(1), (s.h / scale).max(1)).into()
    }

    /// An output's integer scale (1 if none advertised). Physical size = logical × this.
    /// This is the LIVE advertised scale (set from `configured_output_scale`
    /// at output creation and re-applied on live config reload), not the
    /// config lookup itself.
    pub fn output_scale(&self, idx: usize) -> i32 {
        self.outputs.get(idx).map(|o| o.output.current_scale().integer_scale()).unwrap_or(1)
    }

    /// An output's rect in the combined screen space.
    pub fn output_global_rect(&self, idx: usize) -> Rectangle<i32, Logical> {
        let loc = self.outputs.get(idx).map(|o| o.global_pos).unwrap_or_default();
        Rectangle::new(loc, self.output_size(idx))
    }

    /// The combined screen rect (union of every output), the area the
    /// pointer may roam. Origin (0,0); width = sum of output widths laid
    /// left-to-right; height = tallest output.
    pub fn global_bounds(&self) -> Rectangle<i32, Logical> {
        let mut w = 0;
        let mut h = 0;
        // Prefer the sync_layout-cached rects (PERF-11); fall back to the live
        // computation if the cache is out of sync (e.g. before the first
        // sync_layout, or an output count change mid-window).
        if self.output_rects_cache.len() == self.outputs.len() {
            for r in &self.output_rects_cache {
                w = w.max(r.loc.x + r.size.w);
                h = h.max(r.loc.y + r.size.h);
            }
        } else {
            for i in 0..self.outputs.len() {
                let r = self.output_global_rect(i);
                w = w.max(r.loc.x + r.size.w);
                h = h.max(r.loc.y + r.size.h);
            }
        }
        Rectangle::new((0, 0).into(), (w, h).into())
    }

    /// Which output contains a point in combined screen space.
    pub fn output_at_global(&self, p: Point<f64, Logical>) -> Option<usize> {
        let hit = |r: &Rectangle<i32, Logical>| {
            p.x >= r.loc.x as f64
                && p.y >= r.loc.y as f64
                && p.x < (r.loc.x + r.size.w) as f64
                && p.y < (r.loc.y + r.size.h) as f64
        };
        // Prefer the sync_layout-cached rects (PERF-11); live fallback when the
        // cache length doesn't match `outputs`. Both are index-aligned with
        // `outputs`, so the returned index is the same either way.
        if self.output_rects_cache.len() == self.outputs.len() {
            self.output_rects_cache.iter().position(hit)
        } else {
            (0..self.outputs.len()).find(|&i| hit(&self.output_global_rect(i)))
        }
    }

    /// The x-origin for the NEXT output added, laid out left-to-right.
    pub fn next_global_x(&self) -> i32 {
        (0..self.outputs.len())
            .map(|i| self.output_global_rect(i))
            .map(|r| r.loc.x + r.size.w)
            .max()
            .unwrap_or(0)
    }

    /// An output's explicitly-configured position in the combined screen
    /// space (`outputs { "<name>" x=.. y=.. }`), if the config names it.
    /// Unconfigured outputs fall back to left-to-right append.
    pub fn configured_output_pos(&self, name: &str) -> Option<Point<i32, Logical>> {
        self.config.outputs.iter().find(|o| o.name == name).map(|o| Point::from((o.pos.x, o.pos.y)))
    }

    /// An output's explicitly-configured startup plane (`outputs { "<name>"
    /// plane=N }`, 1-based), if the config names it (Phase 3d). `None` =
    /// default (the active plane).
    pub fn configured_output_plane(&self, name: &str) -> Option<usize> {
        self.config.outputs.iter().find(|o| o.name == name).and_then(|o| o.plane)
    }

    /// An output's explicitly-configured display transform (`outputs {
    /// "<name>" transform="90" }`), `Normal` if the config doesn't name it.
    pub fn configured_output_transform(&self, name: &str) -> smithay::utils::Transform {
        self.config
            .outputs
            .iter()
            .find(|o| o.name == name)
            .map(|o| o.transform)
            .unwrap_or(smithay::utils::Transform::Normal)
    }

    /// An output's explicitly-configured integer scale (`outputs { "<name>"
    /// scale=N }`), 1 if the config doesn't name it. The live advertised
    /// value (which this is threaded into at creation/reload) is read back
    /// via `output_scale`.
    pub fn configured_output_scale(&self, name: &str) -> i32 {
        self.config.outputs.iter().find(|o| o.name == name).map(|o| o.scale).unwrap_or(1)
    }

    /// The configured display mode for output `name` (`outputs { "<name>"
    /// mode="WxH@Hz" }`), or `None` = the connector's preferred mode. DRM
    /// only; resolved against the connector's list by `backend::drm::mode`.
    pub fn configured_output_mode(&self, name: &str) -> Option<crate::config::OutputMode> {
        self.config.outputs.iter().find(|o| o.name == name).and_then(|o| o.mode)
    }

    /// The configured VRR policy for output `name` (`outputs { "<name>"
    /// vrr=".." }`); `Off` when unset. DRM only (FUNC-11).
    pub fn configured_output_vrr(&self, name: &str) -> crate::config::VrrMode {
        self.config.outputs.iter().find(|o| o.name == name).map(|o| o.vrr).unwrap_or_default()
    }

    // ── Plane pool ────────────────────────────────────────────────────

    /// The layout currently VIEWED/interacted-with: the gather layout
    /// while gathering, else the active plane. Input, render, and
    /// sync_layout all act on this.
    pub fn active_layout(&self) -> &Layout {
        if let Some(g) = &self.gather {
            return &g.layout;
        }
        self.active_plane_layout()
    }

    /// Mark `id` as wanting attention (FUNC-04): a bell, or an activation
    /// request that isn't a hand-off from the user's own input. No-op for the
    /// focused window, an unknown id or one already marked. Emits
    /// `window urgent-on` and repaints its border.
    pub fn mark_urgent(&mut self, id: WindowId) {
        if self.active_layout().focused() == Some(id)
            || self.urgent.contains(&id)
            || self.window_for(id).is_none()
        {
            return;
        }
        self.urgent.push(id);
        if self.trace.is_enabled() {
            self.trace.log(&format!("urgent {}", id.raw()));
        }
        self.ipc.emit(&atlas_ipc::Event::Window { id: id.raw(), change: "urgent-on".into() });
        self.sync_layout();
    }

    /// Drop `id`'s urgent mark (it got focus), emitting `window urgent-off`.
    fn clear_urgent(&mut self, id: WindowId) {
        if let Some(pos) = self.urgent.iter().position(|w| *w == id) {
            self.urgent.remove(pos);
            self.ipc.emit(&atlas_ipc::Event::Window { id: id.raw(), change: "urgent-off".into() });
        }
    }

    /// Bring `id` to the user (a valid activation hand-off, `focus-urgent`).
    /// If another monitor already shows its plane, move there instead of
    /// pulling the plane onto this one; then focus it (`focus_window`, which
    /// switches this monitor's plane when no monitor shows it).
    pub fn activate_window(&mut self, id: WindowId) {
        let Some(&plane) = self.window_plane.get(&id) else {
            return;
        };
        if plane != self.active {
            if let Some(idx) = self.outputs.iter().position(|o| o.attached == plane) {
                self.focus_output_idx(idx);
            }
        }
        self.focus_window(id);
    }

    /// `focus-urgent`: go to the window that has wanted attention longest.
    pub fn focus_urgent(&mut self) {
        if let Some(&id) = self.urgent.first() {
            self.activate_window(id);
        }
    }

    /// Whether the keyboard-focused surface holds an ACTIVE shortcuts
    /// inhibitor (FUNC-33), so compositor binds should pass through to it.
    /// Read per key event, before `KeyboardHandle::input`.
    pub fn shortcuts_inhibited(&self) -> bool {
        use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitorSeat;
        use smithay::wayland::seat::WaylandFocus;
        let Some(focus) = self.seat.get_keyboard().and_then(|k| k.current_focus()) else {
            return false;
        };
        let Some(surface) = focus.wl_surface() else {
            return false;
        };
        self.seat.keyboard_shortcuts_inhibitor_for_surface(&surface).is_some_and(|i| i.is_active())
    }

    /// Whether the active pointer constraint is a LOCK (cursor pinned). Checked
    /// each motion; when true `pointer_moved` delivers relative-only motion.
    pub fn pointer_locked(&self) -> bool {
        let Some(surface) = self.constrained_pointer_surface.as_ref() else {
            return false;
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return false;
        };
        smithay::wayland::pointer_constraints::with_pointer_constraint(surface, &pointer, |c| {
            c.is_some_and(|c| {
                c.is_active()
                    && matches!(
                        *c,
                        smithay::wayland::pointer_constraints::PointerConstraint::Locked(_)
                    )
            })
        })
    }

    /// Force-deactivate the active pointer constraint (the `unlock-pointer`
    /// escape hatch). No-op when none is active.
    pub fn unlock_pointer(&mut self) {
        self.deactivate_pointer_constraint();
    }

    /// Deactivate + clear the active pointer constraint, if any. Shared by the
    /// unlock verb and the focus-change escape hatch.
    fn deactivate_pointer_constraint(&mut self) {
        let Some(surface) = self.constrained_pointer_surface.take() else {
            return;
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        smithay::wayland::pointer_constraints::with_pointer_constraint(&surface, &pointer, |c| {
            if let Some(c) = c {
                c.deactivate();
            }
        });
        if self.trace.is_enabled() {
            self.trace.log("pointer lock deactivate");
        }
    }

    // clippy's `if let Some` rewrite doesn't pass the borrow checker here
    // (the borrow would span the `else` fall-through to a second &mut self
    // method); the is_some/unwrap form is the borrow-checker-friendly one.
    #[allow(clippy::unnecessary_unwrap)]
    pub fn active_layout_mut(&mut self) -> &mut Layout {
        if self.gather.is_some() {
            return &mut self.gather.as_mut().unwrap().layout;
        }
        self.active_plane_layout_mut()
    }

    /// Whether the active submap is a resize submap (contains a resize verb).
    /// Drives whether the resize-target highlight renders — robust to renaming
    /// the submap, and never true for the pan/planes submaps.
    fn is_resize_submap_active(&self) -> bool {
        self.active_submap
            .as_ref()
            .and_then(|n| self.config.submap(n))
            .map(|s| {
                s.binds.iter().any(|b| {
                    matches!(
                        b.action,
                        crate::input::KeyAction::ResizeX(_)
                            | crate::input::KeyAction::ResizeY(_)
                            | crate::input::KeyAction::ResizeRow(_)
                    )
                })
            })
            .unwrap_or(false)
    }

    /// The resize-target highlight as plane-space border rects (four edges),
    /// or empty when no resize submap is active / nothing to show. Rendered
    /// alongside `tab_strips` (same plane-space, above-windows pipeline), so
    /// only the active output draws it.
    pub fn active_highlight_strips(&self) -> Vec<(atlas_layout::Point, SolidColorBuffer)> {
        if !self.is_resize_submap_active() {
            return Vec::new();
        }
        let b = self.config.resize_highlight_width;
        if b <= 0 {
            return Vec::new();
        }
        let layout = self.active_layout();
        let rect = match &self.resize_highlight {
            None => layout.focused().and_then(|f| layout.rect_of(f)),
            Some(t) => layout.union_rect(&layout.resize_target_windows(t)),
        };
        let Some(rect) = rect else {
            return Vec::new();
        };
        let color = self.config.resize_highlight;
        let edges = [
            (rect.x - b, rect.y - b, rect.w + 2 * b, b),      // top
            (rect.x - b, rect.y + rect.h, rect.w + 2 * b, b), // bottom
            (rect.x - b, rect.y, b, rect.h),                  // left
            (rect.x + rect.w, rect.y, b, rect.h),             // right
        ];
        edges
            .into_iter()
            .map(|(x, y, w, h)| {
                (atlas_layout::Point { x, y }, SolidColorBuffer::new((w, h), color))
            })
            .collect()
    }

    /// The seam/edge highlight as plane-space border rects: from the active
    /// resize drag (`drag_resize`, fixed seams, live geometry) if one is
    /// running, else a Mod-held hover preview of the seam/edge under the
    /// pointer. Empty when off. Same colour/width as the resize-target
    /// highlight; rendered alongside `tab_strips` (active output only).
    pub fn active_seam_strips(&self) -> Vec<(atlas_layout::Point, SolidColorBuffer)> {
        let w = self.config.resize_highlight_width;
        if w <= 0 {
            return Vec::new();
        }
        let layout = self.active_layout();
        let segments: Vec<(atlas_layout::Point, atlas_layout::Point)> = if let Some(viz) =
            self.drag_resize
        {
            match viz {
                crate::grabs::DragResizeViz::Seam(g) => layout.seam_lines(&g),
                crate::grabs::DragResizeViz::Float { id, edge_x, edge_y } => layout
                    .float_rect(id)
                    .map(|r| atlas_layout::float_edge_segments(r, edge_x, edge_y))
                    .unwrap_or_default(),
            }
        } else if self.mod_held() && !self.overview && !self.locked && self.fullscreen.is_none() {
            let Some(ptr) = self.seat.get_pointer() else {
                return Vec::new();
            };
            let loc = ptr.current_location();
            let at = atlas_layout::Point { x: loc.x as i32, y: loc.y as i32 };
            let Some(win) = self.space.element_under(loc).map(|(w, _)| w.clone()) else {
                return Vec::new();
            };
            let Some(id) = win.wl_surface().and_then(|s| self.id_for_surface(&s)) else {
                return Vec::new();
            };
            if layout.is_floating(id) {
                match layout.float_rect(id) {
                    Some(r) => {
                        let (ex, ey) = atlas_layout::float_resize_edges(r, at);
                        atlas_layout::float_edge_segments(r, ex, ey)
                    }
                    None => return Vec::new(),
                }
            } else {
                match layout.seam_grab(id, at) {
                    Some(g) => layout.seam_lines(&g),
                    None => return Vec::new(),
                }
            }
        } else {
            return Vec::new();
        };
        let color = self.config.resize_highlight;
        segments
            .into_iter()
            .map(|(p0, p1)| {
                let (x, y, bw, bh) = if p0.x == p1.x {
                    (p0.x - w / 2, p0.y.min(p1.y), w, (p0.y - p1.y).abs())
                } else {
                    (p0.x.min(p1.x), p0.y - w / 2, (p0.x - p1.x).abs(), w)
                };
                (atlas_layout::Point { x, y }, SolidColorBuffer::new((bw.max(1), bh.max(1)), color))
            })
            .collect()
    }

    /// The active plane's layout, ALWAYS (ignores any gather). Spawn and
    /// the pool ops use this — new windows must never land in the
    /// throwaway gather layout.
    pub fn active_plane_layout(&self) -> &Layout {
        &self
            .planes
            .iter()
            .find(|p| p.id == self.active)
            .expect("active plane is always in the pool")
            .layout
    }

    pub fn active_plane_layout_mut(&mut self) -> &mut Layout {
        let active = self.active;
        &mut self
            .planes
            .iter_mut()
            .find(|p| p.id == active)
            .expect("active plane is always in the pool")
            .layout
    }

    /// Settle the active output's pan so the focused window is visible — the
    /// non-animating part of `scroll_to_focus`, so the zoom verbs can reuse it
    /// without starting a second glide. No-op when nothing is focused.
    pub fn settle_pan_to_focus(&mut self) {
        let rect = {
            let layout = self.active_layout();
            layout.focused().and_then(|id| layout.rect_of(id))
        };
        if let Some(rect) = rect {
            if let Some(vp) = self.viewport_mut() {
                vp.scroll_to(rect);
            }
        }
    }

    /// Start a view glide from a captured (displayed) pan/zoom to the current
    /// settled view, if animations are enabled and the view actually moved.
    /// Callers capture `old_*` via `animated_pan(now)`/`animated_zoom(now)`
    /// BEFORE mutating the viewport, so a mid-glide re-trigger stays smooth.
    pub(crate) fn animate_view_from(
        &mut self,
        old_pan: atlas_layout::Point,
        old_zoom: f32,
        now: std::time::Duration,
    ) {
        if !self.config.animations_enable {
            return;
        }
        let (sp, sz) = {
            let Some(vp) = self.viewport() else {
                return;
            };
            (vp.pan_point(), vp.zoom())
        };
        if old_pan == sp && old_zoom == sz {
            return; // nothing moved → no glide
        }
        let duration = self.config.animation_duration;
        let easing = self.config.animation_easing;
        if let Some(vp) = self.viewport_mut() {
            vp.start_view_anim(old_pan, old_zoom, now, duration, easing);
        }
    }

    /// Scroll the active output so the focused window is visible, easing the pan
    /// (focus travel). Zoom is unchanged here, so only the pan glides.
    pub fn scroll_to_focus(&mut self) {
        let now = self.start_time.elapsed();
        let Some((old_pan, old_zoom)) = self.displayed_view(now) else {
            return;
        };
        self.settle_pan_to_focus();
        self.animate_view_from(old_pan, old_zoom, now);
    }

    /// The active view's pan and zoom as displayed at `now` (mid-glide
    /// included). Capture it BEFORE a view op so `animate_view_from` glides
    /// from where the view is now. `None` when headless.
    pub fn displayed_view(&self, now: std::time::Duration) -> Option<(atlas_layout::Point, f32)> {
        let vp = self.viewport()?;
        Some((vp.animated_pan(now), vp.animated_zoom(now)))
    }

    /// Is any output's viewport mid-glide at `now`? Drives the render loop's
    /// "keep rendering while animating" continuation.
    pub fn is_animating(&self, now: std::time::Duration) -> bool {
        self.outputs.iter().any(|o| o.viewport.is_view_animating(now))
            || self.window_anims.values().any(|a| !a.finished(now))
            || self.window_size_anims.values().any(|a| !a.finished(now))
            || self.window_open_anims.values().any(|a| !a.finished(now))
    }

    /// Any window move/size/open animation live at `now` for a window whose home
    /// plane is `plane`. Uses `window_plane` — the same authoritative
    /// window→plane map `schedule_commit_render` trusts.
    fn plane_has_window_anim(&self, plane: PlaneId, now: std::time::Duration) -> bool {
        let on_plane = |id: &WindowId| self.window_plane.get(id).copied() == Some(plane);
        self.window_anims.iter().any(|(id, a)| !a.finished(now) && on_plane(id))
            || self.window_size_anims.iter().any(|(id, a)| !a.finished(now) && on_plane(id))
            || self.window_open_anims.iter().any(|(id, a)| !a.finished(now) && on_plane(id))
    }

    /// A complex view mode (overview / gather / summon / lock) may show any plane
    /// on any output, so rendering and animation can't be localised to one
    /// output: callers fall back to all outputs.
    fn in_complex_view_mode(&self) -> bool {
        self.overview || self.gather.is_some() || self.summon.is_some() || self.locked
    }

    /// Whether the output at `output_idx` has a live animation at `now`: its own
    /// viewport is mid-glide, or a window on its attached plane is
    /// move/size/open-animating. In a complex view mode (overview/gather/summon/
    /// lock) any plane may be shown on any output, so fall back to the global
    /// `is_animating` — mirrors `schedule_commit_render`'s all-outputs fallback.
    /// Feeds the per-output frame-callback pacing decision (`on_present`).
    pub fn output_is_animating(&self, output_idx: usize, now: std::time::Duration) -> bool {
        if self.in_complex_view_mode() {
            return self.is_animating(now);
        }
        let out = &self.outputs[output_idx];
        out.viewport.is_view_animating(now) || self.plane_has_window_anim(out.attached, now)
    }

    /// The output ids that should keep rendering because they have a live
    /// animation at `now` — the per-output refinement of the animation render
    /// continuation, so a pan/window glide on one monitor no longer drives every
    /// monitor into an empty-frame loop for the animation's duration. Empty ⇒
    /// nothing animating. Complex view modes return ALL outputs (can't localise),
    /// matching `schedule_commit_render`. Pair with `schedule_render_for_outputs`.
    pub fn animating_output_ids(&self, now: std::time::Duration) -> Vec<OutputId> {
        if self.in_complex_view_mode() {
            return if self.is_animating(now) {
                self.outputs.iter().map(|o| o.id).collect()
            } else {
                Vec::new()
            };
        }
        self.outputs
            .iter()
            .filter(|o| {
                o.viewport.is_view_animating(now) || self.plane_has_window_anim(o.attached, now)
            })
            .map(|o| o.id)
            .collect()
    }

    /// Drop finished glides (called once per frame by each backend's render).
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

    /// Per-axis render scale `(sx, sy)` for each size-animating window this frame.
    /// EMPTY ⇒ the active-output render uses the flat Space batch (byte-identical
    /// to no animation — the safety property). Non-empty ⇒ the per-window path
    /// rescales each listed window around its top-left.
    ///
    /// The window's buffer fills its SETTLED slot (its current `space`
    /// geometry, sized by `configure_window` in `sync_layout`); `scale =
    /// eased / settled` makes it LOOK the eased size — `< 1` mid-shrink,
    /// easing to `1.0` as `eased → settled`. A 0 settled dimension is skipped
    /// (no scale) to avoid a divide-by-zero.
    pub fn window_size_scales(
        &self,
        now: std::time::Duration,
    ) -> std::collections::HashMap<WindowId, (f64, f64)> {
        let mut out = std::collections::HashMap::new();
        for (id, anim) in &self.window_size_anims {
            if anim.finished(now) {
                continue;
            }
            let Some(window) = self.window_for(*id) else {
                continue;
            };
            let settled = self.space.element_geometry(window).map(|g| g.size);
            let Some(settled) = settled else { continue };
            if settled.w == 0 || settled.h == 0 {
                continue;
            }
            let (ew, eh) = anim.current(now);
            out.insert(*id, (ew as f64 / settled.w as f64, eh as f64 / settled.h as f64));
        }
        out
    }

    /// Per-window `(scale, alpha)` for each open-animating window this frame.
    /// EMPTY ⇒ no window is popping in ⇒ the render takes the flat batch
    /// (byte-identical — the safety property). The render path applies `alpha`
    /// to the surface and rescales by `scale` around the window's centre.
    pub fn window_open_scales(
        &self,
        now: std::time::Duration,
    ) -> std::collections::HashMap<WindowId, (f32, f32)> {
        let mut out = std::collections::HashMap::new();
        for (id, anim) in &self.window_open_anims {
            if anim.finished(now) {
                continue;
            }
            out.insert(*id, (anim.scale(now), anim.alpha(now)));
        }
        out
    }

    /// Map each animating window to its eased position for this frame. Call at
    /// the top of the render, BEFORE the Space is read — so the render and
    /// pointer hit-testing both track the sliding window. (Collect first: the
    /// window lookup borrows `self.windows`, the remap borrows `self.space`.)
    pub fn apply_window_anims(&mut self, now: std::time::Duration) {
        let moves: Vec<(Window, atlas_layout::Point)> = self
            .window_anims
            .iter()
            .filter_map(|(id, a)| self.window_for(*id).cloned().map(|w| (w, a.current(now))))
            .collect();
        for (w, p) in moves {
            self.space.map_element(w, (p.x, p.y), false);
        }
    }

    /// After a close (content shrinks/repacks), pull the active output's
    /// viewport back onto the content so it doesn't show empty plane where the
    /// window used to be, then keep the focus visible. `scroll_to` alone can't
    /// do this — it only cares whether focus is visible, not whether the view
    /// trails off into dead space. No-op on an empty view.
    pub fn settle_viewport_to_content(&mut self) {
        let bbox = self.active_layout().content_bbox();
        if let Some(bbox) = bbox {
            if let Some(vp) = self.viewport_mut() {
                vp.settle_to_content(bbox);
            }
        }
        self.scroll_to_focus();
    }

    fn plane_index(&self, id: PlaneId) -> usize {
        self.planes.iter().position(|p| p.id == id).expect("plane id is in the pool")
    }

    /// Append a fresh empty plane (disjoint id-base) and return its id.
    pub fn create_plane(&mut self) -> PlaneId {
        let ordinal = self.next_plane_ordinal;
        self.next_plane_ordinal += 1;
        let id = PlaneId(ordinal);
        let size = self.active_layout().reference_size();
        let mut layout = Layout::with_id_base(size, ordinal << ID_STRIDE_SHIFT);
        layout.set_min_size(self.config.min_size);
        self.planes.push(Plane {
            id,
            layout,
            name: None,
            anchors: crate::anchors::AnchorMap::new(),
            marks: crate::marks::MarkMap::new(),
        });
        // Emit here (not at the call site) so autocreate paths —
        // switch_plane_n's fill loop, move_focused_to_plane's neighbor —
        // announce new planes too. Build the event locally first to keep
        // the borrow of self.ipc short.
        let ev = atlas_ipc::Event::Plane { change: "created".into(), id: id.0 };
        self.ipc.emit(&ev);
        id
    }

    /// Switch the active plane (no-op if already active). Re-syncs so the
    /// viewport shows the new plane; keyboard focus follows because
    /// sync_layout's update_focus sets it from the active layout's focus.
    pub fn switch_plane(&mut self, id: PlaneId) {
        if self.active == id || !self.planes.iter().any(|p| p.id == id) {
            return;
        }
        self.prev_plane = Some(self.active);
        self.active = id;
        // Phase 3d: the plane switch targets the ACTIVE output — that monitor
        // now shows this plane (its `attached`), keeping the invariant
        // `outputs[active_output].attached == active`. Other outputs keep
        // their own attached plane. (The per-output `output-plane` IPC event
        // is emitted by sync_layout's diff below, which sees this re-point.)
        let Some(active_idx) = self.index_of_output(self.active_output) else {
            tracing::warn!(active = ?self.active_output, "switch_plane: active_output id not found; skipping");
            return;
        };
        if let Some(o) = self.outputs.get_mut(active_idx) {
            o.attached = id;
        }
        // The single, output-owned viewport carries across the switch; bring
        // the new plane's focused window into view (the old per-plane viewport
        // auto-scrolled on every insert/focus, so a switch landed on a view
        // already showing its focus). Choke point for every plane switch
        // (step/switch_n/move/close/create all route here).
        self.scroll_to_focus();
        self.sync_layout();
        let ev = atlas_ipc::Event::Plane { change: "switch".into(), id: self.active.0 };
        self.ipc.emit(&ev);
    }

    /// Switch to the plane one step from the active one in pool order
    /// (wraps). `forward` = next, otherwise prev. No-op on a one-plane
    /// pool (the only neighbor is the active plane itself).
    pub fn step_plane(&mut self, forward: bool) {
        // A plane verb exits any scratchpad view first (gather or summon —
        // no-op when none is active); switch_plane itself does NOT dismiss,
        // so the inner switch this calls never double-dismisses.
        self.dismiss_scratchpads();
        let idx = self.plane_index(self.active);
        let n = self.planes.len();
        let next = if forward { (idx + 1) % n } else { (idx + n - 1) % n };
        let target = self.planes[next].id;
        self.switch_plane(target);
    }

    /// Resolve a keyboard output target (spatial number / name / direction,
    /// see `output_target`) to an index into `self.outputs`.
    pub fn resolve_output(&self, target: &crate::output_target::OutputTarget) -> Option<usize> {
        let names: Vec<String> = self.outputs.iter().map(|o| o.output.name()).collect();
        let places: Vec<crate::output_target::OutputPlace> = self
            .outputs
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let size = self.output_size(i);
                crate::output_target::OutputPlace {
                    name: &names[i],
                    x: o.global_pos.x,
                    y: o.global_pos.y,
                    w: size.w,
                    h: size.h,
                }
            })
            .collect();
        let active = self.index_of_output(self.active_output).unwrap_or(0);
        crate::output_target::resolve(&places, active, target)
    }

    /// Keyboard "select screen" (`focus-output:<target>`): make the target
    /// output active so subsequent keyboard verbs (focus / spawn / pan / zoom)
    /// act on it — mirrors a pointer-cross (the active plane follows the
    /// monitor it shows), but the cursor is NOT warped. No-op when nothing
    /// matches.
    pub fn focus_output(&mut self, target: &crate::output_target::OutputTarget) {
        if let Some(idx) = self.resolve_output(target) {
            self.focus_output_idx(idx);
        }
    }

    /// Make `self.outputs[idx]` the active output. Kept as a small separate
    /// block rather than refactoring the pointer-cross hot path in
    /// `pointer_moved` (a shared `activate_output` would be a possible future
    /// DRY — TECH-05).
    fn focus_output_idx(&mut self, idx: usize) {
        if idx >= self.outputs.len() {
            return;
        }
        let prev = self.active_output;
        self.active_output = self.outputs[idx].id;
        if self.trace.is_enabled() {
            self.trace.log(&format!("output-focus -> output {idx}"));
        }
        // Crossing to a monitor showing a DIFFERENT plane makes that plane
        // active (keyboard verbs act on it) and re-maps the Space. No-op when
        // the target shows the same plane (just the active-output context moves).
        if self.active_output != prev {
            // The target monitor may be a different size; keep the tiling
            // reference (maximize / width-set) tracking the active output.
            self.sync_reference_to_active_output();
            let attached = self.outputs[idx].attached;
            if attached != self.active {
                // Switching the active plane; dismiss any scratchpad first (as
                // every plane verb does) so its floats leave the plane they live
                // on instead of being stranded when `self.active` moves. (BUG-06.)
                self.dismiss_scratchpads();
                self.active = attached;
                self.sync_layout();
                self.ipc
                    .emit(&atlas_ipc::Event::Plane { change: "switch".into(), id: self.active.0 });
            }
        }
    }

    /// Ensure at least `n` planes exist (1-based), creating empty planes to
    /// fill any gap, and return the n-th plane's id. Does NOT switch the
    /// active plane (unlike [`Self::switch_plane_n`]) — window rules use this to
    /// place a window on a target plane in the background. `n` is assumed
    /// >= 1 (callers validate).
    pub fn ensure_plane(&mut self, n: usize) -> PlaneId {
        // Defensive cap: parse-time validation (config/IPC) already rejects
        // n > MAX_PLANES, but `ensure_plane` is pub — never let a stray
        // caller drive a runaway allocation loop (issue #2).
        let n = n.min(MAX_PLANES);
        while self.planes.len() < n {
            self.create_plane();
        }
        self.planes[n - 1].id
    }

    /// Switch to the n-th plane (1-based), creating planes until it exists.
    pub fn switch_plane_n(&mut self, n: usize) {
        self.dismiss_scratchpads();
        let target = self.ensure_plane(n);
        self.switch_plane(target);
    }

    /// Move the focused window to the adjacent plane and follow it. With
    /// only one plane, a neighbor is created first so there is somewhere
    /// to move to. No-op when nothing is focused.
    pub fn move_focused_to_plane(&mut self, forward: bool) {
        self.dismiss_scratchpads();
        if self.active_layout().focused().is_none() {
            return;
        }
        // Create a neighbor if there is only one plane, so there's
        // somewhere to move to (this mutates `planes`, so re-read idx/n
        // afterwards).
        if self.planes.len() == 1 {
            self.create_plane();
        }
        let n = self.planes.len();
        let idx = self.plane_index(self.active);
        let target_idx = if forward { (idx + 1) % n } else { (idx + n - 1) % n };
        let target = self.planes[target_idx].id;
        if self.move_focused_window_to(target) {
            self.switch_plane(target);
        }
    }

    /// `window-to-plane:<n>`: move the focused window to the n-th plane
    /// (1-based, autocreated) and follow it.
    pub fn move_focused_to_plane_n(&mut self, n: usize) {
        self.dismiss_scratchpads();
        if self.active_layout().focused().is_none() {
            return;
        }
        let target = self.ensure_plane(n);
        if self.move_focused_window_to(target) {
            self.switch_plane(target);
        }
    }

    /// `window-to-output:<target>`: move the focused window to the plane the
    /// target output shows, then make that output active (its plane becomes
    /// the active one, the moved window focused). No-op when the target shows
    /// this same plane — monitors mirroring one plane already share it.
    pub fn move_focused_to_output(&mut self, target: &crate::output_target::OutputTarget) {
        let Some(idx) = self.resolve_output(target) else {
            return;
        };
        let dest = self.outputs[idx].attached;
        if dest == self.active {
            return;
        }
        self.dismiss_scratchpads();
        if self.move_focused_window_to(dest) {
            self.focus_output_idx(idx);
            self.sync_layout();
        }
    }

    /// Pull the focused window off the active plane and adopt it (focused) on
    /// `target`, without following. The id is unchanged — disjoint id bases
    /// keep it globally unique, so `windows`/`window_plane` stay valid. Returns
    /// false when there was nothing to move.
    fn move_focused_window_to(&mut self, target: PlaneId) -> bool {
        let Some(id) = self.active_layout().focused() else {
            return false;
        };
        if target == self.active {
            return false;
        }
        self.active_layout_mut().remove_window(id);
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == target) {
            p.layout.adopt_window(id);
        }
        self.window_plane.insert(id, target);
        true
    }

    /// Bulk-move the focused (active) group to the next/previous plane and
    /// follow it. With only one plane a neighbour is created first. No-op when
    /// the active group has no tiled window (e.g. only floats).
    pub fn move_focused_group_to_plane(&mut self, forward: bool) {
        self.dismiss_scratchpads();
        if self.active_layout().active_group_window_ids().is_empty() {
            return;
        }
        if self.planes.len() == 1 {
            self.create_plane();
        }
        let n = self.planes.len();
        let idx = self.plane_index(self.active);
        let target_idx = if forward { (idx + 1) % n } else { (idx + n - 1) % n };
        let dest = self.planes[target_idx].id;
        self.relocate_focused_group_to(dest);
    }

    /// Bulk-move the focused (active) group to the n-th plane (1-based,
    /// autocreating the gap) and follow it. No-op when n is the current plane.
    pub fn move_focused_group_to_plane_n(&mut self, n: usize) {
        self.dismiss_scratchpads();
        let dest = self.ensure_plane(n);
        self.relocate_focused_group_to(dest);
    }

    /// Detach the active group from the current plane and attach it intact to
    /// `dest`, just right of `dest`'s existing content (no overlap), then
    /// follow. Re-homes every moved window in `window_plane`; tags ride along
    /// (ids unchanged). No-op when `dest` is already active or there is no
    /// tiled group to move.
    fn relocate_focused_group_to(&mut self, dest: PlaneId) {
        if dest == self.active {
            return;
        }
        let from = self.active;
        let Some(detached) = self.active_layout_mut().detach_active_group() else {
            return;
        };
        let ids = detached.window_ids();
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == dest) {
            let origin = p
                .layout
                .content_bbox()
                .map(|b| atlas_layout::Point { x: b.x + b.w, y: b.y })
                .unwrap_or(atlas_layout::Point { x: 0, y: 0 });
            p.layout.attach_group(detached, origin);
        }
        for id in &ids {
            self.window_plane.insert(*id, dest);
        }
        if self.trace.is_enabled() {
            let list: Vec<u64> = ids.iter().map(|i| i.raw()).collect();
            self.trace.log(&format!("group-to-plane {}->{} ids={:?}", from.0, dest.0, list));
        }
        self.switch_plane(dest);
        self.scroll_to_focus();
    }

    /// Move window `id` from plane `from` to plane `to` by id (the
    /// non-following sibling of `move_focused_to_plane`, used by overview
    /// drag). Keeps the id (disjoint id-bases keep it unique); the window's
    /// tags ride along. Does NOT change the active plane — you stay in the
    /// overview, the move shows in the cells.
    pub fn move_window_to_plane(&mut self, id: WindowId, from: PlaneId, to: PlaneId) {
        if from == to {
            return;
        }
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == from) {
            p.layout.remove_window(id);
        }
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == to) {
            p.layout.adopt_window(id);
        }
        self.window_plane.insert(id, to);
        if self.trace.is_enabled() {
            self.trace.log(&format!("overview move {} {}->{}", id.raw(), from.0, to.0));
        }
        self.sync_layout();
    }

    /// Map a parked toplevel: resolve window rules against its app-id/title
    /// and place it accordingly (target plane / column / tab / float +
    /// size), apply tags, then move it into the live window list. The id is
    /// minted on the TARGET plane's layout. Non-following: a rule's target
    /// plane does NOT change the active plane.
    pub fn map_window(
        &mut self,
        window: Window,
        mode: InsertMode,
        spawn_plane: PlaneId,
        app_id: Option<&str>,
        title: Option<&str>,
    ) {
        use crate::rules::{centered_float_rect, client_hints, evaluate, placement_for, Placement};
        let resolved = evaluate(&self.config.rules, app_id, title);
        // Dialogs, transients and fixed-size windows float at their own size
        // unless a rule says otherwise (FUNC-03).
        let hints = client_hints(&window);

        // Target plane: a rule's absolute 1-based plane (autocreated, no
        // switch), else the plane that was active when the window was
        // SPAWNED (`spawn_plane`, captured at new_toplevel) — NOT whatever
        // is active now. A plane switch between spawn and the first buffer
        // commit must not steal the window (issue #1). If `spawn_plane` was
        // destroyed in that window (its layout was empty — the parked
        // window isn't in it yet — so close-empty-plane could remove it),
        // fall back to the active plane so the lookup below can't miss.
        let target = match resolved.plane {
            Some(n) => self.ensure_plane(n as usize),
            None if self.planes.iter().any(|p| p.id == spawn_plane) => spawn_plane,
            None => self.active,
        };

        // Place into the target plane's layout, minting the id there.
        // A rule-floated window centers in the output's visible region;
        // read the (output-owned) viewport before the &mut layout borrow.
        let placement = placement_for(&resolved, mode, hints);
        let (float_vp, float_visible) = self
            .viewport()
            .map(|vp| (vp.pan_point(), vp.visible_size()))
            .unwrap_or((atlas_layout::Point { x: 0, y: 0 }, atlas_layout::Size { w: 0, h: 0 }));
        let layout = &mut self
            .planes
            .iter_mut()
            .find(|p| p.id == target)
            .expect("ensure_plane/active guarantees the target plane exists")
            .layout;
        let id = match placement {
            Placement::Float(size) => {
                let rect = centered_float_rect(size, float_vp, float_visible);
                layout.insert_float(rect)
            }
            Placement::Tab => {
                let was_tabbed = layout.focused_is_tabbed();
                let id = layout.insert_window_below();
                if !was_tabbed {
                    layout.toggle_tabbed();
                }
                id
            }
            Placement::Below => layout.insert_window_below(),
            Placement::SplitH => layout.split_spawn(true),
            Placement::SplitV => layout.split_spawn(false),
            Placement::Column => layout.insert_window(),
            Placement::NewGroup(origin) => layout.add_group(origin),
        };

        self.window_plane.insert(id, target);

        // Apply tags (same dedup + IPC events as manual tagging). Collect
        // which ones actually landed so we emit exactly those.
        let applied: Vec<String> = resolved
            .tags
            .iter()
            .filter(|t| crate::tags::add(&mut self.window_tags, id, t))
            .cloned()
            .collect();

        // Trace: a rule line when anything matched, else the plain mapped line.
        if self.trace.is_enabled() {
            let matched = resolved.plane.is_some()
                || !resolved.tags.is_empty()
                || resolved.float.is_some()
                || resolved.size.is_some()
                || resolved.open_as_tab.is_some();
            let line = if matched {
                format!(
                    "rule matched {} app-id={} title={} -> plane={} tags={:?} float={:?} tab={:?}",
                    id.raw(),
                    app_id.unwrap_or("-"),
                    title.unwrap_or("-"),
                    // The raw PlaneId ordinal (0-based), matching every
                    // other plane number the user reads — `query
                    // windows`/`query planes`/`plane` events and the
                    // `overview move` trace all emit `.0`. (Config `plane
                    // N` is 1-based, so PlaneId(N-1); cross-referencing the
                    // trace against `query windows` must agree, and it does
                    // via `.0`.)
                    target.0,
                    resolved.tags,
                    resolved.float,
                    resolved.open_as_tab,
                )
            } else {
                format!("window {id:?} mapped")
            };
            self.trace.log(&line);
        }

        self.windows_by_id.insert(id, window.clone());
        self.windows.push((id, window));
        // Window open animation (pop in): a newly-mapped app window fades +
        // scales in. Disabled / duration 0 => no clock (byte-identical). Layer
        // surfaces never reach map_window, so bars/launchers are excluded.
        if self.config.animations_enable && !self.config.animation_duration.is_zero() {
            self.window_open_anims.insert(
                id,
                atlas_layout::OpenAnim::new(
                    self.start_time.elapsed(),
                    self.config.animation_duration,
                    self.config.animation_easing,
                ),
            );
        }
        self.ipc.emit(&atlas_ipc::Event::Window { id: id.raw(), change: "mapped".into() });
        for tag in applied {
            self.ipc.emit(&atlas_ipc::Event::Tag { id: id.raw(), tag, change: "added".into() });
        }
        // Scroll the new window into view BEFORE sync_layout, so the Space
        // output mapping (which pointer hit-testing reads via
        // `space.output_geometry`) is synced at the FINAL pan, not the
        // pre-scroll pan (issue #7: render reads the viewport, input read
        // the stale Space → mis-targeted clicks until the next sync). Only
        // when it landed on the active plane — a rule's non-active target
        // must not yank the active view. `rect_of` is pure layout geometry,
        // so the scroll doesn't need sync to have run.
        if target == self.active {
            self.scroll_to_focus();
        }
        self.sync_layout();
    }

    /// Tear a managed window (Wayland or X11) out of the shell by id: emit the
    /// IPC close (+ fullscreen-off), unmap it from the Space, remove it from
    /// its home plane's layout, drop its plane/tag entries, and prune the
    /// gather/summon views. Ends with `sync_layout`. The single cleanup choke
    /// point shared by `toplevel_destroyed` (Wayland) and `unmapped_window`/
    /// `destroyed_window` (X11), so both kinds undo identically. No-op if `id`
    /// is unknown.
    pub fn remove_managed_window(&mut self, id: WindowId) {
        if !self.windows.iter().any(|(w, _)| *w == id) {
            return;
        }
        // Is the closing window in the view we're actually looking at? Only then
        // should the viewport re-settle — a close on a non-active plane (or in a
        // scratchpad we're not viewing) must not yank the active view around.
        let in_active_view = self.active_layout().placements().iter().any(|(w, _)| *w == id);
        if self.trace.is_enabled() {
            self.trace.log(&format!("window {id:?} closed"));
        }
        if self.fullscreen == Some(id) {
            // fullscreen-off before closed: a bar's boolean clears
            // before the window vanishes.
            self.ipc
                .emit(&atlas_ipc::Event::Window { id: id.raw(), change: "fullscreen-off".into() });
            self.fullscreen = None;
        }
        self.ipc.emit(&atlas_ipc::Event::Window { id: id.raw(), change: "closed".into() });
        self.urgent.retain(|w| *w != id);
        self.recent.retain(|w| *w != id);
        if let Some(pos) = self.windows.iter().position(|(w, _)| *w == id) {
            let (_, window) = self.windows.remove(pos);
            self.windows_by_id.remove(&id);
            self.space.unmap_elem(&window);
        }
        // Route the layout removal to the window's HOME plane — a window can
        // close while a different plane is active. Copy the PlaneId out before
        // borrowing self.planes mutably.
        if let Some(&plane) = self.window_plane.get(&id) {
            if let Some(p) = self.planes.iter_mut().find(|p| p.id == plane) {
                p.layout.remove_window(id);
            }
        }
        self.window_plane.remove(&id);
        self.window_tags.remove(&id);
        self.window_anims.remove(&id);
        self.window_size_anims.remove(&id);
        self.window_open_anims.remove(&id);
        self.prev_slot_size.remove(&id);
        // Drop any marks pointing at this window (global + every plane's local).
        self.global_marks.retain(|_, wid| *wid != id);
        for p in &mut self.planes {
            p.marks.retain(|_, wid| *wid != id);
        }
        // Prune the gather view too: a gathered window closing must vanish from
        // the view, not just its home plane (else the transient layout would
        // place a dead window).
        if let Some(g) = self.gather.as_mut() {
            g.layout.remove_window(id);
        }
        // Closing the LAST gathered window empties the view: auto-dismiss
        // rather than stranding the user on a blank gather with no exit.
        if self.gather.as_ref().is_some_and(|g| g.layout.placements().is_empty()) {
            self.gather_dismiss();
        }
        // Prune the summon overlay too: a summoned float closing must be
        // removed from the active plane (it was added there) and dropped from
        // summon.ids. Closing the LAST summoned float empties the overlay →
        // auto-dismiss, mirroring gather.
        if self.summon.as_ref().is_some_and(|s| s.ids.contains(&id)) {
            self.active_plane_layout_mut().remove_window(id);
            if let Some(s) = self.summon.as_mut() {
                s.ids.retain(|&i| i != id);
            }
            if self.summon.as_ref().is_some_and(|s| s.ids.is_empty()) {
                self.summon_dismiss();
            }
        }
        // Refill the view toward focus so closing an edge window doesn't strand
        // the viewport over the empty plane the window left behind.
        if in_active_view {
            self.settle_viewport_to_content();
        }
        self.sync_layout();
    }

    /// Destroy the active plane if empty; switch to a neighbor first.
    /// No-op with a single plane or a non-empty active plane (never
    /// silently orphans windows).
    pub fn close_active_plane(&mut self) {
        // Dismiss first so a plane verb always exits the scratchpad view
        // (gather or summon), even when the close itself is a no-op. The
        // inner step_plane below then finds nothing to dismiss (no
        // double-dismiss).
        self.dismiss_scratchpads();
        if self.planes.len() < 2 {
            return;
        }
        if !self.active_layout().placements().is_empty() {
            return; // never silently orphan windows
        }
        let dead = self.active;
        self.step_plane(true); // move active to a neighbor (syncs + emits switch)
                               // `step_plane` re-pointed the ACTIVE output to `self.active`, but any
                               // OTHER output mirroring the closed plane, and any RememberedView for a
                               // disconnected monitor, still reference `dead`. Re-point them to the
                               // plane the active output moved to; otherwise a later
                               // `self.active = output.attached` (pointer output-cross, focus-output,
                               // hotplug restore) selects a plane no longer in the pool and panics in
                               // `active_plane_layout`. (BUG-02: stale PlaneId session crash.)
        let replacement = self.active;
        for o in &mut self.outputs {
            o.attached = repoint_plane(o.attached, dead, replacement);
        }
        for v in self.remembered.values_mut() {
            v.attached = repoint_plane(v.attached, dead, replacement);
        }
        let ev = atlas_ipc::Event::Plane { change: "closed".into(), id: dead.0 };
        self.ipc.emit(&ev);
        self.planes.retain(|p| p.id != dead);
        // The re-point above happened AFTER step_plane's sync_layout, so its
        // diff hasn't seen the non-active outputs move off `dead` yet — emit
        // now so per-monitor bars don't keep highlighting a closed plane.
        self.emit_output_plane_changes();
    }

    /// Trace a plane verb with the resulting active-plane position.
    pub fn trace_plane(&mut self, verb: &str) {
        if self.trace.is_enabled() {
            let idx = self.plane_index(self.active) + 1;
            let n = self.planes.len();
            self.trace.log(&format!("plane {verb} -> active {idx}/{n}"));
        }
    }

    /// Apply a tag verb to the globally focused window (the active plane's
    /// focused window): mutate `window_tags`, then trace + emit one IPC
    /// `tag` event per tag actually changed. No-op when nothing is focused;
    /// no-op verbs (add already-present, remove absent) emit nothing;
    /// `clear` emits one `removed` per tag it dropped.
    pub fn tag_focused(&mut self, verb: TagVerb) {
        let Some(id) = self.active_layout().focused() else {
            return;
        };
        let changes = crate::tags::apply(&mut self.window_tags, &[id], verb);
        self.emit_tag_changes("tag", changes);
    }

    /// Trace and emit one IPC `tag` event per tag change (`what` prefixes the
    /// trace line: "tag" or "group-tag").
    fn emit_tag_changes(
        &mut self,
        what: &str,
        changes: Vec<(WindowId, String, crate::tags::TagChange)>,
    ) {
        for (id, tag, change) in changes {
            let change = change.as_str();
            if self.trace.is_enabled() {
                self.trace.log(&format!("{what} {change} {tag:?} on {}", id.raw()));
            }
            self.ipc.emit(&atlas_ipc::Event::Tag { id: id.raw(), tag, change: change.to_string() });
        }
    }

    /// Apply a tag verb to every window in the focused (active) group at once.
    /// Toggle is group-aware: if every window already has the tag it is removed
    /// from all, otherwise it is added to all. Emits one IPC `tag` event per
    /// window actually changed (same as per-window tagging). No-op (logged)
    /// when the active group has no tiled window.
    pub fn group_tag(&mut self, verb: TagVerb) {
        let ids = self.active_layout().active_group_window_ids();
        if ids.is_empty() {
            if self.trace.is_enabled() {
                self.trace.log("group-tag -> no windows");
            }
            return;
        }
        let changes = crate::tags::apply(&mut self.window_tags, &ids, verb);
        self.emit_tag_changes("group-tag", changes);
    }

    /// Toggle the gather view for `tag`. Same tag → dismiss; different
    /// tag → re-gather; no tagged windows → no-op (logged).
    pub fn gather_toggle(&mut self, tag: String) {
        if let Some(g) = &self.gather {
            let same = g.tag == tag;
            self.gather_dismiss();
            if same {
                return;
            }
        }
        self.summon_dismiss(); // scratchpads are mutually exclusive
        let ids = crate::gather::gather_ids(&self.window_tags, &tag);
        if ids.is_empty() {
            if self.trace.is_enabled() {
                self.trace.log(&format!("gather {tag:?} -> no windows"));
            }
            return;
        }
        // Capture the size BEFORE setting self.gather and build the
        // transient layout fully (adopt loop) before storing it — the
        // borrow checker won't let active_plane_layout() coexist with a
        // half-built self.gather. The base is irrelevant: this layout
        // only adopts existing ids, never allocates.
        let size = self.active_plane_layout().reference_size();
        let mut layout = Layout::with_id_base(size, 0);
        layout.set_min_size(self.config.min_size);
        for id in &ids {
            layout.adopt_window(*id);
        }
        // Spec §2: focus the FIRST gathered window. The adopt loop leaves
        // focus on the last-adopted, so set it explicitly. ids is non-empty
        // (the is_empty check returned earlier).
        layout.set_focus(ids[0]);
        self.set_fullscreen(None);
        if self.trace.is_enabled() {
            self.trace.log(&format!("gather enter {tag:?} ({} windows)", ids.len()));
        }
        let ev = atlas_ipc::Event::Gather { tag: tag.clone(), change: "enter".into() };
        self.ipc.emit(&ev);
        self.gather = Some(Gather { tag, layout });
        // The gather view is now the active layout; bring its focused window
        // (ids[0]) into the output viewport. The old throwaway gather layout
        // auto-scrolled its own viewport via adopt_window; the shell does it
        // on the output viewport now.
        self.scroll_to_focus();
        self.sync_layout();
    }

    /// Drop any active gather and return to the underlying plane view.
    pub fn gather_dismiss(&mut self) {
        let Some(g) = self.gather.take() else {
            return;
        };
        self.set_fullscreen(None);
        if self.trace.is_enabled() {
            self.trace.log(&format!("gather dismiss {:?}", g.tag));
        }
        let ev = atlas_ipc::Event::Gather { tag: g.tag, change: "dismiss".into() };
        self.ipc.emit(&ev);
        self.sync_layout();
    }

    /// Toggle the summon overlay for `tag`. Same tag → dismiss; else →
    /// dismiss any other scratchpad, float the tag's off-active-plane
    /// windows over the active plane. No-op (logged) if none qualify.
    pub fn summon_toggle(&mut self, tag: String) {
        if let Some(s) = &self.summon {
            let same = s.tag == tag;
            self.summon_dismiss();
            if same {
                return;
            }
        }
        self.gather_dismiss(); // scratchpads are mutually exclusive
        let ids: Vec<WindowId> = crate::gather::gather_ids(&self.window_tags, &tag)
            .into_iter()
            .filter(|id| self.window_plane.get(id) != Some(&self.active))
            .collect();
        if ids.is_empty() {
            if self.trace.is_enabled() {
                self.trace.log(&format!("summon {tag:?} -> no off-plane windows"));
            }
            return;
        }
        let (viewport, visible) = {
            let Some(vp) = self.viewport() else {
                return;
            };
            (vp.pan_point(), vp.visible_size())
        };
        let rects = crate::summon::summon_rects(viewport, visible, ids.len());
        self.set_fullscreen(None);
        for (id, rect) in ids.iter().zip(rects) {
            self.active_plane_layout_mut().add_float(*id, rect);
        }
        if self.trace.is_enabled() {
            self.trace.log(&format!("summon enter {tag:?} ({} floats)", ids.len()));
        }
        let ev = atlas_ipc::Event::Summon { tag: tag.clone(), change: "enter".into() };
        self.ipc.emit(&ev);
        self.summon = Some(Summon { tag, ids });
        self.sync_layout();
    }

    /// Remove the summon overlay (the floated windows return to home only).
    pub fn summon_dismiss(&mut self) {
        let Some(s) = self.summon.take() else {
            return;
        };
        for id in &s.ids {
            self.active_plane_layout_mut().remove_window(*id);
        }
        self.set_fullscreen(None);
        if self.trace.is_enabled() {
            self.trace.log(&format!("summon dismiss {:?}", s.tag));
        }
        let ev = atlas_ipc::Event::Summon { tag: s.tag, change: "dismiss".into() };
        self.ipc.emit(&ev);
        self.sync_layout();
    }

    /// Dismiss whichever scratchpad view (gather or summon) is active.
    pub fn dismiss_scratchpads(&mut self) {
        self.gather_dismiss();
        self.summon_dismiss();
    }

    /// Enter/leave the global overview. Entering dismisses any scratchpad
    /// (overview is a top-level view of the real planes); emits + traces.
    pub fn overview_set(&mut self, on: bool) {
        if self.overview == on {
            return;
        }
        if on {
            self.dismiss_scratchpads();
            self.set_fullscreen(None);
            // Overview swallows touch without the normal-view TouchUp
            // bookkeeping; drop any in-flight touch so fingers held across the
            // transition don't strand a phantom latch on exit.
            self.reset_touch_tracking();
        }
        self.overview = on;
        if self.trace.is_enabled() {
            let line = if on {
                format!("overview enter ({} planes)", self.planes.len())
            } else {
                "overview exit".to_string()
            };
            self.trace.log(&line);
        }
        let ev =
            atlas_ipc::Event::Overview { change: if on { "enter".into() } else { "exit".into() } };
        self.ipc.emit(&ev);
        self.sync_layout();
    }

    pub fn overview_toggle(&mut self) {
        self.overview_set(!self.overview);
    }

    /// Enter the jump-to-window label overlay: badge windows with letters, in
    /// spatial (y, then x) order; press a letter (input guard) to `focus_window`
    /// it. In normal view labels the windows visible in the viewport; in the
    /// overview labels EVERY window across ALL planes (each badge drawn in its
    /// overview cell). No-op with no label keys / windows.
    pub fn enter_labels(&mut self) {
        let keys: Vec<char> = self.config.label_keys.chars().collect();
        if keys.is_empty() {
            return;
        }
        let ids: Vec<WindowId> = if self.overview {
            // Overview: label EVERY window across ALL planes, in reading order —
            // plane pool order, and within a plane top-to-bottom, left-to-right.
            // The render positions each badge in its overview cell.
            self.planes
                .iter()
                .flat_map(|p| {
                    let mut wins = p.layout.placements();
                    wins.sort_by_key(|(_, r)| (r.y, r.x));
                    wins.into_iter().map(|(id, _)| id)
                })
                .collect()
        } else {
            // Normal view: only windows intersecting the viewport.
            let (pan, vis) = {
                let Some(vp) = self.viewport() else {
                    return;
                };
                (vp.pan_point(), vp.visible_size())
            };
            let view = atlas_layout::Rect { x: pan.x, y: pan.y, w: vis.w, h: vis.h };
            let mut wins: Vec<(WindowId, atlas_layout::Rect)> = self
                .active_layout()
                .placements()
                .into_iter()
                .filter(|(_, r)| rects_intersect(*r, view))
                .collect();
            // Spatial order: top-to-bottom, then left-to-right.
            wins.sort_by_key(|(_, r)| (r.y, r.x));
            wins.iter().map(|(id, _)| *id).collect()
        };
        let entries = crate::labels::assign_labels(&ids, &keys);
        if entries.len() < ids.len() && self.trace.is_enabled() {
            self.trace.log(&format!(
                "labels: {} windows > {} keys (surplus unlabelled)",
                ids.len(),
                keys.len()
            ));
        }
        if entries.is_empty() {
            return;
        }
        self.labels = Some(LabelMode { entries, list: false });
        self.sync_layout();
    }

    /// `window-jump-recent` (FUNC-12): label the recently focused windows,
    /// most recent first and across planes, and list them in a panel. Their
    /// letter jumps there (the same `LabelJump` → `focus_window` path as
    /// jump-to-window).
    pub fn enter_recent_labels(&mut self) {
        let keys: Vec<char> = self.config.label_keys.chars().collect();
        let focused = self.active_layout().focused();
        let ids: Vec<WindowId> = crate::labels::recent_candidates(&self.recent, focused)
            .into_iter()
            .filter(|id| self.window_for(*id).is_some())
            .collect();
        let entries = crate::labels::assign_labels(&ids, &keys);
        if entries.is_empty() {
            return;
        }
        self.labels = Some(LabelMode { entries, list: true });
        self.sync_layout();
    }

    /// The recent-windows panel: `letter  title (app) — plane N` rows.
    fn recent_panel(&self) -> Option<crate::overlay::Panel> {
        let mode = self.labels.as_ref().filter(|m| m.list)?;
        let mut rows = Vec::new();
        for e in &mode.entries {
            let Some(window) = self.window_for(e.window) else {
                continue;
            };
            let (title, app_id) = crate::ipc::toplevel_meta(window);
            let name = match (title, app_id) {
                (Some(t), Some(a)) => format!("{t} ({a})"),
                (Some(t), None) => t,
                (None, Some(a)) => a,
                (None, None) => format!("window {}", e.window.raw()),
            };
            let plane = self
                .window_plane
                .get(&e.window)
                .map(|p| self.plane_index(*p) + 1)
                .map(|n| format!(" — plane {n}"))
                .unwrap_or_default();
            rows.push((e.label.to_string(), crate::overlay::clip(&format!("{name}{plane}"))));
        }
        Some(crate::overlay::Panel {
            title: "recent windows  ·  press a letter  ·  Escape cancels".into(),
            rows,
        })
    }

    /// `submap-exit`: leave every key mode, whichever is up: the submap, the
    /// jump letters (window-jump, recent windows) and a prompt waiting for
    /// its name. IPC can send it any time; only a mode actually left is
    /// traced (and a submap's exit emitted).
    pub fn exit_key_modes(&mut self) {
        if self.active_submap.is_some() {
            self.trace.log("submap exit");
            self.ipc.emit(&atlas_ipc::Event::Submap { state: "exit".into(), name: None });
        }
        self.set_active_submap(None);
        if self.labels.is_some() {
            self.trace.log("labels cancelled");
            self.exit_labels();
        }
        if self.key_prompt.take().is_some() {
            self.trace.log("prompt cancelled");
        }
    }

    /// Leave label mode (redraws without the badges).
    pub fn exit_labels(&mut self) {
        if self.labels.take().is_some() {
            self.sync_layout();
        }
    }

    /// Click-to-jump from overview: switch to `plane`, focus the window
    /// at `plane_coord` if any, leave overview. `plane_coord` is in the
    /// TARGET plane's own coordinates (the overview hit-test already
    /// inverted the grid scale), so it is matched against that plane's
    /// placements directly.
    pub fn overview_jump(&mut self, plane: PlaneId, plane_coord: atlas_layout::Point) {
        // The window under the point on that plane, if any.
        let target = self.planes.iter().find(|p| p.id == plane).and_then(|p| {
            p.layout
                .placements()
                .into_iter()
                .find(|(_, r)| {
                    plane_coord.x >= r.x
                        && plane_coord.x < r.x + r.w
                        && plane_coord.y >= r.y
                        && plane_coord.y < r.y + r.h
                })
                .map(|(id, _)| id)
        });
        // A window hit jumps THROUGH focus_window so it resets to normal zoom
        // and glides in — keeping the three overview "jump to a window"
        // gestures (mouse click, keyboard label, touch tap) identical.
        if let Some(id) = target {
            self.focus_window(id);
            return;
        }
        // Empty cell: a plain switch to that plane, leaving overview.
        // switch_plane no-ops if `plane` is already active.
        self.switch_plane(plane);
        self.overview_set(false);
    }

    /// Recompute one output's usable (non-exclusive) tiling area from its
    /// layer map's exclusive zones, after the caller has `arrange()`d the
    /// map. Sets the output's `usable` rect, drives its viewport's visible
    /// size from the usable size, and (for the active output) updates every
    /// plane's `reference_size` so default column widths / row heights track
    /// the tiling area rather than the raw output. No-op if the output
    /// isn't known.
    pub fn recompute_usable_area_for(&mut self, output: &Output) {
        let Some(idx) = self.outputs.iter().position(|o| &o.output == output) else {
            return;
        };
        // non_exclusive_zone() is the rect left after exclusive layer
        // surfaces; its origin is the content_offset, its size the tiling
        // extent. (LayerMap is a separate global, not borrowing self.)
        let usable = smithay::desktop::layer_map_for_output(output).non_exclusive_zone();
        self.outputs[idx].usable = usable;
        let size = atlas_layout::Size { w: usable.size.w, h: usable.size.h };
        self.outputs[idx].viewport.set_size(size);
        if self.outputs[idx].id == self.active_output {
            self.set_reference_size_all(size);
        }
    }

    /// Re-apply per-output config (position + transform) after a live config
    /// reload. For each known output whose configured transform differs from
    /// its current one, call `change_current_state` (DrmCompositor reads the
    /// output transform per frame, so the next render rotates) and re-derive
    /// the dependent geometry (global_pos / viewport size / reference_size).
    /// No-op when nothing changed — the common reload path is untouched.
    pub fn apply_output_config(&mut self) {
        // Collect (idx, name) first so the &self.config borrow in the accessors
        // doesn't fight the &mut self.outputs writes below.
        let names: Vec<(usize, String)> =
            self.outputs.iter().enumerate().map(|(i, o)| (i, o.output.name())).collect();
        // Mode first (DRM only; FUNC-01): a resolution change resizes the
        // output, which the geometry re-derive below must see.
        let mut geometry_changed = crate::backend::drm::apply_output_modes(self);
        let is_session = self.is_session();
        for (idx, name) in names {
            let cur_transform = self.outputs[idx].output.current_transform();
            let want_transform = reload_transform(
                is_session,
                self.configured_output_transform(&name),
                cur_transform,
            );
            if want_transform != cur_transform {
                let mode = self.outputs[idx].output.current_mode();
                self.outputs[idx].output.change_current_state(
                    mode,
                    Some(want_transform),
                    None,
                    None,
                );
                geometry_changed = true;
            }
            // Scale: an explicit config `outputs { "<name>" scale=N }` wins;
            // re-advertise it the same way as transform above (mode/transform
            // are re-read from the output rather than passed through, so this
            // block doesn't clobber a transform change made just above).
            let want_scale = self.configured_output_scale(&name);
            let cur_scale = self.outputs[idx].output.current_scale().integer_scale();
            if want_scale != cur_scale {
                let mode = self.outputs[idx].output.current_mode();
                self.outputs[idx].output.change_current_state(
                    mode,
                    None,
                    Some(smithay::output::Scale::Integer(want_scale)),
                    None,
                );
                geometry_changed = true;
            }
            // Position: an explicit config x/y wins; recompute global_pos and
            // re-advertise it (wl_output.geometry / xdg-output.logical_position)
            // so multi-output clients (grim, slurp) follow a live reposition.
            if let Some(pos) = self.configured_output_pos(&name) {
                if self.outputs[idx].global_pos != pos {
                    self.outputs[idx].global_pos = pos;
                    self.outputs[idx].output.change_current_state(None, None, None, Some(pos));
                    geometry_changed = true;
                }
            }
        }
        if geometry_changed {
            // The transformed logical size feeds the viewport/reference size.
            // Recompute for every output the same way creation does.
            for idx in 0..self.outputs.len() {
                let sz = self.output_size(idx);
                let size = atlas_layout::Size { w: sz.w, h: sz.h };
                self.outputs[idx].usable =
                    smithay::utils::Rectangle::from_size((sz.w, sz.h).into());
                self.outputs[idx].viewport.set_size(size);
            }
            let active_idx = self.index_of_output(self.active_output).unwrap_or(0);
            let active_sz = self.output_size(active_idx);
            self.set_reference_size_all(atlas_layout::Size { w: active_sz.w, h: active_sz.h });
        }
    }

    /// Push the output size onto every plane as its content `reference_size`
    /// (default column widths / row heights), so a winit resize updates all
    /// planes (not just the one currently shown). This is the CONTENT
    /// reference — the output's VIEW extent is the per-output
    /// `OutputState.viewport` size (`viewport_mut().set_size`), updated
    /// separately at the same call sites.
    pub fn set_reference_size_all(&mut self, size: LayoutSize) {
        for p in &mut self.planes {
            p.layout.set_reference_size(size);
        }
    }

    /// Refresh the layout `reference_size` to the ACTIVE output's usable area.
    /// The reference (maximize / width-set / height-set ratios) tracks the
    /// active output, but is otherwise only refreshed when that output's
    /// usable zone changes (`recompute_usable_area_for`). Crossing to a
    /// different-size monitor changes `active_output` without such an event, so
    /// call this right after `active_output` changes — otherwise maximizing on
    /// the external monitor uses whichever output last set the reference (the
    /// laptop), not the monitor the window is actually on.
    pub fn sync_reference_to_active_output(&mut self) {
        let idx = self.index_of_output(self.active_output).unwrap_or(0);
        let usable = self.outputs[idx].usable.size;
        self.set_reference_size_all(LayoutSize { w: usable.w, h: usable.h });
    }

    /// Send a configure only after the initial one (which `handle_commit`
    /// sends on the surface's first commit) — pending state rides along on
    /// that initial configure otherwise.
    /// End of a resize drag: clear the `Resizing` state on the windows the
    /// drag set it on, with a configure each.
    pub fn end_resizing(&mut self) {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as XdgState;
        for id in std::mem::take(&mut self.resizing) {
            let Some(toplevel) = self.window_for(id).and_then(|w| w.toplevel()).cloned() else {
                continue; // closed mid-drag, or X11
            };
            if toplevel.with_pending_state(|s| s.states.unset(XdgState::Resizing)) {
                Self::configure_if_mapped(&toplevel);
            }
        }
    }

    pub(crate) fn configure_if_mapped(toplevel: &ToplevelSurface) {
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    /// The position to hand XWayland (`x11.configure`) for a managed X11 window
    /// whose layout slot is at plane `slot`. Returns its OUTPUT-LOCAL position on
    /// the output currently showing the window's plane (active output preferred),
    /// so it lands inside the (origin-stacked) X screen and its pointer maps
    /// correctly. Parks off the right edge of the screen when no output shows the
    /// plane (other plane / hidden tab) — atlaswm never delivers pointer events
    /// there, so the exact spot only guards against X-server-side overlap.
    /// Wayland windows never call this (their configure ignores the position).
    pub(crate) fn x11_screen_pos(&self, id: WindowId, slot: atlas_layout::Point) -> (i32, i32) {
        let plane = self.window_plane.get(&id).copied();
        let out = if plane == Some(self.active) {
            self.output_by_id(self.active_output)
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
                    .output_by_id(self.active_output)
                    .map(|o| o.viewport.size().w)
                    .unwrap_or(1920);
                (w, 0)
            }
        }
    }

    /// A window's slot as drawn, in plane coordinates: its placement on the
    /// active plane, else on its home plane, inset by the gap when tiled
    /// (`gap_inset`, as `decorate` does). X11 windows are configured to this.
    pub(crate) fn drawn_slot(&self, id: WindowId) -> Option<atlas_layout::Rect> {
        let gap = self.config.gaps;
        let from = |layout: &Layout| {
            layout.placements().into_iter().find(|(p, _)| *p == id).map(|(_, r)| {
                if layout.is_floating(id) {
                    r
                } else {
                    gap_inset(r, gap)
                }
            })
        };
        from(self.active_layout()).or_else(|| {
            self.window_plane
                .get(&id)
                .and_then(|pl| self.planes.iter().find(|p| p.id == *pl))
                .and_then(|p| from(&p.layout))
        })
    }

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
        // Hoist the active plane's placements out of the loop: one tree walk +
        // one map lookup per window instead of a full `placements()` rebuild per
        // X11 window (O(x·n) → O(n + x)). Windows not on the active plane still
        // fall back to their own plane's placements below (rare — off-screen
        // X11). (PERF-06.)
        let gap = self.config.gaps;
        let active = self.active_layout();
        let active_placements: std::collections::HashMap<_, _> = active
            .placements()
            .into_iter()
            .map(|(id, r)| (id, if active.is_floating(id) { r } else { gap_inset(r, gap) }))
            .collect();
        for (id, window) in targets {
            // Skip the fullscreen window (pinned to the screen origin in sync_layout).
            if self.fullscreen == Some(id) {
                continue;
            }
            let Some(rect) = active_placements.get(&id).copied().or_else(|| self.drawn_slot(id))
            else {
                continue;
            };
            let (cx, cy) = self.x11_screen_pos(id, atlas_layout::Point { x: rect.x, y: rect.y });
            // X11-only path (filtered above); the tiled and resizing flags
            // are no-ops here.
            Self::configure_window(&window, cx, cy, rect.w, rect.h, false, false);
        }
    }

    /// Push a slot size onto a window, surface-kind-aware. Xdg toplevels get a
    /// pending `size` + a configure (only when it actually changed — diffing
    /// avoids redundant configures); X11 windows are configured to the full
    /// plane-space rect `(x, y, w, h)` (they don't self-size and live at plane
    /// coordinates, the same coords the Space maps the `Window` to — the
    /// renderer offsets by the viewport).
    ///
    /// `tiled` sets the four `Tiled*` edge states on the toplevel. A bare
    /// configure size is only a *hint*: a plain toplevel (Firefox, native
    /// Wayland) may ignore it and keep its own remembered size, leaving the
    /// slot-drawn border out of sync with the content. Advertising all four
    /// tiled edges makes the size binding so the client fills its tile. Floats
    /// (and the fullscreen window) pass `false` to keep those states clear —
    /// they self-size. The flag only affects Wayland toplevels; X11 windows are
    /// sized authoritatively and ignore it.
    ///
    /// `resizing` sets the `Resizing` state, during a resize drag (see
    /// `resizing_now`); Wayland toplevels only too.
    pub(crate) fn configure_window(
        window: &Window,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        tiled: bool,
        resizing: bool,
    ) {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as XdgState;
        match window.underlying_surface() {
            smithay::desktop::WindowSurface::Wayland(toplevel) => {
                let new_size = Some((w, h).into());
                let changed = toplevel.with_pending_state(|s| {
                    let mut changed = s.size != new_size;
                    s.size = new_size;
                    // set/unset return whether they mutated the set, so a
                    // float↔tile transition re-triggers a configure even when
                    // the size is unchanged.
                    for edge in [
                        XdgState::TiledLeft,
                        XdgState::TiledRight,
                        XdgState::TiledTop,
                        XdgState::TiledBottom,
                    ] {
                        changed |= if tiled { s.states.set(edge) } else { s.states.unset(edge) };
                    }
                    changed |= if resizing {
                        s.states.set(XdgState::Resizing)
                    } else {
                        s.states.unset(XdgState::Resizing)
                    };
                    changed
                });
                if changed {
                    Self::configure_if_mapped(toplevel);
                }
            }
            smithay::desktop::WindowSurface::X11(x11) => {
                let rect = Rectangle::new((x, y).into(), (w, h).into());
                if let Err(e) = x11.configure(Some(rect)) {
                    tracing::warn!("X11 configure failed: {e}");
                }
            }
        }
    }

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
                } else if let Some(x11) = window.x11_surface() {
                    // Tell the X client it's no longer fullscreen (clears
                    // _NET_WM_STATE_FULLSCREEN); the slot configure rides
                    // sync_layout below.
                    let _ = x11.set_fullscreen(false);
                }
            }
            self.ipc
                .emit(&atlas_ipc::Event::Window { id: old.raw(), change: "fullscreen-off".into() });
        }
        if let Some(id) = target {
            if let Some(window) = self.window_for(id).cloned() {
                if let Some(toplevel) = window.toplevel() {
                    toplevel.with_pending_state(|s| {
                        s.states.set(XdgState::Fullscreen);
                    });
                    Self::configure_if_mapped(toplevel);
                } else if let Some(x11) = window.x11_surface() {
                    // Confirm fullscreen to the X client; the actual full-output
                    // sizing/positioning is the fullscreen render path + the
                    // slot configure on sync_layout.
                    let _ = x11.set_fullscreen(true);
                }
                self.fullscreen = Some(id);
                self.active_layout_mut().set_focus(id);
                self.ipc.emit(&atlas_ipc::Event::Window {
                    id: id.raw(),
                    change: "fullscreen-on".into(),
                });
            }
        }
        self.sync_layout();
    }

    /// The fullscreen window to draw on an output currently showing `plane`
    /// (its `attached` plane), if any — i.e. the fullscreen window whose home
    /// plane is `plane`. Independent of which output is active, so a
    /// fullscreen video stays fullscreen on its own monitor while the pointer
    /// roams elsewhere. None when nothing is fullscreen or that plane isn't
    /// the fullscreen window's home.
    pub fn fullscreen_for_plane(&self, plane: PlaneId) -> Option<Window> {
        let fs = self.fullscreen?;
        if self.window_plane.get(&fs) == Some(&plane) {
            self.window_for(fs).cloned()
        } else {
            None
        }
    }

    /// The lock surface covering the output named `name`, if any (M*: session
    /// lock). `None` for an output the locker hasn't drawn yet → render black.
    pub fn lock_surface_for(&self, name: &str) -> Option<&LockSurface> {
        self.lock_surfaces.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    /// Compute a diagnostic record explaining why the fullscreen window is NOT
    /// being directly scanned out. Returns `None` when there is no fullscreen
    /// window. Called on-demand from `atlasctl query scanout` (read-only,
    /// behaviour-neutral).
    ///
    /// Direct scan-out (primary-plane promotion) requires the client buffer to
    /// span the output exactly AND the surface to be fully opaque AND the
    /// dmabuf format+modifier to be accepted by the KMS plane. This captures
    /// the first two conditions from the surface state and the third as
    /// format/modifier strings to cross-check manually.
    ///
    /// Buffer and output sizes are in LOGICAL units (the compositor's coordinate
    /// space, matching the viewport and window placements). For non-HiDPI
    /// outputs logical == physical pixels; for a 2× HiDPI output the logical
    /// size is half the raw mode size. `buffer_size()` from smithay gives the
    /// logical view of the buffer (applies scale + transform).
    pub(crate) fn fullscreen_diag(&self) -> Option<crate::backend::drm::FullscreenDiag> {
        use smithay::backend::renderer::utils::{
            with_renderer_surface_state, RendererSurfaceStateUserData,
        };
        use smithay::backend::renderer::{buffer_type, BufferType};

        let fs_id = self.fullscreen?;
        let window = self.window_for(fs_id)?;
        let surface = window.wl_surface()?;
        let surface = surface.as_ref();

        // Logical size of the active output (same coordinate space as buffer_size).
        let out_sz = self.output_size(self.index_of_output(self.active_output).unwrap_or(0));
        let (out_w, out_h) = (out_sz.w, out_sz.h);

        // Read buffer size, opaque regions from the RendererSurfaceState
        // (populated by on_commit_buffer_handler when the surface commits).
        let (buf_w, buf_h, opaque) = with_renderer_surface_state(surface, |rss| {
            // Logical buffer size (scale + transform applied). Matches the
            // coordinate space used for layout / output sizing.
            let (bw, bh) = rss.buffer_size().map(|s| (s.w, s.h)).unwrap_or((0, 0));
            // Logical surface size (may differ from buffer_size when a
            // wp_viewport dst is set). Opaque regions are in logical coords.
            let (sw, sh) = rss.surface_size().map(|s| (s.w, s.h)).unwrap_or((0, 0));
            // Opaque: any declared region that fully covers the surface is
            // sufficient. The common case for a fullscreen client is a single
            // region equal to the surface size.
            let opaque = if sw > 0 && sh > 0 {
                rss.opaque_regions()
                    .map(|regions| {
                        regions.iter().any(|r| {
                            r.loc.x <= 0
                                && r.loc.y <= 0
                                && r.loc.x + r.size.w >= sw
                                && r.loc.y + r.size.h >= sh
                        })
                    })
                    .unwrap_or(false)
            } else {
                false
            };
            (bw, bh, opaque)
        })
        .unwrap_or((0, 0, false));

        // Format and modifier: read the WlBuffer from RendererSurfaceState and
        // probe it with buffer_type + get_dmabuf (mirrors screencopy.rs).
        // The `Buffer` trait must be in scope for `dmabuf.format()`.
        use smithay::backend::allocator::Buffer as AllocBuffer;
        let (format, modifier) = smithay::wayland::compositor::with_states(surface, |states| {
            // with_states returns T directly; our closure returns Option<(String,String)>.
            let rss = states.data_map.get::<RendererSurfaceStateUserData>();
            let guard = rss.and_then(|r| r.lock().ok());
            let Some(guard) = guard else {
                return ("none".into(), "n/a".into());
            };
            let Some(buf) = guard.buffer() else {
                return ("none".into(), "n/a".into());
            };
            // buf: &smithay::backend::renderer::utils::Buffer which Derefs to WlBuffer.
            let wl_buf: &smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer = buf;
            match buffer_type(wl_buf) {
                Some(BufferType::Dma) => match smithay::wayland::dmabuf::get_dmabuf(wl_buf) {
                    Ok(dmabuf) => {
                        let fmt_code = dmabuf.format().code;
                        let modi_val = dmabuf.format().modifier;
                        let fmt = format!("{}", fmt_code);
                        let modi = format!("{:#018x}", u64::from(modi_val));
                        (fmt, modi)
                    }
                    Err(_) => ("dma-err".into(), "n/a".into()),
                },
                Some(BufferType::Shm) => ("shm".into(), "n/a".into()),
                _ => ("unknown".into(), "n/a".into()),
            }
        });

        let spans = buf_w >= out_w && buf_h >= out_h && out_w > 0 && out_h > 0;

        Some(crate::backend::drm::FullscreenDiag {
            id: fs_id.raw(),
            buffer: (buf_w, buf_h),
            output: (out_w, out_h),
            spans,
            opaque,
            format,
            modifier,
        })
    }

    /// The layer surface a press on `surface` (the pointer's focus) lands
    /// on, if any: its main surface, its keyboard interactivity, and whether
    /// the press is in one of its menus rather than on the surface itself.
    pub fn layer_pressed(
        &self,
        surface: &WlSurface,
    ) -> Option<(WlSurface, smithay::wayland::shell::wlr_layer::KeyboardInteractivity, bool)> {
        let output = &self.output_by_id(self.active_output)?.output;
        let map = smithay::desktop::layer_map_for_output(output);
        let layer = map.layer_for_surface(surface, WindowSurfaceType::ALL)?;
        let on_its_menu = map
            .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL | WindowSurfaceType::SUBSURFACE)
            .is_none();
        Some((layer.wl_surface().clone(), layer.cached_state().keyboard_interactivity, on_its_menu))
    }

    /// Find the surface under the pointer and the focus location to pass to
    /// `pointer.motion`. `pos` is in PLANE coords (the unzoom+pan transform
    /// output, what windows are mapped in); `screen` is the raw OUTPUT/SCREEN
    /// position (what layer surfaces — screen-space — live in).
    ///
    /// Z-order matches the render: overlay/top layer surfaces sit above
    /// windows, bottom/background below. A layer hit returns its location in
    /// `pos`-space so that `pointer.motion` (which gets `pos` as the event
    /// location) computes the correct surface-local offset: smithay does
    /// `event.location - under.location`, so we hand back `pos - surface_local`.
    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
        screen: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        use smithay::wayland::shell::wlr_layer::Layer as WlrLayer;

        // Layer hit in `screen` space → return ITS surface, with a location
        // expressed in `pos` space (see the doc note above).
        let layer_hit = |which: &[WlrLayer]| -> Option<(WlSurface, Point<f64, Logical>)> {
            let output = &self.output_by_id(self.active_output)?.output;
            let map = smithay::desktop::layer_map_for_output(output);
            for &layer in which {
                if let Some(surface) = map.layer_under(layer, screen) {
                    let geo = map.layer_geometry(surface)?;
                    let local = screen - geo.loc.to_f64();
                    if let Some((s, sp)) = surface.surface_under(local, WindowSurfaceType::ALL) {
                        // surface-local of the pointer = local - sp.
                        let surface_local = local - sp.to_f64();
                        return Some((s, pos - surface_local));
                    }
                }
            }
            None
        };

        // When the active output shows a fullscreen window, hit-testing must
        // match the fullscreen render order (`*_elements`): only OVERLAY is
        // drawn above the window; top/bottom/background are hidden underneath
        // it. Including them here would route clicks to an invisible bar/panel
        // the user can't see. Non-fullscreen takes the normal order below.
        let fullscreen = self.fullscreen_for_plane(self.active).is_some();

        // Overlay (+ top, unless fullscreen): above windows.
        let above: &[WlrLayer] =
            if fullscreen { &[WlrLayer::Overlay] } else { &[WlrLayer::Overlay, WlrLayer::Top] };
        if let Some(hit) = layer_hit(above) {
            return Some(hit);
        }
        // XWayland override-redirect menus/tooltips: above normal windows (the
        // render draws them topmost-of-content), below the overlay/top layers
        // checked above. They are not in the Space (issue #20) and sit at
        // OUTPUT-LOCAL positions, so they are hit-tested in `screen` coords.
        // Iterate last-mapped first (topmost).
        for window in self.x11_unmanaged.iter().rev() {
            let Some(x11) = window.x11_surface() else {
                continue;
            };
            // OR geometry is OUTPUT-LOCAL now → hit-test in `screen` coords and
            // return the surface origin in `pos` space (so `pos - origin` =
            // surface-local), mirroring `layer_hit` and the fullscreen path.
            // The X window rect (shadow included) IS the buffer origin: no
            // `geometry().loc` CSD offset (that now subtracts _GTK_FRAME_EXTENTS).
            let location = x11.last_configure().loc;
            let local = screen - location.to_f64();
            if let Some((s, sp)) = window.surface_under(local, WindowSurfaceType::ALL) {
                let surface_local = local - sp.to_f64();
                return Some((s, pos - surface_local));
            }
        }
        // A fullscreen window is rendered screen-space at the output origin,
        // full output size (`fullscreen_elements`) — it ignores pan/zoom AND
        // the exclusive-zone offset, exactly like a layer surface. So hit-test
        // it in output-local `screen` coords, like `layer_hit` above, NOT via
        // the Space (plane) path below: that path applies
        // `(local - content_offset)/zoom`, which lands the pointer a bar's
        // height (content_offset) off — the "selection off by ~waybar height"
        // bug. Mirror `layer_hit`'s return with the layer origin at (0,0):
        // surface origin in `pos` space is `pos - (screen - sp)`. The window
        // covers the output, so it occludes everything beneath (return on a
        // miss too).
        if let Some(window) = self.fullscreen_for_plane(self.active) {
            return window
                .surface_under(screen, WindowSurfaceType::ALL)
                .map(|(s, sp)| (s, pos - screen + sp.to_f64()));
        }
        // Windows (the plane).
        if let Some(hit) = self.space.element_under(pos).and_then(|(window, location)| {
            window
                .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + location).to_f64()))
        }) {
            return Some(hit);
        }
        // Bottom + background: below windows — never reachable while a
        // fullscreen window covers the output.
        if fullscreen {
            return None;
        }
        layer_hit(&[WlrLayer::Bottom, WlrLayer::Background])
    }

    /// XWayland override-redirect windows paired with their OUTPUT-LOCAL
    /// top-left (`X11Surface::last_configure().loc`). Cloned (Window is Arc-backed)
    /// so the caller can hold it across a `&mut backend` borrow. The render
    /// pass (`render::override_redirect_elements`) draws each screen-space, with
    /// no pan/zoom; the list is empty in a session without X11 menus, keeping
    /// that case byte-identical.
    pub fn override_redirect_windows(&self) -> Vec<(Window, Point<i32, Logical>)> {
        self.x11_unmanaged
            .iter()
            .filter_map(|w| w.x11_surface().map(|x| (w.clone(), x.last_configure().loc)))
            .collect()
    }

    pub fn window_for(&self, id: WindowId) -> Option<&Window> {
        self.windows_by_id.get(&id)
    }

    pub fn id_for_surface(&self, surface: &WlSurface) -> Option<WindowId> {
        // Match by the window's wl_surface (WaylandFocus) rather than the xdg
        // toplevel, so this also finds an X11 window (whose `toplevel()` is
        // None) once XWayland lands. Identical for Wayland windows.
        self.windows
            .iter()
            .find(|(_, win)| win.wl_surface().as_deref() == Some(surface))
            .map(|(id, _)| *id)
    }

    /// "The screen may have changed; ensure a render happens." The single
    /// commit-driven render entry point. winit: request one redraw (winit
    /// coalesces). DRM: arm an immediate render of every crtc that is idle
    /// (coalesced + flip-aware via the per-crtc `RenderState`). No-op before a
    /// backend exists. Replaces the winit continuous redraw (#23) and the DRM
    /// idle poll (#22).
    pub fn schedule_render(&mut self) {
        if matches!(self.backend, Some(crate::backend::Backend::Winit(_))) {
            self.backend.as_mut().unwrap().winit_mut().window().request_redraw();
        } else if matches!(self.backend, Some(crate::backend::Backend::Drm(_))) {
            crate::backend::drm::schedule_render(self);
        }
    }

    /// Like [`schedule_render`](Self::schedule_render) but arms only the crtcs
    /// backing the given output ids. An empty slice arms nothing. winit
    /// (single output) just redraws if anything is targeted.
    fn schedule_render_for_outputs(&mut self, outputs: &[OutputId]) {
        if matches!(self.backend, Some(crate::backend::Backend::Winit(_))) {
            if !outputs.is_empty() {
                self.schedule_render();
            }
        } else if matches!(self.backend, Some(crate::backend::Backend::Drm(_))) {
            crate::backend::drm::schedule_render_for_outputs(self, outputs);
        }
    }

    /// Commit-driven render scheduling that targets only the output(s) actually
    /// showing the committing surface — the per-output refinement of
    /// [`schedule_render`](Self::schedule_render). A callback-driven client
    /// (Firefox/WebRender) that commits every frame then re-renders just its own
    /// monitor(s) instead of forcing every monitor into a 60 fps empty-frame loop
    /// (the all-outputs amplification). Also sets the per-output
    /// `committed_since_render` flag the DRM render reads for frame-callback pacing.
    ///
    /// Complex view modes (overview / gather / summon / lock) and any surface not
    /// resolvable to a managed window fall back to ALL outputs — safe, since
    /// over-scheduling only wastes a frame whereas under-scheduling would leave a
    /// real change unpainted.
    pub fn schedule_commit_render(&mut self, surface: &WlSurface) {
        // In a complex view mode any plane may be on screen on any output; don't
        // try to localise — schedule everything (the prior behaviour).
        let plane = if self.in_complex_view_mode() {
            None
        } else {
            // Resolve the committing (sub)surface to its toplevel, then to the
            // managed window's home plane.
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            self.id_for_surface(&root).and_then(|id| self.window_plane.get(&id).copied())
        };

        match plane {
            Some(plane) => {
                // Only outputs whose attached plane matches show this window
                // (active output: `attached == active`; divergent outputs: their
                // own attached). If none do, the window is off-screen — arm
                // nothing; withholding its frame callback is correct, and a later
                // plane switch re-renders it via `sync_layout`.
                let ids: Vec<OutputId> =
                    self.outputs.iter().filter(|o| o.attached == plane).map(|o| o.id).collect();
                for o in self.outputs.iter_mut().filter(|o| o.attached == plane) {
                    o.committed_since_render = true;
                }
                self.schedule_render_for_outputs(&ids);
            }
            None => {
                for o in &mut self.outputs {
                    o.committed_since_render = true;
                }
                self.schedule_render();
            }
        }
    }

    /// Emit an `output-plane` IPC event for every output whose attached plane
    /// changed since the last emission (including outputs that just appeared —
    /// a replug gets a fresh `OutputId`, so it always re-emits). Diff-based
    /// like the Focus emission in sync_layout: callers can invoke it
    /// unconditionally without spamming subscribers. The no-change fast path
    /// is allocation- and lock-free (it runs per sync, i.e. per motion event
    /// during an interactive resize).
    fn emit_output_plane_changes(&mut self) {
        let same = self.ipc.last_output_planes.len() == self.outputs.len()
            && self
                .outputs
                .iter()
                .zip(&self.ipc.last_output_planes)
                .all(|(o, (id, plane))| o.id == *id && o.attached == *plane);
        if same {
            return;
        }
        for o in &self.outputs {
            let cached =
                self.ipc.last_output_planes.iter().find(|(id, _)| *id == o.id).map(|(_, p)| *p);
            if cached != Some(o.attached) {
                self.ipc.emit(&atlas_ipc::Event::OutputPlane {
                    output: o.output.name(),
                    plane: o.attached.0,
                });
            }
        }
        self.ipc.last_output_planes = self.outputs.iter().map(|o| (o.id, o.attached)).collect();
    }

    /// Push the layout's current truth into the Wayland world: window
    /// sizes/positions, viewport (= output position in the Space), focus
    /// and activation. The single choke point called after every action.
    pub fn sync_layout(&mut self) {
        // Focusing a window answers its call for attention (FUNC-04). Done
        // first so the border below is already drawn un-urgent.
        if let Some(f) = self.active_layout().focused() {
            self.clear_urgent(f);
        }
        // Gaps + focus/float borders for the active plane. The SAME `decorate`
        // runs for a non-active monitor's plane in the DRM render, so a monitor
        // looks identical (no window shift, no border toggle) whether or not it
        // is the active one. `placements` are gap-inset; `decoration` is the
        // strip buffers (gapped tab strips + border rects).
        let (placements, decoration) =
            decorate(self.active_layout(), &self.config, self.fullscreen, &self.urgent);
        // Window-slide setup (captured before the mutating loop so the
        // per-window `is_floating`/config reads don't fight the space/
        // window_anims mutations below). `anim` is None when disabled.
        // No glide-capture during an interactive resize drag (Mod+RightClick
        // seam): that calls sync_layout per motion event, which would re-capture
        // a fresh slide each frame and make the resized neighbors rubber-band the
        // seam. Direct manipulation should track instantly. (Floats are already
        // excluded via the `floating` set below.)
        let anim = (self.config.animations_enable && self.drag_resize.is_none()).then(|| {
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
                self.window_anims.remove(id);
                self.window_size_anims.remove(id);
                self.window_open_anims.remove(id);
                continue;
            }
            let Some(window) = self.window_for(*id).cloned() else {
                continue;
            };
            // Capture the currently-displayed size BEFORE configure/remap (the
            // same pre-remap window as the position capture below) — this is the
            // old slot the window is shown at; the new slot is `rect`.
            let old_size = self.space.element_geometry(&window).map(|g| g.size);
            // Wayland windows ignore the configure x/y; X11 windows are placed
            // at their OUTPUT-LOCAL position so they fall inside the X screen
            // (the Space mapping below keeps plane coords for hit-testing).
            let (cx, cy) = if window.x11_surface().is_some() {
                self.x11_screen_pos(*id, atlas_layout::Point { x: rect.x, y: rect.y })
            } else {
                (rect.x, rect.y)
            };
            // A tiled window is told it's tiled so the client honors the slot
            // size; a float self-sizes (its border is tracked on commit).
            let tiled = !self.active_layout().is_floating(*id);
            let resizing = resizing_now(
                self.drag_resize.is_some(),
                self.resizing.contains(id),
                self.prev_slot_size.get(id).copied(),
                (rect.w, rect.h),
            );
            if resizing {
                self.resizing.insert(*id);
            }
            Self::configure_window(&window, cx, cy, rect.w, rect.h, tiled, resizing);
            // Record the slot assigned THIS sync (unconditionally, so the test
            // below is valid even after animations were toggled off then on).
            // `insert` returns last sync's slot for this window — `None` on its
            // first placement.
            let prev_slot = self.prev_slot_size.insert(*id, (rect.w, rect.h));
            // Tiled window slide (3a) + size scale (3b): glide position from
            // where it's displayed now to the new slot, and scale its content
            // from the old slot size to the new. Floats (drag = direct
            // manipulation) are excluded; a not-yet-mapped window (`None`) just
            // appears at the target.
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
                    // Fire the size scale only when the SLOT actually changed
                    // since last sync (`prev_slot` seen and differs) — a real
                    // resize/reflow. Comparing the live `space` geometry to the
                    // slot instead would misfire forever for an X11 client that
                    // clamps to its own size (Steam), re-bouncing on every focus
                    // change. `from` stays the displayed size (what's on screen).
                    let to = (rect.w, rect.h);
                    if prev_slot.is_some_and(|p| p != to) {
                        if let Some(old_size) = old_size {
                            let from = (old_size.w, old_size.h);
                            if from != to {
                                self.window_size_anims.insert(
                                    *id,
                                    atlas_layout::SizeAnim::new(from, to, now, duration, easing),
                                );
                            }
                        }
                    }
                }
            }
            self.space.map_element(window, (rect.x, rect.y), false);
        }

        // Hidden tabs have no placement: unmap them (and drop any in-flight
        // slide / size scale so neither is applied while hidden). Build the
        // placed-id set once for O(1) membership (was O(windows × placements)).
        let placed_ids: std::collections::HashSet<WindowId> =
            placements.iter().map(|(p, _)| *p).collect();
        for (id, window) in &self.windows {
            if !placed_ids.contains(id) {
                self.space.unmap_elem(window);
                self.window_anims.remove(id);
                self.window_size_anims.remove(id);
                self.window_open_anims.remove(id);
                self.prev_slot_size.remove(id);
            }
        }

        // Strips (gapped tab strips + focus/float borders) were built by
        // `decorate` above, in plane coordinates; the renderer subtracts the
        // viewport.
        self.tab_strips = decoration;

        // Cache decorations for planes shown on NON-active outputs (PERF-03): the
        // DRM render of a divergent monitor then reuses a prebuilt (placed,
        // strips) instead of re-running `decorate` (two layout walks + fresh
        // SolidColorBuffers) every frame. Rebuilt here, so the cached buffers
        // keep stable Ids between actions → no per-frame over-damage. Only the
        // divergent planes are built; the active plane renders from the Space.
        let mut plane_decos: std::collections::HashMap<PlaneId, Decoration> =
            std::collections::HashMap::new();
        for o in &self.outputs {
            if o.attached == self.active || plane_decos.contains_key(&o.attached) {
                continue;
            }
            if let Some(plane) = self.planes.iter().find(|p| p.id == o.attached) {
                let (mut placed, strips) =
                    decorate(&plane.layout, &self.config, self.fullscreen, &self.urgent);
                // The divergent render draws `placed` front-to-back as-is.
                stack_front_to_back(
                    &mut placed,
                    |id| plane.layout.is_floating(id),
                    plane.layout.focused(),
                );
                plane_decos.insert(o.attached, (placed, strips));
            }
        }
        // Configure the Wayland windows of planes shown on NON-active outputs
        // too (BUG-60, TECH-04 step 1). The loop above covers the active plane
        // only. A sibling closing, a rule-mapped window or a gaps reload on the
        // other monitor used to leave its windows at their old size until the
        // pointer crossed over.
        // - X11 windows are covered by `reconfigure_x11_positions`.
        // - The active output wins: a window it placed this sync (gather/summon
        //   can show a window whose home plane the other monitor displays) is
        //   skipped, so the two loops never fight over its size.
        // - Configures are diffed, so this is cheap when nothing changed.
        for (plane_id, (placed, _)) in &plane_decos {
            let Some(plane) = self.planes.iter().find(|p| p.id == *plane_id) else {
                continue;
            };
            for (id, rect) in placed {
                if self.fullscreen == Some(*id) || placed_ids.contains(id) {
                    continue;
                }
                let Some(window) = self.window_for(*id) else {
                    continue;
                };
                if window.x11_surface().is_some() {
                    continue;
                }
                // Drags happen on the active plane only: never resizing here.
                let tiled = !plane.layout.is_floating(*id);
                Self::configure_window(window, rect.x, rect.y, rect.w, rect.h, tiled, false);
            }
        }
        self.plane_decorations = plane_decos;

        // Cache per-output global rects (PERF-11): the per-motion pointer path
        // reads these instead of re-locking every Output's mode/transform/scale
        // mutex on each event. Rebuilt here — sync_layout runs after every
        // output add/remove and config-apply, the events that move these rects.
        let output_rects: Vec<Rectangle<i32, Logical>> =
            (0..self.outputs.len()).map(|i| self.output_global_rect(i)).collect();
        self.output_rects_cache = output_rects;

        if !self.outputs.is_empty() {
            if let (Some(os), Some(vp)) = (self.active_output_state(), self.viewport()) {
                let output = os.output.clone();
                let pan = vp.pan_point();
                self.space.map_output(&output, (pan.x, pan.y));
            }
        }

        // Floats stack above the sheet (focused window is raised later
        // by update_focus, which keeps a focused tiled window above
        // unfocused floats only if it was raised last — so raise floats
        // first, then let update_focus put the focused window on top).
        // Reuse the `placements` already computed by `decorate` above rather
        // than a second full `layout_geometry()` tree walk + Vec alloc — the
        // active layout is unmutated in between, and only the ids matter here
        // (the gap-inset rects carry the same id set + order). (PERF-05.)
        for (id, _) in &placements {
            if self.active_layout().is_floating(*id) {
                if let Some(window) = self.window_for(*id).cloned() {
                    self.space.raise_element(&window, false);
                }
            }
        }

        // Headless guard: if the last camera was just torn down there is nothing
        // to position or focus on-screen.  All output-independent work above
        // (window placements, tab strips, float z-order) has already run;
        // skip only the camera-dependent tail (active_output_state / viewport
        // return None when outputs is empty).
        if self.outputs.is_empty() {
            return;
        }

        // Fullscreen: size the window to its HOME output (whichever output
        // shows its plane) and keep it OUT of the Space — the per-output
        // render draws it directly, screen-space + full-output, above the bar
        // (`fullscreen_for_plane` / `winit::fullscreen_elements`). This is
        // independent of the active output, so a fullscreen window stays
        // fullscreen on its own monitor when the pointer roams to another
        // (the old override only fired while its plane was active, so it
        // reverted to its tiled slot on the other screen). Size to the full
        // output mode (NOT the usable rect): a fullscreen surface covers the
        // bar's exclusive zone too.
        if let Some(fs) = self.fullscreen {
            if let Some(window) = self.window_for(fs).cloned() {
                let fs_plane = self.window_plane.get(&fs).copied();
                // Size to the full mode of the output that SHOWS this plane
                // (its home), not the active output — so a fullscreen window on
                // a non-active monitor is still sized to cover that monitor.
                // Size AND position from the output that SHOWS this plane (its
                // home), not the active output. When the window's plane is the
                // active one, the home IS the active output (byte-identical to
                // before). When it's on a NON-active plane (Phase 3d), use the
                // output showing it — so it's sized to and configured at THAT
                // monitor's viewport origin, not the active one's.
                let home = if fs_plane == Some(self.active) {
                    self.output_by_id(self.active_output)
                } else {
                    self.outputs
                        .iter()
                        .find(|o| Some(o.attached) == fs_plane)
                        .or_else(|| self.output_by_id(self.active_output))
                };
                let home_geo = home.and_then(|o| {
                    o.output.current_mode().map(|m| ((m.size.w, m.size.h), o.viewport.pan_point()))
                });
                if let Some(((w, h), _vp)) = home_geo {
                    // Fullscreen renders screen-space at the output origin
                    // (`fullscreen_elements`), so configure the X11 window at the
                    // X-screen origin — that places its pointer mapping correctly.
                    // The Wayland arm uses only the size. Not tiled: the
                    // fullscreen window carries the Fullscreen state instead.
                    Self::configure_window(&window, 0, 0, w, h, false, false);
                }
                // On the active plane, map it at the viewport origin at full
                // size so POINTER hit-testing (surface_under, via the Space)
                // covers the whole output. The window is RENDERED by the
                // dedicated per-output fullscreen path (`fullscreen_elements`),
                // not the Space — the active output uses that path, never
                // `output_elements`, so this Space entry is input-only and
                // never double-draws. On a non-active plane the main unmap pass
                // above already removed it (it isn't in the active placements);
                // the pointer can't be over it without making it active.
                if fs_plane == Some(self.active) {
                    if let Some(vp) = self.viewport() {
                        let pan = vp.pan_point();
                        self.space.map_element(window.clone(), (pan.x, pan.y), false);
                        self.space.raise_element(&window, false);
                    }
                }
            }
        }

        self.update_focus();

        // Keep the fullscreen window topmost in the Space for pointer
        // hit-testing even if keyboard focus moved to a window beneath it
        // (it's drawn on top by `fullscreen_elements`). Active plane only.
        if let Some(fs) =
            self.fullscreen.filter(|fs| self.window_plane.get(fs) == Some(&self.active))
        {
            if let Some(window) = self.window_for(fs).cloned() {
                self.space.raise_element(&window, false);
            }
        }

        // Every focus change funnels through here — diff against the last
        // emitted value so subscribers see one event per actual change.
        // Suppressed while locked: keyboard focus is pinned to the lock surface
        // (update_focus early-returns), so emitting a Focus for a normal window
        // that mapped during the lock would misreport focus to subscribers
        // (waybar / atlasctl subscribe). unlock() clears `locked` before its own
        // sync_layout, so the correct post-unlock focus is emitted then. (BUG-14.)
        if !self.locked {
            let focus_now = self.active_layout().focused();
            if self.ipc.last_focus != Some(focus_now) {
                if let Some(Some(old)) = self.ipc.last_focus {
                    self.prev_focus = Some(old);
                }
                if let Some(f) = focus_now {
                    crate::labels::touch_recent(&mut self.recent, f);
                }
                self.ipc.last_focus = Some(focus_now);
                self.ipc.emit(&atlas_ipc::Event::Focus { id: focus_now.map(|w| w.raw()) });
            }
        }

        // Same diff pattern for the per-output plane mapping: every path that
        // re-points an output (plane switch, hotplug add/restore/removal) ends
        // in sync_layout, so a per-monitor bar hears about every change — not
        // just switch_plane's. (close_active_plane re-points non-active
        // outputs AFTER its inner sync and calls this again itself.) (QS-06.)
        self.emit_output_plane_changes();

        // Refresh X11 window positions; panning/zooming changes on-screen coords
        // without a layout change, so a final pass here keeps them current.
        self.reconfigure_x11_positions();

        // Layout / decoration / focus changed — render once (commit-driven).
        self.schedule_render();
    }

    /// Swap in a new config at runtime: binds take effect immediately
    /// (next keypress reads the table), xkb/repeat re-apply to the
    /// keyboard, pointer accel re-applies to tracked DRM input devices,
    /// colors re-sync.
    pub fn apply_config(&mut self, new: crate::config::Config) {
        let input_changed = new.xkb_layout != self.config.xkb_layout
            || new.xkb_variant != self.config.xkb_variant
            || new.xkb_options != self.config.xkb_options;
        let repeat_changed = new.repeat_delay != self.config.repeat_delay
            || new.repeat_rate != self.config.repeat_rate;
        let pointer_changed =
            new.mouse != self.config.mouse || new.touchpad != self.config.touchpad;
        // Clone the strings into locals before moving new into self.config,
        // so the XkbConfig borrows don't fight the &mut self argument.
        let layout = new.xkb_layout.clone();
        let variant = new.xkb_variant.clone();
        let options = new.xkb_options.clone();
        let repeat_delay = new.repeat_delay;
        let repeat_rate = new.repeat_rate;
        let trace_was = self.config.debug_trace;
        let font_changed = new.font != self.config.font;
        self.config = new;
        // Reload the label font only when its configured path changed.
        if font_changed {
            let path =
                (!self.config.font.is_empty()).then(|| std::path::PathBuf::from(&self.config.font));
            self.font = crate::text::FontRenderer::load(path.as_deref());
        }
        // The minimum row/column size (`layout { min-size }`, BUG-46) applies
        // to every plane and a live gather; it takes effect at the next resize.
        let min_size = self.config.min_size;
        for p in &mut self.planes {
            p.layout.set_min_size(min_size);
        }
        if let Some(g) = self.gather.as_mut() {
            g.layout.set_min_size(min_size);
        }
        // Re-seed plane 1's config anchors (additive; see anchors.rs).
        // Clone out first so the &self.config borrow doesn't fight the
        // &mut self.planes borrow.
        let cfg_anchors = self.config.anchors.clone();
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == PlaneId(0)) {
            crate::anchors::seed_config_anchors(&mut p.anchors, &cfg_anchors);
        }
        if self.config.debug_trace != trace_was {
            if self.config.debug_trace {
                self.trace.enable();
            } else {
                self.trace.disable();
            }
        }
        self.trace.log("config reloaded");
        self.ipc.emit(&atlas_ipc::Event::Config { change: "reloaded".into(), message: None });
        if self.active_submap.is_some() {
            self.trace.log("submap exit (config reload)");
            self.ipc.emit(&atlas_ipc::Event::Submap { state: "exit".into(), name: None });
        }
        self.set_active_submap(None);
        let keyboard = self.seat.get_keyboard().unwrap();
        if input_changed {
            let xkb = smithay::input::keyboard::XkbConfig {
                layout: &layout,
                variant: &variant,
                options: if options.is_empty() { None } else { Some(options) },
                ..Default::default()
            };
            if let Err(e) = keyboard.set_xkb_config(self, xkb) {
                tracing::error!("failed to apply xkb config: {e}");
            }
            // The physical-key bind table follows the layout (FUNC-07).
            self.key_table = crate::config::KeyTable::for_config(&self.config);
        }
        if repeat_changed {
            keyboard.change_repeat_info(repeat_delay, repeat_rate);
        }
        if pointer_changed {
            let (mouse_cfg, touchpad_cfg) = (self.config.mouse, self.config.touchpad);
            if let Some(crate::backend::Backend::Drm(drm)) = self.backend.as_mut() {
                for (device, kind) in drm.pointers.iter_mut() {
                    let cfg = match kind {
                        crate::backend::drm::PointerKind::Mouse => mouse_cfg,
                        crate::backend::drm::PointerKind::Touchpad => touchpad_cfg,
                    };
                    crate::backend::drm::apply_pointer_config(device, &cfg);
                }
            }
        }
        self.apply_output_config();
        self.sync_layout();
        tracing::info!("config reloaded");
    }

    /// 1 Hz poll: reload the config when the file's mtime changes.
    /// A broken *or unreadable* file keeps the last good config (and logs why).
    pub fn maybe_reload_config(&mut self) {
        self.expire_banner();
        let path = crate::config::Config::path();
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if mtime == self.config_mtime {
            return;
        }
        self.config_mtime = mtime;
        match std::fs::read_to_string(&path) {
            // Any read failure keeps the last-good config rather than flashing
            // defaults for a tick. The dominant trigger is a transient ENOENT
            // during an editor's write-temp-then-rename save; EACCES/EIO or a
            // genuine delete land here too. A user who wants defaults truncates
            // the file to empty (which reads fine and parses to defaults), so
            // there's no behaviour worth the extra "missing => defaults" branch.
            // Logged only (no banner): the transient rename case is routine.
            Err(e) => {
                tracing::error!("config unreadable, keeping the previous one: {e}");
                self.trace.log(&format!("config unreadable, kept last-good: {e}"));
            }
            Ok(text) => match crate::config::Config::parse(&text)
                .and_then(|cfg| cfg.check_xkb().map(|()| cfg))
            {
                Ok(cfg) => {
                    if self.banner.as_ref().is_some_and(|b| b.kind == BannerKind::ConfigError) {
                        self.banner = None;
                        self.schedule_render();
                    }
                    self.apply_config(cfg);
                }
                Err(e) => self.config_failed(format!("{e} (keeping the previous config)")),
            },
        }
    }

    /// Report a config error everywhere the user might look (FUNC-02): the
    /// log, the action trace, an IPC `config`/`error` event (for the bar) and
    /// a banner on screen for `BANNER_SECS`.
    pub fn config_failed(&mut self, message: String) {
        tracing::error!("config error: {message}");
        self.trace.log(&format!("config error: {message}"));
        self.ipc.emit(&atlas_ipc::Event::Config {
            change: "error".into(),
            message: Some(message.clone()),
        });
        self.show_banner(banner_text(&message), BannerKind::ConfigError);
    }

    /// Put `line` on screen for `BANNER_SECS`, replacing any banner.
    fn show_banner(&mut self, line: String, kind: BannerKind) {
        let until = self.start_time.elapsed() + std::time::Duration::from_secs(BANNER_SECS);
        self.banner = Some(Banner { line, until, kind });
        self.schedule_render();
    }

    /// Drop the banner once it has expired (called from the 1 Hz tick;
    /// rendering is on-demand, so the clear needs its own repaint).
    fn expire_banner(&mut self) {
        let now = self.start_time.elapsed();
        if self.banner.as_ref().is_some_and(|b| now >= b.until) {
            self.banner = None;
            self.schedule_render();
        }
    }

    /// The banner as a screen-space badge for one output, or `None` when
    /// there is nothing to show (or the session is locked). Centred at the
    /// top of the usable area. `logical_w` / `usable_y` are logical px; the
    /// badge position is physical.
    pub fn banner_badge(
        &mut self,
        logical_w: i32,
        usable_y: i32,
        scale: i32,
    ) -> Option<crate::render::LabelBadge> {
        if self.locked {
            return None;
        }
        let banner = self.banner.as_ref()?;
        let bg = match banner.kind {
            BannerKind::ConfigError => [160, 24, 24, 235],
            BannerKind::QuitCancelled => [150, 95, 0, 235],
        };
        let px = (self.config.label_size as u32).clamp(12, 20);
        let (buf, w, _) = self.font.render_label(&banner.line, px, [255, 255, 255, 255], bg);
        let x = ((logical_w * scale - w) / 2).max(0);
        let y = (usable_y + 8) * scale;
        Some((buf, (x, y).into()))
    }

    /// What the on-screen panels depend on; a change means a repaint.
    pub fn overlay_signature(&self) -> (Option<String>, Option<crate::input::PromptVerb>, bool) {
        (self.active_submap.clone(), self.key_prompt, self.help)
    }

    /// Enter (`Some`) or leave (`None`) a submap. Help is hidden on every
    /// switch: it shows only once asked for in the submap at hand.
    pub fn set_active_submap(&mut self, name: Option<String>) {
        self.active_submap = name;
        self.help = false;
    }

    /// The panel to show on the active output, and whether it is centred
    /// (else bottom-centred): the recent-windows list, a waiting prompt
    /// verb's hint, or, when help is toggled on, the active submap's keys
    /// or (at root) the cheatsheet.
    fn current_panel(&self) -> Option<(crate::overlay::Panel, bool)> {
        if let Some(p) = self.recent_panel() {
            return Some((p, true));
        }
        if let Some(verb) = self.key_prompt {
            return Some((crate::overlay::prompt_panel(verb), false));
        }
        if !self.help {
            return None;
        }
        match self.active_submap.as_deref() {
            Some(name) => self
                .config
                .submap(name)
                .map(|s| (crate::overlay::submap_panel(name, &s.binds), false)),
            None => Some((crate::overlay::cheatsheet_panel(&self.config, self.is_session()), true)),
        }
    }

    /// Every on-screen text badge for one output (FUNC-02/08):
    /// - the banner (config error, cancelled quit), on every output;
    /// - on the `active` output only, the current panel (`current_panel`) as
    ///   one box.
    ///
    /// Nothing while locked. Sizes are logical; positions are physical.
    pub fn overlay_badges(
        &mut self,
        logical: (i32, i32),
        usable_y: i32,
        scale: i32,
        active: bool,
    ) -> Vec<crate::render::LabelBadge> {
        let mut out: Vec<crate::render::LabelBadge> =
            self.banner_badge(logical.0, usable_y, scale).into_iter().collect();
        if self.locked || !active {
            return out;
        }
        let Some((panel, centred)) = self.current_panel() else {
            return out;
        };
        let colors = crate::overlay::panel_colors(
            crate::render::rgba_u8(self.config.label_fg),
            crate::render::rgba_u8(self.config.label_bg),
        );
        let (screen_w, screen_h) = (logical.0 * scale, logical.1 * scale);
        let margin = 24 * scale;
        // A big bind table shrinks its font to fit the screen width.
        let max_px = (self.config.label_size as u32).clamp(12, 20);
        let room = (screen_w - 2 * margin, screen_h - 2 * margin);
        let (layout, px, line_h) = self.font.fit_panel(&panel, max_px, room);
        let items =
            layout.items.into_iter().map(|(text, pos, ink)| (text, pos, colors.ink(ink))).collect();
        let (w, h) = layout.size;
        let buf = self.font.render_panel(items, (w, h), px, colors.bg, line_h / 2);
        let x = ((screen_w - w) / 2).max(0);
        let y = if centred { ((screen_h - h) / 2).max(0) } else { (screen_h - h - margin).max(0) };
        out.push((buf, (x, y).into()));
        out
    }

    /// 1 Hz tick: drop idle-inhibitor surfaces whose owning client has died.
    /// smithay only removes an inhibitor on its explicit `destroy` request — it
    /// runs no handler when the client disconnects or crashes — so a dead
    /// `WlSurface` would otherwise linger in `idle_inhibitors` forever. A single
    /// stale entry keeps the set non-empty, which (a) makes `maybe_autolock`
    /// refresh the idle clock every tick so the security auto-lock never fires,
    /// and (b) pins `idle_notifier` inhibited so ext-idle-notify clients
    /// (swayidle/hypridle) stop firing too. Pruning here lets both recover once
    /// the owner dies. (2026-07-15 review, BUG-12.)
    pub fn prune_dead_idle_inhibitors(&mut self) {
        let before = self.idle_inhibitors.len();
        self.idle_inhibitors.retain(|s| s.is_alive());
        if self.idle_inhibitors.len() != before {
            self.idle_notifier.set_is_inhibited(!self.idle_inhibitors.is_empty());
        }
    }

    /// 1 Hz tick: spawn the configured idle command (`idle { command }`) after
    /// `idle { timeout }` seconds with no input. A held idle inhibitor (a
    /// playing video/game) keeps the clock fresh so the full timeout applies
    /// again once it ends. The fire decision is `crate::autolock::should_autolock`.
    pub fn maybe_autolock(&mut self) {
        // A held inhibitor pauses the countdown by keeping the clock fresh —
        // so when the video ends you get the full timeout again, rather than
        // locking the instant it stops.
        if !self.idle_inhibitors.is_empty() {
            self.last_activity = std::time::Instant::now();
            self.autolock_fired = false;
            return;
        }
        let cmd = self.config.idle_command.trim().to_string();
        let elapsed = self.last_activity.elapsed().as_secs();
        if crate::autolock::should_autolock(
            elapsed,
            self.config.idle_timeout,
            self.locked,
            self.autolock_fired,
            cmd.is_empty(),
        ) {
            let child = crate::input::spawn_command(
                &["sh".into(), "-c".into(), cmd],
                self.xdisplay.as_deref(),
            );
            self.adopt_child(child);
            self.autolock_fired = true;
            self.trace.log("auto-lock fired");
        }
    }

    /// 1 Hz tick: cancel a pending (never-acknowledged) session lock whose
    /// client died before the `locked` event went out. smithay invokes no
    /// handler for a pre-locked destroy or disconnect, so without this the
    /// session would stay `locked = true` forever with no client able to send
    /// unlock_and_destroy (black screen; only a VT switch escapes). The lock
    /// never took effect from the protocol's point of view, so the full unlock
    /// restoration applies. A locker dying AFTER the ack is the opposite case:
    /// the session must stay locked (`pending_lock_ack` is `None` by then, so
    /// this never fires there).
    pub fn maybe_cancel_dead_lock(&mut self) {
        if crate::handlers::session_lock::locker_is_dead(&self.pending_lock_ack) {
            // Only a FRESH lock (never confirmed) is cancelled. A replacement for a
            // crashed locker took over an already-confirmed lock: if it dies too,
            // stay locked (else `lock` + exit would unlock — SEC-07) and just drop
            // the dead entry so the next locker is again classed a replacement.
            let cancel = self
                .pending_lock_ack
                .as_ref()
                .is_some_and(|p| p.decision.cancel_if_locker_dies_before_ack());
            if !cancel {
                tracing::warn!(
                    "replacement session-lock client died before its ack — staying locked"
                );
                self.trace.log("replacement locker died before ack (session stays locked)");
                self.pending_lock_ack = None;
                return;
            }
            tracing::warn!(
                "session-lock client died before the lock was acknowledged — cancelling"
            );
            self.trace.log("lock cancelled (locker died before ack)");
            // Dropping the pending entry inside unlock() sends `finished` to
            // the dead resource — a harmless no-op.
            smithay::wayland::session_lock::SessionLockHandler::unlock(self);
        }
    }

    /// Record the active plane's current viewport center as anchor `name`
    /// (overwriting any existing). Dismisses scratchpads first so it
    /// captures the real plane.
    pub fn anchor_set(&mut self, name: String) {
        self.dismiss_scratchpads();
        let point = {
            let Some(vp) = self.viewport() else {
                return;
            };
            vp.viewport_center()
        };
        let plane = self.active;
        if let Some(p) = self.planes.iter_mut().find(|p| p.id == plane) {
            p.anchors.insert(name.clone(), point);
        }
        if self.trace.is_enabled() {
            self.trace
                .log(&format!("anchor set {name} ({},{}) on plane {}", point.x, point.y, plane.0));
        }
        self.ipc.emit(&atlas_ipc::Event::Anchor {
            plane: plane.0,
            name,
            x: point.x,
            y: point.y,
            change: "set".into(),
        });
    }

    /// Center the active plane's viewport on anchor `name`. No-op (logged)
    /// if the name is unknown on this plane. Stays on the plane.
    pub fn anchor_jump(&mut self, name: String) {
        self.dismiss_scratchpads();
        let plane = self.active;
        let point =
            self.planes.iter().find(|p| p.id == plane).and_then(|p| p.anchors.get(&name).copied());
        match point {
            Some(pt) => {
                if let Some(vp) = self.viewport_mut() {
                    vp.center_on(pt);
                }
                if self.trace.is_enabled() {
                    self.trace.log(&format!("anchor jump {name} -> ({},{})", pt.x, pt.y));
                }
                self.sync_layout();
            }
            None => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("anchor jump {name} -> unknown"));
                }
            }
        }
    }

    /// Drop anchor `name` from the active plane. Emits `cleared` (with the
    /// point it had) only if it existed.
    pub fn anchor_clear(&mut self, name: String) {
        self.dismiss_scratchpads();
        let plane = self.active;
        let removed =
            self.planes.iter_mut().find(|p| p.id == plane).and_then(|p| p.anchors.remove(&name));
        if let Some(pt) = removed {
            if self.trace.is_enabled() {
                self.trace.log(&format!("anchor clear {name}"));
            }
            self.ipc.emit(&atlas_ipc::Event::Anchor {
                plane: plane.0,
                name,
                x: pt.x,
                y: pt.y,
                change: "cleared".into(),
            });
        } else if self.trace.is_enabled() {
            // Absent: logged no-op (no event), mirroring anchor_jump's miss.
            self.trace.log(&format!("anchor clear {name} -> not found"));
        }
    }

    /// The `(pan, zoom)` to start a jump-out-of-overview glide from, so the
    /// target plane appears to zoom up out of its overview cell instead of from
    /// the persisted zoom. Active output's grid; `None` if the plane has no cell
    /// (shouldn't happen while in overview).
    fn overview_glide_start(&self, plane: PlaneId) -> Option<(atlas_layout::Point, f32)> {
        let idx = self.index_of_output(self.active_output).unwrap_or(0);
        let out = self.output_size(idx);
        let planes: Vec<_> = self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
        let grid =
            crate::overview::overview_grid(&planes, atlas_layout::Size { w: out.w, h: out.h });
        let cell = grid.iter().find(|c| c.plane == plane)?;
        let off = self.outputs.get(idx).map(|o| o.usable.loc).unwrap_or_default();
        Some(crate::overview::overview_start_view(cell, atlas_layout::Point { x: off.x, y: off.y }))
    }

    /// Go to a window by id: leave overview/scratchpads, make its home plane
    /// active, focus it, and center the viewport on it. The shared "jump to
    /// this window" primitive (marks now, label overlay later). Unknown id →
    /// no-op.
    pub fn focus_window(&mut self, id: WindowId) {
        let Some(&plane) = self.window_plane.get(&id) else {
            return;
        };
        if self.trace.is_enabled() {
            self.trace.log(&format!("window-focus-id {}", id.raw()));
        }
        // Capture the view the glide eases FROM, BEFORE moving it, so the jump
        // GLIDES instead of snapping (the capture→apply→animate pattern of the
        // zoom verbs). Jumping OUT of the overview should appear to zoom up out
        // of the cell the window sat in, so seed the start from that plane's
        // overview cell; otherwise (normal view / fit) ease from the
        // currently-displayed view. Either way the glide ends at the
        // reset-zoom, centred-on-target view set below.
        let now = self.start_time.elapsed();
        let (old_pan, old_zoom) =
            self.overview.then(|| self.overview_glide_start(plane)).flatten().unwrap_or_else(
                || {
                    self.viewport()
                        .map(|v| (v.animated_pan(now), v.animated_zoom(now)))
                        .unwrap_or((atlas_layout::Point { x: 0, y: 0 }, 1.0_f32))
                },
            );
        if self.overview {
            self.overview_set(false);
        }
        self.dismiss_scratchpads();
        if self.active != plane {
            self.switch_plane(plane);
        }
        self.active_plane_layout_mut().set_focus(id);
        // "Go to this window" should land at normal working zoom centred on it —
        // not stuck zoomed-out from overview/fit. Reset zoom, then centre; the
        // glide below eases from the captured (zoomed-out) view into it.
        if let Some(vp) = self.viewport_mut() {
            vp.zoom_reset();
        }
        if let Some(rect) = self.active_plane_layout().rect_of(id) {
            let center = atlas_layout::Point { x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 };
            if let Some(vp) = self.viewport_mut() {
                vp.center_on(center);
            }
        }
        self.animate_view_from(old_pan, old_zoom, now);
        self.sync_layout();
    }

    /// Record the focused window under `name` (scope by name case: lowercase =
    /// local/per-plane, UPPERCASE = global). Overwrites. No-op (logged) with
    /// nothing focused.
    pub fn mark_set(&mut self, name: String) {
        let Some(id) = self.active_layout().focused() else {
            if self.trace.is_enabled() {
                self.trace.log(&format!("mark set {name} -> no focus"));
            }
            return;
        };
        let global = crate::marks::mark_is_global(&name);
        let scope = if global { "global" } else { "local" };
        if global {
            self.global_marks.insert(name.clone(), id);
        } else {
            let plane = self.active;
            if let Some(p) = self.planes.iter_mut().find(|p| p.id == plane) {
                p.marks.insert(name.clone(), id);
            }
        }
        if self.trace.is_enabled() {
            self.trace.log(&format!("mark set {scope} {name} -> {}", id.raw()));
        }
        self.ipc.emit(&atlas_ipc::Event::Mark { scope: scope.into(), name, change: "set".into() });
    }

    /// Jump to mark `name` in its scope's table. Missing/stale → logged no-op.
    pub fn mark_jump(&mut self, name: String) {
        let global = crate::marks::mark_is_global(&name);
        let scope = if global { "global" } else { "local" };
        let id = if global {
            self.global_marks.get(&name).copied()
        } else {
            let plane = self.active;
            self.planes.iter().find(|p| p.id == plane).and_then(|p| p.marks.get(&name).copied())
        };
        match id {
            Some(id) if self.window_for(id).is_some() => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("mark jump {scope} {name} -> {}", id.raw()));
                }
                self.focus_window(id);
            }
            _ => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("mark jump {scope} {name} -> miss"));
                }
            }
        }
    }

    /// Drop mark `name` from its scope's table. Emits `cleared` only if present.
    pub fn mark_clear(&mut self, name: String) {
        let global = crate::marks::mark_is_global(&name);
        let scope = if global { "global" } else { "local" };
        let removed = if global {
            self.global_marks.remove(&name).is_some()
        } else {
            let plane = self.active;
            self.planes
                .iter_mut()
                .find(|p| p.id == plane)
                .and_then(|p| p.marks.remove(&name))
                .is_some()
        };
        if removed {
            if self.trace.is_enabled() {
                self.trace.log(&format!("mark clear {scope} {name}"));
            }
            self.ipc.emit(&atlas_ipc::Event::Mark {
                scope: scope.into(),
                name,
                change: "cleared".into(),
            });
        } else if self.trace.is_enabled() {
            self.trace.log(&format!("mark clear {scope} {name} -> not found"));
        }
    }

    /// Non-blocking reap of children that already exited, so closed terminals
    /// don't linger as zombies. Runs both on `adopt_child` and on the 1 Hz tick
    /// — a child that exits while nothing new is being spawned would otherwise
    /// sit as a zombie until the next spawn (or shutdown).
    pub fn reap_children(&mut self) {
        reap_exited(&mut self.children);
    }

    /// Remember a spawned child, reaping any that already exited first.
    pub fn adopt_child(&mut self, child: Option<std::process::Child>) {
        self.reap_children();
        self.children.extend(child);
    }

    /// The `quit` action: ask every window to close, and end the session
    /// once they all have, so applications can save their state first. If
    /// some are still open after [`QUIT_GRACE`] (an app asking whether to
    /// save), the quit is cancelled and a banner names them. Quitting again
    /// while waiting, or while that banner shows, ends the session at once.
    pub fn quit(&mut self) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        const POLL: std::time::Duration = std::time::Duration::from_millis(100);

        let cancelled_showing =
            self.banner.as_ref().is_some_and(|b| b.kind == BannerKind::QuitCancelled);
        if self.quit_deadline.is_some() || cancelled_showing || self.windows.is_empty() {
            self.shutdown();
            return;
        }
        self.close_all_windows();
        let deadline = std::time::Instant::now() + QUIT_GRACE;
        self.quit_deadline = Some(deadline);
        tracing::info!(windows = self.windows.len(), "quit: waiting for the windows to close");
        let timer =
            self.loop_handle.insert_source(Timer::from_duration(POLL), move |_, _, state| {
                match quit_step(state.windows.len(), std::time::Instant::now(), deadline) {
                    QuitStep::Wait => TimeoutAction::ToDuration(POLL),
                    QuitStep::End => {
                        state.shutdown();
                        TimeoutAction::Drop
                    }
                    QuitStep::Cancel => {
                        state.cancel_quit();
                        TimeoutAction::Drop
                    }
                }
            });
        if timer.is_err() {
            self.shutdown();
        }
    }

    /// Give up a quit whose windows didn't all close: stay in the session and
    /// say which apps are still open.
    fn cancel_quit(&mut self) {
        self.quit_deadline = None;
        let apps: Vec<String> =
            self.windows.iter().filter_map(|(_, w)| crate::ipc::toplevel_meta(w).1).collect();
        let line = quit_cancelled_line(&apps);
        tracing::warn!("{line}");
        self.trace.log(&line);
        self.show_banner(line, BannerKind::QuitCancelled);
    }

    /// Ask every window to close (xdg `close`, X11 `WM_DELETE_WINDOW`).
    fn close_all_windows(&mut self) {
        for (_, window) in &self.windows {
            match window.underlying_surface() {
                smithay::desktop::WindowSurface::Wayland(toplevel) => toplevel.send_close(),
                smithay::desktop::WindowSurface::X11(x11) => {
                    let _ = x11.close();
                }
            }
        }
        let _ = self.display_handle.flush_clients();
    }

    /// End the session now: ask every window to close, stop the processes we
    /// spawned (SIGTERM, then SIGKILL after [`CHILD_GRACE`]), and stop the
    /// event loop. Without this, spawned terminals outlive the compositor and
    /// spam connection errors against the dead socket. The `quit` action
    /// first gives the windows time to close (`quit`); fatal paths come here
    /// directly.
    pub fn shutdown(&mut self) {
        self.close_all_windows();
        stop_children(std::mem::take(&mut self.children), CHILD_GRACE);
        if let Some(path) = self.ipc.path.take() {
            let _ = std::fs::remove_file(path);
        }
        self.loop_signal.stop();
    }

    fn update_focus(&mut self) {
        // While locked, keyboard focus stays pinned to the lock surface (set
        // directly by session_lock's lock()/new_surface()). A sync_layout that
        // fires while locked — a client mapping a new toplevel or layer surface,
        // or a 1 Hz config reload — must NOT move focus onto a normal window, or
        // the unlock password would be delivered to it. unlock() clears `locked`
        // before its own sync_layout, so focus is restored on unlock. (BUG-01:
        // session-lock keyboard-focus escape.)
        if self.locked {
            return;
        }
        let focused = self.active_layout().focused().and_then(|id| self.window_for(id).cloned());

        // Iterate the Space's windows directly (no clone-collect): the borrow
        // ends with this loop, before the `raise_element` below, and
        // `set_activated` takes `&self` — so the old per-sync Vec + Arc-clone of
        // every mapped window is unnecessary (PERF-08).
        for window in self.space.elements() {
            let active = focused.as_ref() == Some(window);
            // `set_activated` is surface-kind-aware: the xdg arm only stages a
            // pending state (needs the configure below), the X11 arm already
            // committed the activation to the X server. So only the Wayland
            // kind needs the follow-up configure — an X11 window's `toplevel()`
            // is None.
            if window.set_activated(active) {
                if let Some(toplevel) = window.toplevel() {
                    Self::configure_if_mapped(toplevel);
                }
            }
        }
        if let Some(window) = &focused {
            self.space.raise_element(window, true);
            // Also raise it in the X server's stacking order so X11 clients
            // (and any X-side stacking assumptions) agree with what we render
            // on top. Best-effort: no-op for Wayland windows / before XWayland.
            if let Some(x11) = window.x11_surface() {
                if let Some(xwm) = self.xwm.as_mut() {
                    let _ = xwm.raise_window(x11);
                }
            }
        }

        let keyboard = self.seat.get_keyboard().unwrap();
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        // Focus the window as a `KeyboardFocusTarget`, dispatching on its
        // surface kind: an X11 window is focused as an `X11Surface` so smithay
        // sets the X11 input focus / sends WM_TAKE_FOCUS per the ICCCM input
        // model (a globally-active game like PoE2 gets keys only this way); a
        // Wayland window focuses via its wl_surface exactly as before.
        let mut target = focused.as_ref().and_then(crate::focus::KeyboardFocusTarget::for_window);
        // An exclusive layer surface (a launcher like fuzzel) keeps the
        // keyboard while it is up: the protocol requires it, and the
        // launcher only takes it back on its next commit, which may never
        // come if it gets no keys. It outranks a clicked on-demand surface.
        let exclusives = crate::handlers::layer_shell::exclusive_surfaces(
            self.outputs.iter().map(|o| &o.output),
            self.locked,
        );
        let holding = keyboard.current_focus().and_then(|t| t.wl_surface().map(|c| c.into_owned()));
        if let Some(surface) =
            crate::handlers::layer_shell::exclusive_holder(holding.as_ref(), &exclusives)
        {
            target = Some(surface.clone().into());
            self.layer_focus = None;
        } else if let Some(layer) = self.layer_focus.take() {
            // A layer surface a click gave the keyboard (on-demand) keeps it
            // until it goes away or the window focus moves.
            let up =
                layer.surface.is_alive() && crate::handlers::layer_shell::is_mapped(&layer.surface);
            let focus_now = self.active_layout().focused();
            if crate::handlers::layer_shell::layer_keeps_keyboard(
                up,
                layer.focus_at_click,
                focus_now,
            ) {
                target = Some(layer.surface.clone().into());
                self.layer_focus = Some(layer);
            }
        }
        // Keep the focused wl_surface for the escape-hatch check below.
        let focused_surface = target.as_ref().and_then(|t| t.wl_surface().map(|c| c.into_owned()));
        keyboard.set_focus(self, target, serial);

        // Escape hatch: a focus change off the constrained surface frees the
        // pointer (the keyboard is never locked, so any focus keybind works).
        if let Some(s) = self.constrained_pointer_surface.clone() {
            if focused_surface.as_ref() != Some(&s) {
                self.deactivate_pointer_constraint();
            }
        }
    }
}

/// The active jump-to-window label overlay: the entries the render path badges
/// and the input path matches a press against.
pub struct LabelMode {
    pub entries: Vec<crate::labels::LabelEntry>,
    /// Recent-windows mode (`window-jump-recent`): also list every labelled
    /// window in a panel, since most of them aren't on screen.
    pub list: bool,
}

/// Axis-aligned rectangle overlap (touching edges don't count as overlap).
fn rects_intersect(a: atlas_layout::Rect, b: atlas_layout::Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// How long `quit` waits for the windows to close before giving up.
const QUIT_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// How long `shutdown` gives the processes we spawned to exit after SIGTERM.
const CHILD_GRACE: std::time::Duration = std::time::Duration::from_secs(1);

/// Whether a window carries the xdg `Resizing` state in this sync: a resize
/// drag is on (`drag`), and it changed the window's slot size since the last
/// sync (`prev_slot` → `slot`), now or earlier in the drag (`already`). A
/// window the drag doesn't resize (a column beside the dragged seam) is left
/// alone, and so is one placed mid-drag (no previous slot).
fn resizing_now(
    drag: bool,
    already: bool,
    prev_slot: Option<(i32, i32)>,
    slot: (i32, i32),
) -> bool {
    drag && (already || prev_slot.is_some_and(|prev| prev != slot))
}

/// Where a waiting `quit` stands.
#[derive(Debug, PartialEq, Eq)]
enum QuitStep {
    /// Windows are still closing and the grace period isn't over.
    Wait,
    /// Every window closed: end the session.
    End,
    /// The grace period is over with windows still open: stay.
    Cancel,
}

/// Where a `quit` waiting since its close requests stands.
fn quit_step(
    windows_left: usize,
    now: std::time::Instant,
    deadline: std::time::Instant,
) -> QuitStep {
    if windows_left == 0 {
        QuitStep::End
    } else if now >= deadline {
        QuitStep::Cancel
    } else {
        QuitStep::Wait
    }
}

/// Stop the processes we spawned: SIGTERM, up to `grace` to exit, then
/// SIGKILL. Every child is reaped. A child that already exited is a zombie
/// until reaped, so its pid can't have been reused when we signal it.
fn stop_children(mut children: Vec<std::process::Child>, grace: std::time::Duration) {
    for child in &children {
        if let Ok(pid) = i32::try_from(child.id()) {
            // SAFETY: kill only sends a signal, to a pid we spawned and have
            // not reaped.
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }
    let deadline = std::time::Instant::now() + grace;
    loop {
        reap_exited(&mut children);
        if children.is_empty() || std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for mut child in children {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Drop handles for children that have already exited (non-blocking).
/// Keeps running children AND ones whose status check *errored* — dropping an
/// un-waited handle would leak a zombie, and shutdown's kill+wait pass still
/// gets a chance to reap those. Free fn so it's unit-testable without a full
/// `AtlasState`.
fn reap_exited(children: &mut Vec<std::process::Child>) {
    children.retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_))));
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    /// Set for a client that connected through a sandbox's security context
    /// (SEC-11): the privileged globals are hidden from it.
    pub security_context: Option<smithay::wayland::security_context::SecurityContext>,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

pub use crate::tags::TagVerb;

/// Where the next new toplevel goes; set by the spawn keybinds and
/// consumed by `new_toplevel`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InsertMode {
    /// New column right of the focused column (the default).
    #[default]
    Column,
    /// Stack below the focused cell in its column.
    Below,
    /// Split the focused leaf in place, horizontally (side by side).
    SplitH,
    /// Split the focused leaf in place, vertically (stacked).
    SplitV,
    /// Start a NEW disconnected group at this plane-coord origin (the viewport
    /// top-left at spawn time). `spawn-new-group`.
    NewGroup { origin: atlas_layout::Point },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tiled_slot_is_inset_by_half_the_gap_on_each_side() {
        let slot = atlas_layout::Rect { x: 476, y: 0, w: 476, h: 1044 };
        assert_eq!(gap_inset(slot, 8), atlas_layout::Rect { x: 480, y: 4, w: 468, h: 1036 });
        assert_eq!(gap_inset(slot, 0), slot);
        let tiny = atlas_layout::Rect { x: 0, y: 0, w: 4, h: 4 };
        assert_eq!(gap_inset(tiny, 8), atlas_layout::Rect { x: 4, y: 4, w: 1, h: 1 });
    }

    #[test]
    fn reload_keeps_the_nested_output_transform() {
        use smithay::utils::Transform;
        // The winit output carries Flipped180 to undo its flipped framebuffer.
        // `transform` is a DRM-only setting (unset = Normal): a config reload
        // must not "correct" the nested output to it, or the window turns
        // upside down.
        assert_eq!(
            reload_transform(false, Transform::Normal, Transform::Flipped180),
            Transform::Flipped180
        );
        // On a DRM session the configured transform wins, both ways.
        assert_eq!(reload_transform(true, Transform::_90, Transform::Normal), Transform::_90);
        assert_eq!(reload_transform(true, Transform::Normal, Transform::_270), Transform::Normal);
    }

    #[test]
    fn banner_text_is_one_bounded_line() {
        assert_eq!(banner_text("bad key"), "config error: bad key");
        assert_eq!(banner_text("a\nb"), "config error: a / b");
        let long = banner_text(&"é".repeat(500));
        assert_eq!(long.chars().count(), BANNER_MAX_CHARS);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn divergent_planes_stack_like_the_space() {
        let mut l = Layout::new(atlas_layout::Size { w: 1920, h: 1080 });
        let (a, b) = (l.insert_window(), l.insert_window());
        let r = atlas_layout::Rect::new(0, 0, 10, 10);
        let (c, d) = (l.insert_float(r), l.insert_float(r));
        let ids =
            |v: &[(WindowId, atlas_layout::Rect)]| v.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        let floating = |id| id == c || id == d;
        // placement order is tiles then floats; drawn front-to-back the
        // focused window leads, then floats (last-placed on top), then tiles
        let mut placed = vec![(a, r), (b, r), (c, r), (d, r)];
        stack_front_to_back(&mut placed, floating, Some(b));
        assert_eq!(ids(&placed), vec![b, d, c, a]);
        let mut placed = vec![(a, r), (b, r), (c, r), (d, r)];
        stack_front_to_back(&mut placed, floating, Some(c));
        assert_eq!(ids(&placed), vec![c, d, b, a]);
        let mut placed = vec![(a, r), (b, r), (c, r), (d, r)];
        stack_front_to_back(&mut placed, floating, None);
        assert_eq!(ids(&placed), vec![d, c, b, a]);
    }

    #[test]
    fn output_ids_are_unique_and_monotonic() {
        let mut counter = 0u64;
        let a = alloc_output_id(&mut counter);
        let b = alloc_output_id(&mut counter);
        let c = alloc_output_id(&mut counter);
        assert_eq!(a, OutputId(0));
        assert_eq!(b, OutputId(1));
        assert_eq!(c, OutputId(2));
        assert_ne!(a, b);
        assert_eq!(counter, 3, "counter advanced once per allocation");
    }

    #[test]
    fn survivor_is_lowest_remaining_output_id() {
        // ids present: 0,1,2 ; remove 0 -> survivor 1 ; remove 1 -> survivor 0
        let ids = vec![OutputId(0), OutputId(1), OutputId(2)];
        assert_eq!(pick_survivor(&ids, OutputId(0)), Some(OutputId(1)));
        assert_eq!(pick_survivor(&ids, OutputId(1)), Some(OutputId(0)));
        // removing the only one -> None
        assert_eq!(pick_survivor(&[OutputId(0)], OutputId(0)), None);
    }

    #[test]
    fn repoint_plane_redirects_only_the_dead_reference() {
        let dead = PlaneId(3);
        let live = PlaneId(7);
        // An output (or remembered view) still showing the destroyed plane
        // follows to the replacement the active output moved to...
        assert_eq!(repoint_plane(dead, dead, live), live);
        // ...but one showing a different, surviving plane is left untouched —
        // closing a plane must not yank an unrelated monitor's view.
        assert_eq!(repoint_plane(PlaneId(5), dead, live), PlaneId(5));
        // The replacement itself is stable (idempotent re-point).
        assert_eq!(repoint_plane(live, dead, live), live);
    }

    #[test]
    fn a_quit_ends_once_every_window_closed_and_is_cancelled_when_the_grace_runs_out() {
        let now = std::time::Instant::now();
        let later = now + std::time::Duration::from_secs(5);
        assert_eq!(quit_step(2, now, later), QuitStep::Wait, "windows left and time left");
        assert_eq!(quit_step(0, now, later), QuitStep::End, "every window closed");
        assert_eq!(quit_step(0, later, later), QuitStep::End, "closed just in time");
        assert_eq!(quit_step(2, later, later), QuitStep::Cancel, "windows still open");
    }

    #[test]
    fn a_window_is_resizing_once_a_drag_changes_its_size_until_the_drag_ends() {
        let (before, after) = (Some((400, 300)), (420, 300));
        assert!(!resizing_now(true, false, before, (400, 300)), "same size: not touched");
        assert!(resizing_now(true, false, before, after), "the drag changed its size");
        assert!(resizing_now(true, true, Some(after), after), "stays resizing while dragged");
        assert!(!resizing_now(false, true, before, after), "no drag: never resizing");
        assert!(!resizing_now(true, false, None, after), "a window placed mid-drag");
    }

    #[test]
    fn the_quit_cancelled_banner_names_each_app_once() {
        let apps = ["gedit", "firefox", "gedit"].map(String::from);
        assert_eq!(
            quit_cancelled_line(&apps),
            "quit cancelled: gedit, firefox did not close. Quit again now to force it."
        );
        assert_eq!(
            quit_cancelled_line(&[]),
            "quit cancelled: a window did not close. Quit again now to force it."
        );
    }

    #[test]
    fn stopping_children_terminates_politely_then_kills() {
        use std::io::BufRead;
        use std::time::{Duration, Instant};
        let grace = Duration::from_millis(400);

        let polite = std::process::Command::new("sleep").arg("30").spawn().expect("spawn sleep");
        let start = Instant::now();
        stop_children(vec![polite], grace);
        assert!(start.elapsed() < grace, "a child that exits on SIGTERM is not waited for");

        let mut stubborn = std::process::Command::new("sh")
            .args(["-c", "trap '' TERM; echo ready; exec sleep 30"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("spawn sh");
        // Wait for the trap, or SIGTERM could arrive before it.
        let mut line = String::new();
        std::io::BufReader::new(stubborn.stdout.take().expect("piped"))
            .read_line(&mut line)
            .expect("ready line");
        let pid = i32::try_from(stubborn.id()).expect("pid fits");
        let start = Instant::now();
        stop_children(vec![stubborn], grace);
        assert!(start.elapsed() >= grace, "a child that ignores SIGTERM gets the whole grace");
        // SAFETY: signal 0 only checks whether the pid exists.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "and is then killed and reaped");
    }

    #[test]
    fn reap_exited_removes_finished_keeps_running() {
        // `wait()` guarantees the child has exited and caches its status, so the
        // subsequent `try_wait()` in `reap_exited` deterministically sees Some
        // (documented: wait/try_wait cache the status) — no sleep-and-hope race.
        let mut finished = std::process::Command::new("true").spawn().expect("spawn true");
        finished.wait().expect("wait for true to exit");

        let running = std::process::Command::new("sleep").arg("30").spawn().expect("spawn sleep");

        let mut children = vec![finished, running];
        reap_exited(&mut children);
        assert_eq!(children.len(), 1, "the exited child is reaped, the running one kept");

        // Don't leak the sleep for 30s.
        for mut c in children {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
