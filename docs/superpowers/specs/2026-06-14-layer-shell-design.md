# wlr-layer-shell — design

**Goal:** support `zwlr_layer_shell_v1` so bars/panels/launchers (waybar, eww,
fuzzel, …) — and eventually atlaswm's own interaction-feedback bar — can
anchor to a monitor edge, reserve space, and render in the right z-order.

**Status:** design. Smithay 0.7 provides `WlrLayerShellState` +
`WlrLayerShellHandler` + `delegate_layer_shell!` and the `desktop` layer map
(`layer_map_for_output`, `LayerMap::{map_layer, arrange, non_exclusive_zone,
layer_geometry, layers, layer_under}`); `LayerSurface: AsRenderElements`.

## The atlaswm-specific decisions

atlaswm is an infinite-plane compositor: windows live on the plane, the
output is a pannable/zoomable viewport. Layer surfaces are different — they
belong to the **output/screen**, not the plane.

1. **Screen-space, never panned/zoomed.** A layer surface renders at the
   geometry the layer map computes, in output pixels — exactly like the
   cursor. It is NOT wrapped in the zoom rescale and NOT translated by pan.
2. **Per output.** Each `OutputState` has its own layer map (Smithay keys
   `layer_map_for_output` by `Output`). `new_layer_surface`'s requested
   output (or the active output when null) decides which.
3. **Exclusive zones shrink the tiling area.** After `arrange()`,
   `non_exclusive_zone()` is the rect left for windows. atlaswm uses its
   **size** as the output's tiling `reference_size`, and its **origin** as a
   screen-space `content_offset` applied to all window/strip elements (a bar
   at the top → content starts below it). The viewport's visible size uses
   the usable size too, and the pointer transform subtracts `content_offset`.
4. **Z-order (front→back):** cursor, overlay, top, [windows + tab strips],
   bottom, background. (Matches Smithay's `Space::render_elements_for_output`
   ordering; the cursor stays topmost, added by the DRM path.)
5. **Input:** overlay/top layer surfaces that are interactive can take
   pointer (and, for `Exclusive`/`OnDemand` keyboard-interactivity,
   keyboard) focus; `surface_under` consults `layer_under` for the
   top/overlay layers above windows and bottom/background below.

## Render plumbing

The unified render element gains one wrapper so a fixed **screen offset** can
be applied to content (which is zoomed) without touching layer surfaces or
the cursor (which are not):

```
type LayerElement = RelocateRenderElement<ZoomedElement>;   // ZoomedElement = RescaleRenderElement<AtlasRenderElement<GlesRenderer>>
```

- **Content** (windows, tab strips): `Rescale(zoom)` then
  `Relocate(content_offset, Relative)`.
- **Layer surfaces** and **cursor**: `Rescale(1.0)` then `Relocate((0,0))`.

`RescaleRenderElement`'s origin can't express a fixed offset at zoom 1.0
(`O*(1-zoom)=offset` is undefined there), so a separate `Relocate` is the
clean way; at offset `(0,0)` it is the identity, so winit stays
pixel-identical until an exclusive zone exists.

`output_elements(... , output: &Output, content_offset)` builds, front→back:
overlay+top layer elements, the existing content (now Relocated), then
bottom+background layer elements. Layer surfaces render via
`layer.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(renderer,
geo.loc.to_physical, 1.0, 1.0)` where `geo = layer_map.layer_geometry(layer)`.

## Staging (each gated + committed)

1. **Protocol + state + handler.** `WlrLayerShellState` on `AtlasState`,
   created in `new`; `WlrLayerShellHandler` (`new_layer_surface` → choose
   output, `map_layer`; `layer_destroyed` → `unmap_layer` + re-arrange +
   recompute usable area; `new_popup`). `delegate_layer_shell!`. Handle layer
   commits in `CompositorHandler::commit`: `arrange`, send the configure.
   Advertises the global; surfaces are accepted but not yet drawn.
2. **Render.** Introduce `LayerElement`; render layer surfaces z-ordered,
   screen-space, in `output_elements` (both backends + the DRM cursor path).
   A bar now displays (overlapping for now; offset is `(0,0)`).
3. **Exclusive zone.** Per-output usable area from `non_exclusive_zone()` →
   `reference_size` + `content_offset` + viewport visible size + pointer
   transform. Content reflows to clear the bar.
4. **Input.** `surface_under` consults `layer_under`; pointer focus; keyboard
   focus for keyboard-interactive overlay/top surfaces.

## Out of scope (for now)
- Layer-surface popups beyond basic mapping.
- Per-output layer surfaces interacting with the multi-output Phase 3 work
  (one output today; the per-output map already generalizes).
- The atlaswm feedback bar itself (this unblocks it; it's a separate client +
  small spec).

## Testing
- Pure/unit where possible: usable-area → reference_size/offset math.
- Everything visual (does the bar appear, reserve space, z-order, click
  widgets) is **manual/feel-test** — like the rest of the render path.
