use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
        GestureEndEvent, GesturePinchUpdateEvent, GestureSwipeUpdateEvent, InputBackend,
        InputEvent, InputTime, KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
        PointerMotionEvent, ProximityState, TabletToolButtonEvent, TabletToolEvent,
        TabletToolProximityEvent, TabletToolTipEvent, TabletToolTipState, TouchEvent,
    },
    input::{
        keyboard::{FilterResult, Keysym},
        pointer::{
            AxisFrame, ButtonEvent, GestureHoldBeginEvent as PtrHoldBegin,
            GestureHoldEndEvent as PtrHoldEnd, GesturePinchBeginEvent as PtrPinchBegin,
            GesturePinchEndEvent as PtrPinchEnd, GesturePinchUpdateEvent as PtrPinchUpdate,
            GestureSwipeBeginEvent as PtrSwipeBegin, GestureSwipeEndEvent as PtrSwipeEnd,
            GestureSwipeUpdateEvent as PtrSwipeUpdate, MotionEvent, RelativeMotionEvent,
        },
        tablet::{
            tool::{
                ButtonEvent as TabletButton, DownEvent as TabletDown, MotionEvent as TabletMotion,
                ProximityInEvent as TabletProximityIn, ProximityOutEvent as TabletProximityOut,
                UpEvent as TabletUp,
            },
            TabletDescriptor, TabletSeatTrait,
        },
        touch::{DownEvent as TouchDownEvt, MotionEvent as TouchMotionEvt, UpEvent as TouchUpEvt},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::SERIAL_COUNTER,
    wayland::seat::WaylandFocus,
};

use atlas_layout::Dir;

use crate::gestures::GestureMode;

use crate::state::AtlasState;

/// Linux input button codes (input-event-codes.h).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

/// A point in atlaswm's "global" input space (= plane coords; see pointer_moved).
pub(crate) type LogicalPoint = smithay::utils::Point<f64, smithay::utils::Logical>;
/// The surface under a point + the surface's origin (plane coords) — the focus
/// shape Smithay's pointer/touch handles expect.
type SurfaceFocus = Option<(WlSurface, LogicalPoint)>;

/// In-flight touch gesture baseline (output-local coords): the
/// centroid of the active points and their mean spread, captured at the last
/// update so a motion derives the incremental pan (centroid delta) and pinch
/// (spread ratio). Refreshed whenever a finger is added/removed (no jump).
#[derive(Debug, Clone, Copy)]
pub struct TouchGesture {
    pub centroid: LogicalPoint,
    pub spread: f64,
}

/// Screen px the pointer must move between an overview press and release
/// for it to count as a drag (otherwise it's a click → jump).
pub(crate) const OVERVIEW_DRAG_THRESHOLD: i32 = 10;

/// Build a `Command` with `DISPLAY` exported to the child when XWayland is up
/// (`display` = `AtlasState.xdisplay`). WAYLAND_DISPLAY / ATLASWM_SOCKET are
/// inherited from our own env (set by the backend), so only DISPLAY needs
/// explicit plumbing — we never `set_var` it mid-session (UB with driver
/// threads). Built on [`crate::child::command`]: own session, no terminal
/// input, the original fd limit.
fn command_with_display(program: &str, display: Option<&str>) -> std::process::Command {
    let mut cmd = crate::child::command(program);
    if let Some(d) = display {
        cmd.env("DISPLAY", d);
    }
    cmd
}

/// Spawn the user's terminal: $ATLASWM_TERM if set, else the first of a
/// fallback list found on PATH. Children inherit WAYLAND_DISPLAY (set to
/// our socket in winit.rs) and so connect to atlaswm; `display` (the X
/// `DISPLAY`, once XWayland is ready) is passed through for X11 terminals.
/// Returns the child process handle so the compositor can reap it on shutdown.
pub fn spawn_terminal(display: Option<&str>) -> Option<std::process::Child> {
    if let Ok(term) = std::env::var("ATLASWM_TERM") {
        match command_with_display(&term, display).spawn() {
            Ok(child) => return Some(child),
            Err(_) => tracing::warn!(term, "ATLASWM_TERM failed to spawn, trying fallbacks"),
        }
    }
    for term in ["foot", "alacritty", "kitty", "weston-terminal"] {
        if let Ok(child) = command_with_display(term, display).spawn() {
            return Some(child);
        }
    }
    tracing::warn!("no terminal emulator found (set $ATLASWM_TERM)");
    None
}

/// Spawn an arbitrary command (argv: program + args), used by the
/// `spawn-at-startup` config and the `spawn:<command>` bind action. Children
/// inherit WAYLAND_DISPLAY / ATLASWM_SOCKET so they connect to this session;
/// `display` (the X `DISPLAY`, once XWayland is ready) is passed through for
/// X11 apps. Returns the child handle so it can be reaped on shutdown.
pub fn spawn_command(argv: &[String], display: Option<&str>) -> Option<std::process::Child> {
    let (program, args) = argv.split_first()?;
    match command_with_display(program, display).args(args).spawn() {
        Ok(child) => Some(child),
        Err(e) => {
            tracing::warn!(program, "spawn failed: {e}");
            None
        }
    }
}

/// Raw relative-pointer delta for `pointer_moved`: (accelerated,
/// unaccelerated, timestamp) — the zwp_relative_pointer payload.
type RelDelta = (
    smithay::utils::Point<f64, smithay::utils::Logical>,
    smithay::utils::Point<f64, smithay::utils::Logical>,
    InputTime,
);

#[derive(Debug, Clone, PartialEq)]
pub enum KeyAction {
    Spawn {
        mode: crate::state::InsertMode,
    },
    /// Spawn a terminal into a NEW disconnected group at the current viewport.
    SpawnNewGroup,
    /// Launch an arbitrary command line (run via `sh -c`, so args, quoting and
    /// env expansion work). The companion to `spawn-at-startup` for binds —
    /// app launchers (`spawn:wofi --show drun`), screenshots, lock, etc.
    SpawnCmd(String),
    Focus(Dir),
    Move(Dir),
    Pan(i32, i32),
    CycleWidth(bool),
    /// Set the focused column width to a fraction of the screen width.
    WidthSet(f32),
    /// Set the focused row height to a fraction of the screen height.
    HeightSet(f32),
    /// Maximize the focused window: full column width AND full row height
    /// (tiled-100%, neighbours pushed — NOT the `fullscreen` overlay).
    Maximize,
    /// Focus the first / last column of the focused window's row.
    FocusRowFirst,
    FocusRowLast,
    /// Switch to virtual terminal N (1-based), e.g. `Ctrl+Alt+F3`. DRM session
    /// only — a no-op when nested (winit has no seat/VT).
    VtSwitch(i32),
    /// Cycle the focused column width through the given fractions (nearest → next).
    WidthCycle(Vec<f32>),
    /// Cycle the focused row height through the given fractions (nearest → next).
    HeightCycle(Vec<f32>),
    Close,
    Quit,
    ToggleTabs,
    TabCycle(bool),
    Eject(Dir),
    ToggleFloat,
    ToggleFullscreen,
    Submap(String),
    SubmapExit,
    /// Innermost-first width grow/shrink (true = grow).
    ResizeX(bool),
    /// Innermost-first height grow/shrink (true = grow).
    ResizeY(bool),
    /// Whole-row height (true = grow).
    ResizeRow(bool),
    /// Step the zoom ladder (true = forward, toward fit-plane).
    ZoomLadder(bool),
    /// Jump straight to fit-plane (the per-plane overview).
    ZoomFit,
    /// Jump straight back to 100%.
    ZoomReset,
    /// Toggle between fit-plane (the per-plane overview) and 100%: fit if not
    /// already fit, else reset to 100%. One key for the whole standard↔fit flip.
    FitToggle,
    /// Switch the active plane forward/back through the pool order.
    PlaneNext,
    /// Switch back to the plane shown before the last plane switch (toggles).
    PlaneBack,
    /// Jump back to the previously focused window, across planes (FUNC-12).
    FocusBack,
    /// Go to the window that has wanted attention longest (FUNC-04).
    FocusUrgent,
    PlanePrev,
    /// Append a fresh plane and switch to it.
    PlaneCreate,
    /// Destroy the active plane if it is empty (no-op otherwise).
    PlaneClose,
    /// Move the focused window to the next/previous plane and follow it.
    WindowToPlaneNext,
    WindowToPlanePrev,
    /// Switch focus to the next/previous disconnected group on the active plane.
    GroupNext,
    GroupPrev,
    /// Bulk-move the focused group to the next/previous plane, following it.
    GroupToPlaneNext,
    GroupToPlanePrev,
    /// Bulk-move the focused group to the n-th plane (1-based, autocreate),
    /// following it.
    GroupToPlane(usize),
    /// Tag every window in the focused group at once (group-wide companion to
    /// the per-window tag verbs).
    GroupTagToggle(String),
    GroupTagAdd(String),
    GroupTagRemove(String),
    /// Strip all tags from every window in the focused group.
    GroupTagClear,
    /// Switch to the n-th plane (1-based), creating planes up to n.
    PlaneSwitch(usize),
    /// Select an output/screen as active (spatial 1-based number, connector
    /// name, or direction; see `output_target`), so keyboard verbs (focus /
    /// spawn / pan / zoom) act on it — like a pointer-cross, but the cursor is
    /// not moved. No-op when nothing matches.
    FocusOutput(crate::output_target::OutputTarget),
    /// Move the focused window to the plane the target output shows and focus
    /// that output (FUNC-05). No-op when it already shows this plane.
    WindowToOutput(crate::output_target::OutputTarget),
    /// Move the focused window to the n-th plane (1-based, autocreated) and
    /// follow it, like `group-to-plane:<n>` for one window.
    WindowToPlane(usize),
    /// Toggle / set / unset a free-form tag on the focused window.
    TagToggle(String),
    TagAdd(String),
    TagRemove(String),
    /// Remove all tags from the focused window.
    TagClear,
    /// Set a named anchor at the current viewport position on the active plane.
    AnchorSet(String),
    /// Pan the viewport to the named anchor on the active plane.
    AnchorJump(String),
    /// Remove the named anchor from the active plane.
    AnchorClear(String),
    /// Capture the NEXT key as the name for a mark/anchor verb (vim-style:
    /// `mark-set` then `a`). Escape or a non-letter cancels.
    Prompt(PromptVerb),
    /// Record the focused window under a name (case picks scope: lowercase =
    /// per-plane local, UPPERCASE = global).
    MarkSet(String),
    /// Jump focus to the window held by the named mark (in its scope).
    MarkJump(String),
    /// Remove the named mark from its scope.
    MarkClear(String),
    /// Focus a window by raw id (the jump primitive; IPC + future overlay).
    FocusWindow(u64),
    /// Gather every window with this tag into a temporary tiled view
    /// (toggle: same tag dismisses, a different tag re-gathers).
    GatherToggle(String),
    /// Dismiss any active gather.
    GatherDismiss,
    /// Summon a tag's off-plane windows as a floating overlay on the
    /// active plane (toggle: same tag hides).
    SummonToggle(String),
    /// Hide any active summon overlay.
    SummonDismiss,
    /// Toggle the global overview: every plane as a scaled mini-canvas in
    /// a grid. Also reachable by zooming out past fit-plane.
    OverviewToggle,
    /// Show / hide help (FUNC-08): the active submap's keys, or the
    /// cheatsheet of root binds when no submap is active.
    HelpToggle,
    /// Enter the jump-to-window label overlay (badge each on-screen window;
    /// press its letter to focus it).
    JumpToWindow,
    /// Label the recently focused windows (across planes) and list them;
    /// press a letter to jump there (FUNC-12, Mod+Tab).
    JumpRecent,
    /// Force-release any active pointer lock/confine (escape hatch).
    UnlockPointer,
}

