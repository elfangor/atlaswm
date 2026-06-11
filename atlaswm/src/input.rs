use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyboardKeyEvent, KeyState, PointerAxisEvent, PointerButtonEvent,
    },
    input::{
        keyboard::FilterResult,
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::SERIAL_COUNTER,
};

use atlas_layout::Dir;

use crate::state::AtlasState;

/// Spawn the user's terminal: $ATLASWM_TERM if set, else the first of a
/// fallback list found on PATH. Children inherit WAYLAND_DISPLAY (set to
/// our socket in winit.rs) and so connect to atlaswm. Returns the child
/// process handle so the compositor can reap it on shutdown.
pub fn spawn_terminal() -> Option<std::process::Child> {
    if let Ok(term) = std::env::var("ATLASWM_TERM") {
        match std::process::Command::new(&term).spawn() {
            Ok(child) => return Some(child),
            Err(_) => tracing::warn!(term, "ATLASWM_TERM failed to spawn, trying fallbacks"),
        }
    }
    for term in ["foot", "alacritty", "kitty", "weston-terminal"] {
        if let Ok(child) = std::process::Command::new(term).spawn() {
            return Some(child);
        }
    }
    tracing::warn!("no terminal emulator found (set $ATLASWM_TERM)");
    None
}

#[derive(Debug, Clone, PartialEq)]
pub enum KeyAction {
    Spawn { mode: crate::state::InsertMode },
    Focus(Dir),
    Move(Dir),
    Pan(i32, i32),
    CycleWidth(bool),
    Close,
    Quit,
    ToggleTabs,
    TabCycle(bool),
    Eject(Dir),
    ToggleFloat,
    ToggleFullscreen,
    Submap(String),
    SubmapExit,
}


impl AtlasState {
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
        let time = self.start_time.elapsed().as_millis() as u32;
        for keycode in keyboard.pressed_keys() {
            let serial = SERIAL_COUNTER.next_serial();
            keyboard.input::<(), _>(
                self,
                keycode,
                KeyState::Released,
                serial,
                time,
                |_, _, _| FilterResult::Forward,
            );
        }
    }

    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);
                let key_state = event.state();

                let action = self.seat.get_keyboard().unwrap().input::<KeyAction, _>(
                    self,
                    event.key_code(),
                    key_state,
                    serial,
                    time,
                    |state, modifiers, handle| {
                        if key_state == KeyState::Pressed {
                            let raw = handle
                                .raw_latin_sym_or_raw_current_sym()
                                .unwrap_or_else(|| handle.modified_sym());
                            if let Some(action) = state.config.lookup_bind(modifiers, raw) {
                                return FilterResult::Intercept(action);
                            }
                        }
                        FilterResult::Forward
                    },
                );

                if let Some(action) = action {
                    self.handle_action(action);
                }
            }
            InputEvent::PointerMotion { .. } => {}
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let output = self.space.outputs().next().unwrap();

                let output_geo = self.space.output_geometry(output).unwrap();

                let pos = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();

                let serial = SERIAL_COUNTER.next_serial();

                let pointer = self.seat.get_pointer().unwrap();

                let under = self.surface_under(pos);

                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: pos,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let keyboard = self.seat.get_keyboard().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();

                if ButtonState::Pressed == button_state && !pointer.is_grabbed() {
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
                    if let Some((window, _loc)) = self
                        .space
                        .element_under(pointer.current_location())
                        .map(|(w, l)| (w.clone(), l))
                    {
                        if let Some(id) = self
                            .id_for_surface(window.toplevel().unwrap().wl_surface())
                        {
                            self.layout.set_focus(id);
                            self.sync_layout();
                        } else {
                            self.space.raise_element(&window, true);
                            keyboard.set_focus(
                                self,
                                Some(window.toplevel().unwrap().wl_surface().clone()),
                                serial,
                            );
                        }
                    } else {
                        self.space.elements().for_each(|window| {
                            window.set_activated(false);
                            AtlasState::configure_if_mapped(window.toplevel().unwrap());
                        });
                        keyboard.set_focus(self, Option::<WlSurface>::None, serial);
                    }
                };

                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial,
                        time: event.time_msec(),
                    },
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
                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

                let mut frame = AxisFrame::new(event.time_msec()).source(source);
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
            _ => {}
        }
    }

    fn handle_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Spawn { mode } => {
                self.next_insert = mode;
                let child = spawn_terminal();
                self.adopt_child(child);
            }
            KeyAction::Focus(dir) => {
                self.layout.focus_dir(dir);
                self.sync_layout();
            }
            KeyAction::Move(dir) => {
                self.layout.move_window_dir(dir);
                self.sync_layout();
            }
            KeyAction::CycleWidth(forward) => {
                self.layout.cycle_column_width(forward);
                self.sync_layout();
            }
            KeyAction::Pan(dx, dy) => {
                self.layout.pan(dx, dy);
                self.sync_layout();
            }
            KeyAction::Close => {
                if let Some(window) =
                    self.layout.focused().and_then(|id| self.window_for(id))
                {
                    window.toplevel().unwrap().send_close();
                }
            }
            KeyAction::Quit => {
                self.shutdown();
            }
            KeyAction::ToggleTabs => {
                self.layout.toggle_tabbed();
                self.sync_layout();
            }
            KeyAction::TabCycle(forward) => {
                self.layout.tab_cycle(forward);
                self.sync_layout();
            }
            KeyAction::Eject(dir) => {
                self.layout.eject_dir(dir);
                self.sync_layout();
            }
            KeyAction::ToggleFloat => {
                self.layout.toggle_floating();
                self.sync_layout();
            }
            KeyAction::ToggleFullscreen => {
                let target = match self.fullscreen {
                    Some(_) => None,
                    None => self.layout.focused(),
                };
                self.set_fullscreen(target);
            }
            KeyAction::Submap(_) => {
                // Implemented in Task 2: sets self.active_submap
            }
            KeyAction::SubmapExit => {
                // Implemented in Task 2: clears self.active_submap
            }
        }
    }
}
