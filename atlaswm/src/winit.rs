use std::time::Duration;

use smithay::{
    backend::{
        egl::EGLDevice,
        renderer::{
            damage::OutputDamageTracker,
            element::{
                memory::MemoryRenderBufferRenderElement,
                render_elements,
                solid::{SolidColorBuffer, SolidColorRenderElement},
                surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
                utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
                AsRenderElements, Kind,
            },
            gles::GlesRenderer,
            ImportAll, ImportDma, ImportMem,
        },
        winit::{self, WinitEvent},
    },
    desktop::{layer_map_for_output, LayerSurface as DesktopLayer, Window},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::{Logical, Physical, Point, Rectangle, Scale, Transform},
    wayland::{
        dmabuf::{DmabufFeedbackBuilder, DmabufState},
        session_lock::LockSurface,
        shell::wlr_layer::Layer as WlrLayer,
    },
};

use crate::AtlasState;

// One enum so the space's window/popup elements and our solid-color tab
// strips share a render-element type — the same composition smithay's
// `space::render_output` builds internally (custom + space elements).
// The window variant is `WaylandSurfaceRenderElement` (not
// `SpaceRenderElements`) because we collect windows through
// `Space::render_elements_for_region`, which returns the windows'
// surface elements directly.
render_elements! {
    pub AtlasRenderElement<R> where R: ImportAll + ImportMem;
    Window = WaylandSurfaceRenderElement<R>,
    Solid = SolidColorRenderElement,
    // A memory-buffer element: the DRM cursor sprite AND jump-to-window label
    // badges. One variant (render_elements! derives a `From` per inner type, so
    // two variants of the same type would conflict).
    Mem = MemoryRenderBufferRenderElement<R>,
}

/// Every element wrapped for zoom: `RescaleRenderElement` scales
/// geometry and damage around the output origin; at factor 1.0 the
/// integer math is exact, so it's the identity.
pub type ZoomedElement = RescaleRenderElement<AtlasRenderElement<GlesRenderer>>;

/// A zoomed element with a fixed SCREEN offset on top (for the
/// exclusive-zone content shift). `Relocate(content_offset, Relative)`
/// translates content past a reserved bar; layer surfaces + the cursor
/// use offset `(0, 0)` (the identity) so they stay screen-space. At
/// `content_offset = (0, 0)` with no layer surfaces the whole pipeline is
/// pixel-identical to the pre-layer-shell render.
pub type LayerElement = RelocateRenderElement<ZoomedElement>;

/// A rasterized label badge: its buffer + final top-left position (physical px).
pub(crate) type LabelBadge =
    (smithay::backend::renderer::element::memory::MemoryRenderBuffer, Point<i32, Physical>);

/// Config colour (RGBA 0..1) → packed `[r, g, b, a]` bytes for the rasterizer.
pub(crate) fn rgba_u8(c: [f32; 4]) -> [u8; 4] {
    [
        (c[0] * 255.0) as u8,
        (c[1] * 255.0) as u8,
        (c[2] * 255.0) as u8,
        (c[3] * 255.0) as u8,
    ]
}

/// Rasterize each label and centre it on its screen point: returns
/// `(buffer, top-left physical)` per badge. View-agnostic — the caller computes
/// the screen centre (normal view via the viewport transform, overview via the
/// grid). Done BEFORE binding the renderer so `&mut FontRenderer` never overlaps
/// the renderer borrow (which lives inside `state.backend`).
pub(crate) fn label_badges(
    font: &mut crate::text::FontRenderer,
    placed: &[(char, Point<i32, Physical>)],
    size: u32,
    fg: [u8; 4],
    bg: [u8; 4],
) -> Vec<LabelBadge> {
    placed
        .iter()
        .map(|(label, center)| {
            let (buf, w, h) = font.render_label(&label.to_string(), size, fg, bg);
            (buf, Point::from((center.x - w / 2, center.y - h / 2)))
        })
        .collect()
}