impl KeyAction {
    /// Whether this action may run while the session is locked
    /// (ext-session-lock). Locked means the compositor matches NO binds —
    /// keys go to the locker — with ONE exception: VT switching stays live,
    /// so a stuck or crashed locker can always be escaped from another TTY
    /// (the last-resort recovery session_lock.rs promises). Everything else
    /// (spawn, quit, layout, IPC verbs) stays rejected.
    pub fn allowed_while_locked(&self) -> bool {
        matches!(self, KeyAction::VtSwitch(_))
    }
}

/// Why `action` can't run in the current session state, or None. These are
/// the guards `dispatch_action` applies; the IPC reply uses them too, so a
/// refused action answers an error instead of OK (external review A3).
pub(crate) fn action_blocked(
    action: &KeyAction,
    no_outputs: bool,
    locked: bool,
    overview: bool,
) -> Option<&'static str> {
    // Headless: while the last output is disconnected, outputs is empty and
    // active_output_state() / viewport() return None. Only output-independent
    // verbs (Quit, VtSwitch) run, so the user can still exit cleanly.
    // pointer_moved / TouchDown / TouchMotion and sync_layout guard the same
    // way at their own call sites.
    if no_outputs && !matches!(action, KeyAction::Quit | KeyAction::VtSwitch(_)) {
        return Some("no monitor is connected");
    }
    // While locked, no action runs — not even from an IPC client (keybinds
    // are already swallowed by the locked guard in the key filter) — except
    // the VT-switch escape hatch (allowed_while_locked): the TTY/greeter it
    // lands on does its own auth, so nothing is bypassed.
    if locked && !action.allowed_while_locked() {
        return Some("the session is locked");
    }
    // In overview, only navigation verbs act (navigation-only since M4d-1).
    // ZoomLadder(false) is allowed so the ZoomLadder arm can exit with it.
    // MarkJump and FocusWindow are allowed so a jump works from overview.
    // Plane switching is allowed so the keyboard can move between planes
    // while browsing: it moves the active plane (the accent frame follows)
    // and stays in overview; exiting (Escape / overview-toggle / zoom-in)
    // then lands on the chosen plane.
    if overview
        && !matches!(
            action,
            KeyAction::OverviewToggle
                | KeyAction::ZoomLadder(false)
                | KeyAction::Quit
                | KeyAction::VtSwitch(_)
                | KeyAction::MarkJump(_)
                | KeyAction::FocusWindow(_)
                | KeyAction::JumpToWindow
                | KeyAction::Focus(_)
                | KeyAction::PlaneNext
                | KeyAction::PlanePrev
                | KeyAction::PlaneSwitch(_)
        )
    {
        return Some("not available in the overview");
    }
    None
}

/// Who asked for an action — keybind or IPC client. Only the action
/// trace cares (its line prefix), the dispatch is identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionSource {
    Key,
    Ipc,
}

/// Carrier for what the keyboard filter intercepts.
enum SubmapInput {
    /// Run this action.
    Action(KeyAction),
    /// A prompt verb got its name key: run the verb with that name.
    Prompt(PromptVerb, String),
    /// A prompt verb got a key that isn't a name (Escape, space, …): cancel.
    PromptCancel,
    /// Exit the active submap (anti-lockout Escape hatch or explicit exit).
    Exit,
    /// Leave the global overview (Escape with no submap active).
    OverviewExit,
    /// Jump-to-window label mode: a labelled key was pressed → focus its window.
    LabelJump(atlas_layout::WindowId),
    /// Jump-to-window label mode: any non-label key → cancel.
    LabelCancel,
    /// Swallow the key silently (modal — client receives nothing).
    Swallow,
}

/// The mark/anchor verbs that can take their name from the next key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptVerb {
    MarkSet,
    MarkJump,
    AnchorSet,
    AnchorJump,
}

impl PromptVerb {
    /// The verb run once the name key arrives.
    fn with_name(self, name: String) -> KeyAction {
        match self {
            PromptVerb::MarkSet => KeyAction::MarkSet(name),
            PromptVerb::MarkJump => KeyAction::MarkJump(name),
            PromptVerb::AnchorSet => KeyAction::AnchorSet(name),
            PromptVerb::AnchorJump => KeyAction::AnchorJump(name),
        }
    }
}

/// The name a prompt verb takes from a key: one ASCII letter or digit, case
/// kept (an UPPERCASE mark is global). Anything else cancels the prompt.
fn prompt_name(sym: Keysym) -> Option<String> {
    sym.key_char().filter(char::is_ascii_alphanumeric).map(String::from)
}

/// A tablet tool event's changed axes as a protocol axis frame (FUNC-34).
fn tablet_axis_frame<B: InputBackend, E: TabletToolEvent<B>>(
    e: &E,
) -> smithay::input::tablet::tool::AxisFrame {
    smithay::input::tablet::tool::AxisFrame {
        pressure: e.pressure_has_changed().then(|| e.pressure()),
        distance: e.distance_has_changed().then(|| e.distance()),
        tilt: e.tilt_has_changed().then(|| e.tilt()),
        rotation: e.rotation_has_changed().then(|| e.rotation()),
        slider: e.slider_has_changed().then(|| e.slider_position()),
        wheel: e.wheel_has_changed().then(|| (e.wheel_delta(), e.wheel_delta_discrete())),
    }
}

/// True for bare modifier keysyms that should pass through even when a
/// submap is active, so the XKB state tracker stays coherent.
fn is_modifier_sym(sym: Keysym) -> bool {
    matches!(
        sym,
        Keysym::Shift_L
            | Keysym::Shift_R
            | Keysym::Control_L
            | Keysym::Control_R
            | Keysym::Alt_L
            | Keysym::Alt_R
            | Keysym::Super_L
            | Keysym::Super_R
            | Keysym::Meta_L
            | Keysym::Meta_R
            | Keysym::ISO_Level3_Shift
            | Keysym::ISO_Level5_Shift
            | Keysym::Num_Lock
            | Keysym::Hyper_L
            | Keysym::Hyper_R
            | Keysym::Caps_Lock
    )
}

impl AtlasState {
    /// Is the configured Mod (resolved for this backend) held?
    pub(crate) fn mod_held(&self) -> bool {
        let mods = self.seat.get_keyboard().unwrap().modifier_state();
        match self.resolved_mod() {
            crate::config::ModKey::Super => mods.logo,
            _ => mods.alt,
        }
    }

    /// Nested-compositor hygiene, called when our winit window loses focus.
    ///
    /// The host compositor delivers a bare modifier press (e.g. Super) to
    /// our window, but if the user then triggers a host keybind, focus
    /// moves away and the release goes to another window. Without this,
    /// the key stays latched in our xkb state and every key we forward to
    /// clients carries a phantom modifier (kitty then encodes letters as
    /// CSI-u sequences like `ESC [113;9u`).
    pub fn release_all_keys(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        let time = InputTime::from_millis(self.start_time.elapsed().as_millis() as u32);
        for keycode in keyboard.pressed_keys() {
            let serial = SERIAL_COUNTER.next_serial();
            keyboard.input::<(), _>(self, keycode, KeyState::Released, serial, time, |_, _, _| {
                FilterResult::Forward
            });
        }
    }

    /// Map an output-LOCAL touch position to (plane-coord location, surface
    /// under it). Plane space is atlaswm's "global" input space — the same
    /// screen->plane transform `pointer_moved` uses: `(local - content_offset)
    /// / zoom + pan`. `local` doubles as the layer-surface (screen) hit space.
    fn touch_plane_focus(&self, idx: usize, local: LogicalPoint) -> (LogicalPoint, SurfaceFocus) {
        let out = &self.outputs[idx];
        let zoom = out.viewport.zoom() as f64;
        let pan = out.viewport.pan_point();
        let content_offset = out.usable.loc;
        let pos = smithay::utils::Point::from((
            (local.x - content_offset.x as f64) / zoom,
            (local.y - content_offset.y as f64) / zoom,
        )) + smithay::utils::Point::from((pan.x as f64, pan.y as f64));
        (pos, self.surface_under(pos, local))
    }

    /// Baseline (centroid + mean spread) of the active touch points, or `None`
    /// with <2 fingers. The spread is a scale measure (mean distance from the
    /// centroid); only its RATIO across updates matters, so the constant factor
    /// vs. true finger separation is irrelevant.
    fn touch_gesture_baseline(&self) -> Option<TouchGesture> {
        let n = self.touch_points.len();
        if n < 2 {
            return None;
        }
        let (mut sx, mut sy) = (0.0, 0.0);
        for p in self.touch_points.values() {
            sx += p.x;
            sy += p.y;
        }
        let centroid = LogicalPoint::from((sx / n as f64, sy / n as f64));
        let spread = self
            .touch_points
            .values()
            .map(|p| ((p.x - centroid.x).powi(2) + (p.y - centroid.y).powi(2)).sqrt())
            .sum::<f64>()
            / n as f64;
        Some(TouchGesture { centroid, spread: spread.max(1.0) })
    }

    /// Map a tablet event's absolute position onto the ACTIVE output and move
    /// the pointer there (FUNC-34: the tablet follows focus). Returns the
    /// surface under the pen and the location tool events use (the one
    /// `pointer_moved` just delivered).
    #[allow(clippy::type_complexity)]
    fn tablet_move<B: InputBackend, E: AbsolutePositionEvent<B>>(
        &mut self,
        event: &E,
    ) -> Option<(Option<(WlSurface, LogicalPoint)>, LogicalPoint)> {
        let idx = self.index_of_output(self.active_output)?;
        let local = event.position_transformed(self.output_size(idx));
        let origin = self.outputs[idx].global_pos;
        let global = LogicalPoint::from((origin.x as f64 + local.x, origin.y as f64 + local.y));
        self.pointer_moved(global, Event::time(event), None);
        let location = self.seat.get_pointer()?.current_location();
        Some((self.last_pointer_focus.clone(), location))
    }

    /// Pan the active viewport by a touchpad swipe delta (FUNC-09): content
    /// follows the fingers. Fractions carry over in `gesture_rem`, so a slow
    /// swipe still moves. Direct manipulation: cancels any in-flight glide.
    fn gesture_pan(&mut self, dx: f64, dy: f64) {
        let (rx, ry) = (self.gesture_rem.0 + dx, self.gesture_rem.1 + dy);
        let (ix, iy) = (rx.trunc(), ry.trunc());
        self.gesture_rem = (rx - ix, ry - iy);
        if let Some(vp) = self.viewport_mut() {
            vp.cancel_view_anim();
            vp.pan(-(ix as i32), -(iy as i32));
        }
        self.schedule_render();
    }

