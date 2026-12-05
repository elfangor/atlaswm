//! wlr-layer-shell: bars / panels / launchers (waybar, eww, fuzzel) that
//! anchor to a monitor edge.
//!
//! Layer surfaces belong to the OUTPUT (screen), not the infinite plane:
//! each output owns a Smithay `LayerMap` (keyed by `Output` via
//! `layer_map_for_output`). `new_layer_surface` picks the output (the
//! client's requested one, else the active one) and maps the surface there;
//! the commit handler (handlers/compositor.rs) sends the initial configure
//! and re-arranges. Rendering (winit.rs `output_elements`) and exclusive
//! zones (per-output `usable`) come in later stages.

use smithay::{
    desktop::{layer_map_for_output, LayerSurface as DesktopLayerSurface},
    output::Output,
    reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface},
    wayland::{
        compositor::with_states,
        shell::wlr_layer::{
            KeyboardInteractivity, Layer, LayerSurface, LayerSurfaceData, WlrLayerShellHandler,
            WlrLayerShellState,
        },
    },
};

use crate::AtlasState;

impl WlrLayerShellHandler for AtlasState {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        wl_output: Option<WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        // Pick the output: the client's requested one (resolved from the
        // wl_output resource), else the active output. `outputs` is
        // non-empty after backend init; if a layer surface somehow arrives
        // before any output exists, there is nowhere to put it — drop it.
        let output = wl_output
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.output_by_id(self.active_output).map(|o| o.output.clone()));
        let Some(output) = output else {
            tracing::warn!("layer surface {namespace:?} arrived with no output; dropping");
            return;
        };

        let desktop_surface = DesktopLayerSurface::new(surface, namespace);
        {
            let mut map = layer_map_for_output(&output);
            if let Err(err) = map.map_layer(&desktop_surface) {
                tracing::warn!(?err, "failed to map layer surface");
                return;
            }
            // arrange() lays the surface out; the initial configure is sent
            // on the surface's first commit (compositor.rs). Recompute the
            // usable area so an exclusive zone reserves tiling space.
            map.arrange();
        }
        self.recompute_usable_area_for(&output);
        self.sync_layout();
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        // Find the output whose map holds this surface, unmap it, re-arrange
        // and recompute that output's usable area.
        let mut affected: Option<Output> = None;
        for out_state in &self.outputs {
            let output = &out_state.output;
            let mut map = layer_map_for_output(output);
            let found = map.layers().find(|l| l.layer_surface() == &surface).cloned();
            if let Some(layer) = found {
                map.unmap_layer(&layer);
                map.arrange();
                affected = Some(output.clone());
                break;
            }
        }
        if self.layer_focus.as_ref().is_some_and(|f| &f.surface == surface.wl_surface()) {
            self.layer_focus = None;
        }
        if let Some(output) = affected {
            self.recompute_usable_area_for(&output);
            self.sync_layout();
        }
    }
}

/// A layer surface holding the keyboard because it was clicked (an
/// on-demand bar or panel, see `takes_keyboard_on_click`), and the window
/// focus at that moment. `update_focus` keeps the keyboard on it while
/// `layer_keeps_keyboard` holds.
pub struct LayerFocus {
    pub surface: WlSurface,
    pub focus_at_click: Option<atlas_layout::WindowId>,
}

/// Whether a press on a layer surface gives it the keyboard: only an
/// on-demand one asks for it on a click (an exclusive one has it already, a
/// bar with none never takes keys), and not a press in one of its menus,
/// which holds the keyboard through its own popup grab.
pub(crate) fn takes_keyboard_on_click(
    interactivity: KeyboardInteractivity,
    on_its_menu: bool,
) -> bool {
    interactivity == KeyboardInteractivity::OnDemand && !on_its_menu
}

/// Whether the layer surface a click gave the keyboard keeps it: it is still
/// up, and the window focus hasn't moved since the click (a focus key, a new
/// window). A click on a window ends it directly (input.rs).
pub(crate) fn layer_keeps_keyboard(
    mapped: bool,
    focus_at_click: Option<atlas_layout::WindowId>,
    focus_now: Option<atlas_layout::WindowId>,
) -> bool {
    mapped && focus_at_click == focus_now
}

/// Whether a surface has a buffer attached (is shown).
pub(crate) fn is_mapped(surface: &WlSurface) -> bool {
    smithay::backend::renderer::utils::with_renderer_surface_state(surface, |rss| {
        rss.buffer().is_some()
    })
    .unwrap_or(false)
}

