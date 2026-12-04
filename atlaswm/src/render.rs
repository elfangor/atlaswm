//! Backend-neutral render element vocabulary + per-output element builders,
//! shared by the winit and DRM backends and screencopy.

use smithay::{
    backend::renderer::{
        element::{
            memory::MemoryRenderBufferRenderElement,
            render_elements,
            solid::{SolidColorBuffer, SolidColorRenderElement},
            surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
            utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            AsRenderElements, Kind,
        },
        gles::GlesRenderer,
        ImportAll, ImportMem,
    },
    desktop::{layer_map_for_output, LayerSurface as DesktopLayer, Window},
    output::Output,
    utils::{Logical, Physical, Point, Rectangle, Scale},
    wayland::{session_lock::LockSurface, shell::wlr_layer::Layer as WlrLayer},
};
use std::collections::HashMap;

use atlas_layout::WindowId;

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
    // A window surface element pre-wrapped in a per-axis size rescale (3b
    // window size-scale animation). `RescaleRenderElement<WaylandSurfaceRenderElement>`
    // is a distinct type from `Window` above, so no `From` conflict. Only used
    // while ≥1 window is size-animating (the per-window active/divergent path).
    ScaledWindow = RescaleRenderElement<WaylandSurfaceRenderElement<R>>,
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

/// The single logical→physical conversion for output-scale. Physical = logical
/// × scale (integer). Every render coordinate that used to be built as
/// `Point::<Physical>::from((logical…))` routes through here so no site is
/// missed when scale ≠ 1. At scale 1 this is the identity.
pub(crate) fn logical_to_physical(p: (i32, i32), scale: i32) -> Point<i32, Physical> {
    Point::from((p.0 * scale, p.1 * scale))
}

