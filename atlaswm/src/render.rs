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

/// One decoration rectangle (a border edge or a tab segment), in plane
/// coordinates, stacked with the window it belongs to (see [`stack_strips`]).
#[derive(Debug, Clone)]
pub struct Strip {
    /// The bordered window, or the window a tab group shows.
    pub owner: WindowId,
    /// The owner is tiled (not floating).
    pub tiled: bool,
    pub pos: atlas_layout::Point,
    pub buffer: SolidColorBuffer,
}

/// One entry of a front-to-back draw order: a strip or a window, by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Draw {
    Strip(usize),
    Window(usize),
}

/// Interleave decoration strips with a window stack (frontmost first; `None`
/// = a window without an id, which owns no strips). `strips[i]` is
/// (owner, owner is tiled).
///
/// A float's strips go directly in front of it, so whatever is stacked above
/// the float hides them. Consecutive tiles share one layer: their strips go
/// in front of the run's frontmost tile. Tiles never overlap, but with
/// `gaps 0` a border reaches into the neighbour, and both borders of a seam
/// must stay visible. A strip whose owner isn't stacked goes last.
pub(crate) fn stack_strips(windows: &[Option<WindowId>], strips: &[(WindowId, bool)]) -> Vec<Draw> {
    let mut by_owner: HashMap<WindowId, Vec<usize>> = HashMap::new();
    for (i, (owner, _)) in strips.iter().enumerate() {
        by_owner.entry(*owner).or_default().push(i);
    }
    let tiled: Vec<bool> = windows
        .iter()
        .map(|w| {
            w.and_then(|id| by_owner.get(&id)).is_some_and(|ix| ix.iter().any(|&i| strips[i].1))
        })
        .collect();
    let mut order = Vec::with_capacity(windows.len() + strips.len());
    let mut start = 0;
    while start < windows.len() {
        // A run: one window, or consecutive tiles.
        let mut end = start + 1;
        if tiled[start] {
            while end < windows.len() && tiled[end] {
                end += 1;
            }
        }
        for w in windows[start..end].iter().flatten() {
            if let Some(ix) = by_owner.remove(w) {
                order.extend(ix.into_iter().map(Draw::Strip));
            }
        }
        order.extend((start..end).map(Draw::Window));
        start = end;
    }
    let mut rest: Vec<usize> = by_owner.into_values().flatten().collect();
    rest.sort_unstable();
    order.extend(rest.into_iter().map(Draw::Strip));
    order
}

