use std::time::Duration;

use smithay::{
    backend::{
        egl::EGLDevice,
        renderer::{
            damage::OutputDamageTracker,
            element::{
                render_elements, solid::SolidColorRenderElement,
                surface::WaylandSurfaceRenderElement, utils::RescaleRenderElement, Kind,
            },
            gles::GlesRenderer,
            ImportAll, ImportDma,
        },
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::{Logical, Physical, Point, Rectangle, Transform},
    wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState},
};

use crate::{AtlasState, CalloopData};

// One enum so the space's window/popup elements and our solid-color tab
// strips share a render-element type — the same composition smithay's
// `space::render_output` builds internally (custom + space elements).
// The window variant is `WaylandSurfaceRenderElement` (not
// `SpaceRenderElements`) because we collect windows through
// `Space::render_elements_for_region`, which returns the windows'
// surface elements directly.
render_elements! {
    pub AtlasRenderElement<R> where R: ImportAll;
    Window = WaylandSurfaceRenderElement<R>,
    Solid = SolidColorRenderElement,
}

/// Every element wrapped for zoom: `RescaleRenderElement` scales
/// geometry and damage around the output origin; at factor 1.0 the
/// integer math is exact, so it's the identity.
type ZoomedElement = RescaleRenderElement<AtlasRenderElement<GlesRenderer>>;

pub fn init_winit(
    event_loop: &mut EventLoop<CalloopData>,
    data: &mut CalloopData,
) -> Result<(), Box<dyn std::error::Error>> {
    let display_handle = &mut data.display_handle;
    let state = &mut data.state;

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
    state.output = Some(output.clone());
    state.set_viewport_size_all(atlas_layout::Size {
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
            let feedback = DmabufFeedbackBuilder::new(node.dev_id(), formats)
                .build()
                .unwrap();
            dmabuf_state.create_global_with_default_feedback::<AtlasState>(display_handle, &feedback)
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

    state.backend = Some(backend);

    let mut damage_tracker = OutputDamageTracker::from_output(&output);

    std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);

    event_loop.handle().insert_source(winit, move |event, _, data| {
        let display = &mut data.display_handle;
        let state = &mut data.state;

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
                state.set_viewport_size_all(atlas_layout::Size {
                    w: size.w,
                    h: size.h,
                });
                state.sync_layout();
            }
            WinitEvent::Input(event) => state.process_input_event(event),
            // The host delivers key releases to whichever window is focused,
            // so any key still down when we lose focus would stay stuck in
            // our xkb state. Release everything on focus-out.
            WinitEvent::Focus(false) => state.release_all_keys(),
            WinitEvent::Redraw => {
                // Read the active plane's view (viewport + zoom) up front:
                // active_layout() borrows all of state, so it can't run
                // while `backend` (also off state) is mutably borrowed.
                let vp = state.active_layout().viewport();
                let zoom = state.active_layout().zoom() as f64;

                let backend = state.backend.as_mut().unwrap();
                let size = backend.window_size();
                let damage = Rectangle::from_size(size);

                // Custom elements draw above every space element — a
                // fullscreen surface must not have tab strips bleeding
                // over it.
                let strips: Vec<SolidColorRenderElement> = if state.fullscreen.is_some() {
                    Vec::new()
                } else {
                    state
                        .tab_strips
                        .iter()
                        .map(|(pos, buffer)| {
                            SolidColorRenderElement::from_buffer(
                                buffer,
                                Point::<i32, Physical>::from((pos.x - vp.x, pos.y - vp.y)),
                                1.0,
                                1.0,
                                Kind::Unspecified,
                            )
                        })
                        .collect()
                };

                {
                    let origin = Point::<i32, Physical>::from((0, 0));
                    let (renderer, mut framebuffer) = backend.bind().unwrap();
                    // Collect window elements for the ZOOM-EXPANDED visible
                    // region, not via `space_render_elements`: that helper
                    // culls to `output_geometry` — the unzoomed 1:1 viewport
                    // rect — so at zoom < 1 every window outside it would be
                    // dropped before `RescaleRenderElement` could scale it
                    // into view (strips would float over missing windows).
                    //
                    // Coordinate contract: windows are mapped at PLANE
                    // coords and the output sits at the viewport top-left,
                    // so `region.loc = vp` and the returned element
                    // locations are `plane - vp` — viewport-relative, the
                    // same origin the strips use (`pos - vp`) and the same
                    // origin the old output-culled path produced. Both then
                    // rescale around (0, 0) = the viewport top-left. At
                    // zoom 1.0 the region equals the old output rect.
                    let region: Rectangle<i32, Logical> = Rectangle::new(
                        (vp.x, vp.y).into(),
                        (
                            (size.w as f64 / zoom).ceil() as i32,
                            (size.h as f64 / zoom).ceil() as i32,
                        )
                            .into(),
                    );
                    let space_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                        state.space.render_elements_for_region(renderer, &region, 1.0, 1.0);
                    // The damage tracker takes elements front-to-back
                    // (first = topmost). Strips go first so they draw
                    // above windows — the same order render_output used
                    // (custom elements prepended to space elements).
                    let mut elements: Vec<ZoomedElement> =
                        Vec::with_capacity(strips.len() + space_elems.len());
                    elements.extend(strips.into_iter().map(|strip| {
                        RescaleRenderElement::from_element(
                            AtlasRenderElement::Solid(strip),
                            origin,
                            zoom,
                        )
                    }));
                    elements.extend(space_elems.into_iter().map(|elem| {
                        RescaleRenderElement::from_element(
                            AtlasRenderElement::Window(elem),
                            origin,
                            zoom,
                        )
                    }));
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
                }
                backend.submit(Some(&[damage])).unwrap();

                state.space.elements().for_each(|window| {
                    window.send_frame(
                        &output,
                        state.start_time.elapsed(),
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    )
                });

                state.space.refresh();
                state.popups.cleanup();
                let _ = display.flush_clients();

                // Ask for redraw to schedule new frame.
                state
                    .backend
                    .as_mut()
                    .unwrap()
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