/// Config colour (RGBA 0..1) → packed `[r, g, b, a]` bytes for the rasterizer.
pub(crate) fn rgba_u8(c: [f32; 4]) -> [u8; 4] {
    [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8]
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

/// Screen-space solid rectangles (the minimap, FUNC-06) as `LayerElement`s:
/// each buffer at its final physical position, identity rescale + relocate
/// like the label badges.
pub(crate) fn solid_layer_elements(
    solids: &[(Point<i32, Physical>, SolidColorBuffer)],
) -> Vec<LayerElement> {
    let origin = Point::<i32, Physical>::from((0, 0));
    solids
        .iter()
        .map(|(loc, buf)| {
            let elem = SolidColorRenderElement::from_buffer(buf, *loc, 1.0, 1.0, Kind::Unspecified);
            RelocateRenderElement::from_element(
                RescaleRenderElement::from_element(AtlasRenderElement::Solid(elem), origin, 1.0),
                origin,
                Relocate::Relative,
            )
        })
        .collect()
}

/// Badges as screen-space `ZoomedElement`s (identity rescale), for the winit
/// overview path which composes `ZoomedElement`s directly (no Relocate wrap —
/// that wrap is what `label_layer_elements` adds for the LayerElement paths).
pub(crate) fn label_zoomed_elements(
    renderer: &mut GlesRenderer,
    badges: &[LabelBadge],
) -> Vec<ZoomedElement> {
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
            Some(RescaleRenderElement::from_element(AtlasRenderElement::Mem(elem), origin, 1.0))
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
    windows: &[(WindowId, Window)],
    size_scales: &HashMap<WindowId, (f64, f64)>,
    open: &HashMap<WindowId, (f32, f32)>,
    tab_strips: &[(atlas_layout::Point, SolidColorBuffer)],
    override_redirect: &[(Window, Point<i32, Logical>)],
    pan: atlas_layout::Point,
    zoom: f64,
    size: smithay::utils::Size<i32, Physical>,
    output: &Output,
    content_offset: Point<i32, Physical>,
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);

    // A fullscreen window is no longer drawn here — it has its own
    // screen-space, full-output path (`fullscreen_elements`), chosen by the
    // caller when this output shows the fullscreen window's plane.
    let strips: Vec<SolidColorRenderElement> = tab_strips
        .iter()
        .map(|(pos, buffer)| {
            SolidColorRenderElement::from_buffer(
                buffer,
                logical_to_physical((pos.x - pan.x, pos.y - pan.y), scale),
                scale as f64,
                1.0,
                Kind::Unspecified,
            )
        })
        .collect();

    // CONTENT (tab strips + windows) is the zoomed sheet, then shifted by
    // the screen-space `content_offset` so it clears any exclusive-zone bar.
    // At `content_offset = (0, 0)` the Relocate is the identity → pixel-
    // identical to the pre-layer-shell render. The damage tracker takes
    // elements front-to-back (first = topmost); strips go first (above
    // windows), the same order render_output used.
    let content_relocate = |ze: ZoomedElement| {
        RelocateRenderElement::from_element(ze, content_offset, Relocate::Relative)
    };
    let mut content: Vec<LayerElement> = Vec::new();
    content.extend(strips.into_iter().map(|strip| {
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Solid(strip),
            origin,
            zoom,
        ))
    }));

    if size_scales.is_empty() && open.is_empty() {
        // COMMON CASE — no window is size-animating. Byte-identical to the
        // pre-3b path: collect all windows as ONE flat batch via the Space.
        //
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
            ((size.w as f64 / zoom).ceil() as i32, (size.h as f64 / zoom).ceil() as i32).into(),
        );
        let space_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            space.render_elements_for_region(renderer, &region, scale as f64, 1.0);
        content.extend(space_elems.into_iter().map(|elem| {
            content_relocate(RescaleRenderElement::from_element(
                AtlasRenderElement::Window(elem),
                origin,
                zoom,
            ))
        }));
    } else {
        // ≥1 window is size-animating (a ~150 ms burst). The flat batch can't
        // scale a single window's content, so render windows PER-WINDOW and
        // wrap each size-animating window's elements in a per-axis size rescale
        // BEFORE the outer zoom rescale. The resolved id → scale lookup uses
        // `size_scales`. Geometry contract mirrors `output_elements_for_plane`:
        // a window's geometry lands at its mapped Space location
        // (`element_location`, the eased 3a position), so subtract
        // `geometry().loc` then express viewport-relative (minus pan).
        //
        // Z-order: `space.elements()` yields BACK-to-front (bottommost first);
        // the element list (and the flat `render_elements_for_region`) needs
        // FRONT-to-back (topmost first), so iterate `.rev()` to match the flat
        // path's stacking exactly.
        //
        // Resolve each window's id via a one-shot reverse map (O(1) per window)
        // instead of a linear `windows.iter().find()` per on-screen window: this
        // branch is per-frame during a size/open burst, so the old scan was
        // O(on-screen × total-windows). (PERF-02.)
        // `mutable_key_type`: smithay's Window hashes/compares solely on its
        // immutable `id` (window.rs); the interior-mutable AtomicF64 it also
        // carries never affects the key, so this is a false positive.
        #[allow(clippy::mutable_key_type)]
        let id_of: HashMap<&Window, WindowId> = windows.iter().map(|(id, w)| (w, *id)).collect();
        for window in space.elements().rev() {
            let Some(loc_logical) = space.element_location(window) else {
                continue;
            };
            let geo_loc = window.geometry().loc;
            let loc = logical_to_physical(
                (loc_logical.x - geo_loc.x - pan.x, loc_logical.y - geo_loc.y - pan.y),
                scale,
            );
            // Resolve this window's id once (for both scale lookups).
            let id = id_of.get(window).copied();
            let open_anim = id.and_then(|id| open.get(&id).copied()); // (scale, alpha)
            let alpha = open_anim.map(|(_, a)| a).unwrap_or(1.0);
            let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                window.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                    renderer,
                    loc,
                    Scale::from(scale as f64),
                    alpha,
                );
            let size_scale = id.and_then(|id| size_scales.get(&id).copied());
            // Size-rescale origin = the window's top-left in content space.
            let size_origin =
                logical_to_physical((loc_logical.x - pan.x, loc_logical.y - pan.y), scale);
            // Open-rescale origin = the window's centre (grow from the middle).
            // Computed from LOGICAL values (not `size_origin + geo_size/2`) so the
            // half-size offset is scaled too — `geo_size` is the window's logical
            // geometry size, untouched by output scale.
            let geo_size = window.geometry().size;
            let open_origin = logical_to_physical(
                (loc_logical.x - pan.x + geo_size.w / 2, loc_logical.y - pan.y + geo_size.h / 2),
                scale,
            );
            content.extend(win_elems.into_iter().map(|elem| {
                let inner = if let Some((s, _)) = open_anim {
                    AtlasRenderElement::ScaledWindow(RescaleRenderElement::from_element(
                        elem,
                        open_origin,
                        (s as f64, s as f64),
                    ))
                } else if let Some((sx, sy)) = size_scale {
                    AtlasRenderElement::ScaledWindow(RescaleRenderElement::from_element(
                        elem,
                        size_origin,
                        (sx, sy),
                    ))
                } else {
                    AtlasRenderElement::Window(elem)
                };
                content_relocate(RescaleRenderElement::from_element(inner, origin, zoom))
            }));
        }
    }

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
                    .map(|geo| (layer.clone(), logical_to_physical((geo.loc.x, geo.loc.y), scale)))
            })
            .collect()
    };
    // Z-order front→back: overlay, top above content; bottom, background
    // below. (Cursor is prepended by the DRM path; winit lets the host
    // draw the cursor.)
    let above: Vec<_> =
        collect_layer(WlrLayer::Overlay).into_iter().chain(collect_layer(WlrLayer::Top)).collect();
    let below: Vec<_> = collect_layer(WlrLayer::Bottom)
        .into_iter()
        .chain(collect_layer(WlrLayer::Background))
        .collect();

    let layer_relocate = |layer: &DesktopLayer,
                          loc: Point<i32, Physical>,
                          renderer: &mut GlesRenderer|
     -> Vec<LayerElement> {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, loc, Scale::from(scale as f64), 1.0);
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

    // OR menus/tooltips: above normal windows, below the overlay/top layer
    // surfaces and the cursor. Plane-space (pan+zoom), NOT screen-space — see
    // `override_redirect_elements`. No-op (empty Vec) when there are none, so
    // the common case is byte-identical.
    let or_elements = override_redirect_elements(renderer, override_redirect, scale);

    let mut elements: Vec<LayerElement> = Vec::new();
    for (layer, loc) in &above {
        elements.extend(layer_relocate(layer, *loc, renderer));
    }
    elements.extend(or_elements);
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
    placements: &[(WindowId, Window, atlas_layout::Rect)],
    size_scales: &HashMap<WindowId, (f64, f64)>,
    tab_strips: &[(atlas_layout::Point, SolidColorBuffer)],
    pan: atlas_layout::Point,
    zoom: f64,
    output: &Output,
    content_offset: Point<i32, Physical>,
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);

    let strips: Vec<SolidColorRenderElement> = tab_strips
        .iter()
        .map(|(pos, buffer)| {
            SolidColorRenderElement::from_buffer(
                buffer,
                logical_to_physical((pos.x - pan.x, pos.y - pan.y), scale),
                scale as f64,
                1.0,
                Kind::Unspecified,
            )
        })
        .collect();

    // Windows: each rendered at its plane rect minus pan (viewport-relative),
    // the same origin the strips use; the rescale below applies the zoom.
    //
    // Subtract the window's `geometry().loc` to match how the active output's
    // Space path places it. `Space::render_elements_for_region` draws a mapped
    // element at `render_location() = mapped_loc - geometry().loc` (smithay
    // space/mod.rs), so a window MAPPED at `rect` has its *geometry* (not its
    // raw buffer/bbox) land at `rect`. `Window::render_elements(loc)` here draws
    // the buffer tree at `loc` literally (no geometry subtraction), so without
    // this term a CSD client with a non-zero geometry offset (e.g. Firefox's
    // shadow/decoration margin) would render shifted by `geometry().loc`
    // (down-and-right) relative to the active path — the divergent path's window
    // jumping inside its column when the active monitor flips (issue #26). The
    // tab-strip/border decorations are computed in plane coords (geometry-
    // agnostic) and render identically on both paths, so the window shifting
    // alone exposed wallpaper at the tile's top-left. With this term the
    // divergent path is geometry-equivalent to the Space path; for an X11 or a
    // zero-margin window `geometry().loc` is (0,0) → byte-for-byte unchanged.
    // A size-animating window (3b) wraps its surface elements in a per-axis
    // size rescale (origin = the window's content top-left in viewport coords,
    // `rect - pan`) BEFORE the outer zoom rescale; a non-animating window is a
    // plain `Window` element — `size_scales` empty ⇒ every window takes the
    // plain branch, byte-identical to the pre-3b divergent path.
    let mut win_elems: Vec<AtlasRenderElement<GlesRenderer>> = Vec::new();
    for (id, window, rect) in placements {
        let geo_loc = window.geometry().loc;
        let loc =
            logical_to_physical((rect.x - geo_loc.x - pan.x, rect.y - geo_loc.y - pan.y), scale);
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            window.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                renderer,
                loc,
                Scale::from(scale as f64),
                1.0,
            );
        let size_scale = size_scales.get(id).copied();
        let size_origin = logical_to_physical((rect.x - pan.x, rect.y - pan.y), scale);
        win_elems.extend(elems.into_iter().map(|elem| match size_scale {
            Some((sx, sy)) => AtlasRenderElement::ScaledWindow(RescaleRenderElement::from_element(
                elem,
                size_origin,
                (sx, sy),
            )),
            None => AtlasRenderElement::Window(elem),
        }));
    }

    let content_relocate = |ze: ZoomedElement| {
        RelocateRenderElement::from_element(ze, content_offset, Relocate::Relative)
    };
    let mut content: Vec<LayerElement> = Vec::with_capacity(strips.len() + win_elems.len());
    content.extend(strips.into_iter().map(|strip| {
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Solid(strip),
            origin,
            zoom,
        ))
    }));
    content.extend(
        win_elems
            .into_iter()
            .map(|elem| content_relocate(RescaleRenderElement::from_element(elem, origin, zoom))),
    );

    // Layer surfaces — identical to output_elements (per-output, screen-space).
    let collect_layer = |which: WlrLayer| -> Vec<(DesktopLayer, Point<i32, Physical>)> {
        let map = layer_map_for_output(output);
        map.layers_on(which)
            .filter_map(|layer| {
                map.layer_geometry(layer)
                    .map(|geo| (layer.clone(), logical_to_physical((geo.loc.x, geo.loc.y), scale)))
            })
            .collect()
    };
    let above: Vec<_> =
        collect_layer(WlrLayer::Overlay).into_iter().chain(collect_layer(WlrLayer::Top)).collect();
    let below: Vec<_> = collect_layer(WlrLayer::Bottom)
        .into_iter()
        .chain(collect_layer(WlrLayer::Background))
        .collect();
    let layer_relocate = |layer: &DesktopLayer,
                          loc: Point<i32, Physical>,
                          renderer: &mut GlesRenderer|
     -> Vec<LayerElement> {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, loc, Scale::from(scale as f64), 1.0);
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