/// Is this surface a (root) layer surface? Layer surfaces carry
/// `LayerSurfaceData` in their surface data map.
pub fn is_layer_surface(surface: &WlSurface) -> bool {
    with_states(surface, |states| states.data_map.get::<LayerSurfaceData>().is_some())
}

/// Handle a commit on a layer surface: find the output whose map holds it,
/// re-arrange (a new buffer/anchor/exclusive-zone can change geometry),
/// send the initial configure on the first commit, and recompute the
/// usable area when arrange changed something. Called from
/// `CompositorHandler::commit` (compositor.rs) only for layer surfaces.
pub fn handle_layer_commit(state: &mut AtlasState, surface: &WlSurface) {
    // Locate the output whose layer map contains this surface.
    let mut owning: Option<Output> = None;
    for out_state in &state.outputs {
        let output = &out_state.output;
        let has = layer_map_for_output(output)
            .layer_for_surface(surface, smithay::desktop::WindowSurfaceType::TOPLEVEL)
            .is_some();
        if has {
            owning = Some(output.clone());
            break;
        }
    }
    let Some(output) = owning else {
        return;
    };

    // Re-arrange (geometry may have changed) and send the initial configure
    // if it hasn't gone out yet.
    let arranged = {
        let mut map = layer_map_for_output(&output);
        map.arrange()
    };

    let initial_sent = with_states(surface, |states| {
        states
            .data_map
            .get::<LayerSurfaceData>()
            .map(|d| d.lock().unwrap().initial_configure_sent)
            .unwrap_or(true)
    });
    if !initial_sent {
        // Find the desktop layer surface to send its configure.
        let layer = layer_map_for_output(&output)
            .layer_for_surface(surface, smithay::desktop::WindowSurfaceType::TOPLEVEL)
            .cloned();
        if let Some(layer) = layer {
            layer.layer_surface().send_configure();
        }
    }

    if arranged || !initial_sent {
        state.recompute_usable_area_for(&output);
        state.sync_layout();
    }

    // Keyboard focus: a mapped Exclusive layer surface on Top or Overlay
    // (e.g. a launcher like fuzzel) takes keyboard focus once it is up (see
    // `takes_exclusive_focus`). Re-checked every commit so a surface that
    // flips to Exclusive after mapping is honored; already-focused is a cheap
    // no-op in smithay's set_focus.
    let mapped = is_mapped(surface);
    let exclusive = layer_map_for_output(&output)
        .layer_for_surface(surface, smithay::desktop::WindowSurfaceType::TOPLEVEL)
        .is_some_and(|l| {
            let cached = l.cached_state();
            takes_exclusive_focus(cached.keyboard_interactivity, cached.layer, mapped, state.locked)
        });
    if exclusive {
        // It outranks a surface a click gave the keyboard: once it closes,
        // the keyboard goes back to the focused window.
        state.layer_focus = None;
        if let Some(keyboard) = state.seat.get_keyboard() {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            keyboard.set_focus(state, Some(surface.clone().into()), serial);
        }
    }
}

/// Whether a layer surface takes the keyboard on commit (SEC-12): only a
/// mapped surface on the Top or Overlay layer that asks for Exclusive. The
/// protocol lets Bottom and Background use normal focus semantics, and an
/// unmapped surface would take keys while nothing shows. Never while locked:
/// it would receive the unlock password (BUG-01).
pub(crate) fn takes_exclusive_focus(
    interactivity: KeyboardInteractivity,
    layer: Layer,
    mapped: bool,
    locked: bool,
) -> bool {
    interactivity == KeyboardInteractivity::Exclusive
        && matches!(layer, Layer::Top | Layer::Overlay)
        && mapped
        && !locked
}

/// The exclusive layer surfaces up now on any of `outputs` (see
/// `takes_exclusive_focus`), Overlay ones first, then Top.
pub(crate) fn exclusive_surfaces<'a>(
    outputs: impl Iterator<Item = &'a Output> + Clone,
    locked: bool,
) -> Vec<WlSurface> {
    let mut found = Vec::new();
    for layer in [Layer::Overlay, Layer::Top] {
        for output in outputs.clone() {
            let map = layer_map_for_output(output);
            for l in map.layers_on(layer) {
                let surface = l.wl_surface();
                let cached = l.cached_state();
                if takes_exclusive_focus(
                    cached.keyboard_interactivity,
                    cached.layer,
                    is_mapped(surface),
                    locked,
                ) {
                    found.push(surface.clone());
                }
            }
        }
    }
    found
}

