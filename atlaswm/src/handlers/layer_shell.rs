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
        if let Some(output) = affected {
            self.recompute_usable_area_for(&output);
            self.sync_layout();
        }
    }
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
    let mapped = smithay::backend::renderer::utils::with_renderer_surface_state(surface, |rss| {
        rss.buffer().is_some()
    })
    .unwrap_or(false);
    let exclusive = layer_map_for_output(&output)
        .layer_for_surface(surface, smithay::desktop::WindowSurfaceType::TOPLEVEL)
        .is_some_and(|l| {
            let cached = l.cached_state();
            takes_exclusive_focus(cached.keyboard_interactivity, cached.layer, mapped, state.locked)
        });
    if exclusive {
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

#[cfg(test)]
mod tests {
    use super::takes_exclusive_focus;
    use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};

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