/// Render XWayland override-redirect (OR) windows — menus, tooltips, popups —
/// in SCREEN space (no pan/zoom/content_offset). OR windows are positioned by
/// X11 in OUTPUT-LOCAL coords (relative to their parent, which atlaswm now
/// configures at output-local position), so they must be drawn and hit-tested
/// screen-space — mirroring `fullscreen_elements` and the layer-surface path.
///
/// `windows` carries each OR window paired with its output-local top-left
/// (`X11Surface::last_configure().loc`). Empty `windows` → empty Vec, so a session
/// with no OR windows is byte-identical to one without this pass.
pub fn override_redirect_elements(
    renderer: &mut GlesRenderer,
    windows: &[(Window, Point<i32, Logical>)],
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);
    let wrap = |e: WaylandSurfaceRenderElement<GlesRenderer>| -> LayerElement {
        RelocateRenderElement::from_element(
            RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0),
            origin,
            Relocate::Relative,
        )
    };
    let mut elements: Vec<LayerElement> = Vec::new();
    for (window, geo_loc) in windows {
        // `geo_loc` is OUTPUT-LOCAL (X-screen) coords now. Draw screen-space at
        // exactly that position — the X window rect (shadow included) IS the
        // buffer origin, so no `geometry().loc` CSD offset (on smithay master
        // that subtracts _GTK_FRAME_EXTENTS) — and no plane pan/zoom/offset.
        let loc = logical_to_physical((geo_loc.x, geo_loc.y), scale);
        let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            window.render_elements(renderer, loc, Scale::from(scale as f64), 1.0);
        elements.extend(win_elems.into_iter().map(wrap));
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
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);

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
                    .map(|geo| (layer.clone(), logical_to_physical((geo.loc.x, geo.loc.y), scale)))
            })
            .collect()
    };

    let mut elements: Vec<LayerElement> = Vec::new();
    for (layer, loc) in &overlay {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, *loc, Scale::from(scale as f64), 1.0);
        elements.extend(elems.into_iter().map(wrap));
    }
    let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        window.render_elements(renderer, origin, Scale::from(scale as f64), 1.0);
    elements.extend(win_elems.into_iter().map(wrap));
    elements
}