/// Wrap pre-rendered badges into topmost screen-space `LayerElement`s (the
/// buffer's `loc` is the final position; identity rescale + relocate keep it
/// pan/zoom-independent). Prepend to the element list (below the cursor).
pub(crate) fn label_layer_elements(
    renderer: &mut GlesRenderer,
    badges: &[LabelBadge],
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));
    badges
        .iter()
        .filter_map(|(buf, loc)| {
            let elem = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                loc.to_f64(),
                buf,
                None,
                None,
                None,
                Kind::Unspecified,
            )
            .ok()?;
            Some(RelocateRenderElement::from_element(
                RescaleRenderElement::from_element(AtlasRenderElement::Mem(elem), origin, 1.0),
                origin,
                Relocate::Relative,
            ))
        })
        .collect()
}

/// Build the front-to-back render-element list for the non-overview view
/// of one output: tab strips (above windows, suppressed under a
/// fullscreen surface) then the active plane's windows, each wrapped in a
/// `RescaleRenderElement` for zoom (identity at 1.0).
///
/// Backend-neutral: it takes the disjoint state pieces it needs (the
/// `Space`, tab strips, fullscreen flag, the output's viewport pan/zoom,
/// and the output size in physical pixels) plus the renderer the caller
/// has bound. winit's Redraw and the DRM `render_surface` both call it —
/// the renderer (`GlesRenderer`) and element types are identical between
/// backends. The borrow is split deliberately (renderer separate from the
/// other fields) so the winit caller can pass a renderer that lives inside
/// `state.backend` while still reading `state.space`/`state.tab_strips`.
///
/// The comments inside reproduce the coordinate contract worked out for
/// the original winit path (windows mapped at PLANE coords, output at the
/// viewport top-left, the zoom-expanded region avoiding the 1:1 cull).
#[allow(clippy::too_many_arguments)]
pub fn output_elements(
    renderer: &mut GlesRenderer,
    space: &smithay::desktop::Space<Window>,
    tab_strips: &[(atlas_layout::Point, SolidColorBuffer)],
    pan: atlas_layout::Point,
    zoom: f64,
    size: smithay::utils::Size<i32, Physical>,
    output: &Output,
    content_offset: Point<i32, Physical>,
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));

    // A fullscreen window is no longer drawn here — it has its own
    // screen-space, full-output path (`fullscreen_elements`), chosen by the
    // caller when this output shows the fullscreen window's plane.
    let strips: Vec<SolidColorRenderElement> = tab_strips
        .iter()
        .map(|(pos, buffer)| {
            SolidColorRenderElement::from_buffer(
                buffer,
                Point::<i32, Physical>::from((pos.x - pan.x, pos.y - pan.y)),
                1.0,
                1.0,
                Kind::Unspecified,
            )
        })
        .collect();

    // Collect window elements for the ZOOM-EXPANDED visible region, not
    // via `space_render_elements`: that helper culls to `output_geometry`
    // — the unzoomed 1:1 viewport rect — so at zoom < 1 every window
    // outside it would be dropped before `RescaleRenderElement` could
    // scale it into view (strips would float over missing windows).
    //
    // Coordinate contract: windows are mapped at PLANE coords and the
    // output sits at the viewport top-left, so `region.loc = pan` and the
    // returned element locations are `plane - pan` — viewport-relative,
    // the same origin the strips use (`pos - pan`). Both then rescale
    // around (0, 0) = the viewport top-left. At zoom 1.0 the region equals
    // the old output rect.
    let region: Rectangle<i32, Logical> = Rectangle::new(
        (pan.x, pan.y).into(),
        (
            (size.w as f64 / zoom).ceil() as i32,
            (size.h as f64 / zoom).ceil() as i32,
        )
            .into(),
    );
    let space_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        space.render_elements_for_region(renderer, &region, 1.0, 1.0);

    // CONTENT (tab strips + windows) is the zoomed sheet, then shifted by
    // the screen-space `content_offset` so it clears any exclusive-zone bar.
    // At `content_offset = (0, 0)` the Relocate is the identity → pixel-
    // identical to the pre-layer-shell render. The damage tracker takes
    // elements front-to-back (first = topmost); strips go first (above
    // windows), the same order render_output used.
    let content_relocate = |ze: ZoomedElement| {
        RelocateRenderElement::from_element(ze, content_offset, Relocate::Relative)
    };
    let mut content: Vec<LayerElement> = Vec::with_capacity(strips.len() + space_elems.len());
    content.extend(strips.into_iter().map(|strip| {
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Solid(strip),
            origin,
            zoom,
        ))
    }));
    content.extend(space_elems.into_iter().map(|elem| {
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Window(elem),
            origin,
            zoom,
        ))
    }));

    // LAYER SURFACES: screen-space (never panned/zoomed), drawn at the
    // geometry the layer map computed. Each is wrapped at zoom 1.0 + an
    // identity Relocate so the element type matches content. Clone the
    // layer surfaces + their geometries out of the map guard FIRST (the
    // guard can't be held while `&mut renderer` is borrowed by
    // render_elements; LayerSurface is Arc-backed so the clone is cheap).
    let collect_layer = |which: WlrLayer| -> Vec<(DesktopLayer, Point<i32, Physical>)> {
        let map = layer_map_for_output(output);
        map.layers_on(which)
            .filter_map(|layer| {
                map.layer_geometry(layer)
                    .map(|geo| (layer.clone(), geo.loc.to_physical_precise_round(1.0)))
            })
            .collect()
    };
    // Z-order front→back: overlay, top above content; bottom, background
    // below. (Cursor is prepended by the DRM path; winit lets the host
    // draw the cursor.)
    let above: Vec<_> = collect_layer(WlrLayer::Overlay)
        .into_iter()
        .chain(collect_layer(WlrLayer::Top))
        .collect();
    let below: Vec<_> = collect_layer(WlrLayer::Bottom)
        .into_iter()
        .chain(collect_layer(WlrLayer::Background))
        .collect();

    let layer_relocate = |layer: &DesktopLayer,
                          loc: Point<i32, Physical>,
                          renderer: &mut GlesRenderer|
     -> Vec<LayerElement> {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, loc, Scale::from(1.0), 1.0);
        elems
            .into_iter()
            .map(|e| {
                RelocateRenderElement::from_element(
                    RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0),
                    origin,
                    Relocate::Relative,
                )
            })
            .collect()
    };

    let mut elements: Vec<LayerElement> = Vec::new();
    for (layer, loc) in &above {
        elements.extend(layer_relocate(layer, *loc, renderer));
    }
    elements.extend(content);
    for (layer, loc) in &below {
        elements.extend(layer_relocate(layer, *loc, renderer));
    }
    elements
}

