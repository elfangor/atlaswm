use std::time::Duration;

use smithay::{
    backend::{
        egl::EGLDevice,
        renderer::{
            damage::OutputDamageTracker,
            element::{
                solid::{SolidColorBuffer, SolidColorRenderElement},
                surface::WaylandSurfaceRenderElement,
                utils::RescaleRenderElement,
                AsRenderElements, Kind,
            },
            gles::GlesRenderer,
            ImportDma,
        },
        winit::{self, WinitEvent},
    },
    desktop::{layer_map_for_output, Window},
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::{Physical, Point, Rectangle, Scale, Transform},
    wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState},
};

use crate::render::{
    fullscreen_elements, label_badges, label_layer_elements, label_zoomed_elements, lock_elements,
    output_elements, rgba_u8, AtlasRenderElement, ZoomedElement,
};
use crate::AtlasState;

pub fn init_winit(
    event_loop: &mut EventLoop<AtlasState>,
    state: &mut AtlasState,
) -> Result<(), Box<dyn std::error::Error>> {
    let display_handle = state.display_handle.clone();
    let display_handle = &display_handle;

    let (mut backend, winit): (smithay::backend::winit::WinitGraphicsBackend<GlesRenderer>, _) =
        winit::init()?;

    let mode = Mode { size: backend.window_size(), refresh: 60_000 };

    let output = Output::new(
        "winit".to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "atlaswm".into(),
            model: "Winit".into(),
            serial_number: "Unknown".into(),
        },
    );
    let global = output.create_global::<AtlasState>(display_handle);
    let scale = state.configured_output_scale(&output.name());
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        Some(smithay::output::Scale::Integer(scale)),
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    state.space.map_output(&output, (0, 0));
    let id = state.next_output_id();
    // LOGICAL output size (mode.size / scale) — feeds the viewport, usable
    // rect, and layout reference size, which all work in logical px. Mirrors
    // the DRM init path's `state.output_size(idx)`. At scale 1 == mode.size.
    let logical = atlas_layout::Size { w: mode.size.w / scale, h: mode.size.h / scale };
    state.outputs.push(crate::state::OutputState {
        output: output.clone(),
        global,
        id,
        viewport: atlas_layout::Viewport::new(logical),
        // Full output rect until a layer surface reserves an exclusive zone.
        usable: Rectangle::from_size((logical.w, logical.h).into()),
        // winit is a single output at the screen origin, showing the active plane.
        global_pos: (0, 0).into(),
        attached: state.active,
        committed_since_render: false,
    });
    state.active_output = id;
    state.set_reference_size_all(logical);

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
                    tracing::warn!(
                        ?err,
                        "dmabuf feedback build failed; creating dmabuf v3 global without feedback"
                    );
                    dmabuf_state.create_global::<AtlasState>(
                        display_handle,
                        backend.renderer().dmabuf_formats(),
                    )
                }
            }
        }
        Ok(None) => {
            tracing::warn!("no render node; creating dmabuf v3 global without feedback");
            dmabuf_state
                .create_global::<AtlasState>(display_handle, backend.renderer().dmabuf_formats())
        }
        Err(err) => {
            tracing::warn!(?err, "no EGL device; creating dmabuf v3 global without feedback");
            dmabuf_state
                .create_global::<AtlasState>(display_handle, backend.renderer().dmabuf_formats())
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
                // Preserve the live scale (winit is single-output) — a bare
                // `None` here would reset the advertised scale to 1 on every
                // host resize.
                let scale = state.output_scale(0);
                output.change_current_state(
                    Some(Mode { size, refresh: 60_000 }),
                    None,
                    Some(smithay::output::Scale::Integer(scale)),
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
            // Regaining host focus may have left us with stale pixels (no
            // self-perpetuating redraw anymore) — repaint once.
            WinitEvent::Focus(true) => state.schedule_render(),
            // The host delivers key releases to whichever window is focused,
            // so any key still down when we lose focus would stay stuck in
            // our xkb state. Release everything on focus-out.
            WinitEvent::Focus(false) => state.release_all_keys(),
            WinitEvent::Redraw => {
                let size = state.backend.as_ref().unwrap().winit().window_size();
                let damage = Rectangle::from_size(size);
                let now = state.start_time.elapsed();
                state.apply_window_anims(now);
                // winit is single-output; the render scale threaded into every
                // element builder below (both branches).
                let scale = state.output_scale(0);

                if !state.overview {
                    // Read the output's view (viewport + zoom) up front:
                    // capture into locals before the later `backend` mutable
                    // borrow off state.
                    let (vp, zoom) = {
                        let Some(viewport) = state.viewport() else {
                            return;
                        };
                        (viewport.animated_pan(now), viewport.animated_zoom(now) as f64)
                    };
                    // A fullscreen window covering this output (single output
                    // nested, so its plane is the active plane) takes the
                    // dedicated screen-space, full-output path.
                    let fs_window = state.fullscreen_for_plane(state.active);
                    // Screen-space content offset: the usable rect's origin
                    // (e.g. a top bar shifts content down). (0,0) with no
                    // exclusive zone — the Relocate is then the identity.
                    let usable_loc = {
                        let Some(os) = state.active_output_state() else {
                            return;
                        };
                        os.usable.loc
                    };
                    let content_offset =
                        crate::render::logical_to_physical((usable_loc.x, usable_loc.y), scale);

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
                                    let sx = ((cx - vp.x) as f64 * zoom * scale as f64) as i32
                                        + content_offset.x;
                                    let sy = ((cy - vp.y) as f64 * zoom * scale as f64) as i32
                                        + content_offset.y;
                                    Some((e.label, Point::<i32, Physical>::from((sx, sy))))
                                })
                                .collect()
                        };
                        label_badges(&mut state.font, &placed, sz, fg, bg)
                    } else {
                        Vec::new()
                    };
                    // Config-error banner + which-key / cheatsheet panels
                    // (FUNC-02/08); ride the label layer. winit = one output.
                    let mut label_bufs = label_bufs;
                    label_bufs.extend(state.overlay_badges(
                        (size.w / scale, size.h / scale),
                        usable_loc.y,
                        scale,
                        true,
                    ));
                    let minimap =
                        state.overlay_solids((size.w / scale, size.h / scale), scale, true);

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
                    // XWayland override-redirect menus/tooltips: owned (Arc)
                    // clones with their plane-space geometry, captured before
                    // the &mut backend borrow. Empty without X11 menus.
                    let override_redirect = state.override_redirect_windows();
                    // Per-window size-scale map (3b). Empty ⇒ output_elements
                    // takes the flat-batch path (byte-identical). Captured before
                    // the &mut backend borrow (reads state.space/windows).
                    let size_scales = state.window_size_scales(now);
                    let open_scales = state.window_open_scales(now);
                    let backend = state.backend.as_mut().unwrap().winit_mut();
                    let (renderer, mut framebuffer) = match backend.bind() {
                        Ok(bound) => bound,
                        Err(err) => {
                            tracing::warn!("winit bind failed, skipping frame: {err}");
                            return;
                        }
                    };
                    let elements = if let Some(lock) = lock {
                        lock_elements(renderer, lock.as_ref(), scale)
                    } else if let Some(ref w) = fs_window {
                        fullscreen_elements(renderer, w, &output, scale)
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
                            &state.windows,
                            &size_scales,
                            &open_scales,
                            &strips,
                            &override_redirect,
                            vp,
                            zoom,
                            size,
                            &output,
                            content_offset,
                            scale,
                        )
                    };
                    // Prepend label badges (topmost), then the minimap.
                    let elements = if label_bufs.is_empty() && minimap.is_empty() {
                        elements
                    } else {
                        label_layer_elements(renderer, &label_bufs)
                            .into_iter()
                            .chain(crate::render::solid_layer_elements(&minimap))
                            .chain(elements)
                            .collect()
                    };
                    // age 0 = full redraw every frame, exactly what the
                    // old render_output call passed.
                    if let Err(err) = damage_tracker.render_output(
                        renderer,
                        &mut framebuffer,
                        0,
                        &elements,
                        [0.1, 0.1, 0.1, 1.0],
                    ) {
                        tracing::warn!("winit render_output failed, skipping frame: {err}");
                        return;
                    }
                } else {
                    // OVERVIEW: render every plane scaled into a grid cell.
                    // Each plane's windows render via Window::render_elements
                    // (AsRenderElements — independent of the Space, so
                    // non-active planes still draw), placed relative to the
                    // plane's content bbox, then wrapped in a per-cell
                    // RescaleRenderElement that maps a window at `loc` to
                    // `content_origin + loc * scale` (origin =
                    // content_origin / (1 - scale), the rescale fixed point).
                    //
                    // `overview_grid` is pure LOGICAL math (see its doc
                    // comment), so it's fed the LOGICAL output size —
                    // `state.output_size(0)` — NOT the raw physical `size`
                    // above (that's the winit window's physical pixel size,
                    // `size.w/h = logical.w/h * scale`; feeding it here would
                    // mix physical cell extents against the logical window
                    // `Rect`s `plane_bbox` reads, corrupting the content-fit
                    // ratio at scale != 1). This also keeps the grid in sync
                    // with the hit-test grid (`input.rs`'s
                    // `active_plane_layout().reference_size()`, also logical).
                    let out_logical = state.output_size(0);
                    let out_size = atlas_layout::Size { w: out_logical.w, h: out_logical.h };
                    let planes: Vec<(
                        crate::state::PlaneId,
                        Vec<(atlas_layout::WindowId, atlas_layout::Rect)>,
                    )> = state.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
                    let grid = crate::overview::overview_grid(&planes, out_size);
                    let active = state.active;
                    let accent = state.config.tab_active;

                    // While a drag is in progress AND the cursor has moved past
                    // the threshold from the drag start, the cell currently
                    // under the pointer is the prospective drop target. Capture
                    // the hovered cell index up front (off `state.overview_drag`
                    // + `state.last_pointer_screen`), BEFORE the renderer is
                    // bound, so the highlight buffers below can fold it in.
                    // HIT-TEST, not a render position: `state.last_pointer_screen`
                    // is LOGICAL (input never sees output scale) and `grid` is now
                    // LOGICAL too (see above) — deliberately UNSCALED, logical vs
                    // logical, matching `input.rs`'s `overview_hit` calls.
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
                    // clone is cheap. Pairs run parallel to `grid`. `loc` is
                    // LOGICAL (a delta between two logical `Rect`s from
                    // `atlas_layout`) — `atlas_layout::Point`, not a
                    // `smithay` `Physical` point; converted at each render
                    // use site below via `logical_to_physical`.
                    let cell_windows: Vec<Vec<(atlas_layout::Point, Window)>> = grid
                        .iter()
                        .zip(planes.iter())
                        .map(|(cell, (_pid, placements))| {
                            placements
                                .iter()
                                .filter_map(|(id, prect)| {
                                    state.windows.iter().find(|(w, _)| w == id).map(|(_, w)| {
                                        (
                                            atlas_layout::Point {
                                                x: prect.x - cell.bbox.x,
                                                y: prect.y - cell.bbox.y,
                                            },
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
                        // top, bottom, left, right (LOGICAL output coords —
                        // `r` = a grid cell, now logical). Position converts
                        // to physical here; the buffer's (w, h) STAYS logical
                        // — `SolidColorRenderElement::from_buffer` below is
                        // handed `scale` and expands the buffer's logical
                        // size to physical itself (same contract as the
                        // tab-strip buffers in `output_elements`).
                        [
                            (r.x, r.y, r.w, HL),
                            (r.x, r.y + r.h - HL, r.w, HL),
                            (r.x, r.y, HL, r.h),
                            (r.x + r.w - HL, r.y, HL, r.h),
                        ]
                        .into_iter()
                        .map(|(x, y, w, h)| {
                            (
                                crate::render::logical_to_physical((x, y), scale),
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
                    // Jump-to-window badges (overview): one per window across ALL
                    // planes, placed at its centre in the grid cell. Rasterized
                    // BEFORE the renderer borrow (so &mut state.font never overlaps).
                    let label_bufs =
                        if let Some(mode) = state.labels.as_ref().filter(|_| !state.locked) {
                            let sz = state.config.label_size as u32;
                            let fg = rgba_u8(state.config.label_fg);
                            let bg = rgba_u8(state.config.label_bg);
                            let placed: Vec<(char, Point<i32, Physical>)> = mode
                                .entries
                                .iter()
                                .filter_map(|e| {
                                    let plane = *state.window_plane.get(&e.window)?;
                                    let r = state
                                        .planes
                                        .iter()
                                        .find(|p| p.id == plane)?
                                        .layout
                                        .rect_of(e.window)?;
                                    let p = crate::overview::overview_label_pos(&grid, plane, r)?;
                                    Some((
                                        e.label,
                                        crate::render::logical_to_physical((p.x, p.y), scale),
                                    ))
                                })
                                .collect();
                            label_badges(&mut state.font, &placed, sz, fg, bg)
                        } else {
                            Vec::new()
                        };
                    let (renderer, mut framebuffer) =
                        match state.backend.as_mut().unwrap().winit_mut().bind() {
                            Ok(bound) => bound,
                            Err(err) => {
                                tracing::warn!("winit bind failed, skipping frame: {err}");
                                return;
                            }
                        };
                    let mut elements: Vec<ZoomedElement> = Vec::new();

                    // Labels topmost (above the frame + windows), so they're readable.
                    elements.extend(label_zoomed_elements(renderer, &label_bufs));

                    // Highlight frame first (front = topmost), as identity
                    // RescaleRenderElements so the element type is uniform.
                    for (pos, buffer) in &highlight_buffers {
                        let solid = SolidColorRenderElement::from_buffer(
                            buffer,
                            *pos,
                            scale as f64,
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
                            // `cell.content_origin` and `loc` (this window's
                            // offset within the plane's content bbox) are both
                            // LOGICAL — convert to physical here, at the render
                            // site, same as the main path.
                            let (render_loc, origin, rescale) = if s >= NEAR_ONE {
                                (
                                    crate::render::logical_to_physical(
                                        (
                                            cell.content_origin.x + loc.x,
                                            cell.content_origin.y + loc.y,
                                        ),
                                        scale,
                                    ),
                                    Point::<i32, Physical>::from((0, 0)),
                                    1.0_f64,
                                )
                            } else {
                                let content_origin_phys = crate::render::logical_to_physical(
                                    (cell.content_origin.x, cell.content_origin.y),
                                    scale,
                                );
                                let denom = 1.0 - s;
                                let origin = Point::<i32, Physical>::from((
                                    (content_origin_phys.x as f64 / denom) as i32,
                                    (content_origin_phys.y as f64 / denom) as i32,
                                ));
                                (
                                    crate::render::logical_to_physical((loc.x, loc.y), scale),
                                    origin,
                                    s,
                                )
                            };
                            let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = window
                                .render_elements(
                                    renderer,
                                    render_loc,
                                    Scale::from(scale as f64),
                                    1.0,
                                );
                            for e in win_elems {
                                elements.push(RescaleRenderElement::from_element(
                                    AtlasRenderElement::Window(e),
                                    origin,
                                    rescale,
                                ));
                            }
                        }
                    }

                    // Wallpaper backdrop (bottom-most): the Background layer
                    // full-size, so empty planes + gaps + behind windows show
                    // the wallpaper instead of the clear colour.
                    elements.extend(crate::render::overview_backdrop(renderer, &output, scale));

                    if let Err(err) = damage_tracker.render_output(
                        renderer,
                        &mut framebuffer,
                        0,
                        &elements,
                        [0.05, 0.05, 0.07, 1.0],
                    ) {
                        tracing::warn!("winit render_output failed, skipping frame: {err}");
                        return;
                    }
                }

                if let Err(err) =
                    state.backend.as_mut().unwrap().winit_mut().submit(Some(&[damage]))
                {
                    tracing::warn!("winit submit failed, skipping frame: {err}");
                    return;
                }

                // ext-session-lock ack: the buffer just submitted was rendered
                // while locked, so only locked content (blank or lock surface)
                // is visible. Winit has no true presentation feedback; a
                // successful submit is the closest signal (dev backend only).
                if state.locked
                    && crate::handlers::session_lock::note_locked_frame(
                        &mut state.pending_lock_ack,
                        &output.name(),
                    )
                {
                    state.trace.log("session locked (all outputs presented)");
                }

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

                // XWayland override-redirect menus/tooltips: not in the Space
                // (issue #20), so they need frame callbacks here or a menu that
                // throttles on them would stall after its first frame.
                for window in &state.x11_unmanaged {
                    window.send_frame(
                        &output,
                        state.start_time.elapsed(),
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    );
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

                // Animation driver: drop finished glides; if anything is still
                // animating, ask for the next frame (winit coalesces). Stops
                // self-scheduling when the glide ends → back to on-demand idle.
                state.advance_animations(now);
                if state.is_animating(now) {
                    state.schedule_render();
                }

                // No unconditional re-request: rendering is commit-driven now
                // (#23). The next frame comes from `schedule_render` (→
                // request_redraw), driven by a client commit, input, layout
                // change, etc. WinitEvent::Redraw still fires on host-driven
                // resize/expose and renders then.
            }
            WinitEvent::CloseRequested => {
                state.shutdown();
            }
        };
    })?;

    // Paint the first frame (clear color) before any client commits — without
    // the old self-perpetuating redraw loop, nothing else would until the
    // first scheduled render.
    state.schedule_render();

    Ok(())
}