/// Which exclusive layer surface holds the keyboard, given the ones up now
/// (`candidates`, Overlay first, then Top) and the keyboard's `current`
/// focus: the one that already has it, else the first. None when no
/// exclusive surface is up, and the window focus applies.
pub(crate) fn exclusive_holder<'a, T: PartialEq>(
    current: Option<&T>,
    candidates: &'a [T],
) -> Option<&'a T> {
    candidates.iter().find(|c| Some(*c) == current).or_else(|| candidates.first())
}

#[cfg(test)]
mod tests {
    use super::{
        exclusive_holder, layer_keeps_keyboard, takes_exclusive_focus, takes_keyboard_on_click,
    };
    use atlas_layout::WindowId;
    use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

    #[test]
    fn only_an_on_demand_surface_takes_the_keyboard_on_a_click() {
        assert!(takes_keyboard_on_click(KeyboardInteractivity::OnDemand, false));
        // A bar that takes no keys stays out; an exclusive one has them.
        assert!(!takes_keyboard_on_click(KeyboardInteractivity::None, false));
        assert!(!takes_keyboard_on_click(KeyboardInteractivity::Exclusive, false));
    }

    #[test]
    fn a_click_in_a_bars_menu_leaves_the_keyboard_to_the_menu() {
        assert!(!takes_keyboard_on_click(KeyboardInteractivity::OnDemand, true));
    }

    #[test]
    fn a_clicked_surface_keeps_the_keyboard_until_it_goes_or_the_focus_moves() {
        let (a, b) = (Some(WindowId::from_raw(1)), Some(WindowId::from_raw(2)));
        assert!(layer_keeps_keyboard(true, a, a), "still up, same window focus");
        assert!(layer_keeps_keyboard(true, None, None), "no window at all");
        assert!(!layer_keeps_keyboard(false, a, a), "unmapped or gone");
        assert!(!layer_keeps_keyboard(true, a, b), "the focus moved (a key, a new window)");
    }

    #[test]
    fn a_mapped_exclusive_launcher_on_top_or_overlay_takes_the_keyboard() {
        assert!(takes_exclusive_focus(KeyboardInteractivity::Exclusive, Layer::Top, true, false));
        assert!(takes_exclusive_focus(
            KeyboardInteractivity::Exclusive,
            Layer::Overlay,
            true,
            false
        ));
    }

    #[test]
    fn an_unmapped_surface_never_takes_the_keyboard() {
        assert!(!takes_exclusive_focus(KeyboardInteractivity::Exclusive, Layer::Top, false, false));
    }

    #[test]
    fn bottom_and_background_surfaces_never_take_the_keyboard() {
        assert!(!takes_exclusive_focus(
            KeyboardInteractivity::Exclusive,
            Layer::Bottom,
            true,
            false
        ));
        assert!(!takes_exclusive_focus(
            KeyboardInteractivity::Exclusive,
            Layer::Background,
            true,
            false
        ));
    }

    #[test]
    fn a_launcher_holding_the_keyboard_keeps_it_through_a_layout_change() {
        // Candidates come Overlay first, then Top; "b" holds the keyboard.
        assert_eq!(exclusive_holder(Some(&"b"), &["a", "b"]), Some(&"b"));
    }

    #[test]
    fn with_no_launcher_holding_it_the_first_candidate_takes_the_keyboard() {
        assert_eq!(exclusive_holder(Some(&"window"), &["a", "b"]), Some(&"a"));
        assert_eq!(exclusive_holder(None, &["a"]), Some(&"a"));
    }

    #[test]
    fn with_no_exclusive_surface_up_nothing_overrides_the_window_focus() {
        assert_eq!(exclusive_holder::<&str>(Some(&"a"), &[]), None);
    }

    #[test]
    fn only_exclusive_interactivity_and_never_while_locked() {
        assert!(!takes_exclusive_focus(KeyboardInteractivity::OnDemand, Layer::Top, true, false));
        assert!(!takes_exclusive_focus(
            KeyboardInteractivity::Exclusive,
            Layer::Overlay,
            true,
            true
        ));
    }
}