/// Like [`output_elements`] but renders a SPECIFIC plane's windows DIRECTLY
/// (not via the Space) — for a non-active output showing its own attached
/// plane (M5 Phase 3d). Windows come from `placements` (the plane's placed
/// (Window, plane-Rect) pairs); the wrapping (zoom rescale + `content_offset`
/// relocate), tab strips, and per-output layer surfaces match
/// `output_elements` exactly. Popups are not rendered — a non-active output
/// is a live view, not interactive.
#[allow(clippy::too_many_arguments)]
pub fn output_elements_for_plane(
    renderer: &mut GlesRenderer,
    placements: &[(Window, atlas_layout::Rect)],
    tab_strips: &[(atlas_layout::Point, SolidColorBuffer)],
    pan: atlas_layout::Point,
    zoom: f64,
    output: &Output,
    content_offset: Point<i32, Physical>,
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));

    let strips: Vec<SolidColorRenderElement> = tab_strips
        .iter()
        .map(|(pos, buffer)| {
            SolidColorRenderElement::from_buffer(
                buffer,
                Point::<i32, Physical>::from((pos.x - pan.x, pos.y - pan.y)),
                1.0,
                1.0,
                Kind::Unspecified,
            )
        })
        .collect();

    // Windows: each rendered at its plane rect minus pan (viewport-relative),
    // the same origin the strips use; the rescale below applies the zoom.
    let mut win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = Vec::new();
    for (window, rect) in placements {
        let loc = Point::<i32, Physical>::from((rect.x - pan.x, rect.y - pan.y));
        win_elems.extend(window.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
            renderer,
            loc,
            Scale::from(1.0),
            1.0,
        ));
    }

    let content_relocate =
        |ze: ZoomedElement| RelocateRenderElement::from_element(ze, content_offset, Relocate::Relative);
    let mut content: Vec<LayerElement> = Vec::with_capacity(strips.len() + win_elems.len());
    content.extend(strips.into_iter().map(|strip| {
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Solid(strip),
            origin,
            zoom,
        ))
    }));
    content.extend(win_elems.into_iter().map(|elem| {
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Window(elem),
            origin,
            zoom,
        ))
    }));

    // Layer surfaces — identical to output_elements (per-output, screen-space).
    let collect_layer = |which: WlrLayer| -> Vec<(DesktopLayer, Point<i32, Physical>)> {
        let map = layer_map_for_output(output);
        map.layers_on(which)
            .filter_map(|layer| {
                map.layer_geometry(layer)
                    .map(|geo| (layer.clone(), geo.loc.to_physical_precise_round(1.0)))
            })
            .collect()
    };
    let above: Vec<_> = collect_layer(WlrLayer::Overlay)
        .into_iter()
        .chain(collect_layer(WlrLayer::Top))
        .collect();
    let below: Vec<_> = collect_layer(WlrLayer::Bottom)
        .into_iter()
        .chain(collect_layer(WlrLayer::Background))
        .collect();
    let layer_relocate = |layer: &DesktopLayer,
                          loc: Point<i32, Physical>,
                          renderer: &mut GlesRenderer|
     -> Vec<LayerElement> {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, loc, Scale::from(1.0), 1.0);
        elems
            .into_iter()
            .map(|e| {
                RelocateRenderElement::from_element(
                    RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0),
                    origin,
                    Relocate::Relative,
                )
            })
            .collect()
    };

    let mut elements: Vec<LayerElement> = Vec::new();
    for (layer, loc) in &above {
        elements.extend(layer_relocate(layer, *loc, renderer));
    }
    elements.extend(content);
    for (layer, loc) in &below {
        elements.extend(layer_relocate(layer, *loc, renderer));
    }
    elements
}