/// Build the front-to-back render-element list for the non-overview view
/// of one output: the interaction overlays (resize target, seams), then the
/// active plane's windows, each with its decoration strips stacked by
/// [`stack_strips`], each wrapped in a `RescaleRenderElement` for zoom
/// (identity at 1.0).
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
    decorations: &[Strip],
    overlays: &[(atlas_layout::Point, SolidColorBuffer)],
    override_redirect: &[(Window, Point<i32, Logical>)],
    pan: atlas_layout::Point,
    zoom: f64,
    size: smithay::utils::Size<i32, Physical>,
    output: &Output,
    content_offset: Point<i32, Physical>,
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);

    // CONTENT (overlays, strips, windows) is the zoomed sheet, then shifted by
    // the screen-space `content_offset` so it clears any exclusive-zone bar.
    // At `content_offset = (0, 0)` the Relocate is the identity → pixel-
    // identical to the pre-layer-shell render. The damage tracker takes
    // elements front-to-back (first = topmost): the interaction overlays
    // (resize target, seams) go first, above every window; each window's
    // decoration strips are stacked with it (`stack_strips`).
    //
    // A fullscreen window is not drawn here: it has its own screen-space,
    // full-output path (`fullscreen_elements`), chosen by the caller when this
    // output shows the fullscreen window's plane.
    let content_relocate = |ze: ZoomedElement| {
        RelocateRenderElement::from_element(ze, content_offset, Relocate::Relative)
    };
    let solid = |pos: atlas_layout::Point, buffer: &SolidColorBuffer| {
        let elem = SolidColorRenderElement::from_buffer(
            buffer,
            logical_to_physical((pos.x - pan.x, pos.y - pan.y), scale),
            scale as f64,
            1.0,
            Kind::Unspecified,
        );
        content_relocate(RescaleRenderElement::from_element(
            AtlasRenderElement::Solid(elem),
            origin,
            zoom,
        ))
    };
    let mut content: Vec<LayerElement> =
        overlays.iter().map(|(pos, buffer)| solid(*pos, buffer)).collect();

    // Windows are rendered one by one, front-to-back, so each one's strips
    // can sit right in front of it, and a size- or open-animating window can
    // wrap its elements in a rescale BEFORE the outer zoom rescale.
    //
    // Cull to the ZOOM-EXPANDED visible region, not via
    // `space_render_elements`: that helper culls to `output_geometry` — the
    // unzoomed 1:1 viewport rect — so at zoom < 1 every window outside it
    // would be dropped before `RescaleRenderElement` could scale it into view
    // (strips would float over missing windows). The test is the one
    // `Space::render_elements_for_region` uses (the window's bbox at its
    // render location); an animating window is never culled, since its
    // scaled content can reach past that bbox. Strips are never culled
    // either (solid colours, clipped by the damage tracker).
    //
    // Coordinate contract: windows are mapped at PLANE coords and the output
    // sits at the viewport top-left, so `region.loc = pan` and a window's
    // geometry lands at its mapped location (`element_location`, the eased
    // window-move position) minus `geometry().loc`, expressed viewport-relative
    // (minus pan) — the same origin the strips use (`pos - pan`). Both then
    // rescale around (0, 0) = the viewport top-left. At zoom 1.0 the region
    // equals the output rect.
    let region: Rectangle<i32, Logical> = Rectangle::new(
        (pan.x, pan.y).into(),
        ((size.w as f64 / zoom).ceil() as i32, (size.h as f64 / zoom).ceil() as i32).into(),
    );
    // Z-order: `space.elements()` yields BACK-to-front (bottommost first); the
    // element list needs FRONT-to-back (topmost first), hence `.rev()`.
    //
    // Resolve each window's id via a one-shot reverse map (O(1) per window)
    // instead of a linear `windows.iter().find()` per window. (PERF-02.)
    // `mutable_key_type`: smithay's Window hashes/compares solely on its
    // immutable `id` (window.rs); the interior-mutable AtomicF64 it also
    // carries never affects the key, so this is a false positive.
    #[allow(clippy::mutable_key_type)]
    let id_of: HashMap<&Window, WindowId> = windows.iter().map(|(id, w)| (w, *id)).collect();
    let stack: Vec<&Window> = space.elements().rev().collect();
    let ids: Vec<Option<WindowId>> = stack.iter().map(|w| id_of.get(*w).copied()).collect();
    let owners: Vec<(WindowId, bool)> = decorations.iter().map(|s| (s.owner, s.tiled)).collect();
    for draw in stack_strips(&ids, &owners) {
        let i = match draw {
            Draw::Strip(i) => {
                content.push(solid(decorations[i].pos, &decorations[i].buffer));
                continue;
            }
            Draw::Window(i) => i,
        };
        let (window, id) = (stack[i], ids[i]);
        let Some(loc_logical) = space.element_location(window) else {
            continue;
        };
        let open_anim = id.and_then(|id| open.get(&id).copied()); // (scale, alpha)
        let size_scale = id.and_then(|id| size_scales.get(&id).copied());
        let geo_loc = window.geometry().loc;
        if open_anim.is_none() && size_scale.is_none() {
            let mut bbox = window.bbox();
            bbox.loc += loc_logical - geo_loc;
            if !region.overlaps(bbox) {
                continue;
            }
        }
        let loc = logical_to_physical(
            (loc_logical.x - geo_loc.x - pan.x, loc_logical.y - geo_loc.y - pan.y),
            scale,
        );
        let alpha = open_anim.map(|(_, a)| a).unwrap_or(1.0);
        let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
            window.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                renderer,
                loc,
                Scale::from(scale as f64),
                alpha,
            );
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
    // surfaces and the cursor. Screen-space at their output-local X position,
    // no pan/zoom — see `override_redirect_elements`. No-op (empty Vec) when
    // there are none, so the common case is byte-identical.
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
    decorations: &[Strip],
    pan: atlas_layout::Point,
    zoom: f64,
    output: &Output,
    content_offset: Point<i32, Physical>,
    scale: i32,
) -> Vec<LayerElement> {
    let origin = logical_to_physical((0, 0), scale);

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
    //
    // `placements` arrive front-to-back (`stack_front_to_back`), so each
    // window's strips are stacked with it exactly as on the active output
    // (`stack_strips`).
    let content_relocate = |ze: ZoomedElement| {
        RelocateRenderElement::from_element(ze, content_offset, Relocate::Relative)
    };
    let ids: Vec<Option<WindowId>> = placements.iter().map(|(id, ..)| Some(*id)).collect();
    let owners: Vec<(WindowId, bool)> = decorations.iter().map(|s| (s.owner, s.tiled)).collect();
    let mut content: Vec<LayerElement> = Vec::with_capacity(decorations.len() + placements.len());
    for draw in stack_strips(&ids, &owners) {
        let (id, window, rect) = match draw {
            Draw::Strip(i) => {
                let Strip { pos, buffer, .. } = &decorations[i];
                let strip = SolidColorRenderElement::from_buffer(
                    buffer,
                    logical_to_physical((pos.x - pan.x, pos.y - pan.y), scale),
                    scale as f64,
                    1.0,
                    Kind::Unspecified,
                );
                content.push(content_relocate(RescaleRenderElement::from_element(
                    AtlasRenderElement::Solid(strip),
                    origin,
                    zoom,
                )));
                continue;
            }
            Draw::Window(i) => &placements[i],
        };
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
        content.extend(elems.into_iter().map(|elem| {
            let inner = match size_scale {
                Some((sx, sy)) => AtlasRenderElement::ScaledWindow(
                    RescaleRenderElement::from_element(elem, size_origin, (sx, sy)),
                ),
                None => AtlasRenderElement::Window(elem),
            };
            content_relocate(RescaleRenderElement::from_element(inner, origin, zoom))
        }));
    }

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

    fn wid(n: u64) -> WindowId {
        WindowId::from_raw(n)
    }

    #[test]
    fn a_float_covers_the_strips_of_the_tiles_below_it() {
        // Stack, frontmost first: float 1 over tile 2. Strip 0 is the tile's
        // border, strip 1 the float's.
        let order = stack_strips(&[Some(wid(1)), Some(wid(2))], &[(wid(2), true), (wid(1), false)]);
        use Draw::{Strip, Window};
        assert_eq!(order, vec![Strip(1), Window(0), Strip(0), Window(1)]);
    }

    #[test]
    fn a_run_of_tiles_shares_one_strip_layer() {
        // Tiles never overlap; with gaps 0 a border reaches into the
        // neighbour, so both borders of a seam stay above both tiles.
        let order = stack_strips(&[Some(wid(1)), Some(wid(2))], &[(wid(1), true), (wid(2), true)]);
        use Draw::{Strip, Window};
        assert_eq!(order, vec![Strip(0), Strip(1), Window(0), Window(1)]);
    }

    #[test]
    fn a_focused_tile_above_the_floats_keeps_its_strips_on_top() {
        // update_focus raises the focused tile above the floats: it forms its
        // own run; the floats split it from the tiles behind them.
        let stack = [Some(wid(1)), Some(wid(2)), Some(wid(3)), Some(wid(4))];
        let strips = [(wid(3), true), (wid(1), true), (wid(4), true), (wid(2), false)];
        use Draw::{Strip, Window};
        assert_eq!(
            stack_strips(&stack, &strips),
            vec![
                Strip(1),
                Window(0),
                Strip(3),
                Window(1),
                Strip(0),
                Strip(2),
                Window(2),
                Window(3)
            ]
        );
    }

    #[test]
    fn strips_without_a_stacked_owner_go_behind_every_window() {
        // An unidentified window draws no strips; a strip whose owner isn't
        // stacked (not expected) is still drawn, at the back.
        let order = stack_strips(&[None, Some(wid(2))], &[(wid(9), true), (wid(2), false)]);
        use Draw::{Strip, Window};
        assert_eq!(order, vec![Window(0), Strip(1), Window(1), Strip(0)]);
    }

    #[test]
    fn logical_to_physical_multiplies_by_scale() {
        assert_eq!(logical_to_physical((10, 20), 2), (20, 40).into());
        assert_eq!(logical_to_physical((5, 7), 1), (5, 7).into());
    }
}