/// Wallpaper backdrop for the global overview: the output's Background layer
/// surface(s) (e.g. swaybg) rendered full-size at the screen origin. Drawn as
/// the BOTTOM of the overview so the gaps, the empty planes and the area behind
/// every plane's windows show the wallpaper instead of black `CLEAR_COLOR`.
///
/// Returns the inner [`ZoomedElement`]s (identity rescale, screen-space): the
/// DRM path wraps each in an identity `Relocate` to get a `LayerElement`; winit
/// uses them directly. Empty when no Background layer (no wallpaper) is set, so
/// a wallpaper-less desktop is unchanged (still `CLEAR_COLOR`).
pub fn overview_backdrop(
    renderer: &mut GlesRenderer,
    output: &Output,
    scale: i32,
) -> Vec<ZoomedElement> {
    let origin = logical_to_physical((0, 0), scale);
    let backgrounds: Vec<DesktopLayer> = {
        let map = layer_map_for_output(output);
        map.layers_on(WlrLayer::Background).cloned().collect()
    };
    let mut out: Vec<ZoomedElement> = Vec::new();
    for layer in &backgrounds {
        let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            layer.render_elements(renderer, origin, Scale::from(scale as f64), 1.0);
        out.extend(elems.into_iter().map(|e| {
            RescaleRenderElement::from_element(AtlasRenderElement::Window(e), origin, 1.0)
        }));
    }
    out
}

/// Render the session-lock screen for one output: ONLY the lock surface (the
/// locker's UI), drawn screen-space at the output origin. `None` (the locker
/// hasn't covered this output yet, or died while locked) renders nothing — the
/// frame's clear colour blanks the screen, so no normal content is ever shown
/// while locked. Caller draws this instead of everything else when locked.
pub fn lock_elements(
    renderer: &mut GlesRenderer,
    lock: Option<&LockSurface>,
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);
    let Some(lock) = lock else {
        return Vec::new();
    };
    let surf: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = render_elements_from_surface_tree(
        renderer,
        lock.wl_surface(),
        origin,
        scale as f64,
        1.0,
        Kind::Unspecified,
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_to_physical_multiplies_by_scale() {
        assert_eq!(logical_to_physical((10, 20), 2), (20, 40).into());
        assert_eq!(logical_to_physical((5, 7), 1), (5, 7).into());
    }
}