/// Render a window that should cover an ENTIRE output (fullscreen): the
/// window drawn at the output origin at its (full-output) size, SCREEN-space
/// — no plane pan/zoom and no exclusive-zone `content_offset`, so it is never
/// pushed down by a bar or truncated. It sits above the top/bottom/background
/// layers (which it occludes, so they're skipped) but BELOW the overlay layer
/// (lock screens / critical notifications stay on top). The DRM caller
/// prepends the cursor as usual. Chosen by the caller for whichever output
/// shows the fullscreen window's plane — so it stays fullscreen on its own
/// monitor regardless of which output is active.
pub fn fullscreen_elements(
    renderer: &mut GlesRenderer,
    window: &Window,
    output: &Output,
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));

    // Wrap any surface element as a screen-space LayerElement (identity zoom
    // + identity content offset), matching the layer-surface wrapping.
    let wrap = |e: WaylandSurfaceRenderElement<GlesRenderer>| -> LayerElement {
        RelocateRenderElement::from_element(
            RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0),
            origin,
            Relocate::Relative,
        )
    };

    // Front-to-back (first = topmost): overlay layer over the fullscreen
    // window; nothing else (it covers the output).
    let overlay: Vec<(DesktopLayer, Point<i32, Physical>)> = {
        let map = layer_map_for_output(output);
        map.layers_on(WlrLayer::Overlay)
            .filter_map(|layer| {
                map.layer_geometry(layer)
                    .map(|geo| (layer.clone(), geo.loc.to_physical_precise_round(1.0)))
            })
            .collect()
    };

    let mut elements: Vec<LayerElement> = Vec::new();
    for (layer, loc) in &overlay {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, *loc, Scale::from(1.0), 1.0);
        elements.extend(elems.into_iter().map(wrap));
    }
    let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        window.render_elements(renderer, origin, Scale::from(1.0), 1.0);
    elements.extend(win_elems.into_iter().map(wrap));
    elements
}

/// Render the session-lock screen for one output: ONLY the lock surface (the
/// locker's UI), drawn screen-space at the output origin. `None` (the locker
/// hasn't covered this output yet, or died while locked) renders nothing — the
/// frame's clear colour blanks the screen, so no normal content is ever shown
/// while locked. Caller draws this instead of everything else when locked.
pub fn lock_elements(
    renderer: &mut GlesRenderer,
    lock: Option<&LockSurface>,
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));
    let Some(lock) = lock else {
        return Vec::new();
    };
    let surf: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        render_elements_from_surface_tree(renderer, lock.wl_surface(), origin, 1.0, 1.0, Kind::Unspecified);
    surf.into_iter()
        .map(|e| {
            RelocateRenderElement::from_element(
                RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0),
                origin,
                Relocate::Relative,
            )
        })
        .collect()
}