    /// Set the active viewport's zoom to `z`, keeping the plane point under
    /// the pointer fixed (pinch, Mod+touchpad scroll). The pointer is taken
    /// relative to the active output's visible region.
    fn zoom_around_pointer(&mut self, z: f32) {
        let Some(idx) = self.index_of_output(self.active_output) else {
            return;
        };
        let o = &self.outputs[idx];
        let fx = (self.last_pointer_screen.x as i32 - o.global_pos.x - o.usable.loc.x).max(0);
        let fy = (self.last_pointer_screen.y as i32 - o.global_pos.y - o.usable.loc.y).max(0);
        if let Some(vp) = self.viewport_mut() {
            vp.cancel_view_anim();
            vp.zoom_set_around(z, fx, fy);
        }
        self.schedule_render();
    }

    /// Run what a finished switch swipe decided (FUNC-09): plane next/prev,
    /// or open / close the overview.
    fn gesture_switch(&mut self, outcome: crate::gestures::SwitchOutcome) {
        use crate::gestures::SwitchOutcome as O;
        let action = match outcome {
            O::PlaneNext => Some(KeyAction::PlaneNext),
            O::PlanePrev => Some(KeyAction::PlanePrev),
            O::OverviewOn if !self.overview => Some(KeyAction::OverviewToggle),
            O::OverviewOff if self.overview => Some(KeyAction::OverviewToggle),
            _ => None,
        };
        if let Some(action) = action {
            self.handle_action(action, ActionSource::Key);
        }
    }

    /// Apply one step of the touch gesture (`touch_kind`). A manipulation acts
    /// on the active output's viewport: pan by the centroid delta (content
    /// follows the fingers) and/or pinch-zoom by the spread ratio around the
    /// centroid; it cancels any in-flight glide. A switch swipe accumulates
    /// the centroid's travel, decided when the fingers lift. Re-baselines.
    fn apply_touch_gesture(&mut self, idx: usize) {
        let (Some(prev), Some(now)) = (self.touch_gesture, self.touch_gesture_baseline()) else {
            return;
        };
        let (pan, zoom) = match self.touch_kind {
            Some(crate::gestures::TouchKind::Manipulate { pan, zoom }) => (pan, zoom),
            Some(crate::gestures::TouchKind::Switch { dx, dy }) => {
                self.touch_kind = Some(crate::gestures::TouchKind::Switch {
                    dx: dx + now.centroid.x - prev.centroid.x,
                    dy: dy + now.centroid.y - prev.centroid.y,
                });
                self.touch_gesture = Some(now);
                return;
            }
            None => return,
        };
        if let Some(vp) = self.viewport_mut() {
            vp.cancel_view_anim();
        }
        // Pan: content follows the fingers (centroid right → content right →
        // pan decreases). `pan` takes screen px and divides by zoom internally.
        let dcx = (now.centroid.x - prev.centroid.x) as i32;
        let dcy = (now.centroid.y - prev.centroid.y) as i32;
        if pan && (dcx != 0 || dcy != 0) {
            if let Some(vp) = self.viewport_mut() {
                vp.pan(-dcx, -dcy);
            }
        }
        // Pinch: zoom by the spread ratio, around the centroid (focal point).
        let ratio = (now.spread / prev.spread) as f32;
        if zoom && (ratio - 1.0).abs() > 0.001 {
            let z = {
                let Some(vp) = self.viewport() else {
                    return;
                };
                vp.zoom() * ratio
            };
            let off = self.outputs[idx].usable.loc;
            if let Some(vp) = self.viewport_mut() {
                vp.zoom_set_around(z, now.centroid.x as i32 - off.x, now.centroid.y as i32 - off.y);
            }
        }
        self.touch_gesture = Some(now);
        // The gesture branch in `process_input_event` returns before the
        // trailing `schedule_render()`, and rendering is on-demand — so the
        // pan/pinch must drive a frame itself or the screen freezes until
        // finger-lift.
        self.schedule_render();
    }

    /// Drop all in-flight touch tracking. Called when entering a mode
    /// (overview, lock) that swallows touch without running the normal-view
    /// `TouchUp` bookkeeping: otherwise a finger still physically down gets
    /// stranded in `touch_points`, and a later tap miscounts it into a phantom
    /// two-finger latch that wedges single-finger touch until a hardware
    /// `TouchCancel`.
    pub(crate) fn reset_touch_tracking(&mut self) {
        self.touch_points.clear();
        self.touch_gesture = None;
        self.touch_kind = None;
        self.touch_latched = false;
    }