pub fn init_winit(
    event_loop: &mut EventLoop<AtlasState>,
    state: &mut AtlasState,
) -> Result<(), Box<dyn std::error::Error>> {
    let display_handle = state.display_handle.clone();
    let display_handle = &display_handle;

    let (mut backend, winit): (smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>, _) =
        winit::init()?;

    let mode = Mode {
        size: backend.window_size(),
        refresh: 60_000,
    };

    let output = Output::new(
        "winit".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "atlaswm".into(),
            model: "Winit".into(),
        },
    );
    let _global = output.create_global::<AtlasState>(display_handle);
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    state.space.map_output(&output, (0, 0));
    state.outputs.push(crate::state::OutputState {
        output: output.clone(),
        viewport: atlas_layout::Viewport::new(atlas_layout::Size {
            w: mode.size.w,
            h: mode.size.h,
        }),
        // Full output rect until a layer surface reserves an exclusive zone.
        usable: Rectangle::from_size((mode.size.w, mode.size.h).into()),
        // winit is a single output at the screen origin, showing the active plane.
        global_pos: (0, 0).into(),
        attached: state.active,
    });
    state.active_output = 0;
    state.set_reference_size_all(atlas_layout::Size {
        w: mode.size.w,
        h: mode.size.h,
    });

    // dmabuf global: v4 with default feedback when we can identify the
    // render node (required for Mesa clients to go hardware-accelerated),
    // v3 otherwise.
    let render_node = EGLDevice::device_for_display(backend.renderer().egl_context().display())
        .and_then(|device| device.try_get_render_node());
    let mut dmabuf_state = DmabufState::new();
    let dmabuf_global = match render_node {
        Ok(Some(node)) => {
            let formats = backend.renderer().dmabuf_formats();
            // build() creates a sealed tmpfile for the format table and can fail
            // on a resource-constrained host; fall back to the v3 global rather
            // than panicking startup (matches the Ok(None)/Err arms below).
            match DmabufFeedbackBuilder::new(node.dev_id(), formats).build() {
                Ok(feedback) => dmabuf_state
                    .create_global_with_default_feedback::<AtlasState>(display_handle, &feedback),
                Err(err) => {
                    tracing::warn!(?err, "dmabuf feedback build failed; creating dmabuf v3 global without feedback");
                    dmabuf_state
                        .create_global::<AtlasState>(display_handle, backend.renderer().dmabuf_formats())
                }
            }
        }
        Ok(None) => {
            tracing::warn!("no render node; creating dmabuf v3 global without feedback");
            dmabuf_state.create_global::<AtlasState>(display_handle, backend.renderer().dmabuf_formats())
        }
        Err(err) => {
            tracing::warn!(?err, "no EGL device; creating dmabuf v3 global without feedback");
            dmabuf_state.create_global::<AtlasState>(display_handle, backend.renderer().dmabuf_formats())
        }
    };
    state.dmabuf_state = Some((dmabuf_state, dmabuf_global));

    state.backend = Some(crate::backend::Backend::Winit(backend));

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

    std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);

    event_loop.handle().insert_source(winit, move |event, _, state| {
        let mut display = state.display_handle.clone();

        match event {
            WinitEvent::Resized { size, .. } => {
                output.change_current_state(
                    Some(Mode {
                        size,
                        refresh: 60_000,
                    }),
                    None,
                    None,
                    None,
                );
                // Re-anchor layer surfaces to the new output size, then
                // re-derive the usable area (which sets the viewport visible
                // size + every plane's reference_size off the usable rect).
                layer_map_for_output(&output).arrange();
                state.recompute_usable_area_for(&output);
                state.sync_layout();
            }
            WinitEvent::Input(event) => state.process_input_event(event),
            // The host delivers key releases to whichever window is focused,
            // so any key still down when we lose focus would stay stuck in
            // our xkb state. Release everything on focus-out.
            WinitEvent::Focus(false) => state.release_all_keys(),
            WinitEvent::Redraw => {
                let size = state.backend.as_ref().unwrap().winit().window_size();
                let damage = Rectangle::from_size(size);

                if !state.overview {
                    // Read the output's view (viewport + zoom) up front:
                    // capture into locals before the later `backend` mutable
                    // borrow off state.
                    let vp = state.viewport().pan_point();
                    let zoom = state.viewport().zoom() as f64;
                    // A fullscreen window covering this output (single output
                    // nested, so its plane is the active plane) takes the
                    // dedicated screen-space, full-output path.
                    let fs_window = state.fullscreen_for_plane(state.active);
                    // Screen-space content offset: the usable rect's origin
                    // (e.g. a top bar shifts content down). (0,0) with no
                    // exclusive zone — the Relocate is then the identity.
                    let usable_loc = state.active_output_state().usable.loc;
                    let content_offset =
                        Point::<i32, Physical>::from((usable_loc.x, usable_loc.y));

                    // Jump-to-window label badges (normal view): screen-centre
                    // each labelled window via the viewport transform and
                    // rasterize them BEFORE the renderer borrow (so &mut
                    // state.font never overlaps it). Skipped while locked or
                    // fullscreen (those draw their own element sets).
                    let label_bufs = if let Some(mode) =
                        state.labels.as_ref().filter(|_| !state.locked && fs_window.is_none())
                    {
                        let sz = state.config.label_size as u32;
                        let fg = rgba_u8(state.config.label_fg);
                        let bg = rgba_u8(state.config.label_bg);
                        let placed: Vec<(char, Point<i32, Physical>)> = {
                            let layout = state.active_layout();
                            mode.entries
                                .iter()
                                .filter_map(|e| {
                                    let r = layout.rect_of(e.window)?;
                                    let cx = r.x + r.w / 2;
                                    let cy = r.y + r.h / 2;
                                    let sx = ((cx - vp.x) as f64 * zoom) as i32 + content_offset.x;
                                    let sy = ((cy - vp.y) as f64 * zoom) as i32 + content_offset.y;
                                    Some((e.label, Point::<i32, Physical>::from((sx, sy))))
                                })
                                .collect()
                        };
                        label_badges(&mut state.font, &placed, sz, fg, bg)
                    } else {
                        Vec::new()
                    };

                    // Split the borrow: the renderer lives inside
                    // `state.backend`, the element sources (`space`,
                    // `tab_strips`) are disjoint fields. `output_elements`
                    // (shared with the DRM backend) takes them separately.
                    // When the session is locked, draw ONLY the lock surface
                    // (captured before the &mut backend borrow).
                    let lock = if state.locked {
                        Some(state.lock_surface_for(&output.name()).cloned())
                    } else {
                        None
                    };
                    // Resize-target highlight (active output only): owned Vec
                    // computed before the &mut backend borrow.
                    let highlight = state.active_highlight_strips();
                    let seam = state.active_seam_strips();
                    let backend = state.backend.as_mut().unwrap().winit_mut();
                    let (renderer, mut framebuffer) = backend.bind().unwrap();
                    let elements = if let Some(lock) = lock {
                        lock_elements(renderer, lock.as_ref())
                    } else if let Some(ref w) = fs_window {
                        fullscreen_elements(renderer, w, &output)
                    } else {
                        let strips: Vec<_> = state
                            .tab_strips
                            .iter()
                            .cloned()
                            .chain(highlight.iter().cloned())
                            .chain(seam.iter().cloned())
                            .collect();
                        output_elements(
                            renderer,
                            &state.space,
                            &strips,
                            vp,
                            zoom,
                            size,
                            &output,
                            content_offset,
                        )
                    };
                    // Prepend label badges (topmost) when label mode is active.
                    let elements = if label_bufs.is_empty() {
                        elements
                    } else {
                        label_layer_elements(renderer, &label_bufs)
                            .into_iter()
                            .chain(elements)
                            .collect()
                    };
                    // age 0 = full redraw every frame, exactly what the
                    // old render_output call passed.
                    damage_tracker
                        .render_output(
                            renderer,
                            &mut framebuffer,
                            0,
                            &elements,
                            [0.1, 0.1, 0.1, 1.0],
                        )
                        .unwrap();
                } else {
                    // OVERVIEW: render every plane scaled into a grid cell.
                    // Each plane's windows render via Window::render_elements
                    // (AsRenderElements — independent of the Space, so
                    // non-active planes still draw), placed relative to the
                    // plane's content bbox, then wrapped in a per-cell
                    // RescaleRenderElement that maps a window at `loc` to
                    // `content_origin + loc * scale` (origin =
                    // content_origin / (1 - scale), the rescale fixed point).
                    let out_size = atlas_layout::Size { w: size.w, h: size.h };
                    let planes: Vec<(
                        crate::state::PlaneId,
                        Vec<(atlas_layout::WindowId, atlas_layout::Rect)>,
                    )> = state
                        .planes
                        .iter()
                        .map(|p| (p.id, p.layout.placements()))
                        .collect();
                    let grid = crate::overview::overview_grid(&planes, out_size);
                    let active = state.active;
                    let accent = state.config.tab_active;

                    // While a drag is in progress AND the cursor has moved past
                    // the threshold from the drag start, the cell currently
                    // under the pointer is the prospective drop target. Capture
                    // the hovered cell index up front (off `state.overview_drag`
                    // + `state.last_pointer_screen`), BEFORE the renderer is
                    // bound, so the highlight buffers below can fold it in.
                    let drag_target: Option<usize> = state.overview_drag.as_ref().and_then(|d| {
                        let s = state.last_pointer_screen;
                        let moved = (s.x as i32 - d.start_screen.x).abs()
                            > crate::input::OVERVIEW_DRAG_THRESHOLD
                            || (s.y as i32 - d.start_screen.y).abs()
                                > crate::input::OVERVIEW_DRAG_THRESHOLD;
                        if !moved {
                            return None;
                        }
                        grid.iter().position(|c| {
                            let sx = s.x as i32;
                            let sy = s.y as i32;
                            sx >= c.cell.x
                                && sx < c.cell.x + c.cell.w
                                && sy >= c.cell.y
                                && sy < c.cell.y + c.cell.h
                        })
                    });

                    // Pre-resolve each cell's windows to (loc, Window clone)
                    // BEFORE binding the renderer, so the per-window render
                    // loop never borrows `state.windows` while the renderer
                    // (off `state.backend`) is live. Window is Arc-backed —
                    // clone is cheap. Pairs run parallel to `grid`.
                    let cell_windows: Vec<Vec<(Point<i32, Physical>, Window)>> = grid
                        .iter()
                        .zip(planes.iter())
                        .map(|(cell, (_pid, placements))| {
                            placements
                                .iter()
                                .filter_map(|(id, prect)| {
                                    state
                                        .windows
                                        .iter()
                                        .find(|(w, _)| w == id)
                                        .map(|(_, w)| {
                                            (
                                                Point::<i32, Physical>::from((
                                                    prect.x - cell.bbox.x,
                                                    prect.y - cell.bbox.y,
                                                )),
                                                w.clone(),
                                            )
                                        })
                                })
                                .collect()
                        })
                        .collect();

                    // Active-plane highlight: four thin accent bars framing
                    // the active cell, built into a LOCAL Vec that outlives
                    // the render_output call (the SolidColorRenderElements
                    // borrow these buffers). Built BEFORE the bind/render. The
                    // prospective drop-target cell (if a drag is moving) gets
                    // the SAME 4-bar accent frame, folded into the same Vec; if
                    // it coincides with the active cell, drawing both is
                    // harmless (the bars overlap exactly).
                    const HL: i32 = 3;
                    let frame_bars = |r: atlas_layout::Rect| {
                        // top, bottom, left, right (output coords).
                        [
                            (r.x, r.y, r.w, HL),
                            (r.x, r.y + r.h - HL, r.w, HL),
                            (r.x, r.y, HL, r.h),
                            (r.x + r.w - HL, r.y, HL, r.h),
                        ]
                        .into_iter()
                        .map(|(x, y, w, h)| {
                            (
                                Point::<i32, Physical>::from((x, y)),
                                SolidColorBuffer::new((w, h), accent),
                            )
                        })
                    };
                    let mut highlight_buffers: Vec<(Point<i32, Physical>, SolidColorBuffer)> =
                        Vec::new();
                    if let Some(c) = grid.iter().find(|c| c.plane == active) {
                        highlight_buffers.extend(frame_bars(c.cell));
                    }
                    if let Some(c) = drag_target.map(|i| &grid[i]) {
                        highlight_buffers.extend(frame_bars(c.cell));
                    }

                    let identity = Point::<i32, Physical>::from((0, 0));
                    let (renderer, mut framebuffer) = state.backend.as_mut().unwrap().winit_mut().bind().unwrap();
                    let mut elements: Vec<ZoomedElement> = Vec::new();

                    // Highlight frame first (front = topmost), as identity
                    // RescaleRenderElements so the element type is uniform.
                    for (pos, buffer) in &highlight_buffers {
                        let solid = SolidColorRenderElement::from_buffer(
                            buffer,
                            *pos,
                            1.0,
                            1.0,
                            Kind::Unspecified,
                        );
                        elements.push(RescaleRenderElement::from_element(
                            AtlasRenderElement::Solid(solid),
                            identity,
                            1.0,
                        ));
                    }

                    // Windows, per cell, scaled around the cell fixed point.
                    //
                    // The grid clamps scale to (0, 1]. At/near scale 1.0 (any
                    // plane whose content bbox fits inside its cell — a single
                    // plane, an empty one) the rescale fixed point
                    // origin = content_origin/(1-scale) blows up to i32::MAX,
                    // which pins every window to the output top-left. So at
                    // scale ~= 1 we place the content ABSOLUTELY (at
                    // content_origin + loc) with an identity rescale; below
                    // that, the fixed point maps `loc` → content_origin + loc*s.
                    const NEAR_ONE: f64 = 1.0 - 1e-6;
                    for (cell, windows) in grid.iter().zip(cell_windows.iter()) {
                        let s = (cell.scale as f64).min(1.0);
                        if s <= 0.0 {
                            continue;
                        }
                        for (loc, window) in windows {
                            let (render_loc, origin, rescale) = if s >= NEAR_ONE {
                                (
                                    Point::<i32, Physical>::from((
                                        cell.content_origin.x + loc.x,
                                        cell.content_origin.y + loc.y,
                                    )),
                                    Point::<i32, Physical>::from((0, 0)),
                                    1.0_f64,
                                )
                            } else {
                                let denom = 1.0 - s;
                                let origin = Point::<i32, Physical>::from((
                                    (cell.content_origin.x as f64 / denom) as i32,
                                    (cell.content_origin.y as f64 / denom) as i32,
                                ));
                                (*loc, origin, s)
                            };
                            let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = window
                                .render_elements(renderer, render_loc, Scale::from(1.0), 1.0);
                            for e in win_elems {
                                elements.push(RescaleRenderElement::from_element(
                                    AtlasRenderElement::Window(e),
                                    origin,
                                    rescale,
                                ));
                            }
                        }
                    }

                    damage_tracker
                        .render_output(
                            renderer,
                            &mut framebuffer,
                            0,
                            &elements,
                            [0.05, 0.05, 0.07, 1.0],
                        )
                        .unwrap();
                }

                state.backend.as_mut().unwrap().winit_mut().submit(Some(&[damage])).unwrap();

                if state.overview {
                    // Keep every plane's clients drawing so the mini-canvases
                    // stay live (the Space maps only the active plane).
                    for (_, window) in &state.windows {
                        window.send_frame(
                            &output,
                            state.start_time.elapsed(),
                            Some(Duration::ZERO),
                            |_, _| Some(output.clone()),
                        );
                    }
                } else {
                    state.space.elements().for_each(|window| {
                        window.send_frame(
                            &output,
                            state.start_time.elapsed(),
                            Some(Duration::ZERO),
                            |_, _| Some(output.clone()),
                        )
                    });
                }

                // Layer-shell clients (bars/panels) need frame callbacks too,
                // or a GTK bar like waybar paints once and never redraws (its
                // async modules — a custom script, the clock — freeze at their
                // first value).
                for layer in layer_map_for_output(&output).layers() {
                    layer.send_frame(
                        &output,
                        state.start_time.elapsed(),
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    );
                }

                // The lock surface (ext-session-lock) needs frame callbacks for
                // the same reason as layer surfaces: an animated/feedback locker
                // (clock, password dots, GTK redraws) throttles on them and
                // otherwise stalls after its first frame.
                if state.locked {
                    if let Some(lock) = state.lock_surface_for(&output.name()) {
                        smithay::desktop::utils::send_frames_surface_tree(
                            lock.wl_surface(),
                            &output,
                            state.start_time.elapsed(),
                            Some(Duration::ZERO),
                            |_, _| Some(output.clone()),
                        );
                    }
                }

                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // Ask for redraw to schedule new frame.
                state
                    .backend
                    .as_mut()
                    .unwrap()
                    .winit_mut()
                    .window()
                    .request_redraw();
            }
            WinitEvent::CloseRequested => {
                state.shutdown();
            }
            _ => (),
        };
    })?;

    Ok(())
}