    /// Move the pointer to a GLOBAL screen position (combined-output space).
    /// The output under the pointer becomes the active output (so pan / focus
    /// target the monitor the mouse is on), then screen->plane is inverted
    /// through THAT output's viewport. winit has one output at the origin, so
    /// `global` == output-local and behaviour is unchanged.
    fn pointer_moved(
        &mut self,
        global: smithay::utils::Point<f64, smithay::utils::Logical>,
        time: InputTime,
        // Raw device delta for the relative-pointer protocol (mouse-look in
        // games): (accelerated, unaccelerated, microseconds). `Some` for
        // relative devices (libinput/DRM), `None` for absolute motion (winit,
        // which has no relative delta). Additive — clients that don't bind
        // relative-pointer are unaffected.
        relative: Option<RelDelta>,
    ) {
        if self.outputs.is_empty() {
            return;
        }
        // Pointer-LOCK (mouse-look): a focused surface with an active Locked
        // constraint pins the cursor. Deliver only the raw relative delta to it
        // (no output switch, no absolute move, cursor frozen). Reuses the focus
        // from the last absolute motion.
        if self.pointer_locked() {
            if let (Some((delta, delta_unaccel, time)), Some(focus)) =
                (relative, self.last_pointer_focus.clone())
            {
                let pointer = self.seat.get_pointer().unwrap();
                pointer.relative_motion(
                    self,
                    Some(focus),
                    &RelativeMotionEvent { delta, delta_unaccel, time },
                );
                pointer.frame(self);
            }
            return;
        }
        // The output containing the pointer becomes active (fall back to the
        // current one if the point lands in a gap between outputs), except
        // during a drag on the plane (`motion_output`).
        let prev = self.active_output;
        let current = self.index_of_output(self.active_output).unwrap_or(0);
        let dragging = self.plane_drag_output.and_then(|id| self.index_of_output(id));
        let idx = motion_output(dragging, self.output_at_global(global), current);
        self.active_output = self.outputs[idx].id;
        // Phase 3d: crossing to a monitor that shows a DIFFERENT plane makes
        // that plane active (keyboard verbs act on the monitor the mouse is
        // on) and re-maps the Space to it. No-op when both share a plane.
        if self.active_output != prev {
            // The new monitor may be a different size; keep the tiling
            // reference (maximize / width-set) tracking the active output.
            self.sync_reference_to_active_output();
            let attached = self.outputs[idx].attached;
            if attached != self.active {
                // Crossing to a monitor showing a different plane switches the
                // active plane; dismiss any scratchpad first (as every plane
                // verb does) so its floats leave the plane they live on instead
                // of being stranded on it when `self.active` moves. (BUG-06.)
                self.dismiss_scratchpads();
                self.active = attached;
                self.sync_layout();
                // Tell subscribers (e.g. a waybar plane indicator) the active
                // plane changed — a pointer cross switches it without a verb.
                self.ipc
                    .emit(&atlas_ipc::Event::Plane { change: "switch".into(), id: self.active.0 });
            }
        }
        // Stash the GLOBAL screen position: the relative-motion accumulator and
        // the per-output cursor render both read it; the overview grid converts
        // it to active-output-local at its hit-test.
        self.last_pointer_screen = global;
        let (zoom, pan, content_offset, opos) = {
            let out = &self.outputs[idx];
            (out.viewport.zoom() as f64, out.viewport.pan_point(), out.usable.loc, out.global_pos)
        };
        // Pointer LOCAL to its output (origin = the output's top-left).
        let local = smithay::utils::Point::<f64, smithay::utils::Logical>::from((
            global.x - opos.x as f64,
            global.y - opos.y as f64,
        ));
        // Invert the render's content transform: a window at plane `p` is drawn
        // at `(p - pan) * zoom + content_offset`, so screen -> plane is
        // `(local - content_offset) / zoom + pan`.
        let pos = smithay::utils::Point::from((
            (local.x - content_offset.x as f64) / zoom,
            (local.y - content_offset.y as f64) / zoom,
        )) + smithay::utils::Point::from((pan.x as f64, pan.y as f64));
        let serial = SERIAL_COUNTER.next_serial();
        let pointer = self.seat.get_pointer().unwrap();
        // No client gets pointer focus while the overview is up — overview is
        // a compositor view, not a surface. `pos` is plane coords (windows),
        // `local` is active-output screen coords (layer surfaces).
        // While locked, the pointer only ever reaches this output's lock
        // surface (screen-space at the output origin → surface-local == the
        // output-local position); never a normal window. Overview suppresses
        // pointer focus entirely (it's a compositor view, not a surface).
        let (under, motion_loc) = if self.locked {
            let name = self.outputs[idx].output.name();
            let surf = self.lock_surface_for(&name).map(|ls| {
                (
                    ls.wl_surface().clone(),
                    smithay::utils::Point::<f64, smithay::utils::Logical>::from((0.0, 0.0)),
                )
            });
            (surf, local)
        } else if self.overview {
            (None, pos)
        } else {
            (self.surface_under(pos, local), pos)
        };
        // Remember the focus for the lock path (relative-only motion reuses it).
        self.last_pointer_focus = under.clone();
        // pointer-constraints: lazily activate a lock/confine on the focused
        // surface under the pointer; a confine clamps THIS motion to its rect.
        let mut motion_loc = motion_loc;
        if !self.locked && !self.overview {
            if let Some((surface, surf_origin)) = under.as_ref() {
                // Pointer constraints are rare (mouse-look games). Do the cheap
                // authoritative "does THIS surface even have a constraint" check
                // first (reusing the outer `pointer`), so the common no-constraint
                // motion skips the keyboard-focus lookup + WlSurface clone below
                // entirely (PERF-13). Borrow `under` rather than clone it (PERF-12).
                let has_constraint = smithay::wayland::pointer_constraints::with_pointer_constraint(
                    surface,
                    &pointer,
                    |c| c.is_some(),
                );
                if has_constraint {
                    let focused_here = self
                        .seat
                        .get_keyboard()
                        .unwrap()
                        .current_focus()
                        .and_then(|f| f.wl_surface().map(|c| c.into_owned()))
                        .as_ref()
                        == Some(surface);
                    if focused_here {
                        let local = (motion_loc - *surf_origin).to_i32_round();
                        let mut activated = false;
                        let mut confined = false;
                        smithay::wayland::pointer_constraints::with_pointer_constraint(
                            surface,
                            &pointer,
                            |c| {
                                if let Some(c) = c {
                                    if !c.is_active()
                                        && c.region().is_none_or(|r| r.contains(local))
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
                                .id_for_surface(surface)
                                .and_then(|id| self.active_layout().rect_of(id))
                            {
                                let r = smithay::utils::Rectangle::new(
                                    smithay::utils::Point::from((rect.x as f64, rect.y as f64)),
                                    (rect.w as f64, rect.h as f64).into(),
                                );
                                motion_loc = crate::handlers::pointer_constraints::clamp_point(
                                    motion_loc, r,
                                );
                            }
                        }
                    }
                }
            }
        }
        pointer.motion(self, under.clone(), &MotionEvent { location: motion_loc, serial, time });
        // relative-pointer: deliver the raw device delta to the focused
        // surface (after the absolute motion, same focus), so games/3D apps
        // can read mouse-look motion. Skipped for absolute (winit) input.
        if let Some((delta, delta_unaccel, rel_time)) = relative {
            pointer.relative_motion(
                self,
                under,
                &RelativeMotionEvent { delta, delta_unaccel, time: rel_time },
            );
        }
        pointer.frame(self);
    }

    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        // ext-idle-notify: any input is activity — reset the idle timers (fires
        // `resumed` to an idle daemon if it had idled). Cloned seat to avoid
        // borrowing self twice.
        let seat = self.seat.clone();
        self.idle_notifier.notify_activity(&seat);
        // Built-in auto-lock: any input is activity — restart the idle clock
        // and re-arm so a future idle stretch can fire again.
        self.last_activity = std::time::Instant::now();
        self.autolock_fired = false;
        match event {
            InputEvent::Keyboard { event, .. } => {
                // On-screen panels (help, prompt, recent windows) follow this
                // state; rendering is on-demand, so repaint when it changes.
                let overlay_before = self.overlay_signature();
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time(&event);
                let key_state = event.state();
                // Read before `input()`: the focused client holds an active
                // shortcuts inhibitor (VM / remote desktop, FUNC-33).
                let inhibited = self.shortcuts_inhibited();

                let action = self.seat.get_keyboard().unwrap().input::<SubmapInput, _>(
                    self,
                    event.key_code(),
                    key_state,
                    serial,
                    time,
                    |state, modifiers, handle| {
                        // Binds match the physical key (FUNC-07): the pressed
                        // keycode plus its raw symbol for the fallback.
                        let press = |sym| crate::config::KeyPress { code: handle.raw_code(), sym };
                        // While the session is locked the compositor matches NO
                        // binds — every key (press and release) goes straight to
                        // the focused lock surface so the user can type. ONE
                        // exception: a bind resolving to VtSwitch still fires
                        // (`Config::escape_bind`), so a stuck or crashed locker
                        // can always be escaped from another TTY.
                        // Shortcuts inhibited (FUNC-33) follow the same rule:
                        // every key goes to the client except that escape; a
                        // mouse click elsewhere also moves focus away.
                        let raw = handle
                            .raw_latin_sym_or_raw_current_sym()
                            .unwrap_or_else(|| handle.modified_sym());
                        if state.locked || inhibited {
                            if key_state == KeyState::Pressed {
                                if let Some(action) = state.config.escape_bind(
                                    modifiers,
                                    press(raw),
                                    &state.key_table,
                                    state.is_session(),
                                ) {
                                    return FilterResult::Intercept(SubmapInput::Action(action));
                                }
                            }
                            return FilterResult::Forward;
                        }
                        if key_state == KeyState::Pressed {
                            // Escape closes the root cheatsheet (FUNC-08). In a
                            // submap, Escape exits it (help goes with it).
                            if state.help && state.active_submap.is_none() && raw == Keysym::Escape
                            {
                                return FilterResult::Intercept(SubmapInput::Action(
                                    KeyAction::HelpToggle,
                                ));
                            }
                            // A prompt verb is waiting for its name key (FUNC-08):
                            // one letter/digit names it, anything else cancels.
                            // Bare modifiers pass so Shift can pick a global mark.
                            if let Some(verb) = state.key_prompt {
                                if is_modifier_sym(raw) {
                                    return FilterResult::Forward;
                                }
                                return FilterResult::Intercept(
                                    match prompt_name(handle.modified_sym()) {
                                        Some(name) => SubmapInput::Prompt(verb, name),
                                        None => SubmapInput::PromptCancel,
                                    },
                                );
                            }
                            // Jump-to-window label mode swallows every key: a
                            // labelled key jumps to its window, anything else
                            // (incl. Escape) cancels. Checked before submaps/binds.
                            if let Some(mode) = state.labels.as_ref() {
                                return FilterResult::Intercept(
                                    match crate::labels::label_hit(&mode.entries, raw) {
                                        Some(id) => SubmapInput::LabelJump(id),
                                        None => SubmapInput::LabelCancel,
                                    },
                                );
                            }
                            if let Some(name) = state.active_submap.clone() {
                                // Anti-lockout: Escape exits UNCONDITIONALLY —
                                // checked before the table so no config can
                                // rebind it into a keyboard trap.
                                if raw == Keysym::Escape {
                                    return FilterResult::Intercept(SubmapInput::Exit);
                                }
                                if let Some(sm) = state.config.submap(&name) {
                                    if let Some(action) = state.config.lookup_in(
                                        &sm.binds,
                                        modifiers,
                                        press(raw),
                                        &state.key_table,
                                        state.is_session(),
                                    ) {
                                        return FilterResult::Intercept(SubmapInput::Action(
                                            action,
                                        ));
                                    }
                                }
                                // Toggle-exit: the same shortcut that entered
                                // this submap also leaves it (on top of Escape).
                                if let Some(KeyAction::Submap(n)) = state.config.lookup_bind(
                                    modifiers,
                                    press(raw),
                                    &state.key_table,
                                    state.is_session(),
                                ) {
                                    if n == name {
                                        return FilterResult::Intercept(SubmapInput::Exit);
                                    }
                                }
                                // Modal: swallow unbound keys, but let bare
                                // modifier presses through so xkb state stays
                                // coherent for the submap's own matching.
                                if !is_modifier_sym(raw) {
                                    return FilterResult::Intercept(SubmapInput::Swallow);
                                }
                            } else if state.overview && raw == Keysym::Escape {
                                // Escape is the universal "get out": with no
                                // submap active, it leaves the overview
                                // (mirrors the submap Escape hatch above).
                                return FilterResult::Intercept(SubmapInput::OverviewExit);
                            } else if let Some(action) = state.config.lookup_bind(
                                modifiers,
                                press(raw),
                                &state.key_table,
                                state.is_session(),
                            ) {
                                return FilterResult::Intercept(SubmapInput::Action(action));
                            }
                        }
                        FilterResult::Forward
                    },
                );

                if let Some(input) = action {
                    match input {
                        SubmapInput::Action(a) => {
                            // A one-shot submap exits after its first bound
                            // action (unless the action itself switched/exited
                            // the submap). Root actions run with no submap
                            // active, so `oneshot` is None for them — no-op.
                            // Showing help is not that action: F1 in a
                            // one-shot submap keeps it open.
                            let keeps = matches!(a, KeyAction::HelpToggle);
                            let oneshot = self.active_submap.clone().filter(|n| {
                                !keeps && self.config.submap(n).map(|s| s.oneshot).unwrap_or(false)
                            });
                            self.handle_action(a, ActionSource::Key);
                            if let Some(name) = oneshot {
                                if self.active_submap.as_deref() == Some(name.as_str()) {
                                    self.trace.log("submap exit (oneshot)");
                                    self.ipc.emit(&atlas_ipc::Event::Submap {
                                        state: "exit".into(),
                                        name: None,
                                    });
                                    self.set_active_submap(None);
                                }
                            }
                        }
                        SubmapInput::Exit => {
                            self.trace.log("submap exit");
                            self.ipc.emit(&atlas_ipc::Event::Submap {
                                state: "exit".into(),
                                name: None,
                            });
                            self.set_active_submap(None);
                        }
                        SubmapInput::OverviewExit => self.overview_set(false),
                        SubmapInput::LabelJump(id) => {
                            self.exit_labels();
                            self.focus_window(id);
                        }
                        SubmapInput::LabelCancel => self.exit_labels(),
                        SubmapInput::Prompt(verb, name) => {
                            self.key_prompt = None;
                            self.handle_action(verb.with_name(name), ActionSource::Key);
                        }
                        SubmapInput::PromptCancel => {
                            self.key_prompt = None;
                            self.trace.log("prompt cancelled");
                        }
                        SubmapInput::Swallow => {}
                    }
                }
                if self.overlay_signature() != overlay_before {
                    self.schedule_render();
                }
            }
            InputEvent::PointerMotion { event, .. } => {
                // RELATIVE motion (libinput, DRM): accumulate the delta in the
                // COMBINED screen space and clamp to the union of all outputs,
                // so the pointer crosses freely between monitors. `pointer_moved`
                // picks the output it landed on.
                let bounds = self.global_bounds();
                let mut global = self.last_pointer_screen + event.delta();
                global.x = global.x.clamp(0.0, (bounds.size.w.max(1) - 1) as f64);
                global.y = global.y.clamp(0.0, (bounds.size.h.max(1) - 1) as f64);
                let relative = Some((event.delta(), event.delta_unaccel(), event.time()));
                self.pointer_moved(global, event.time(), relative);
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                // ABSOLUTE motion (winit): map the device position into output
                // px. winit is a single output at the origin, so that IS the
                // global position. Finish reading `state.space` first.
                let Some(output) = self.space.outputs().next() else {
                    return;
                };
                let size = self.space.output_geometry(output).unwrap().size;
                let global = event.position_transformed(size);
                // winit absolute motion has no relative delta.
                self.pointer_moved(global, event.time(), None);
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let keyboard = self.seat.get_keyboard().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();

                // While locked, the click goes only to the lock surface (the
                // last motion already focused it) — no focus changes, no
                // overview interaction.
                if self.locked {
                    pointer.button(
                        self,
                        &ButtonEvent { button, state: button_state, serial, time: event.time() },
                    );
                    pointer.frame(self);
                    return;
                }

                // Overview drag (M4d-2): a press RECORDS the hit (window +
                // plane + coord + screen pos), it does NOT act. The decision
                // — click-to-jump vs cross-plane move vs cancel — happens at
                // release (below). Hit-test the grid in SCREEN coords
                // (last_pointer_screen is the raw output position;
                // pointer.current_location() would be active-plane PLANE
                // coords — wrong for the grid). A press outside every cell
                // records nothing. Either way we RETURN, never falling
                // through to the normal click-to-focus path.
                if ButtonState::Pressed == button_state && self.overview {
                    // The plane's reference size is the active output's
                    // USABLE area (set_reference_size_all). The overview render
                    // feeds overview_grid the FULL output size, so with a bar
                    // reserving space the hit-test grid and the drawn grid
                    // disagree near cell edges (BUG-25, not fixed yet).
                    let out = self.active_plane_layout().reference_size();
                    let planes: Vec<_> =
                        self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                    let grid = crate::overview::overview_grid(&planes, out);
                    // global -> active-output-local (the grid is drawn per output).
                    let opos = {
                        let Some(os) = self.active_output_state() else {
                            pointer.frame(self);
                            return;
                        };
                        os.global_pos
                    };
                    let screen = self.last_pointer_screen - opos.to_f64();
                    let spt = atlas_layout::Point { x: screen.x as i32, y: screen.y as i32 };
                    self.overview_drag =
                        crate::overview::overview_hit(&grid, spt).map(|(plane, coord)| {
                            // the window under the press point on that plane, if any
                            let window = self
                                .planes
                                .iter()
                                .find(|p| p.id == plane)
                                .and_then(|p| {
                                    p.layout.placements().into_iter().find(|(_, r)| {
                                        coord.x >= r.x
                                            && coord.x < r.x + r.w
                                            && coord.y >= r.y
                                            && coord.y < r.y + r.h
                                    })
                                })
                                .map(|(id, _)| id);
                            crate::state::OverviewDrag {
                                window,
                                from_plane: plane,
                                coord,
                                start_screen: spt,
                            }
                        });
                    pointer.frame(self);
                    return;
                }

                // Overview drag release: take the recorded press and decide.
                // drag_outcome (pure) returns Move (cross-plane drag with a
                // window) / Jump (no movement → click feel, M4d-1) / Cancel
                // (in-cell drag or off-grid). RETURNS, never falling through.
                if ButtonState::Released == button_state && self.overview {
                    if let Some(d) = self.overview_drag.take() {
                        let out = self.active_plane_layout().reference_size();
                        let planes: Vec<_> =
                            self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                        let grid = crate::overview::overview_grid(&planes, out);
                        let opos = {
                            let Some(os) = self.active_output_state() else {
                                return;
                            };
                            os.global_pos
                        };
                        let screen = self.last_pointer_screen - opos.to_f64();
                        let ept = atlas_layout::Point { x: screen.x as i32, y: screen.y as i32 };
                        let hit = crate::overview::overview_hit(&grid, ept);
                        match crate::overview::drag_outcome(
                            d.window.is_some(),
                            d.from_plane,
                            d.start_screen,
                            ept,
                            hit,
                            OVERVIEW_DRAG_THRESHOLD,
                        ) {
                            crate::overview::DragOutcome::Move(to) => {
                                // guard a stale id (window closed mid-drag)
                                if let Some(id) =
                                    d.window.filter(|id| self.windows.iter().any(|(w, _)| w == id))
                                {
                                    self.move_window_to_plane(id, d.from_plane, to);
                                }
                            }
                            crate::overview::DragOutcome::Jump => {
                                self.overview_jump(d.from_plane, d.coord);
                            }
                            crate::overview::DragOutcome::Cancel => {}
                        }
                    }
                    pointer.frame(self);
                    return;
                }

                if ButtonState::Pressed == button_state && !pointer.is_grabbed() {
                    let on_layer = pointer.current_focus().and_then(|s| self.layer_pressed(&s));
                    if let Some((surface, interactivity, on_its_menu)) = on_layer {
                        // A press on a layer surface (a bar, a panel, or one
                        // of its menus) never focuses a window, even one
                        // under it on the plane. An on-demand one takes the
                        // keyboard until a window is clicked or the focus
                        // moves (`update_focus`).
                        if crate::handlers::layer_shell::takes_keyboard_on_click(
                            interactivity,
                            on_its_menu,
                        ) {
                            self.layer_focus = Some(crate::handlers::layer_shell::LayerFocus {
                                surface: surface.clone(),
                                focus_at_click: self.active_layout().focused(),
                            });
                            keyboard.set_focus(self, Some(surface.into()), serial);
                        }
                    } else if let Some(window) =
                        self.space.element_under(pointer.current_location()).map(|(w, _)| w.clone())
                    {
                        // A click on a window takes the keyboard back from a
                        // layer surface.
                        self.layer_focus = None;
                        // Match by the window's wl_surface (works for both
                        // Wayland and X11 kinds). `None` for an X11
                        // override-redirect window (a menu) under the pointer —
                        // it isn't a managed toplevel, so it can't take the
                        // tiling focus; the press still forwards to it below.
                        if let Some(id) = window.wl_surface().and_then(|s| self.id_for_surface(&s))
                        {
                            self.active_layout_mut().set_focus(id);
                            self.sync_layout();
                            // No drag grabs under fullscreen: they'd mutate the covered layout invisibly.
                            let drag_ok = self.fullscreen.is_none() && self.mod_held();
                            // Mod+drag on a float: left moves, right resizes.
                            // The press is NOT forwarded below — the grab
                            // owns it from here.
                            if drag_ok
                                && (button == BTN_LEFT || button == BTN_RIGHT)
                                && self.active_layout().is_floating(id)
                            {
                                let rect = self.active_layout().float_rect(id).unwrap();
                                // Pointer location IS plane coordinates:
                                // windows are mapped into the Space at their
                                // plane rects and the output sits at the
                                // viewport offset.
                                let loc = pointer.current_location();
                                let mode = if button == BTN_LEFT {
                                    if self.trace.is_enabled() {
                                        self.trace.log(&format!("grab move-float id={id:?}"));
                                    }
                                    self.drag_resize = None;
                                    crate::grabs::DragMode::MoveFloat {
                                        id,
                                        initial: atlas_layout::Point { x: rect.x, y: rect.y },
                                    }
                                } else {
                                    // Resize from the quadrant under the pointer.
                                    let (edge_x, edge_y) = atlas_layout::float_resize_edges(
                                        rect,
                                        atlas_layout::Point { x: loc.x as i32, y: loc.y as i32 },
                                    );
                                    if self.trace.is_enabled() {
                                        self.trace.log(&format!(
                                            "grab resize-float id={id:?} edges=({edge_x},{edge_y})"
                                        ));
                                    }
                                    crate::grabs::DragMode::ResizeFloat {
                                        id,
                                        initial: rect,
                                        edge_x,
                                        edge_y,
                                    }
                                };
                                let grab = crate::grabs::PlaneDragGrab {
                                    start_data: smithay::input::pointer::GrabStartData {
                                        focus: None,
                                        button,
                                        location: loc,
                                    },
                                    mode,
                                };
                                grab.start(self, &pointer, serial);
                                return;
                            }
                            // Mod+RightClick on a tiled window: drag the
                            // two seams nearest the pointer (resolved
                            // innermost-first by the layout).
                            if drag_ok && button == BTN_RIGHT {
                                let loc = pointer.current_location();
                                let at = atlas_layout::Point { x: loc.x as i32, y: loc.y as i32 };
                                if let Some(seams) = self.active_layout().seam_grab(id, at) {
                                    if self.trace.is_enabled() {
                                        self.trace.log(&format!(
                                            "grab seam x={:?} y={:?}",
                                            seams.x, seams.y
                                        ));
                                    }
                                    let grab = crate::grabs::PlaneDragGrab {
                                        start_data: smithay::input::pointer::GrabStartData {
                                            focus: None,
                                            button,
                                            location: loc,
                                        },
                                        mode: crate::grabs::DragMode::Seam(seams),
                                    };
                                    grab.start(self, &pointer, serial);
                                    return;
                                }
                                // seam_grab returning None for a tiled
                                // window shouldn't happen — fall through
                                // to normal click handling rather than
                                // panic.
                            }
                        } else {
                            self.space.raise_element(&window, true);
                            // Focus by surface kind: an X11 window (incl. an
                            // override-redirect menu wanting key events) is
                            // focused as an X11Surface so smithay sets the X11
                            // input focus / take-focus; Wayland as before.
                            keyboard.set_focus(
                                self,
                                crate::focus::KeyboardFocusTarget::for_window(&window),
                                serial,
                            );
                        }
                    }
                    // A press on empty canvas leaves the focus alone
                    // (BUG-64): the focused window keeps its border, its
                    // activation and the keyboard.
                };

                pointer.button(
                    self,
                    &ButtonEvent { button, state: button_state, serial, time: event.time() },
                );
                pointer.frame(self);
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();

                let horizontal_amount = event.amount(Axis::Horizontal).unwrap_or_else(|| {
                    event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.
                });
                let vertical_amount = event.amount(Axis::Vertical).unwrap_or_else(|| {
                    event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.
                });

                // Mod+scroll steps the zoom ladder: wheel up (negative)
                // zooms in, down zooms out. The event is swallowed — the
                // client under the pointer never sees it. Disabled while
                // locked (the scroll forwards to the lock surface instead).
                if !self.locked && self.mod_held() && vertical_amount != 0.0 {
                    if source == AxisSource::Finger {
                        // Touchpad: a continuous zoom around the pointer. A
                        // swipe sends dozens of events; stepping the whole
                        // ladder per event raced into the overview (BUG-33).
                        let z = self.viewport().map(|v| v.zoom()).unwrap_or(1.0);
                        self.zoom_around_pointer(crate::gestures::smooth_zoom(z, vertical_amount));
                    } else {
                        self.handle_action(
                            KeyAction::ZoomLadder(vertical_amount > 0.0),
                            ActionSource::Key,
                        );
                    }
                    return;
                }

                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

                let mut frame = AxisFrame::new(event.time()).source(source);
                if horizontal_amount != 0.0 {
                    frame = frame.value(Axis::Horizontal, horizontal_amount);
                    if let Some(discrete) = horizontal_amount_discrete {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical_amount != 0.0 {
                    frame = frame.value(Axis::Vertical, vertical_amount);
                    if let Some(discrete) = vertical_amount_discrete {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }

                if source == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }

                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            // Touchscreen: touch acts as a first-class pointer. Touch maps to the
            // ACTIVE output (single-touchscreen laptops; per-device output
            // mapping is issue #33). Plane space is the "global" input space
            // (see pointer_moved). Fingers go to the client until their count
            // is one the `gestures` block claims (3+, like the touchpad): that
            // cancels the client's sequence and starts atlaswm's gesture
            // (`gestures::classify_touch`, `touch_latched`, below).
            InputEvent::TouchDown { event, .. } => {
                let Some(touch) = self.seat.get_touch() else {
                    return;
                };
                if self.outputs.is_empty() {
                    return;
                }
                let idx = self.index_of_output(self.active_output).unwrap_or(0);
                let local = event.position_transformed(self.output_size(idx));
                let serial = SERIAL_COUNTER.next_serial();
                let time = event.time();
                let slot = event.slot();

                if self.locked {
                    // Only the lock surface sees touch (screen-space at origin).
                    let name = self.outputs[idx].output.name();
                    let focus = self
                        .lock_surface_for(&name)
                        .map(|ls| (ls.wl_surface().clone(), (0.0, 0.0).into()));
                    touch.down(self, focus, &TouchDownEvt { slot, location: local, serial, time });
                    touch.frame(self);
                    return;
                }
                if self.overview {
                    // Tap = jump to the window/plane under the finger (the touch
                    // analog of click-to-jump). No touch sequence is started.
                    let out = self.active_plane_layout().reference_size();
                    let planes: Vec<_> =
                        self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                    let grid = crate::overview::overview_grid(&planes, out);
                    let spt = atlas_layout::Point { x: local.x as i32, y: local.y as i32 };
                    if let Some((plane, coord)) = crate::overview::overview_hit(&grid, spt) {
                        let win = self.planes.iter().find(|p| p.id == plane).and_then(|p| {
                            p.layout.placements().into_iter().find(|(_, r)| {
                                coord.x >= r.x
                                    && coord.x < r.x + r.w
                                    && coord.y >= r.y
                                    && coord.y < r.y + r.h
                            })
                        });
                        match win {
                            Some((id, _)) => self.focus_window(id),
                            None => self.overview_jump(plane, coord),
                        }
                    }
                    return;
                }
                // Normal view — gesture-aware.
                self.touch_points.insert(slot, local);
                let fingers = self.touch_points.len();
                match crate::gestures::classify_touch(fingers, self.config.gestures) {
                    Some(kind) => {
                        // A count the config claims: atlaswm's gesture. Cancel
                        // the app's sequence once (no stray tap or drag), then
                        // pick the gesture and (re)baseline. Fingers land a few
                        // ms apart, so a landing finger re-picks it. Latched
                        // until every finger lifts.
                        if !self.touch_latched {
                            touch.cancel(self);
                            self.touch_latched = true;
                        }
                        self.touch_kind = Some(kind);
                        self.touch_gesture = self.touch_gesture_baseline();
                        return;
                    }
                    None if self.touch_latched => {
                        // An unclaimed count after a gesture started: the app's
                        // sequence is gone, so the touch is inert until all lift.
                        self.touch_kind = None;
                        self.touch_gesture = None;
                        return;
                    }
                    None => {}
                }
                // The app's touch: the first finger focuses the window under
                // it (like a click); every finger goes to the surface under it.
                let (pos, under) = self.touch_plane_focus(idx, local);
                if fingers == 1 {
                    if let Some(id) = self
                        .space
                        .element_under(pos)
                        .and_then(|(w, _)| w.wl_surface().and_then(|s| self.id_for_surface(&s)))
                    {
                        self.active_layout_mut().set_focus(id);
                        self.sync_layout();
                    }
                }
                touch.down(self, under, &TouchDownEvt { slot, location: pos, serial, time });
                touch.frame(self);
            }
            InputEvent::TouchMotion { event, .. } => {
                let Some(touch) = self.seat.get_touch() else {
                    return;
                };
                // In overview the down did a jump (no sequence); ignore motion.
                if self.outputs.is_empty() || self.overview {
                    return;
                }
                let idx = self.index_of_output(self.active_output).unwrap_or(0);
                let local = event.position_transformed(self.output_size(idx));
                let time = event.time();
                let slot = event.slot();
                if self.locked {
                    let name = self.outputs[idx].output.name();
                    let f = self
                        .lock_surface_for(&name)
                        .map(|ls| (ls.wl_surface().clone(), (0.0, 0.0).into()));
                    touch.motion(self, f, &TouchMotionEvt { slot, location: local, time });
                    touch.frame(self);
                    return;
                }
                // Normal view — gesture-aware.
                if !self.touch_points.contains_key(&slot) {
                    return;
                }
                self.touch_points.insert(slot, local);
                if self.touch_latched {
                    // atlaswm's gesture (or its aftermath: one finger left).
                    if self.touch_gesture.is_some() {
                        self.apply_touch_gesture(idx);
                    }
                    return;
                }
                let (loc, focus) = self.touch_plane_focus(idx, local);
                touch.motion(self, focus, &TouchMotionEvt { slot, location: loc, time });
                touch.frame(self);
            }
            InputEvent::TouchUp { event, .. } => {
                let Some(touch) = self.seat.get_touch() else {
                    return;
                };
                let serial = SERIAL_COUNTER.next_serial();
                let slot = event.slot();
                let time = event.time();
                if self.locked {
                    touch.up(self, &TouchUpEvt { slot, serial, time });
                    touch.frame(self);
                    return;
                }
                if self.overview {
                    return; // the overview tap-jump started no sequence
                }
                // Normal view — gesture-aware.
                self.touch_points.remove(&slot);
                if !self.touch_latched {
                    // The app's sequence: every finger's up goes to it.
                    touch.up(self, &TouchUpEvt { slot, serial, time });
                    touch.frame(self);
                } else {
                    // atlaswm's gesture goes on with the fingers left
                    // (re-baselined, no jump); a lift never re-picks it. When
                    // the last one lifts, a switch swipe is decided, as on the
                    // touchpad.
                    let n = self.touch_points.len();
                    self.touch_gesture = if n >= 2 { self.touch_gesture_baseline() } else { None };
                    if n == 0 {
                        if let Some(crate::gestures::TouchKind::Switch { dx, dy }) = self.touch_kind
                        {
                            self.gesture_switch(crate::gestures::switch_outcome(dx, dy, false));
                        }
                        self.touch_kind = None;
                        self.touch_latched = false;
                    }
                }
            }
            InputEvent::TouchFrame { .. } => {
                if let Some(touch) = self.seat.get_touch() {
                    touch.frame(self);
                }
            }
            InputEvent::TouchCancel { .. } => {
                if let Some(touch) = self.seat.get_touch() {
                    touch.cancel(self);
                }
                self.reset_touch_tracking();
            }
            // Touchpad gestures (FUNC-09): classified once at begin
            // (`gestures.rs`); the compositor keeps 3+ finger swipes/pinches it
            // is configured for and forwards everything else to the client.
            InputEvent::GestureSwipeBegin { event } => {
                let fingers = event.fingers();
                let mode = if self.locked {
                    GestureMode::Forward
                } else {
                    crate::gestures::classify_swipe(fingers, self.config.gestures)
                };
                self.gesture = Some(mode);
                self.gesture_rem = (0.0, 0.0);
                if mode == GestureMode::Forward {
                    let pointer = self.seat.get_pointer().unwrap();
                    let serial = SERIAL_COUNTER.next_serial();
                    let ev = PtrSwipeBegin { serial, time: Event::time(&event), fingers };
                    pointer.gesture_swipe_begin(self, &ev);
                }
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let d = event.delta();
                match self.gesture {
                    Some(GestureMode::Pan) => self.gesture_pan(d.x, d.y),
                    Some(GestureMode::Switch { dx, dy }) => {
                        self.gesture = Some(GestureMode::Switch { dx: dx + d.x, dy: dy + d.y });
                    }
                    _ => {
                        let pointer = self.seat.get_pointer().unwrap();
                        let ev = PtrSwipeUpdate { time: Event::time(&event), delta: d };
                        pointer.gesture_swipe_update(self, &ev);
                    }
                }
            }
            InputEvent::GestureSwipeEnd { event } => match self.gesture.take() {
                Some(GestureMode::Switch { dx, dy }) => {
                    let outcome = crate::gestures::switch_outcome(dx, dy, event.cancelled());
                    self.gesture_switch(outcome);
                }
                Some(GestureMode::Pan) | Some(GestureMode::Zoom { .. }) => {}
                _ => {
                    let pointer = self.seat.get_pointer().unwrap();
                    let serial = SERIAL_COUNTER.next_serial();
                    let ev = PtrSwipeEnd {
                        serial,
                        time: Event::time(&event),
                        cancelled: event.cancelled(),
                    };
                    pointer.gesture_swipe_end(self, &ev);
                }
            },
            InputEvent::GesturePinchBegin { event } => {
                let fingers = event.fingers();
                let zoom = self.viewport().map(|v| v.zoom()).unwrap_or(1.0);
                let mode = if self.locked {
                    GestureMode::Forward
                } else {
                    crate::gestures::classify_pinch(fingers, self.config.gestures, zoom)
                };
                self.gesture = Some(mode);
                if mode == GestureMode::Forward {
                    let pointer = self.seat.get_pointer().unwrap();
                    let serial = SERIAL_COUNTER.next_serial();
                    let ev = PtrPinchBegin { serial, time: Event::time(&event), fingers };
                    pointer.gesture_pinch_begin(self, &ev);
                }
            }
            InputEvent::GesturePinchUpdate { event } => match self.gesture {
                Some(GestureMode::Zoom { start }) => {
                    self.zoom_around_pointer(start * event.scale() as f32);
                }
                _ => {
                    let pointer = self.seat.get_pointer().unwrap();
                    let ev = PtrPinchUpdate {
                        time: Event::time(&event),
                        delta: event.delta(),
                        scale: event.scale(),
                        rotation: event.rotation(),
                    };
                    pointer.gesture_pinch_update(self, &ev);
                }
            },
            InputEvent::GesturePinchEnd { event } => match self.gesture.take() {
                Some(GestureMode::Zoom { .. }) => {}
                _ => {
                    let pointer = self.seat.get_pointer().unwrap();
                    let serial = SERIAL_COUNTER.next_serial();
                    let ev = PtrPinchEnd {
                        serial,
                        time: Event::time(&event),
                        cancelled: event.cancelled(),
                    };
                    pointer.gesture_pinch_end(self, &ev);
                }
            },
            // Drawing tablet (FUNC-34; ported from anvil). The pen maps to the
            // active output and moves the pointer; tool events go to the
            // surface under it with pressure / tilt / buttons.
            InputEvent::TabletToolAxis { event } => {
                if let Some((under, location)) = self.tablet_move(&event) {
                    if let Some(tool) = self.seat.tablet_seat().get_tool(&event.tool()) {
                        tool.axis(self, tablet_axis_frame(&event));
                        let serial = SERIAL_COUNTER.next_serial();
                        let ev = TabletMotion { location, serial, time: Event::time(&event) };
                        tool.motion(self, under, &ev);
                        tool.frame(self, Event::time(&event));
                    }
                }
            }
            InputEvent::TabletToolProximity { event } => {
                if let Some((under, location)) = self.tablet_move(&event) {
                    let tablet_seat = self.seat.tablet_seat();
                    let dh = self.display_handle.clone();
                    let descriptor = event.tool();
                    let tool = tablet_seat
                        .get_tool(&descriptor)
                        .unwrap_or_else(|| tablet_seat.add_wp_tool(self, &dh, &descriptor));
                    let tablet = tablet_seat.get_tablet(&TabletDescriptor::from(&event.device()));
                    let time = Event::time(&event);
                    if let Some(tablet) = tablet {
                        let serial = SERIAL_COUNTER.next_serial();
                        match event.state() {
                            ProximityState::In => {
                                let axis = Some(tablet_axis_frame(&event));
                                let ev = TabletProximityIn { location, axis, serial, time };
                                tool.proximity_in(self, under, tablet, &ev);
                            }
                            ProximityState::Out => {
                                tool.proximity_out(self, &TabletProximityOut { serial, time });
                            }
                        }
                        tool.frame(self, time);
                    }
                }
            }
            InputEvent::TabletToolTip { event } => {
                if let Some(tool) = self.seat.tablet_seat().get_tool(&event.tool()) {
                    let serial = SERIAL_COUNTER.next_serial();
                    let time = Event::time(&event);
                    match event.tip_state() {
                        TabletToolTipState::Down => {
                            tool.down(self, &TabletDown { serial, time });
                            // A pen tap focuses the window under it, like a click.
                            let at = self.seat.get_pointer().unwrap().current_location();
                            if let Some(id) = self.space.element_under(at).and_then(|(w, _)| {
                                w.wl_surface().and_then(|s| self.id_for_surface(&s))
                            }) {
                                self.active_layout_mut().set_focus(id);
                                self.sync_layout();
                            }
                        }
                        TabletToolTipState::Up => tool.up(self, &TabletUp { serial, time }),
                    }
                    tool.frame(self, time);
                }
            }
            InputEvent::TabletToolButton { event } => {
                if let Some(tool) = self.seat.tablet_seat().get_tool(&event.tool()) {
                    let time = Event::time(&event);
                    let ev = TabletButton {
                        serial: SERIAL_COUNTER.next_serial(),
                        button: event.button(),
                        state: event.button_state(),
                        time,
                    };
                    tool.button(self, &ev);
                    tool.frame(self, time);
                }
            }
            // Hold gestures are never claimed: forward them as-is.
            InputEvent::GestureHoldBegin { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                let serial = SERIAL_COUNTER.next_serial();
                let ev =
                    PtrHoldBegin { serial, time: Event::time(&event), fingers: event.fingers() };
                pointer.gesture_hold_begin(self, &ev);
            }
            InputEvent::GestureHoldEnd { event } => {
                let pointer = self.seat.get_pointer().unwrap();
                let serial = SERIAL_COUNTER.next_serial();
                let ev =
                    PtrHoldEnd { serial, time: Event::time(&event), cancelled: event.cancelled() };
                pointer.gesture_hold_end(self, &ev);
            }
            _ => {}
        }

        // Any input may have moved the cursor (DRM sprite), panned/zoomed, or
        // had a layout effect — render once (commit-driven).
        self.schedule_render();
    }

    pub(crate) fn handle_action(&mut self, action: KeyAction, source: ActionSource) {
        let overlay_before = self.overlay_signature();
        self.dispatch_action(action, source);
        if self.overlay_signature() != overlay_before {
            self.schedule_render();
        }
        // Debug builds (nested dev + scripts/test-drm.sh) re-check every plane's
        // layout after each action (TECH-02). Report, don't panic: a debug_assert
        // would take a TTY test session down on the first corruption.
        #[cfg(debug_assertions)]
        self.report_layout_invariants();
    }

    /// The first layout-invariant violation of the session, logged with the
    /// flight recorder (the action that caused it is its last line). Later
    /// ones are suppressed so a corrupt tree can't spam the log. Known open
    /// bugs are tolerated by `check_invariants` itself.
    #[cfg(debug_assertions)]
    fn report_layout_invariants(&self) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static REPORTED: AtomicBool = AtomicBool::new(false);
        if REPORTED.load(Ordering::Relaxed) {
            return;
        }
        for plane in &self.planes {
            if let Err(e) = plane.layout.check_invariants() {
                REPORTED.store(true, Ordering::Relaxed);
                tracing::error!(plane = plane.id.0, "layout invariant violated: {e}");
                crate::trace::dump_recent("layout invariant violated");
                return;
            }
        }
    }

    /// Why `action` can't run now, or None (see the free `action_blocked`).
    pub(crate) fn action_blocked(&self, action: &KeyAction) -> Option<&'static str> {
        action_blocked(action, self.outputs.is_empty(), self.locked, self.overview)
    }

    fn dispatch_action(&mut self, action: KeyAction, source: ActionSource) {
        if self.trace.is_enabled() {
            let src = match source {
                ActionSource::Key => "key",
                ActionSource::Ipc => "ipc",
            };
            let ctx = match &self.active_submap {
                Some(name) => format!(" (submap: {name})"),
                None => String::new(),
            };
            self.trace.log(&format!("{src} {action:?}{ctx}"));
        }
        if self.action_blocked(&action).is_some() {
            return;
        }
        match action {
            KeyAction::Spawn { mode } => {
                self.next_insert = mode;
                let child = spawn_terminal(self.xdisplay.as_deref());
                self.adopt_child(child);
            }
            KeyAction::SpawnNewGroup => {
                // New group anchored at the active output's viewport top-left.
                let origin = {
                    let Some(vp) = self.viewport() else {
                        return;
                    };
                    vp.pan_point()
                };
                self.next_insert = crate::state::InsertMode::NewGroup { origin };
                let child = spawn_terminal(self.xdisplay.as_deref());
                self.adopt_child(child);
            }
            KeyAction::SpawnCmd(cmd) => {
                // Run through the shell so a launcher's args/quoting work like
                // Hyprland's `exec`. The child inherits WAYLAND_DISPLAY /
                // ATLASWM_SOCKET, so it connects to this session.
                let child =
                    spawn_command(&["sh".into(), "-c".into(), cmd], self.xdisplay.as_deref());
                self.adopt_child(child);
            }
            KeyAction::Focus(dir) => {
                if self.overview {
                    // In overview, directional keys navigate the plane grid
                    // SPATIALLY: move the active plane (the accent frame follows);
                    // leaving the overview lands on it. Same grid the overview
                    // render/hit-test use (reference_size).
                    let out = self.active_plane_layout().reference_size();
                    let planes: Vec<_> =
                        self.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                    let grid = crate::overview::overview_grid(&planes, out);
                    if let Some(target) =
                        crate::overview::overview_neighbor(&grid, self.active, dir)
                    {
                        self.switch_plane(target);
                    }
                } else {
                    self.active_layout_mut().focus_dir(dir);
                    self.scroll_to_focus();
                    self.sync_layout();
                }
            }
            KeyAction::Move(dir) => {
                self.active_layout_mut().move_window_dir(dir);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::CycleWidth(forward) => {
                self.active_layout_mut().cycle_column_width(forward);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::WidthSet(ratio) => {
                self.active_layout_mut().set_column_width_ratio(ratio);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::HeightSet(ratio) => {
                self.active_layout_mut().set_row_height_ratio(ratio);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::Maximize => {
                let layout = self.active_layout_mut();
                layout.set_column_width_ratio(1.0);
                layout.set_row_height_ratio(1.0);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::FocusRowFirst => {
                self.active_layout_mut().focus_row_first();
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::FocusRowLast => {
                self.active_layout_mut().focus_row_last();
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::WidthCycle(ratios) => {
                self.active_layout_mut().cycle_column_width_ratios(&ratios);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::HeightCycle(ratios) => {
                self.active_layout_mut().cycle_row_height_ratios(&ratios);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::Pan(dx, dy) => {
                if let Some(vp) = self.viewport_mut() {
                    vp.pan(dx, dy);
                }
                self.sync_layout();
            }
            KeyAction::Close => {
                if let Some(window) =
                    self.active_layout().focused().and_then(|id| self.window_for(id))
                {
                    // Surface-kind-aware: xdg send_close vs X11 close.
                    match window.underlying_surface() {
                        smithay::desktop::WindowSurface::Wayland(toplevel) => toplevel.send_close(),
                        smithay::desktop::WindowSurface::X11(x11) => {
                            let _ = x11.close();
                        }
                    }
                }
            }
            KeyAction::Quit => {
                self.quit();
            }
            KeyAction::VtSwitch(n) => {
                // Switch VT via the libseat session (DRM only). atlaswm pauses
                // cleanly via the session notifier (PauseSession). No-op nested.
                use smithay::backend::session::Session;
                if let Some(crate::backend::Backend::Drm(backend)) = self.backend.as_mut() {
                    if let Err(e) = backend.session.change_vt(n) {
                        tracing::warn!("vt-switch to {n} failed: {e}");
                    }
                }
                if self.trace.is_enabled() {
                    self.trace.log(&format!("vt-switch {n}"));
                }
            }
            KeyAction::ToggleTabs => {
                self.active_layout_mut().toggle_tabbed();
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::TabCycle(forward) => {
                // tab_cycle does NOT auto-scroll in the layout (cycling tabs
                // keeps the cell in place), so the shell doesn't either.
                self.active_layout_mut().tab_cycle(forward);
                self.sync_layout();
            }
            KeyAction::Eject(dir) => {
                self.active_layout_mut().eject_dir(dir);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::ToggleFloat => {
                self.active_layout_mut().toggle_floating();
                if self.trace.is_enabled() {
                    let line = match self.active_layout().focused() {
                        Some(id) => format!(
                            "float toggle {id:?} -> {}",
                            if self.active_layout().is_floating(id) { "on" } else { "off" }
                        ),
                        None => "float toggle (no focus)".to_string(),
                    };
                    self.trace.log(&line);
                }
                if let Some(id) = self.active_layout().focused() {
                    let change =
                        if self.active_layout().is_floating(id) { "float-on" } else { "float-off" };
                    self.ipc
                        .emit(&atlas_ipc::Event::Window { id: id.raw(), change: change.into() });
                }
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::ToggleFullscreen => {
                let target = match self.fullscreen {
                    Some(_) => None,
                    None => self.active_layout().focused(),
                };
                self.set_fullscreen(target);
            }
            KeyAction::Submap(name) => {
                if self.trace.is_enabled() {
                    self.trace.log(&format!("submap enter {name}"));
                }
                self.ipc.emit(&atlas_ipc::Event::Submap {
                    state: "enter".into(),
                    name: Some(name.clone()),
                });
                self.set_active_submap(Some(name));
                // Entering a (resize) submap resets the highlight to the focused
                // window; the first resize press sets it to the actual target.
                self.resize_highlight = None;
            }
            KeyAction::SubmapExit => self.exit_key_modes(),
            KeyAction::ResizeX(grow) => {
                // active_layout_mut borrows all of self, so the step
                // scalars (also off self) must be copied out first.
                let (px, share) = (self.config.resize_step_px, self.config.resize_step_share);
                let target =
                    self.active_layout_mut().resize_focused(atlas_layout::Axis::X, grow, px, share);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("  -> {target:?}"));
                }
                self.resize_highlight = target;
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::ResizeY(grow) => {
                let (px, share) = (self.config.resize_step_px, self.config.resize_step_share);
                let target =
                    self.active_layout_mut().resize_focused(atlas_layout::Axis::Y, grow, px, share);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("  -> {target:?}"));
                }
                self.resize_highlight = target;
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::ResizeRow(grow) => {
                let px = self.config.resize_step_px;
                let target = self.active_layout_mut().resize_row(grow, px);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("  -> {target:?}"));
                }
                self.resize_highlight = target;
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::ZoomLadder(forward) => {
                if self.overview {
                    // zoom-in (forward == false) leaves overview to the
                    // active plane's fit; zoom-out is a no-op (already the
                    // outermost rung).
                    if !forward {
                        self.overview_set(false);
                    }
                    return;
                }
                if forward && self.viewport().is_some_and(|vp| vp.at_fit()) {
                    // already at the fit rung → next step out is overview
                    self.overview_set(true);
                    return;
                }
                // The fit rung needs the active view's content bbox.
                let steps = self.config.zoom_steps.clone();
                let bbox = self.active_layout().content_bbox();
                // Capture the displayed view before the op so the zoom (and the
                // pan that moves with it) glide together from where it is now.
                let now = self.start_time.elapsed();
                let Some((old_pan, old_zoom)) = self.displayed_view(now) else {
                    return;
                };
                let f = {
                    let Some(vp) = self.viewport_mut() else {
                        return;
                    };
                    // None: already at that end of the ladder (zoom-in at
                    // 100 %) — leave the view, pan included, where it is.
                    let Some(f) = vp.zoom_ladder(forward, &steps, bbox) else {
                        return;
                    };
                    f
                };
                // Step rungs scroll to focus; the fit rung centers on the bbox.
                if !self.viewport().is_some_and(|vp| vp.at_fit()) {
                    self.settle_pan_to_focus();
                }
                self.animate_view_from(old_pan, old_zoom, now);
                if self.trace.is_enabled() {
                    let fit =
                        if self.viewport().is_some_and(|vp| vp.at_fit()) { " (fit)" } else { "" };
                    self.trace.log(&format!("  -> zoom {f:.2}{fit}"));
                }
                self.sync_layout();
            }
            KeyAction::ZoomFit => {
                // fit centers on the content bbox — no scroll-to-focus.
                let bbox = self.active_layout().content_bbox();
                let now = self.start_time.elapsed();
                let Some((old_pan, old_zoom)) = self.displayed_view(now) else {
                    return;
                };
                let f = {
                    let Some(vp) = self.viewport_mut() else {
                        return;
                    };
                    vp.zoom_fit(bbox)
                };
                self.animate_view_from(old_pan, old_zoom, now);
                if self.trace.is_enabled() {
                    self.trace.log(&format!("  -> zoom fit {f:.2}"));
                }
                self.sync_layout();
            }
            KeyAction::ZoomReset => {
                let now = self.start_time.elapsed();
                let Some((old_pan, old_zoom)) = self.displayed_view(now) else {
                    return;
                };
                if let Some(vp) = self.viewport_mut() {
                    vp.zoom_reset();
                }
                self.settle_pan_to_focus();
                self.animate_view_from(old_pan, old_zoom, now);
                if self.trace.is_enabled() {
                    self.trace.log("  -> zoom 1.00");
                }
                self.sync_layout();
            }
            KeyAction::FitToggle => {
                // One key flips standard <-> fit-plane: reset to 100% if already
                // fit, else fit. Runs the ZoomReset / ZoomFit arm, glide included.
                let at_fit = self.viewport().is_some_and(|vp| vp.at_fit());
                let toggled = if at_fit { KeyAction::ZoomReset } else { KeyAction::ZoomFit };
                self.dispatch_action(toggled, source);
            }
            KeyAction::GroupNext => {
                self.active_layout_mut().group_next(true);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::GroupPrev => {
                self.active_layout_mut().group_next(false);
                self.scroll_to_focus();
                self.sync_layout();
            }
            KeyAction::GroupToPlaneNext => {
                self.move_focused_group_to_plane(true);
                self.trace_plane("group-to-next");
            }
            KeyAction::GroupToPlanePrev => {
                self.move_focused_group_to_plane(false);
                self.trace_plane("group-to-prev");
            }
            KeyAction::GroupToPlane(n) => {
                self.move_focused_group_to_plane_n(n);
                self.trace_plane("group-to-n");
            }
            KeyAction::GroupTagToggle(name) => self.group_tag(crate::state::TagVerb::Toggle(name)),
            KeyAction::GroupTagAdd(name) => self.group_tag(crate::state::TagVerb::Add(name)),
            KeyAction::GroupTagRemove(name) => self.group_tag(crate::state::TagVerb::Remove(name)),
            KeyAction::GroupTagClear => self.group_tag(crate::state::TagVerb::Clear),
            KeyAction::PlaneNext => {
                self.step_plane(true);
                self.trace_plane("next");
            }
            KeyAction::PlanePrev => {
                self.step_plane(false);
                self.trace_plane("prev");
            }
            KeyAction::PlaneBack => {
                if let Some(prev) = self.prev_plane {
                    self.dismiss_scratchpads();
                    self.switch_plane(prev);
                }
                self.trace_plane("back");
            }
            KeyAction::FocusUrgent => self.focus_urgent(),
            KeyAction::FocusBack => {
                if let Some(prev) = self.prev_focus {
                    self.focus_window(prev);
                }
            }
            KeyAction::PlaneCreate => {
                // A plane verb exits any scratchpad view first (gather or
                // summon — keeps self.active authoritative); no-op when none
                // is active.
                self.dismiss_scratchpads();
                // create_plane now emits the "created" event itself (so
                // autocreate paths announce planes too); switch_plane
                // still emits "switch".
                let id = self.create_plane();
                self.switch_plane(id);
                self.trace_plane("create");
            }
            KeyAction::PlaneClose => {
                self.close_active_plane();
                self.trace_plane("close");
            }
            KeyAction::WindowToPlaneNext => {
                self.move_focused_to_plane(true);
                self.trace_plane("move-next");
            }
            KeyAction::WindowToPlanePrev => {
                self.move_focused_to_plane(false);
                self.trace_plane("move-prev");
            }
            KeyAction::PlaneSwitch(n) => {
                self.switch_plane_n(n);
                self.trace_plane("switch-n");
            }
            KeyAction::FocusOutput(target) => self.focus_output(&target),
            KeyAction::WindowToOutput(target) => {
                self.move_focused_to_output(&target);
                self.trace_plane("move-to-output");
            }
            KeyAction::WindowToPlane(n) => {
                self.move_focused_to_plane_n(n);
                self.trace_plane("move-n");
            }
            KeyAction::TagToggle(name) => self.tag_focused(crate::state::TagVerb::Toggle(name)),
            KeyAction::TagAdd(name) => self.tag_focused(crate::state::TagVerb::Add(name)),
            KeyAction::TagRemove(name) => self.tag_focused(crate::state::TagVerb::Remove(name)),
            KeyAction::TagClear => self.tag_focused(crate::state::TagVerb::Clear),
            KeyAction::AnchorSet(name) => self.anchor_set(name),
            KeyAction::AnchorJump(name) => self.anchor_jump(name),
            KeyAction::AnchorClear(name) => self.anchor_clear(name),
            KeyAction::Prompt(verb) => {
                // The next key press names it (see the key filter).
                self.key_prompt = Some(verb);
            }
            KeyAction::MarkSet(name) => self.mark_set(name),
            KeyAction::MarkJump(name) => self.mark_jump(name),
            KeyAction::MarkClear(name) => self.mark_clear(name),
            KeyAction::FocusWindow(id) => self.focus_window(atlas_layout::WindowId::from_raw(id)),
            KeyAction::GatherToggle(tag) => self.gather_toggle(tag),
            KeyAction::GatherDismiss => self.gather_dismiss(),
            KeyAction::SummonToggle(tag) => self.summon_toggle(tag),
            KeyAction::SummonDismiss => self.summon_dismiss(),
            KeyAction::OverviewToggle => self.overview_toggle(),
            KeyAction::HelpToggle => self.help = !self.help,
            KeyAction::JumpToWindow => self.enter_labels(),
            KeyAction::JumpRecent => self.enter_recent_labels(),
            KeyAction::UnlockPointer => self.unlock_pointer(),
        }

        // Covers IPC-dispatched actions (and is a harmless, coalesced second
        // schedule for key-dispatched ones) — incl. viewport pans/zooms that
        // change pixels without `sync_layout`.
        self.schedule_render();
    }
}

/// The output a pointer motion belongs to (an index into the outputs): the
/// one under the pointer (`under`), or the current one in a gap between
/// outputs. A drag on the plane (`drag`, the output it started on) keeps its
/// output: crossing to a monitor showing another plane would switch the
/// active plane under it, and one showing the same plane at another pan or
/// zoom would jump its plane coordinates. The pointer keeps that output's
/// coordinates, extended past its edge, until the release.
fn motion_output(drag: Option<usize>, under: Option<usize>, current: usize) -> usize {
    drag.or(under).unwrap_or(current)
}

#[cfg(test)]
mod tests {
    use super::KeyAction;

    #[test]
    fn an_action_runs_when_nothing_blocks_it() {
        use super::action_blocked;
        assert_eq!(action_blocked(&KeyAction::Close, false, false, false), None);
    }

    #[test]
    fn a_locked_session_refuses_every_action_but_the_vt_switch() {
        use super::action_blocked;
        assert_eq!(
            action_blocked(&KeyAction::Close, false, true, false),
            Some("the session is locked")
        );
        assert_eq!(action_blocked(&KeyAction::VtSwitch(2), false, true, false), None);
    }

    #[test]
    fn with_no_monitor_only_quit_and_the_vt_switch_run() {
        use super::action_blocked;
        assert_eq!(
            action_blocked(&KeyAction::Close, true, false, false),
            Some("no monitor is connected")
        );
        assert_eq!(action_blocked(&KeyAction::Quit, true, false, false), None);
        assert_eq!(action_blocked(&KeyAction::VtSwitch(1), true, true, false), None);
    }

    #[test]
    fn the_overview_runs_only_navigation() {
        use super::action_blocked;
        assert_eq!(
            action_blocked(&KeyAction::Close, false, false, true),
            Some("not available in the overview")
        );
        assert_eq!(action_blocked(&KeyAction::PlaneNext, false, false, true), None);
        assert_eq!(action_blocked(&KeyAction::OverviewToggle, false, false, true), None);
    }

    #[test]
    fn a_drag_keeps_the_output_it_started_on() {
        use super::motion_output;
        assert_eq!(motion_output(None, Some(1), 0), 1, "no drag: the output under the pointer");
        assert_eq!(motion_output(None, None, 0), 0, "in a gap: stay");
        assert_eq!(motion_output(Some(0), Some(1), 0), 0, "a drag stays where it started");
    }

    #[test]
    fn prompt_names_are_single_letters_or_digits_keeping_case() {
        use super::{prompt_name, Keysym};
        assert_eq!(prompt_name(Keysym::a), Some("a".into()));
        assert_eq!(prompt_name(Keysym::A), Some("A".into())); // Shift = global mark
        assert_eq!(prompt_name(Keysym::_7), Some("7".into()));
        assert_eq!(prompt_name(Keysym::Escape), None); // cancels
        assert_eq!(prompt_name(Keysym::space), None);
        assert_eq!(prompt_name(Keysym::eacute), None); // letters only, no accents
    }

    #[test]
    fn bare_prompt_verbs_parse() {
        use super::PromptVerb;
        let p = |s| crate::config::parse_action(s, 200).unwrap();
        assert_eq!(p("mark-set"), KeyAction::Prompt(PromptVerb::MarkSet));
        assert_eq!(p("mark-jump"), KeyAction::Prompt(PromptVerb::MarkJump));
        assert_eq!(p("anchor-set"), KeyAction::Prompt(PromptVerb::AnchorSet));
        assert_eq!(p("anchor-jump"), KeyAction::Prompt(PromptVerb::AnchorJump));
        assert_eq!(p("mark-set:a"), KeyAction::MarkSet("a".into())); // explicit still works
    }

    #[test]
    fn vt_switch_is_allowed_while_locked() {
        assert!(KeyAction::VtSwitch(3).allowed_while_locked());
    }

    #[test]
    fn other_actions_are_rejected_while_locked() {
        assert!(!KeyAction::Quit.allowed_while_locked());
        assert!(!KeyAction::Close.allowed_while_locked());
        assert!(!KeyAction::SpawnCmd("sh".into()).allowed_while_locked());
        assert!(!KeyAction::UnlockPointer.allowed_while_locked());
    }
}
