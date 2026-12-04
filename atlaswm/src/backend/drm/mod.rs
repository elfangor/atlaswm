//! DRM/KMS backend — atlaswm as a standalone session driving the GPU.
//! Modeled on Smithay 0.7's anvil `udev.rs`, heavily simplified for a
//! single GPU and a single `GlesRenderer`.
//!
//! M5 Phase 1+2 Part B scope so far:
//! - **Task 4**: open the real libseat session, find the primary GPU via
//!   udev, open the DRM device + GBM + EGL + `GlesRenderer`.
//! - **Task 5** (this pass): modeset each connected connector into an
//!   `Output` + per-crtc `DrmCompositor`, render the active plane's tiling
//!   (shared `output_elements` helper, same as winit), queue frames, and
//!   drive the render loop off vblank. All outputs show the active plane
//!   at the same origin (per-output plane attachment + positioning is
//!   Phase 3). A terminal is spawned (`WAYLAND_DISPLAY` exported) so the
//!   hardware gate shows live client pixels — there is NO input yet
//!   (Task 6) and no VT switching (Task 7).
//!
//! Deferred (not in Task 5): graceful render-error handling / unwrap
//! removal, the dmabuf global / backend-neutral import (clients use shm),
//! the overview render under DRM, multi-output plane attachment, VT
//! handling, and hotplug beyond the initial scan.
//!
//! Hardware gate (do the monitors light up) is the user's to run on a
//! TTY; this file is structurally modeled on anvil v0.7.0's `udev.rs` and
//! compiles, but has NOT been exercised against real hardware.
use std::collections::HashMap;
use std::path::Path;

mod gpu_health;
mod mode;
use mode::pick_mode;
mod render_state;
mod scanout;
pub(crate) use gpu_health::GpuHealth;
pub(crate) use scanout::FullscreenDiag;

use smithay::backend::input::InputEvent;
use smithay::backend::{
    allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
    drm::{
        compositor::{DrmCompositor, FrameFlags, PrimaryPlaneElement},
        exporter::gbm::{GbmFramebufferExporter, NodeFilter},
        DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, DrmSurface, VrrSupport,
    },
    egl::{EGLContext, EGLDevice, EGLDisplay},
    libinput::{LibinputInputBackend, LibinputSessionInterface},
    renderer::{
        element::{
            memory::MemoryRenderBufferRenderElement,
            solid::{SolidColorBuffer, SolidColorRenderElement},
            surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
            utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            AsRenderElements, Kind,
        },
        gles::GlesRenderer,
        sync::SyncPoint,
        ImportDma,
    },
    session::{libseat::LibSeatSession, Event as SessionEvent, Session},
    udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent},
};
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::output::{Mode as WlMode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::input::{
    AccelProfile as LibinputAccelProfile, ClickMethod as LibinputClickMethod, Device,
    DeviceCapability, Led, Libinput,
};
use smithay::reexports::{
    calloop::{
        ping::{make_ping, Ping},
        timer::{TimeoutAction, Timer},
        EventLoop, LoopHandle,
    },
    drm::control::{connector, crtc, Device as _},
    rustix::fs::OFlags,
};
use smithay::utils::DeviceFd;
use smithay::wayland::compositor::with_states;
use smithay::wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState};
use smithay::wayland::drm_syncobj::{supports_syncobj_eventfd, DrmSyncobjState};

use crate::render::{
    fullscreen_elements, output_elements, AtlasRenderElement, LayerElement, ZoomedElement,
};
use crate::state::OutputId;
use crate::AtlasState;
use render_state::{PostPresent, RenderState};
use scanout::ScanoutState;

/// The concrete `DrmCompositor` for this backend: GBM allocator + GBM
/// framebuffer exporter, no per-frame user-data (`()` — presentation
/// feedback is deferred; v1 just queues `()`), single GPU. Mirrors
/// anvil's `GbmDrmCompositor` alias, minus the multi-GPU `DrmOutput`
/// wrapper (we drive `DrmCompositor` directly per crtc).
pub type AtlasDrmCompositor =
    DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

/// A clear color obvious enough that a working modeset shows SOMETHING
/// even with no windows mapped (a dark slate, distinct from a black/blank
/// screen so the hardware gate is unambiguous).
const CLEAR_COLOR: [f32; 4] = [0.1, 0.1, 0.12, 1.0];

/// How long rendering may fail continuously (no successful present anywhere)
/// before atlaswm concludes the GPU is unrecoverable and exits to greetd. Long
/// enough to ride out a transient (mode-set / hotplug / VT round-trip), short
/// enough that a real wedge ends the opaque freeze fast.
const GPU_GIVE_UP: std::time::Duration = std::time::Duration::from_secs(5);

/// The DRM session backend state. Single GPU, single renderer — no
/// `GpuManager`/multi-GPU (anvil's complexity is deferred; see the
/// module docs). `dmabuf`/lease/syncobj state is deferred to later tasks.
pub struct DrmBackend {
    pub session: LibSeatSession,
    pub primary_gpu: DrmNode,
    pub devices: HashMap<DrmNode, DeviceData>,
    /// The libinput context for this session. Kept here so it outlives the
    /// calloop event source (which holds a clone) and so Task 7 can call
    /// `suspend()`/`resume()` on VT switch.
    pub libinput: Libinput,
    /// Wake-the-loop primitive that drives `schedule_render`. A
    /// `Timer::immediate()` inserted from inside a callback is NOT serviced on
    /// an otherwise-idle loop (only an fd wake — libinput — flushes it), which
    /// froze the desktop at startup / left a new window invisible until the
    /// mouse moved. A `Ping` is an fd source, so `ping()` reliably wakes
    /// `poll()` from anywhere; its source drains `pending_renders`.
    pub render_ping: Ping,
    /// crtcs that `schedule_render` armed (the `Idle -> Queued` edge) and the
    /// ping source will render. Replaces the per-call immediate `Timer`.
    pub pending_renders: Vec<(DrmNode, crtc::Handle)>,
    /// Keyboard libinput devices, tracked on DeviceAdded/Removed so the LED
    /// state (Num/Caps/Scroll Lock) can be pushed to them via `led_update` when
    /// smithay's `led_state_changed` fires. A real session owns the physical
    /// keyboard, so the compositor (not the host) must drive its LEDs.
    pub keyboards: Vec<Device>,
    /// Pointer libinput devices + their mouse/touchpad classification,
    /// tracked on DeviceAdded/Removed so a live config reload can re-apply
    /// the `input { mouse {} touchpad {} }` accel settings (a libinput
    /// context cannot enumerate its devices after the fact).
    pub pointers: Vec<(Device, PointerKind)>,
}

/// Per-DRM-device resources. `surfaces` holds one `DrmCompositor` per
/// lit-up crtc (built by `connector_connected` in Task 5).
///
/// NOTE: anvil keeps a `smithay_drm_extras::drm_scanner::DrmScanner`
/// here to track connector connect/disconnect across hotplug. That crate
/// is published only as an old `0.1.0` that pins an incompatible smithay,
/// so it is NOT used; we assign crtcs to connected connectors via the raw
/// `drm-control` API instead (see `assign_crtcs`). Full hotplug
/// connect/disconnect tracking (a vendored ~150-line `DrmScanner` or
/// direct tracking) is deferred beyond the initial scan.
pub struct DeviceData {
    pub drm: DrmDevice,
    pub gbm: GbmDevice<DrmDeviceFd>,
    pub renderer: GlesRenderer,
    pub gbm_allocator: GbmAllocator<DrmDeviceFd>,
    /// One `DrmCompositor` per active crtc (= per lit-up connector).
    pub surfaces: HashMap<crtc::Handle, SurfaceData>,
    /// calloop token for the DRM device event source, removed by the
    /// `UdevEvent::Removed` handler so the source doesn't leak (BUG-09).
    pub drm_token: smithay::reexports::calloop::RegistrationToken,
}

/// Per-crtc render state: the `DrmCompositor` that owns the swapchain +
/// scanout for this connector, and which `state.outputs` entry it drives.
/// All surfaces currently show the active plane (per-output plane
/// attachment is Phase 3); `output_id` is the stable `OutputId` of the
/// `AtlasState.outputs` camera whose `viewport` (pan/zoom) + `output`
/// (mode/geometry) this surface renders.
pub struct SurfaceData {
    pub compositor: AtlasDrmCompositor,
    /// `OutputId` of the `AtlasState.outputs` camera this surface drives.
    pub output_id: OutputId,
    /// Commit-driven render scheduling for this crtc (replaces the old idle
    /// poll). Starts `Idle`; the first frame is armed by the `sync_layout`
    /// in `connector_connected` (which calls `schedule_render`).
    pub render_state: RenderState,
    /// Last frame's scanout summary, for transition-only trace logging (so a
    /// steady-state 60 Hz stream stays quiet). `None` until the first frame.
    pub(crate) last_scanout: Option<ScanoutState>,
    /// The frame queued for scan-out was rendered while `state.locked` — its
    /// vblank confirms a locked frame reached the glass (ext-session-lock ack,
    /// see `state.pending_lock_ack`). Set at queue time, consumed at vblank,
    /// so a pre-lock frame's vblank can never count.
    pub(crate) lock_frame_queued: bool,
    /// The driver said this connector can't do VRR (or refused a toggle):
    /// stop asking every frame. Reset only by relighting the connector.
    pub(crate) vrr_unsupported: bool,
}

/// Errors that can abort opening a single DRM device. Logged and skipped
/// (the primary-GPU open is the only one that must succeed in Task 4).
#[derive(Debug)]
enum DeviceAddError {
    DeviceOpen(smithay::backend::session::libseat::Error),
    DrmDevice(smithay::backend::drm::DrmError),
    GbmDevice(std::io::Error),
    Egl(smithay::backend::egl::Error),
    Renderer(smithay::backend::renderer::gles::GlesError),
    InsertSource(String),
}

impl std::fmt::Display for DeviceAddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DeviceOpen(e) => write!(f, "failed to open device via libseat: {e}"),
            Self::DrmDevice(e) => write!(f, "failed to initialize DRM device: {e}"),
            Self::GbmDevice(e) => write!(f, "failed to initialize GBM device: {e}"),
            Self::Egl(e) => write!(f, "failed to set up EGL: {e}"),
            Self::Renderer(e) => write!(f, "failed to create the GLES renderer: {e}"),
            Self::InsertSource(e) => write!(f, "failed to insert the DRM event source: {e}"),
        }
    }
}

impl std::error::Error for DeviceAddError {}

/// Entry point for the DRM session backend (selected from a TTY / with
/// `--session`). Opens the session, finds the primary GPU, wires the
/// udev + session event sources, and opens the primary device so its
/// connectors are scanned + logged immediately.
pub fn init_drm(
    event_loop: &mut EventLoop<'static, AtlasState>,
    data: &mut AtlasState,
) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("DRM backend: starting libseat session");

    // 1. Open the real session via libseat. The notifier delivers
    //    pause/activate (VT switch) events — Task 7 fills the handler in;
    //    for now we only log.
    let (session, notifier) = LibSeatSession::new()
        .map_err(|e| format!("could not initialize a libseat session: {e}"))?;

    let handle = event_loop.handle();

    handle
        .insert_source(notifier, |event, _, data: &mut AtlasState| match event {
            SessionEvent::PauseSession => {
                // VT switch AWAY: stop touching the GPU + input devices.
                // logind revokes the device fds for the inactive session, so
                // suspend libinput and mark each DRM device inactive (master
                // is also dropped when the session is privileged).
                tracing::info!("DRM session: paused (VT switch away)");
                if let Some(crate::backend::Backend::Drm(backend)) = data.backend.as_mut() {
                    backend.libinput.suspend();
                    for device in backend.devices.values_mut() {
                        device.drm.pause();
                    }
                }
                // Stop the GPU-hang watchdog from counting render failures while
                // the session is paused: a render attempted on a paused device
                // fails with "device paused", which is expected, not a wedge.
                // Without this, sitting on another VT for >5s while anything
                // drives renders trips the watchdog and exits to the login
                // manager. Cleared again by `reset()` on ActivateSession.
                data.gpu_health.pause();
            }
            SessionEvent::ActivateSession => {
                // VT switch BACK: resume input, reactivate each DRM device
                // (re-acquire master + mark active), reset every compositor's
                // crtc state (recommended after a VT switch — forces the next
                // render_frame to actually draw), then kick a redraw of every
                // surface to restart the vblank loop.
                tracing::info!("DRM session: activated (VT switch back)");
                if let Some(crate::backend::Backend::Drm(backend)) = data.backend.as_mut() {
                    if backend.libinput.resume().is_err() {
                        tracing::error!("failed to resume libinput after VT switch");
                    }
                    for (node, device) in backend.devices.iter_mut() {
                        if let Err(err) = device.drm.activate(false) {
                            tracing::warn!(?node, "drm activate failed after VT switch: {err}");
                        }
                        for (crtc, surface) in device.surfaces.iter_mut() {
                            if let Err(err) = surface.compositor.reset_state() {
                                tracing::warn!(
                                    ?node,
                                    ?crtc,
                                    "compositor reset_state failed after VT switch: {err}"
                                );
                            }
                            // Clean slate after the reset; `schedule_render`
                            // below re-arms a fresh render for every surface.
                            surface.render_state = RenderState::Idle;
                        }
                    }
                }
                // The `&mut backend` borrow above has ended; forget any
                // failure streak that accrued while the device was paused, then
                // reschedule every surface (restarts the render loop).
                data.gpu_health.reset();
                data.schedule_render();
            }
        })
        .map_err(|e| format!("failed to insert the session notifier source: {e}"))?;

    // 2. Resolve the primary GPU. Prefer the udev primary; fall back to
    //    the first enumerated GPU. Anvil normalizes to the render node;
    //    here a single GlesRenderer is opened directly on whatever node
    //    we pick, so the bare path is enough.
    let seat = session.seat();
    let primary_path = primary_gpu(&seat)
        .map_err(|e| format!("failed to query the primary GPU: {e}"))?
        .or_else(|| all_gpus(&seat).ok().and_then(|gpus| gpus.into_iter().next()))
        .ok_or("no GPU found for this seat")?;
    let primary_gpu = DrmNode::from_path(&primary_path)
        .map_err(|e| format!("primary GPU path {primary_path:?} is not a DRM node: {e}"))?;
    tracing::info!(?primary_path, ?primary_gpu, "DRM backend: primary GPU resolved");

    // 3. The udev backend watches for device hotplug. On Added we open
    //    the device; Changed/Removed are stubbed (Tasks 5+).
    let udev_backend = UdevBackend::new(&seat)
        .map_err(|e| format!("failed to initialize the udev backend: {e}"))?;

    // Snapshot the device list before moving the udev backend into the
    // loop, so we can open the primary immediately.
    let primary_device = udev_backend
        .device_list()
        .find(|(device_id, _)| DrmNode::from_dev_id(*device_id).ok() == Some(primary_gpu))
        .map(|(id, path)| (id, path.to_path_buf()));

    let loop_handle = handle.clone();
    handle
        .insert_source(udev_backend, move |event, _, data: &mut AtlasState| {
            match event {
                UdevEvent::Added { device_id, path } => {
                    let node = match DrmNode::from_dev_id(device_id) {
                        Ok(node) => node,
                        Err(err) => {
                            tracing::error!("ignoring udev device {device_id}: {err}");
                            return;
                        }
                    };
                    // Open the device (short `&mut backend` borrow), then run
                    // the modeset against the whole `&mut state`.
                    let opened = match data.backend.as_mut() {
                        Some(crate::backend::Backend::Drm(drm)) => {
                            device_added(drm, node, &path, &loop_handle)
                        }
                        _ => return,
                    };
                    match opened {
                        Ok(()) => {
                            scan_connectors(data, node);
                            // If the PRIMARY GPU only just arrived (it wasn't in
                            // udev's initial device_list, so init_drm's one-shot
                            // global creation was skipped), create the dmabuf +
                            // explicit-sync globals now that its renderer is up —
                            // otherwise they'd never appear and hardware-accel
                            // clients + screen-sharing would stay broken all
                            // session (BUG-18). Both are idempotent, so this is a
                            // no-op on the normal cold-plug path; the is-primary
                            // gate avoids a spurious "no primary yet" warn when a
                            // secondary GPU arrives before the primary.
                            let is_primary = matches!(
                                data.backend.as_ref(),
                                Some(crate::backend::Backend::Drm(b)) if b.primary_gpu == node
                            );
                            if is_primary {
                                create_drm_dmabuf_global(data);
                                create_drm_syncobj_global(data);
                            }
                        }
                        Err(err) => tracing::error!("skipping DRM device {device_id}: {err}"),
                    }
                }
                UdevEvent::Changed { device_id } => match DrmNode::from_dev_id(device_id) {
                    Ok(node) => hotplug_rescan(data, node),
                    Err(err) => tracing::error!("ignoring udev change {device_id}: {err}"),
                },
                UdevEvent::Removed { device_id } => {
                    let Ok(node) = DrmNode::from_dev_id(device_id) else { return };
                    // Tear down every camera on this device, then drop it.
                    let victims: Vec<(OutputId, crtc::Handle)> = if let Some(
                        crate::backend::Backend::Drm(backend),
                    ) = data.backend.as_ref()
                    {
                        backend
                            .devices
                            .get(&node)
                            .map(|d| d.surfaces.iter().map(|(c, s)| (s.output_id, *c)).collect())
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    for (id, crtc) in victims {
                        teardown_camera(data, node, crtc, id);
                    }
                    // Drop the device and capture its DrmDevice-notifier token
                    // (the `map` ends the `backend` borrow so `loop_handle` is
                    // free below). The notifier keeps its own Arc on the device
                    // fd, so dropping DeviceData does NOT close it — the calloop
                    // source must be removed explicitly or it stays registered
                    // and polling forever across GPU add/remove cycles (BUG-09).
                    let removed_token = if let Some(crate::backend::Backend::Drm(backend)) =
                        data.backend.as_mut()
                    {
                        backend.devices.remove(&node).map(|d| d.drm_token)
                    } else {
                        None
                    };
                    if let Some(token) = removed_token {
                        data.loop_handle.remove(token);
                    }
                }
            }
        })
        .map_err(|e| format!("failed to insert the udev backend source: {e}"))?;

    // 4. Open libinput with a udev seat so all input devices on this seat
    //    are enumerated automatically. `LibinputSessionInterface` wraps the
    //    libseat session so libinput can open/close device fds via the same
    //    privileged seat (no root required). The context is cloned into the
    //    calloop source; we keep the original in `DrmBackend` so Task 7 can
    //    call `suspend()`/`resume()` on VT switch.
    let mut libinput_context =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput_context
        .udev_assign_seat(&session.seat())
        .map_err(|_| "failed to assign libinput udev seat")?;
    let libinput_backend = LibinputInputBackend::new(libinput_context.clone());
    handle
        .insert_source(libinput_backend, move |event, _, data: &mut AtlasState| {
            track_input_device(data, &event);
            data.process_input_event(event);
        })
        .map_err(|e| format!("failed to insert the libinput event source: {e}"))?;
    tracing::info!("DRM backend: libinput wired (seat {})", session.seat());

    // 4b. The render wake-up: a `Ping` whose source renders every crtc that
    //     `schedule_render` armed. This replaces driving each render off a
    //     fresh `Timer::immediate()`, which does not fire on an idle loop.
    let (render_ping, render_ping_source) =
        make_ping().map_err(|e| format!("failed to create the render ping: {e}"))?;
    handle
        .insert_source(render_ping_source, |_, _, state| {
            drain_pending_renders(state);
        })
        .map_err(|e| format!("failed to insert the render ping source: {e}"))?;

    // 5. Stash the (empty) backend into the state FIRST, so connector
    //    bring-up (which needs `&mut AtlasState`) can reach it, then open
    //    the primary device + modeset its connectors immediately.
    data.backend = Some(crate::backend::Backend::Drm(DrmBackend {
        session,
        primary_gpu,
        devices: HashMap::new(),
        libinput: libinput_context,
        render_ping,
        pending_renders: Vec::new(),
        keyboards: Vec::new(),
        pointers: Vec::new(),
    }));
    // Load the cursor sprite once, at scale 1 (no output — hence no scale —
    // is known yet at this point in startup; no renderer needed either, the
    // texture is imported lazily on first render). winit leaves this None
    // (the host draws the cursor); the DRM backend must rasterize its own.
    // The render path (below) reloads this at the active output's scale the
    // first time it draws a Named cursor there, so a scale != 1 output gets
    // a crisp sprite well before the first frame is visible.
    data.cursor = Some(crate::cursor::load_cursor(1));

    if let Some((device_id, path)) = primary_device {
        match DrmNode::from_dev_id(device_id) {
            Ok(node) => {
                let opened = match data.backend.as_mut() {
                    Some(crate::backend::Backend::Drm(drm)) => {
                        device_added(drm, node, &path, &handle)
                    }
                    _ => unreachable!("backend was just set to Drm"),
                };
                match opened {
                    Ok(()) => scan_connectors(data, node),
                    Err(err) => {
                        // The primary GPU failing to open is fatal for a real
                        // session: without it there are no outputs, so the
                        // compositor would run headless while children connect
                        // to a black/unusable session. Fail loudly so the
                        // launcher/display-manager reports it instead of
                        // dropping the user into a broken session (stderr is
                        // captured to session.log under `--session`).
                        return Err(format!(
                            "failed to open the primary DRM device {path:?}: {err}"
                        )
                        .into());
                    }
                }
            }
            Err(err) => {
                tracing::error!("primary device {device_id} is not a DRM node: {err}");
            }
        }
    } else {
        tracing::warn!(
            ?primary_gpu,
            "primary GPU not present in the udev device list; waiting for a hotplug Added event"
        );
    }

    // Export the wayland socket so children (the terminal spawned by main
    // after this returns) connect to us; winit does the same. There is no
    // input yet (Task 6) — the spawned terminal is purely to prove the
    // modeset shows live client pixels.
    std::env::set_var("WAYLAND_DISPLAY", &data.socket_name);

    // Advertise linux-dmabuf now that the primary renderer is up (#8). Without
    // this the DRM session never exposed `zwp_linux_dmabuf_v1`, so Mesa clients
    // fell back to slow software paths AND xdg-desktop-portal-wlr refused to
    // start (it needs BOTH wlr-screencopy AND linux-dmabuf), breaking
    // screen-sharing. winit already did this; the DRM backend never had.
    create_drm_dmabuf_global(data);
    // …and explicit sync (linux-drm-syncobj-v1) — its REQUIRED companion on
    // NVIDIA. nvidia's egl-wayland reads its device from linux-dmabuf and then
    // uses the dmabuf + explicit-sync path; advertising dmabuf WITHOUT this made
    // nvidia client EGL init fail (EGL_BAD_ALLOC), so kitty wouldn't spawn.
    create_drm_syncobj_global(data);

    tracing::info!("DRM backend: session up, connectors modeset — first frames queued");
    Ok(())
}

/// Create the `wp_linux_drm_syncobj_manager_v1` (explicit-sync) global from the
/// primary DRM device, the required companion to the linux-dmabuf global on
/// NVIDIA (see `create_drm_dmabuf_global` + `AtlasState::syncobj_state`). Only
/// created when the device supports syncobj eventfd (the smithay-documented
/// precondition); otherwise skipped (logged) — without it nvidia dmabuf clients
/// can fail EGL init. Idempotent.
fn create_drm_syncobj_global(state: &mut AtlasState) {
    if state.syncobj_state.is_some() {
        return;
    }
    // The import device is the primary GPU's DRM fd. Clone it out, then drop the
    // `&state` borrow before mutating `state.syncobj_state`.
    let import_device = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else {
            return;
        };
        let Some(device) = backend.devices.get(&backend.primary_gpu) else {
            tracing::warn!("no primary device; skipping the explicit-sync global");
            return;
        };
        device.drm.device_fd().clone()
    };
    if !supports_syncobj_eventfd(&import_device) {
        tracing::warn!(
            "DRM device lacks syncobj eventfd support; skipping explicit-sync \
             (NVIDIA dmabuf clients may fail EGL init)"
        );
        return;
    }
    let dh = state.display_handle.clone();
    state.syncobj_state = Some(DrmSyncobjState::new::<AtlasState>(&dh, import_device));
    tracing::info!("DRM backend: explicit-sync (linux-drm-syncobj-v1) global created");
}

/// Create the `zwp_linux_dmabuf_v1` global from the primary GPU's renderer (#8),
/// mirroring `winit.rs`: v4 with default feedback when the render node is known
/// (lets Mesa clients pick the right GPU), v3 otherwise. Additive — clients that
/// don't use dmabuf are unaffected, and a per-buffer import failure still falls
/// back to shm (see `dmabuf_imported`). Best-effort: if the primary renderer is
/// not up yet (e.g. the primary GPU arrives via a later hotplug) the global is
/// skipped and dmabuf clients / screen-sharing won't work until then.
fn create_drm_dmabuf_global(state: &mut AtlasState) {
    if state.dmabuf_state.is_some() {
        return; // already created (idempotent)
    }
    // Pull the render node + supported formats out of the primary renderer, then
    // drop the `&state` borrow before mutating `state.dmabuf_state` below.
    let (render_node, formats) = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else {
            return;
        };
        let Some(device) = backend.devices.get(&backend.primary_gpu) else {
            tracing::warn!(
                "no primary renderer yet; skipping the linux-dmabuf global \
                 (dmabuf clients + screen-sharing won't work until the primary GPU is up)"
            );
            return;
        };
        let renderer = &device.renderer;
        let render_node = EGLDevice::device_for_display(renderer.egl_context().display())
            .and_then(|d| d.try_get_render_node());
        (render_node, renderer.dmabuf_formats())
    };

    let dh = state.display_handle.clone();
    let mut dmabuf_state = DmabufState::new();
    let dmabuf_global = match render_node {
        Ok(Some(node)) => {
            // build() seals a tmpfile for the format table and can fail on a
            // resource-constrained host; fall back to the v3 global rather than
            // aborting the session (matches the Ok(None)/Err arms + winit).
            match DmabufFeedbackBuilder::new(node.dev_id(), formats.clone()).build() {
                Ok(feedback) => {
                    dmabuf_state.create_global_with_default_feedback::<AtlasState>(&dh, &feedback)
                }
                Err(err) => {
                    tracing::warn!(
                        ?err,
                        "dmabuf feedback build failed; creating dmabuf v3 global without feedback"
                    );
                    dmabuf_state.create_global::<AtlasState>(&dh, formats)
                }
            }
        }
        Ok(None) => {
            tracing::warn!("no render node; creating dmabuf v3 global without feedback");
            dmabuf_state.create_global::<AtlasState>(&dh, formats)
        }
        Err(err) => {
            tracing::warn!(?err, "no EGL device; creating dmabuf v3 global without feedback");
            dmabuf_state.create_global::<AtlasState>(&dh, formats)
        }
    };
    state.dmabuf_state = Some((dmabuf_state, dmabuf_global));
    tracing::info!(
        "DRM backend: linux-dmabuf global created (hardware-accelerated clients + screen-share enabled)"
    );
}

/// Open a single DRM device: session-open the fd, build the
/// `DrmDevice`/`GbmDevice`, an EGL display+context, a `GlesRenderer`, and
/// a `GbmAllocator`; then scan + LOG the connectors (via the raw
/// `drm-control` API — see the `DeviceData` note on the dropped
/// `DrmScanner`). Inserts a stub DRM event source (logs vblank/error). No
/// modeset or render — that is Task 5.
fn device_added(
    backend: &mut DrmBackend,
    node: DrmNode,
    path: &Path,
    loop_handle: &LoopHandle<'static, AtlasState>,
) -> Result<(), DeviceAddError> {
    tracing::info!(?node, ?path, "DRM backend: opening device");

    // libseat hands us a privileged, master-capable fd.
    let fd = backend
        .session
        .open(path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK)
        .map_err(DeviceAddError::DeviceOpen)?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));

    // disable_connectors=true: we take over the outputs cleanly.
    let (drm, drm_notifier) =
        DrmDevice::new(fd.clone(), true).map_err(DeviceAddError::DrmDevice)?;
    let gbm = GbmDevice::new(fd).map_err(DeviceAddError::GbmDevice)?;

    // GBM → EGL display → context → single GlesRenderer (no GpuManager).
    // SAFETY: the GBM device outlives the EGLDisplay (both live in
    // DeviceData), as smithay's EGLDisplay::new requires.
    let egl_display = unsafe { EGLDisplay::new(gbm.clone()).map_err(DeviceAddError::Egl)? };
    let egl_context = EGLContext::new(&egl_display).map_err(DeviceAddError::Egl)?;
    // SAFETY: the context is current to this thread for the renderer's
    // lifetime (single-threaded calloop session).
    let renderer = unsafe { GlesRenderer::new(egl_context).map_err(DeviceAddError::Renderer)? };

    let gbm_allocator =
        GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);

    // Insert the DRM event source. On VBlank, mark the frame submitted
    // and render the next one (render-on-vblank pacing — a Timer would add
    // throttling but the simple loop suffices for v1). On Error, log.
    let drm_token = loop_handle
        .insert_source(drm_notifier, move |event, _meta, data: &mut AtlasState| match event {
            DrmEvent::VBlank(crtc) => {
                frame_finished(data, node, crtc);
            }
            DrmEvent::Error(error) => {
                tracing::error!(?node, "DRM error: {error}");
            }
        })
        .map_err(|e| DeviceAddError::InsertSource(e.to_string()))?;

    backend.devices.insert(
        node,
        DeviceData { drm, gbm, renderer, gbm_allocator, surfaces: HashMap::new(), drm_token },
    );

    Ok(())
}

/// Map the device's connected connectors to free crtcs and bring each up
/// as an `Output` + `DrmCompositor` (see `connector_connected`). Runs
/// AFTER the device is stored in `state.backend` (it needs `&mut
/// AtlasState` to push outputs + map them into the space).
fn scan_connectors(state: &mut crate::AtlasState, node: DrmNode) {
    // Read the connector → crtc assignment from the device (immutable
    // borrow of the backend) into an owned list, then release the borrow
    // before `connector_connected` takes a fresh `&mut state`.
    let assignment: Vec<(connector::Info, crtc::Handle)> = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else {
            return;
        };
        let Some(device) = backend.devices.get(&node) else {
            return;
        };
        let occupied: Vec<crtc::Handle> = device.surfaces.keys().copied().collect();
        // Bring-up only — an enumeration error just means no connectors light
        // up this scan (nothing destructive), so log and carry on with none.
        let connected = connected_connectors(&device.drm).unwrap_or_else(|err| {
            tracing::warn!(?node, "connector scan failed: {err}");
            Vec::new()
        });
        assign_crtcs(&device.drm, &connected, &occupied)
    };

    for (connector, crtc) in assignment {
        if let Err(err) = connector_connected(state, node, connector, crtc) {
            tracing::error!(?node, ?crtc, "failed to bring up connector: {err}");
        }
    }
}

/// A connector's stable name (`DP-1`, `HDMI-A-2`, …) — the key used for
/// cameras, remembered views, and the hotplug diff.
fn connector_name(info: &connector::Info) -> String {
    format!("{}-{}", info.interface().as_str(), info.interface_id())
}

/// The device's currently-CONNECTED connectors with at least one mode — the
/// connectivity truth set. Deliberately independent of crtc availability
/// (see `hotplug_diff`).
///
/// `Err` on ANY read failure, including a single connector: an incomplete
/// enumeration must never prove disconnection — `hotplug_rescan` tears down
/// whatever is missing from this list, so treating a transient DRM ioctl
/// error as "everything unplugged" would blank live monitors. Only a
/// successfully-read non-Connected state counts as gone.
fn connected_connectors(drm: &DrmDevice) -> Result<Vec<connector::Info>, String> {
    let resources = drm
        .resource_handles()
        .map_err(|err| format!("failed to read DRM resource handles: {err}"))?;
    let mut out = Vec::new();
    for conn_handle in resources.connectors() {
        let info = drm
            .get_connector(*conn_handle, false)
            .map_err(|err| format!("failed to read connector info ({conn_handle:?}): {err}"))?;
        if info.state() == connector::State::Connected && !info.modes().is_empty() {
            out.push(info);
        }
    }
    Ok(out)
}

/// Pick a free crtc for each of the GIVEN connectors. Standard DRM dance:
/// for each connector, walk its encoders, intersect each encoder's
/// `possible_crtcs` with the device's crtc list, and take the first crtc not
/// already claimed by an earlier connector.
///
/// `occupied` seeds the claimed set with crtcs already driven by LIVE surfaces
/// so a newly-plugged, earlier-enumerated connector isn't handed a crtc that
/// `create_surface` would then reject — which left the new monitor black.
/// (BUG-05.) Callers pass only connectors that NEED a crtc (all of them at
/// device bring-up, just the new arrivals on hotplug — survivors keep the
/// crtc they are scanning out on and are never re-assigned here).
fn assign_crtcs(
    drm: &DrmDevice,
    connectors: &[connector::Info],
    occupied: &[crtc::Handle],
) -> Vec<(connector::Info, crtc::Handle)> {
    let resources = match drm.resource_handles() {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!("failed to read DRM resource handles: {err}");
            return Vec::new();
        }
    };

    let mut used: Vec<crtc::Handle> = occupied.to_vec();
    let mut out: Vec<(connector::Info, crtc::Handle)> = Vec::new();

    for info in connectors {
        // Find a free crtc reachable from one of this connector's encoders.
        let crtc = info
            .encoders()
            .iter()
            .filter_map(|enc_handle| drm.get_encoder(*enc_handle).ok())
            .flat_map(|enc| resources.filter_crtcs(enc.possible_crtcs()))
            .find(|c| !used.contains(c));

        match crtc {
            Some(crtc) => {
                used.push(crtc);
                out.push((info.clone(), crtc));
            }
            None => {
                tracing::warn!(
                    connector = %connector_name(info),
                    "no free crtc for connected connector"
                );
            }
        }
    }

    out
}

/// Bring one connected connector up: pick its preferred mode, build a
/// Smithay `Output` + global, create a `DrmSurface` and a `DrmCompositor`
/// for the crtc, push an `OutputState` (with a fresh `Viewport` sized to
/// the mode), map the output into the space, and kick off the first frame
/// (which starts the vblank render cycle).
///
/// Each output advertises its `global_pos` (laid out left-to-right) as its
/// logical position and shows its attached plane.
fn connector_connected(
    state: &mut crate::AtlasState,
    node: DrmNode,
    connector: connector::Info,
    crtc: crtc::Handle,
) -> Result<(), Box<dyn std::error::Error>> {
    let name = format!("{}-{}", connector.interface().as_str(), connector.interface_id());

    // The configured `mode=` if the connector offers it, else its preferred
    // mode (else the first listed). Same selection as the live reload path
    // (`apply_output_modes`), so startup and reload always agree.
    let preferred = pick_mode(&name, connector.modes(), None)
        .ok_or_else(|| format!("connector {name} lists no modes"))?;
    let drm_mode = pick_mode(&name, connector.modes(), state.configured_output_mode(&name))
        .unwrap_or(preferred);
    let (w, h) = drm_mode.size();
    tracing::info!(connector = %name, ?crtc, mode = %format!("{w}x{h}@{}", drm_mode.vrefresh()), "DRM: bringing up connector");

    // Physical size (mm) for the Output's PhysicalProperties.
    let (phys_w, phys_h) = connector.size().unwrap_or((0, 0));
    let output = Output::new(
        name.clone(),
        PhysicalProperties {
            size: (phys_w as i32, phys_h as i32).into(),
            subpixel: Subpixel::from(connector.subpixel()),
            make: "atlaswm".into(),
            model: name.clone(),
            serial_number: "Unknown".into(),
        },
    );
    // The output's origin in the combined screen space: an explicit config
    // position (`outputs { "<name>" x=.. y=.. }`) wins; otherwise lay it out
    // left-to-right where the others end. This is what `wl_output.geometry` /
    // `xdg-output.logical_position` advertise, so multi-output clients (grim,
    // slurp) see the monitors side-by-side instead of stacked — and it matches
    // the `global_pos` the pointer already roams (stored on OutputState below).
    let global_pos =
        state.configured_output_pos(&name).unwrap_or_else(|| (state.next_global_x(), 0).into());
    // The transform comes from the per-output config
    // (`outputs { "<name>" transform="90" }`); Normal is the native pass-
    // through. DrmCompositor (built with &output below) rotates scan-out for
    // a 90/180/270 panel.
    let transform = state.configured_output_transform(&name);
    // The scale comes from the per-output config (`outputs { "<name>" scale=N
    // }`); 1 (unset) advertises the smithay default, byte-identical to before
    // this was threaded through.
    let scale = state.configured_output_scale(&name);
    // wl_output's "preferred" flag stays the monitor's own preferred mode,
    // whatever `mode=` lights.
    output.set_preferred(WlMode::from(preferred));
    output.change_current_state(
        Some(WlMode::from(drm_mode)),
        Some(transform),
        Some(smithay::output::Scale::Integer(scale)),
        Some(global_pos),
    );
    // Create the DrmSurface + DrmCompositor for this crtc FIRST — it is the
    // fallible step, so a failure here (occupied/bad crtc, allocator, modeset)
    // leaves NOTHING registered: no wl_output global, no Space mapping, no
    // OutputState. Advertising the output only after the crtc is confirmed
    // usable avoids a phantom output that clients can bind but that never
    // renders (and, with the global leak, could not be removed). (BUG-04.)
    //
    // A configured mode the driver refuses must never leave the monitor dark,
    // because on a single-monitor machine that is a lockout. So it is retried
    // once with the preferred mode.
    let compositor = match light_crtc(state, node, crtc, connector.handle(), &output, drm_mode) {
        Ok(compositor) => compositor,
        Err(e) if drm_mode != preferred => {
            tracing::warn!(connector = %name, "configured mode failed to light ({e}); falling back to the preferred mode");
            output.change_current_state(Some(WlMode::from(preferred)), None, None, None);
            light_crtc(state, node, crtc, connector.handle(), &output, preferred)?
        }
        Err(e) => return Err(e),
    };

    // The crtc is confirmed usable — now advertise the output. Keep the
    // GlobalId so `teardown_camera` can retire the global on unplug (see
    // OutputState.global / BUG-03).
    let global = output.create_global::<crate::AtlasState>(&state.display_handle);
    // The Space mapping stays at origin here; `sync_layout` remaps the active
    // output to its viewport pan (for surface enter/leave + render culling),
    // which is a separate concern from the advertised position above.
    state.space.map_output(&output, (0, 0));

    // Register the OutputState (output-owned viewport, sized to the mode)
    // and remember its index.
    let output_idx = state.outputs.len();
    // `global_pos` was computed above (and advertised via change_current_state).
    // Startup plane (Phase 3d): a remembered view from a prior session wins
    // (restored on replug); otherwise config `outputs { "<name>" plane=N }`
    // (1-based, autocreated) or the active plane by default.
    let (attached, restored_viewport) = match state.view_for_new_camera(&name) {
        Some(v) => (v.attached, Some(v.viewport)),
        None => {
            let attached = match state.configured_output_plane(&name) {
                Some(n) => state.ensure_plane(n),
                None => state.active,
            };
            (attached, None)
        }
    };
    let id = state.next_output_id();
    state.outputs.push(crate::state::OutputState {
        output: output.clone(),
        global,
        id,
        // Placeholder size; re-derived from the TRANSFORMED logical size below
        // (a 90/270 panel is H×W) via output_size, which reads the transform
        // already set on `output` at change_current_state.
        viewport: atlas_layout::Viewport::new(atlas_layout::Size { w: 0, h: 0 }),
        usable: smithay::utils::Rectangle::from_size((0, 0).into()),
        global_pos,
        attached,
        committed_since_render: false,
    });
    // Re-derive the viewport/usable extent from the LOGICAL (transform-aware)
    // size, so a portrait monitor sizes its view to H×W.
    let logical = state.output_size(output_idx);
    let log_size = atlas_layout::Size { w: logical.w, h: logical.h };
    state.outputs[output_idx].viewport.set_size(log_size);
    // Restore pan/zoom from a remembered view (replug path). Size is always
    // re-derived from the live mode; only pan and zoom are restored.
    if let Some(v) = restored_viewport {
        let vp = &mut state.outputs[output_idx].viewport;
        // Restore zoom first, then re-center on the remembered viewport center.
        // center_on is zoom-invariant, so this restores the view correctly even
        // when the remembered zoom != 1.0 (pan-then-zoom_set would shift it).
        vp.zoom_set(v.zoom());
        vp.center_on(v.viewport_center());
    }
    state.outputs[output_idx].usable =
        smithay::utils::Rectangle::from_size((logical.w, logical.h).into());
    // The first output is the active one; its size is the layout reference.
    if output_idx == 0 {
        state.active_output = id;
        // Phase 3d: the active plane is the active output's attached plane, so
        // its configured startup plane (if any) is what shows. Keeps the
        // invariant `outputs[active_output].attached == active`.
        state.active = attached;
        state.set_reference_size_all(log_size);
    }

    // Stash the surface.
    if let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() {
        if let Some(device) = backend.devices.get_mut(&node) {
            device.surfaces.insert(
                crtc,
                SurfaceData {
                    compositor,
                    output_id: id,
                    render_state: RenderState::Idle,
                    last_scanout: None,
                    lock_frame_queued: false,
                    vrr_unsupported: false,
                },
            );
        }
    }

    // Map the active plane's windows into the space (so the first frame has
    // something to draw) and scroll the new output to focus. `sync_layout`
    // ends in `schedule_render`, which arms this new surface's first frame.
    state.sync_layout();
    state.scroll_to_focus();

    Ok(())
}

/// Create the `DrmSurface` + `DrmCompositor` that drive `crtc` → `conn` in
/// `mode`: the fallible half of `connector_connected` (allocator, planes,
/// and the driver's test commit of the mode).
///
/// The renderer's dmabuf formats drive the scan-out format intersection; the
/// allocator and gbm device are cloned out of the DeviceData (DrmCompositor
/// takes them by value). DrmCompositor::new does NOT borrow the renderer
/// mutably (only its FORMATS), so this is a short immutable backend borrow.
fn light_crtc(
    state: &mut crate::AtlasState,
    node: DrmNode,
    crtc: crtc::Handle,
    conn: connector::Handle,
    output: &Output,
    mode: smithay::reexports::drm::control::Mode,
) -> Result<AtlasDrmCompositor, Box<dyn std::error::Error>> {
    let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() else {
        return Err("DRM backend missing during connector bring-up".into());
    };
    let device = backend.devices.get_mut(&node).ok_or("device gone during connector bring-up")?;

    let drm_surface: DrmSurface = device.drm.create_surface(crtc, mode, &[conn])?;
    // Let CLIENT dmabufs be scanned out directly (fullscreen games/video on
    // the primary plane, no composite pass). `NodeFilter::All` accepts any
    // client buffer — most clients never send `SetSamplingDevice`, so their
    // dmabufs carry no node and a `Node(render)` filter would never match.
    // Safe on a single GPU; DrmCompositor still TEST-commits every plane
    // assignment and composites on rejection. Was `None` (never), which is
    // why fullscreen always composited.
    let exporter = GbmFramebufferExporter::new(device.gbm.clone(), NodeFilter::All);
    let renderer_formats = device.renderer.dmabuf_formats();
    let cursor_size = device.drm.cursor_size();

    Ok(DrmCompositor::new(
        output,
        drm_surface,
        None, // use all planes the surface reports
        device.gbm_allocator.clone(),
        exporter,
        [smithay::reexports::drm::buffer::DrmFourcc::Argb8888],
        renderer_formats,
        cursor_size,
        Some(device.gbm.clone()),
    )?)
}

/// Bring this crtc's VRR state to `want` (FUNC-11), applied by the next
/// queued frame. A no-op when it already matches, because `vrr_enabled`
/// reads the *pending* state, so calling this every frame is cheap. The
/// first time VRR is wanted, the driver is asked whether the connector
/// supports it. `NotSupported`, or a refused toggle, is logged once, and the
/// connector is left alone until it is relit. `RequiresModeset` still
/// toggles, but each switch costs a brief blank.
fn sync_vrr(surface: &mut SurfaceData, connector: &str, want: bool) {
    if surface.vrr_unsupported || surface.compositor.vrr_enabled() == want {
        return;
    }
    if want {
        let Some(conn) = surface.compositor.surface().current_connectors().into_iter().next()
        else {
            return;
        };
        match surface.compositor.vrr_supported(conn) {
            Ok(VrrSupport::Supported) => {}
            Ok(VrrSupport::RequiresModeset) => {
                tracing::info!(connector, "DRM: VRR toggles need a modeset here (brief blank)");
            }
            Ok(VrrSupport::NotSupported) => {
                tracing::warn!(
                    connector,
                    "DRM: VRR requested but the connector doesn't support it"
                );
                surface.vrr_unsupported = true;
                return;
            }
            // e.g. DeviceInactive while on another VT: not a verdict, retry later.
            Err(e) => {
                tracing::debug!(connector, "DRM: can't query VRR support yet: {e}");
                return;
            }
        }
    }
    match surface.compositor.use_vrr(want) {
        Ok(()) => tracing::info!(connector, vrr = want, "DRM: VRR"),
        Err(e) => {
            tracing::warn!(connector, vrr = want, "DRM: VRR toggle refused, leaving it alone: {e}");
            surface.vrr_unsupported = true;
        }
    }
}

/// Re-apply `outputs { "<name>" mode= }` on config reload (FUNC-01, live).
///
/// For each lit surface, the configured mode is resolved against its
/// connector's mode list with the same [`pick_mode`] bring-up uses. Only
/// when that differs from the compositor's pending mode does this call
/// `DrmCompositor::use_mode`. smithay validates and stores the mode and
/// resizes the swapchain, and the next queued frame performs the modeset.
/// The `wl_output` current mode is then re-advertised. Removing `mode=`
/// reverts to the preferred mode, the same as at startup. A refused mode
/// keeps the current one.
///
/// Returns whether any output's mode *size* changed, so the caller
/// re-derives output geometry. Does nothing outside the DRM backend.
pub(crate) fn apply_output_modes(state: &mut crate::AtlasState) -> bool {
    let wants: Vec<(crate::state::OutputId, String, Option<crate::config::OutputMode>)> = state
        .outputs
        .iter()
        .map(|o| {
            let name = o.output.name();
            let want = state.configured_output_mode(&name);
            (o.id, name, want)
        })
        .collect();
    let mut switched = Vec::new();
    let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() else {
        return false;
    };
    for device in backend.devices.values_mut() {
        let DeviceData { drm, surfaces, .. } = device;
        for surface in surfaces.values_mut() {
            let Some((_, name, want)) = wants.iter().find(|(id, ..)| *id == surface.output_id)
            else {
                continue;
            };
            let Some(conn) = surface.compositor.surface().current_connectors().into_iter().next()
            else {
                continue;
            };
            let info = match drm.get_connector(conn, false) {
                Ok(info) => info,
                Err(e) => {
                    tracing::warn!(connector = %name, "mode reload: can't read the connector: {e}");
                    continue;
                }
            };
            let Some(target) = pick_mode(name, info.modes(), *want) else {
                continue;
            };
            if target == surface.compositor.pending_mode() {
                continue;
            }
            let (w, h) = target.size();
            let mode = format!("{w}x{h}@{}", target.vrefresh());
            match surface.compositor.use_mode(target) {
                Ok(()) => {
                    tracing::info!(connector = %name, %mode, "DRM: switching mode");
                    switched.push((surface.output_id, target));
                }
                Err(e) => {
                    tracing::warn!(connector = %name, %mode, "DRM: mode refused, keeping the current one: {e}");
                }
            }
        }
    }
    let mut resized = false;
    for (id, target) in switched {
        let Some(o) = state.outputs.iter().find(|o| o.id == id) else {
            continue;
        };
        let new = WlMode::from(target);
        if o.output.current_mode().map(|m| m.size) != Some(new.size) {
            resized = true;
        }
        o.output.change_current_state(Some(new), None, None, None);
    }
    resized
}

/// Which `input {}` pointer section applies to a device. Classified once at
/// DeviceAdded. libinput doesn't label device types; the heuristic (same as
/// sway's) is that only touchpads support tap-to-click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Mouse,
    Touchpad,
}

/// The classification rule, kept pure so it's unit-testable: a pointer
/// device with a nonzero tap finger count is a touchpad.
fn pointer_kind(tap_finger_count: u32) -> PointerKind {
    if tap_finger_count > 0 {
        PointerKind::Touchpad
    } else {
        PointerKind::Mouse
    }
}

/// Push one pointer section's accel settings onto a libinput device. Every
/// call is guarded on device support — trackpoints and virtual devices
/// legitimately refuse — so an unsupported device is skipped with a debug
/// log, never an error.
pub(crate) fn apply_pointer_config(device: &mut Device, cfg: &crate::config::PointerConfig) {
    if device.config_accel_is_available() {
        if let Err(e) = device.config_accel_set_speed(cfg.accel_speed) {
            tracing::debug!("pointer {}: accel-speed rejected: {e:?}", device.name());
        }
        let profile = match cfg.accel_profile {
            crate::config::AccelProfile::Adaptive => LibinputAccelProfile::Adaptive,
            crate::config::AccelProfile::Flat => LibinputAccelProfile::Flat,
        };
        if device.config_accel_profiles().contains(&profile) {
            if let Err(e) = device.config_accel_set_profile(profile) {
                tracing::debug!("pointer {}: accel-profile rejected: {e:?}", device.name());
            }
        } else {
            tracing::debug!("pointer {}: profile {profile:?} unsupported, skipping", device.name());
        }
    } else {
        tracing::debug!("pointer {}: accel config unsupported, skipping", device.name());
    }

    // Touchpad toggles (FUNC-09). `None` leaves the device default; each one
    // is applied only where the device supports it.
    if let Some(on) = cfg.tap {
        if device.config_tap_finger_count() > 0 {
            if let Err(e) = device.config_tap_set_enabled(on) {
                tracing::debug!("pointer {}: tap rejected: {e:?}", device.name());
            }
        }
    }
    if let Some(on) = cfg.natural_scroll {
        if device.config_scroll_has_natural_scroll() {
            if let Err(e) = device.config_scroll_set_natural_scroll_enabled(on) {
                tracing::debug!("pointer {}: natural-scroll rejected: {e:?}", device.name());
            }
        }
    }
    if let Some(on) = cfg.dwt {
        if device.config_dwt_is_available() {
            if let Err(e) = device.config_dwt_set_enabled(on) {
                tracing::debug!("pointer {}: dwt rejected: {e:?}", device.name());
            }
        }
    }
    if let Some(method) = cfg.click_method {
        let method = match method {
            crate::config::ClickMethod::Clickfinger => LibinputClickMethod::Clickfinger,
            crate::config::ClickMethod::ButtonAreas => LibinputClickMethod::ButtonAreas,
        };
        if device.config_click_methods().contains(&method) {
            if let Err(e) = device.config_click_set_method(method) {
                tracing::debug!("pointer {}: click-method rejected: {e:?}", device.name());
            }
        }
    }
}

/// Track libinput devices on DeviceAdded/Removed. Keyboards are kept so the
/// LED state (Num/Caps/Scroll Lock) can be pushed to them via `led_update`
/// when smithay's `led_state_changed` fires — a real session owns the
/// physical keyboard, so the compositor (not the host) must drive its LEDs;
/// a newly-added keyboard immediately gets the current LED state so it
/// lights correctly on hotplug. Pointers are classified (mouse vs touchpad)
/// and kept so the `input { mouse {} touchpad {} }` accel settings apply on
/// add and re-apply on live config reload.
fn track_input_device(state: &mut AtlasState, event: &InputEvent<LibinputInputBackend>) {
    match event {
        InputEvent::DeviceAdded { device } => {
            // Drawing tablets (FUNC-34): advertise the tablet to clients.
            if device.has_capability(DeviceCapability::TabletTool) {
                use smithay::input::tablet::{TabletDescriptor, TabletSeatTrait};
                let dh = state.display_handle.clone();
                state.seat.tablet_seat().add_wp_tablet(&dh, &TabletDescriptor::from(device));
            }
            let leds = state.seat.get_keyboard().map(|k| led_flags(k.led_state()));
            // Copy the two pointer sections out before borrowing the backend.
            let (mouse_cfg, touchpad_cfg) = (state.config.mouse, state.config.touchpad);
            let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() else {
                return;
            };
            if device.has_capability(DeviceCapability::Keyboard) {
                let mut device = device.clone();
                if let Some(leds) = leds {
                    device.led_update(leds);
                }
                drm.keyboards.push(device);
            }
            if device.has_capability(DeviceCapability::Pointer) {
                let mut device = device.clone();
                let kind = pointer_kind(device.config_tap_finger_count());
                tracing::debug!("pointer added: {} classified as {kind:?}", device.name());
                let cfg = match kind {
                    PointerKind::Mouse => mouse_cfg,
                    PointerKind::Touchpad => touchpad_cfg,
                };
                apply_pointer_config(&mut device, &cfg);
                drm.pointers.push((device, kind));
            }
        }
        InputEvent::DeviceRemoved { device } => {
            if device.has_capability(DeviceCapability::TabletTool) {
                use smithay::input::tablet::{TabletDescriptor, TabletSeatTrait};
                let tablet_seat = state.seat.tablet_seat();
                tablet_seat.remove_tablet(&TabletDescriptor::from(device));
                if tablet_seat.count_tablets() == 0 {
                    tablet_seat.clear_tools();
                }
            }
            if let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() {
                drm.keyboards.retain(|d| d != device);
                drm.pointers.retain(|(d, _)| d != device);
            }
        }
        _ => {}
    }
}

/// Map smithay's `LedState` to the libinput `Led` bitflags (set = LED on).
pub(crate) fn led_flags(s: smithay::input::keyboard::LedState) -> Led {
    let mut leds = Led::empty();
    if s.num == Some(true) {
        leds |= Led::NUMLOCK;
    }
    if s.caps == Some(true) {
        leds |= Led::CAPSLOCK;
    }
    if s.scroll == Some(true) {
        leds |= Led::SCROLLLOCK;
    }
    leds
}

/// Ensure each crtc surface renders once for a pixel-changing event. For every
/// surface currently `Idle`, transition to `Queued`, record it in
/// `pending_renders`, and `ping()` so the loop wakes and renders it; a flip
/// already in flight just records `pending` (the next vblank re-renders).
/// Repeated calls in one loop iteration coalesce to a single render per surface
/// (the `on_schedule` edge) and a single ping (calloop coalesces pings).
///
/// The render is driven by a `Ping` (an fd source), NOT a fresh
/// `Timer::immediate()`: a timer inserted from inside a callback is not
/// serviced on an otherwise-idle loop — only an fd wake flushes it — which
/// froze the desktop until the mouse moved. See `DrmBackend::render_ping`.
///
/// Called via `AtlasState::schedule_render` from the pixel-changing choke
/// points (sync_layout / commit / input / cursor image / screencopy).
pub(crate) fn schedule_render(state: &mut AtlasState) {
    let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() else {
        return;
    };
    let mut armed = false;
    for (node, device) in drm.devices.iter_mut() {
        for (crtc, surface) in device.surfaces.iter_mut() {
            if surface.render_state.on_schedule() {
                drm.pending_renders.push((*node, *crtc));
                armed = true;
            }
        }
    }
    // Only wake the loop if something actually went `Idle -> Queued` (an empty
    // ping is harmless but pointless). The borrow of `drm` is fine here:
    // `render_ping` and `devices`/`pending_renders` are disjoint fields, and the
    // mutable iteration above has ended.
    if armed {
        drm.render_ping.ping();
    }
}

/// Like [`schedule_render`] but arms only the crtcs whose `output_id` is in
/// `outputs` — the per-output refinement so a client committing on one monitor
/// doesn't force every monitor to render. An empty slice arms nothing. Same
/// coalescing/flip-awareness as `schedule_render` (via `on_schedule`).
pub(crate) fn schedule_render_for_outputs(state: &mut AtlasState, outputs: &[OutputId]) {
    if outputs.is_empty() {
        return;
    }
    let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() else {
        return;
    };
    let mut armed = false;
    for (node, device) in drm.devices.iter_mut() {
        for (crtc, surface) in device.surfaces.iter_mut() {
            if outputs.contains(&surface.output_id) && surface.render_state.on_schedule() {
                drm.pending_renders.push((*node, *crtc));
                armed = true;
            }
        }
    }
    if armed {
        drm.render_ping.ping();
    }
}

/// The render ping's source: render every crtc that `schedule_render` armed.
/// Runs on a real loop wake (the ping is an fd), so it fires even on an
/// otherwise-idle loop. `on_schedule` already coalesced duplicates (a surface
/// is `Queued` after its first push, so a second push can't happen before this
/// drains), so no dedup is needed.
fn drain_pending_renders(state: &mut AtlasState) {
    let pending = {
        let Some(crate::backend::Backend::Drm(drm)) = state.backend.as_mut() else {
            return;
        };
        std::mem::take(&mut drm.pending_renders)
    };
    for (node, crtc) in pending {
        render_surface(state, node, crtc);
    }
}

/// VBlank handler: mark the just-presented frame submitted, then render
/// the next one (render-on-vblank). Tolerant of a missing device/surface
/// (teardown races).
fn frame_finished(state: &mut crate::AtlasState, node: DrmNode, crtc: crtc::Handle) {
    let (should_render, locked_frame_output) = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() else {
            return;
        };
        let Some(device) = backend.devices.get_mut(&node) else {
            return;
        };
        let Some(surface) = device.surfaces.get_mut(&crtc) else {
            return;
        };
        if let Err(err) = surface.compositor.frame_submitted() {
            tracing::warn!(?node, ?crtc, "frame_submitted failed: {err}");
        }
        // ext-session-lock ack: this vblank presented a frame tagged at queue
        // time as rendered-while-locked — resolve its output after the backend
        // borrow ends and drain it from the pending ack.
        let locked_frame_output = if surface.lock_frame_queued {
            surface.lock_frame_queued = false;
            Some(surface.output_id)
        } else {
            None
        };
        // Re-render only if a schedule arrived while this flip was in flight
        // (else go Idle — no unconditional render-on-vblank poll). Note: if the
        // vblank never arrives (driver stall without a VT switch) the surface
        // stays WaitingForVblank; the VT-resume path (`SessionEvent::Activate`
        // → `reset_state` → `Idle`) is the only recovery — a watchdog timeout
        // is a possible future hardening but is out of scope.
        (surface.render_state.on_vblank(), locked_frame_output)
    };
    // This vblank reached the fence of the frame it presented, so any
    // explicit-sync release waiting on that render can now fire (release timing
    // fix — see `handlers::syncobj`).
    crate::handlers::syncobj::drain_deferred_releases(state);
    if let Some(id) = locked_frame_output {
        if let Some(name) = state.output_by_id(id).map(|o| o.output.name()) {
            if crate::handlers::session_lock::note_locked_frame(&mut state.pending_lock_ack, &name)
            {
                state.trace.log("session locked (all outputs presented)");
            }
        }
    }
    if should_render {
        render_surface(state, node, crtc);
    }
}

/// Screen-space physical point (overview render helper alias).
type OvPoint = smithay::utils::Point<i32, smithay::utils::Physical>;
/// Pre-resolved global-overview render data (grid cells, per-cell cloned
/// windows + offsets, active-plane accent-frame buffers), captured before the
/// renderer borrow. `None` unless the overview is open. The per-cell window
/// offsets are `atlas_layout::Point` (LOGICAL — a delta between two logical
/// `Rect`s), converted to `OvPoint` (physical) at the render use site; the
/// accent-frame positions are already `OvPoint` (converted at construction).
type OverviewPrep = (
    Vec<crate::overview::OverviewCell>,
    Vec<Vec<(atlas_layout::Point, smithay::desktop::Window)>>,
    Vec<(OvPoint, SolidColorBuffer)>,
);

/// Render + queue one frame for a surface. Builds the active plane's
/// element list (shared `output_elements` helper, same as winit), renders
/// into the compositor's swapchain, queues it for scan-out, and sends
/// wayland frame callbacks so clients keep drawing.
///
/// The borrow is split by reaching into `state.backend` (the device +
/// renderer + surface) and `state.space`/`state.tab_strips`/`state.outputs`
/// as DISJOINT fields of `state` in one body — the same field-disjoint
/// trick the winit Redraw uses.
fn render_surface(state: &mut crate::AtlasState, node: DrmNode, crtc: crtc::Handle) {
    // Second drain trigger for explicit-sync releases (the first is vblank).
    // A frame whose `queue_frame` failed gets NO vblank, so a release gated on
    // its fence would otherwise sit deferred until some unrelated output
    // flipped. Every deferred release originates in a client commit, which
    // schedules a render — so draining here guarantees a trigger even when
    // page flips are failing (VT-switch pause). Cheap: the Vec is ~always empty.
    crate::handlers::syncobj::drain_deferred_releases(state);
    // Pull the per-output view (pan/zoom/size) up front — peek the stable
    // `output_id` from the surface, then resolve it to a Vec index each
    // frame so a hotplug-driven shift in `state.outputs` can't point this
    // surface at the wrong camera.
    let output_id = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else {
            return;
        };
        let Some(device) = backend.devices.get(&node) else {
            return;
        };
        match device.surfaces.get(&crtc) {
            Some(s) => s.output_id,
            None => return,
        }
    };
    let Some(output_idx) = state.index_of_output(output_id) else {
        return;
    };
    let Some(out_state) = state.outputs.get(output_idx) else {
        return;
    };
    let output = out_state.output.clone();
    let conn_name = output.name();
    let trace_on = state.trace.is_enabled();
    // One line per render of this connector, so a per-output render count can
    // be grepped, e.g. `grep -c "render DP-1"` vs "render HDMI-A-1" during an
    // animation. That confirms a static output isn't driven by another
    // output's glide (PERF-01) or by a client on a divergent plane (PERF-03).
    // Per-FRAME, so it is a `tracing` line, not an action-trace line (TECH-03):
    // enable with `RUST_LOG=atlaswm::render=trace`; it lands in session.log.
    tracing::trace!(target: "atlaswm::render", "render {conn_name}");
    let now = state.start_time.elapsed();
    let pan = out_state.viewport.animated_pan(now);
    let zoom = out_state.viewport.animated_zoom(now) as f64;
    // Screen-space content offset: the usable rect's origin (exclusive-zone
    // bars shift content). (0,0) with no exclusive zone.
    let usable_loc = out_state.usable.loc;
    // This output's origin in the combined screen space (Phase 3): the cursor
    // only draws here when the global pointer is over this output.
    let global_pos = out_state.global_pos;
    let attached = out_state.attached;
    // Re-map sliding windows to their eased positions before the Space is read
    // by `output_elements` below. (out_state's borrow has ended.)
    state.apply_window_anims(now);
    // Logical (transform-aware) size of this output: H×W for a 90/270 panel.
    // Replaces the raw mode size for the cursor hit-test and region extent.
    // CAUTION (Task 6): whether the region extent should be logical or physical
    // on a rotated output is confirmed on hardware — logical matches the content
    // layout space. physical = logical × scale (state.output_size is logical;
    // this backend derives the physical extent by multiplying back up).
    let logical_size = state.output_size(output_idx);
    let scale = state.output_scale(output_idx);
    let size = smithay::utils::Size::<i32, smithay::utils::Physical>::from((
        logical_size.w * scale,
        logical_size.h * scale,
    ));

    // A fullscreen window whose home plane is the one THIS output shows
    // covers the whole output via the dedicated screen-space path — regardless
    // of which output is active (so it stays fullscreen on its own monitor).
    // Cloned (Arc-cheap) before the &mut backend borrow below.
    let fs_window = state.fullscreen_for_plane(attached);

    // Session lock takes over everything: when locked, this output draws only
    // its lock surface (or black). Captured (Arc-cheap clone) before the &mut
    // backend borrow. `Some(None)` = locked but the locker hasn't covered this
    // output yet → black.
    let lock =
        if state.locked { Some(state.lock_surface_for(&output.name()).cloned()) } else { None };

    // A locked game draws its own cursor; hide the compositor sprite. Computed
    // before the &mut renderer borrow below to avoid a borrow conflict.
    let cursor_hidden = state.pointer_locked();

    // Phase 3d: the active output shows `state.active` via the Space; a
    // NON-active output whose attached plane differs renders that plane
    // DIRECTLY (its placed windows + tab strips, built here from the plane's
    // layout — owned Vecs, so no borrow is held across the &mut backend
    // borrow below). `state.planes`/`windows`/`config` are disjoint from
    // `state.outputs` (out_state) and `state.backend`. Skipped when a
    // fullscreen window owns this output (its path takes over).
    type DivergentPlane = (
        Vec<(atlas_layout::WindowId, smithay::desktop::Window, atlas_layout::Rect)>,
        Vec<(atlas_layout::Point, SolidColorBuffer)>,
    );
    let divergent: Option<DivergentPlane> = if lock.is_some()
        || fs_window.is_some()
        || attached == state.active
    {
        None
    } else {
        // Reuse the decoration `sync_layout` cached for this plane (PERF-03)
        // instead of re-running `decorate` (two layout walks + fresh
        // SolidColorBuffers) every frame. Same gaps + borders as the active
        // plane, so the monitor looks identical whether or not it's active.
        // Cloning the cached `strips` reuses their SolidColorBuffers (stable
        // Ids → no per-frame over-damage); only the Window handles are cloned
        // here (cheap Arc bumps).
        state.plane_decorations.get(&attached).map(|(placed, strips)| {
            let placements = placed
                .iter()
                .filter_map(|(id, rect)| state.window_for(*id).cloned().map(|w| (*id, w, *rect)))
                .collect();
            (placements, strips.clone())
        })
    };

    // Jump-to-window label badges for the active-plane output (normal view).
    // Rasterized here (state.font), BEFORE the &mut backend borrow, so the
    // font borrow never overlaps the renderer. Centre each labelled window via
    // the same plane->screen transform output_elements uses.
    // Labels show in the overview (badge every window across all planes, placed
    // in its grid cell) OR in normal view on the active output (visible windows,
    // placed via the plane->screen transform). Never while locked/fullscreen.
    let labels_here =
        lock.is_none() && (state.overview || (fs_window.is_none() && attached == state.active));
    let label_bufs = if let Some(mode) = state.labels.as_ref().filter(|_| labels_here) {
        let sz = state.config.label_size as u32;
        let fg = crate::render::rgba_u8(state.config.label_fg);
        let bg = crate::render::rgba_u8(state.config.label_bg);
        let placed: Vec<(char, smithay::utils::Point<i32, smithay::utils::Physical>)> = if state
            .overview
        {
            // Overview: each badge at its window's centre in the grid cell.
            // `overview_grid` is pure LOGICAL math (see its doc comment) —
            // feed it the LOGICAL output size (`logical_size`, computed
            // above), not the PHYSICAL `size` (= logical * scale); mixing
            // physical cell extents against the logical window `Rect`s
            // `plane_bbox` reads would corrupt the content-fit ratio at
            // scale != 1.
            let out_size = atlas_layout::Size { w: logical_size.w, h: logical_size.h };
            let planes: Vec<(
                crate::state::PlaneId,
                Vec<(atlas_layout::WindowId, atlas_layout::Rect)>,
            )> = state.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
            let grid = crate::overview::overview_grid(&planes, out_size);
            mode.entries
                .iter()
                .filter_map(|e| {
                    let plane = *state.window_plane.get(&e.window)?;
                    let r =
                        state.planes.iter().find(|p| p.id == plane)?.layout.rect_of(e.window)?;
                    let p = crate::overview::overview_label_pos(&grid, plane, r)?;
                    Some((e.label, crate::render::logical_to_physical((p.x, p.y), scale)))
                })
                .collect()
        } else {
            let layout = state.active_layout();
            mode.entries
                .iter()
                .filter_map(|e| {
                    let r = layout.rect_of(e.window)?;
                    let cx = r.x + r.w / 2;
                    let cy = r.y + r.h / 2;
                    let sx =
                        ((cx - pan.x) as f64 * zoom * scale as f64) as i32 + usable_loc.x * scale;
                    let sy =
                        ((cy - pan.y) as f64 * zoom * scale as f64) as i32 + usable_loc.y * scale;
                    Some((e.label, smithay::utils::Point::from((sx, sy))))
                })
                .collect()
        };
        crate::render::label_badges(&mut state.font, &placed, sz, fg, bg)
    } else {
        Vec::new()
    };
    // Config-error banner (every output) + which-key / cheatsheet panels
    // (active output only; FUNC-02/08). They ride the label layer.
    let mut label_bufs = label_bufs;
    let is_active_output = state.active_output == output_id;
    label_bufs.extend(state.overlay_badges(
        (logical_size.w, logical_size.h),
        usable_loc.y,
        scale,
        is_active_output,
    ));
    // The corner minimap (FUNC-06): solid rects, drawn under the badges.
    let minimap = state.overlay_solids((logical_size.w, logical_size.h), scale, is_active_output);

    // Resize-target highlight (active output only): owned Vec computed before
    // the &mut backend borrow. Never shown on a divergent output.
    let highlight = state.active_highlight_strips();
    let seam = state.active_seam_strips();
    // XWayland override-redirect menus/tooltips: owned (Arc) clones with their
    // plane-space geometry, captured before the &mut backend borrow. Drawn only
    // on the Space (active-plane) path below; empty without X11 menus.
    let override_redirect = state.override_redirect_windows();
    // Per-window size-scale map (3b). Empty ⇒ output_elements takes the flat-
    // batch path (byte-identical). Captured before the &mut backend borrow
    // (reads state.space/windows, disjoint from state.backend).
    let size_scales = state.window_size_scales(now);
    let open_scales = state.window_open_scales(now);

    // Frame-callback pacing: did a client shown on THIS output commit since its
    // last render? If the frame below turns out empty (no damage), a true here
    // means a callback-driven client (Firefox/swaylock) is driving frames on this
    // monitor and is owed a paced `wl_surface.frame`, so we re-arm at the refresh
    // interval instead of idling. Per-output (set by `schedule_commit_render`),
    // so a chatty client on another monitor doesn't pace this one. Read + cleared
    // here, before the backend borrow (out_state's borrow ended above).
    // `frame_duration` is the active mode's refresh period.
    let client_committed = std::mem::take(&mut state.outputs[output_idx].committed_since_render);
    // A running animation also drives frames: when its eased value has visually
    // settled but the clock hasn't expired, frames go empty — pace those at the
    // refresh interval too (via PaceRepaint), instead of the `is_animating ->
    // schedule_render` path re-arming `Timer::immediate` and spinning sub-ms.
    // Read before the backend borrow (is_animating borrows all of `state`).
    // Per-output (PERF-01): only pace THIS output if IT is animating — a pan on
    // another monitor must not pace a static one into PaceRepaint.
    let animating = state.output_is_animating(output_idx, now);
    let frame_duration = output
        .current_mode()
        .map(|m| std::time::Duration::from_secs_f64(1000.0 / (m.refresh.max(1) as f64)))
        .filter(|d| {
            *d >= std::time::Duration::from_millis(1) && *d <= std::time::Duration::from_millis(100)
        })
        .unwrap_or(std::time::Duration::from_millis(16));

    // Global overview pre-resolution. The per-cell window list reads
    // state.planes/state.windows, so capture it (cloning the Arc-backed
    // Windows — cheap) BEFORE the renderer (under state.backend) is borrowed —
    // the same ordering the winit overview render uses. `None` unless the
    // overview is open; the active plane gets a thin accent frame.
    let overview_prep: Option<OverviewPrep> = if state.overview {
        // LOGICAL output size — see the comment on the label pre-resolution
        // block above (same fix, same reasoning).
        let out_size = atlas_layout::Size { w: logical_size.w, h: logical_size.h };
        let planes: Vec<(
            crate::state::PlaneId,
            Vec<(atlas_layout::WindowId, atlas_layout::Rect)>,
        )> = state.planes.iter().map(|p| (p.id, p.layout.placements())).collect();
        let grid = crate::overview::overview_grid(&planes, out_size);
        // `loc` (window offset within the plane's content bbox) is LOGICAL —
        // `atlas_layout::Point`, not a `smithay` `Physical` point; converted
        // at each render use site below via `logical_to_physical`.
        let cell_windows: Vec<Vec<(atlas_layout::Point, smithay::desktop::Window)>> = grid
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
        // Active-plane accent frame: four thin bars around its cell.
        // `r` (a grid cell) is LOGICAL; convert the bar's position to
        // physical here, at construction — the buffer's (w, h) STAYS
        // logical, expanded to physical by `from_buffer`'s scale arg at the
        // render use site below (same contract as `output_elements`'s tab
        // strips and the winit overview render).
        const HL: i32 = 3;
        let accent = state.config.tab_active;
        let mut highlights: Vec<(OvPoint, SolidColorBuffer)> = Vec::new();
        if let Some(c) = grid.iter().find(|c| c.plane == state.active) {
            let r = c.cell;
            for (x, y, w, h) in [
                (r.x, r.y, r.w, HL),
                (r.x, r.y + r.h - HL, r.w, HL),
                (r.x, r.y, HL, r.h),
                (r.x + r.w - HL, r.y, HL, r.h),
            ] {
                highlights.push((
                    crate::render::logical_to_physical((x, y), scale),
                    SolidColorBuffer::new((w, h), accent),
                ));
            }
        }
        Some((grid, cell_windows, highlights))
    } else {
        None
    };

    // VRR for this frame (FUNC-11), decided before the &mut backend borrow. A
    // fullscreen window only counts when it is what this output actually
    // shows, so not under the lock screen or the overview.
    let vrr = mode::vrr_wanted(
        state.configured_output_vrr(&conn_name),
        fs_window.is_some() && lock.is_none() && overview_prep.is_none(),
    );

    // Field-disjoint borrows: the renderer/surface live under
    // `state.backend`; `state.space`/`state.tab_strips` are sibling fields.
    let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() else {
        return;
    };
    let Some(device) = backend.devices.get_mut(&node) else {
        return;
    };
    let Some(surface) = device.surfaces.get_mut(&crtc) else {
        return;
    };
    sync_vrr(surface, &conn_name, vrr);

    let content_offset = crate::render::logical_to_physical((usable_loc.x, usable_loc.y), scale);
    let elements: Vec<LayerElement> = if let Some(lock) = lock {
        // Session locked: only the lock surface (or black).
        crate::render::lock_elements(&mut device.renderer, lock.as_ref(), scale)
    } else if let Some((grid, cell_windows, highlights)) = overview_prep.as_ref() {
        // Global overview: every plane as a scaled mini-canvas in a grid, the
        // active plane framed. Mirrors the winit overview render; each window's
        // elements are scaled around the cell fixed point and wrapped as
        // screen-space LayerElements (identity Relocate). The gaps show
        // CLEAR_COLOR. Frame callbacks go to ALL windows below (the `render_ok`
        // block iterates state.windows), so every mini-canvas keeps drawing.
        let identity = OvPoint::from((0, 0));
        let ov_layer = |ze: ZoomedElement| -> LayerElement {
            RelocateRenderElement::from_element(ze, identity, Relocate::Relative)
        };
        let mut ov: Vec<LayerElement> = Vec::new();
        // Accent frame first (topmost). `pos` was converted to physical at
        // construction (above), so the buffer's LOGICAL (w, h) is what needs
        // expanding here — `scale`, not the `1.0` identity.
        for (pos, buffer) in highlights {
            let solid = SolidColorRenderElement::from_buffer(
                buffer,
                *pos,
                scale as f64,
                1.0,
                Kind::Unspecified,
            );
            ov.push(ov_layer(RescaleRenderElement::from_element(
                AtlasRenderElement::Solid(solid),
                identity,
                1.0,
            )));
        }
        // Windows, per cell, scaled around the cell fixed point. At scale ~1
        // the fixed point blows up (origin = content/(1-scale)), so place
        // absolutely with an identity rescale; below that use the fixed point.
        const NEAR_ONE: f64 = 1.0 - 1e-6;
        for (cell, windows) in grid.iter().zip(cell_windows.iter()) {
            let s = (cell.scale as f64).min(1.0);
            if s <= 0.0 {
                continue;
            }
            for (loc, window) in windows {
                // `cell.content_origin` and `loc` are LOGICAL — convert to
                // physical here, at the render site, same as the main path.
                let (render_loc, origin_pt, rescale) = if s >= NEAR_ONE {
                    (
                        crate::render::logical_to_physical(
                            (cell.content_origin.x + loc.x, cell.content_origin.y + loc.y),
                            scale,
                        ),
                        identity,
                        1.0_f64,
                    )
                } else {
                    let content_origin_phys = crate::render::logical_to_physical(
                        (cell.content_origin.x, cell.content_origin.y),
                        scale,
                    );
                    let denom = 1.0 - s;
                    let origin_pt = OvPoint::from((
                        (content_origin_phys.x as f64 / denom) as i32,
                        (content_origin_phys.y as f64 / denom) as i32,
                    ));
                    (crate::render::logical_to_physical((loc.x, loc.y), scale), origin_pt, s)
                };
                let win_elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = window
                    .render_elements(
                        &mut device.renderer,
                        render_loc,
                        smithay::utils::Scale::from(scale as f64),
                        1.0,
                    );
                for e in win_elems {
                    ov.push(ov_layer(RescaleRenderElement::from_element(
                        AtlasRenderElement::Window(e),
                        origin_pt,
                        rescale,
                    )));
                }
            }
        }
        // Wallpaper backdrop (bottom-most): the output's Background layer drawn
        // full-size, so the gaps, the empty planes and the area behind every
        // plane's windows show the wallpaper instead of black CLEAR_COLOR.
        ov.extend(
            crate::render::overview_backdrop(&mut device.renderer, &output, scale)
                .into_iter()
                .map(ov_layer),
        );
        ov
    } else if let Some(ref w) = fs_window {
        // Fullscreen window owns this output: screen-space, full-output,
        // above the bar.
        fullscreen_elements(&mut device.renderer, w, &output, scale)
    } else {
        match &divergent {
            // Active output (or any output on state.active): the Space path.
            None => {
                let strips: Vec<_> = state
                    .tab_strips
                    .iter()
                    .cloned()
                    .chain(highlight.iter().cloned())
                    .chain(seam.iter().cloned())
                    .collect();
                output_elements(
                    &mut device.renderer,
                    &state.space,
                    &state.windows,
                    &size_scales,
                    &open_scales,
                    &strips,
                    &override_redirect,
                    pan,
                    zoom,
                    size,
                    &output,
                    content_offset,
                    scale,
                )
            }
            // Non-active output on its own plane: render that plane directly.
            Some((placements, strips)) => crate::render::output_elements_for_plane(
                &mut device.renderer,
                placements,
                &size_scales,
                strips,
                pan,
                zoom,
                &output,
                content_offset,
                scale,
            ),
        }
    };
    // Prepend label badges above content (the cursor is prepended after this,
    // so it stays topmost).
    let elements = if label_bufs.is_empty() && minimap.is_empty() {
        elements
    } else {
        crate::render::label_layer_elements(&mut device.renderer, &label_bufs)
            .into_iter()
            .chain(crate::render::solid_layer_elements(&minimap))
            .chain(elements)
            .collect()
    };

    // Cursor sprite (DRM-only — winit lets the host draw it). It is drawn
    // topmost in SCREEN space, NOT scaled by plane zoom, so it is wrapped in
    // an identity RescaleRenderElement (origin (0,0), factor 1.0). Positioned
    // at the raw screen pointer position minus the hotspot. `state.cursor`,
    // `state.cursor_status`, and `state.last_pointer_screen` are disjoint
    // fields of `state` from the `state.backend`-rooted `device`/`surface`,
    // so reading them here is sound (same field-disjoint trick as
    // `output_elements`).
    let origin = smithay::utils::Point::<i32, smithay::utils::Physical>::from((0, 0));
    // The pointer is in GLOBAL screen space; this output draws the cursor only
    // when the pointer is over it, at the position LOCAL to this output.
    let global = state.last_pointer_screen;
    let on_this_output = global.x >= global_pos.x as f64
        && global.y >= global_pos.y as f64
        && global.x < (global_pos.x + logical_size.w) as f64
        && global.y < (global_pos.y + logical_size.h) as f64;
    let cur = smithay::utils::Point::<f64, smithay::utils::Logical>::from((
        global.x - global_pos.x as f64,
        global.y - global_pos.y as f64,
    ));
    // The cursor is a LayerElement (matching `elements`) but stays screen-
    // space: identity RescaleRenderElement (zoom 1.0) + identity Relocate.
    let cursor_layer = |ze: ZoomedElement| -> LayerElement {
        RelocateRenderElement::from_element(ze, origin, Relocate::Relative)
    };
    let mut cursor_elements: Vec<LayerElement> = Vec::new();
    // Only the output the pointer is over draws a cursor (others: none); a
    // locked pointer hides the compositor cursor (the game draws its own).
    if on_this_output && !cursor_hidden {
        match &state.cursor_status {
            CursorImageStatus::Hidden => {}
            CursorImageStatus::Surface(cursor_surface) => {
                let hotspot = with_states(cursor_surface, |states| {
                    states
                        .data_map
                        .get::<CursorImageSurfaceData>()
                        .map(|d| d.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                // `hotspot` is LOGICAL (client-set via wl_pointer.set_cursor in
                // surface-local coords — smithay's `CursorImageAttributes::hotspot:
                // Point<i32, Logical>`), same space as `cur`. So:
                //   physical_pos = (logical_pointer_pos - logical_hotspot) * output_scale
                // — the same `logical_to_physical` conversion every window-location
                // site in this file uses (see `usable_loc`/window `loc` above).
                // `render_elements_from_surface_tree`'s `location` parameter is a
                // root PHYSICAL point — only the surface tree's per-child view
                // offsets get scaled internally (via the `scale` arg passed below),
                // the root itself is taken as-is — so `loc` must already be
                // physical here, not left logical-typed-as-physical.
                let loc = crate::render::logical_to_physical(
                    (cur.x as i32 - hotspot.x, cur.y as i32 - hotspot.y),
                    scale,
                );
                let surf: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                    render_elements_from_surface_tree(
                        &mut device.renderer,
                        cursor_surface,
                        loc,
                        scale as f64,
                        1.0,
                        Kind::Cursor,
                    );
                cursor_elements.extend(surf.into_iter().map(|e| {
                    cursor_layer(RescaleRenderElement::from_element(
                        AtlasRenderElement::Window(e),
                        origin,
                        1.0,
                    ))
                }));
            }
            CursorImageStatus::Named(_) => {
                // v1 scope: cache exactly one CursorState, sized for whichever
                // output currently draws it (this render path runs per-output,
                // and the cursor is only drawn `on_this_output`, so `scale` here
                // already IS that output's scale — see `state.output_scale`
                // above). Mixed-scale outputs will thrash-reload on pointer
                // crossing; deferred per-output cache is a follow-up, not needed
                // for today's single/matched-scale setups.
                if state.cursor.as_ref().map(|c| c.scale) != Some(scale) {
                    state.cursor = Some(crate::cursor::load_cursor(scale));
                }
                if let Some(cursor) = state.cursor.as_ref() {
                    // physical_pos = logical_pointer_pos * output_scale - hotspot.
                    // `cursor.hotspot` is already in the buffer's NATIVE pixel
                    // coords (part A / `cursor.rs`'s doc comment), and since the
                    // buffer's `buffer_scale` is kept equal to this output's
                    // `scale` by the reload above, those native pixels ARE
                    // physical pixels here — only `cur` (logical) needs scaling.
                    let loc = smithay::utils::Point::<f64, smithay::utils::Physical>::from((
                        cur.x * scale as f64 - cursor.hotspot.x as f64,
                        cur.y * scale as f64 - cursor.hotspot.y as f64,
                    ));
                    if let Ok(elem) = MemoryRenderBufferRenderElement::from_buffer(
                        &mut device.renderer,
                        loc,
                        &cursor.buffer,
                        None,
                        None,
                        None,
                        Kind::Cursor,
                    ) {
                        cursor_elements.push(cursor_layer(RescaleRenderElement::from_element(
                            AtlasRenderElement::Mem(elem),
                            origin,
                            1.0,
                        )));
                    }
                }
            }
        }
    }
    // Cursor is topmost: prepend. Record how many cursor elements lead the
    // combined list so screencopy can slice them off for an overlay_cursor=false
    // capture (LayerElement isn't Clone, so we slice rather than recombine).
    let cursor_count = cursor_elements.len();
    let elements: Vec<LayerElement> = cursor_elements.into_iter().chain(elements).collect();

    let mut scanout_this_frame: Option<ScanoutState> = None;
    // The GL render out-fence for this frame (explicit-sync release timing): a
    // client buffer sampled into this frame's swapchain is safe to release once
    // this fence reaches. `None` on direct scan-out (no GL composite — inactive
    // on this GPU, fullscreen composites) or a render error.
    let mut render_fence: Option<SyncPoint> = None;
    // The tuple's third field, `gpu_rendered`, is whether the RENDERER
    // (`render_frame` / GL) succeeded, independent of whether the page-FLIP
    // (`queue_frame`) did. The GPU-hang watchdog keys on THIS, not on `render_ok`:
    // a `queue_frame` failure is CONNECTOR-local (a marginal cable or a rejected
    // atomic commit), so it must not count toward a GPU-WIDE wedge — else one
    // failing monitor could log the whole session out (BUG-13). Only a
    // `render_frame` error (the nvidia-Xid signature, where every render fails)
    // advances the give-up streak.
    let (presented, render_ok, gpu_rendered) = match surface.compositor.render_frame(
        &mut device.renderer,
        &elements,
        CLEAR_COLOR,
        FrameFlags::DEFAULT,
    ) {
        Ok(render_result) => {
            if let PrimaryPlaneElement::Swapchain(ref e) = render_result.primary_element {
                render_fence = Some(e.sync.clone());
            }
            scanout_this_frame = Some(ScanoutState {
                primary_scanout: matches!(
                    render_result.primary_element,
                    PrimaryPlaneElement::Element(_)
                ),
                overlays: render_result.overlay_elements.len(),
                cursor_plane: render_result.cursor_element.is_some(),
            });
            if !render_result.is_empty {
                // Non-empty: queue the frame for scan-out. The `DrmEvent::VBlank`
                // → `frame_finished` re-renders only if something was scheduled
                // mid-flight (the state machine), so there is no idle poll (#22).
                // A failed queue means no flip and no vblank, so treat it as
                // not-presented → `Idle` and let a later `schedule_render` retry.
                match surface.compositor.queue_frame(()) {
                    Ok(()) => (true, true, true),
                    Err(err) => {
                        // Flip rejected (connector-local): not presented, but the
                        // GPU rendered fine — `gpu_rendered` stays true (BUG-13).
                        tracing::warn!(?node, ?crtc, "queue_frame failed: {err}");
                        (false, false, true)
                    }
                }
            } else {
                // Empty (no damage): nothing queued, no vblank will fire. Go
                // Idle; the next `schedule_render` re-arms a single render. This
                // deletes the old ~60 Hz idle Timer re-arm (#22). The GPU
                // rendered fine, so this is a SUCCESS for health purposes.
                (false, true, true)
            }
        }
        Err(err) => {
            // Renderer error — the GPU-wide wedge signal `gpu_rendered` = false.
            tracing::warn!(?node, ?crtc, "render_frame failed: {err}");
            (false, false, false)
        }
    };
    // Record this output's render out-fence for explicit-sync release timing.
    // For ANY successful GL render, NOT only presented ones: a failed
    // `queue_frame` (VT-switch pause, rejected flip) still means `render_frame`
    // sampled the client buffers, so their release MUST be gated on this fence
    // — skipping it would signal the release while the GPU is still reading,
    // i.e. exactly the flicker this fixes. The fence reaches on GPU completion,
    // independent of any page flip; `drain_deferred_releases` runs on vblank
    // AND at the top of `render_surface`, so a flip-less frame can't strand a
    // deferred release. Overwriting the previous fence is safe: an output's
    // renders are vblank-serialized, and GL commands on one context complete in
    // order, so this fence reaching implies the earlier reads finished.
    // `state.last_render_fence` is field-disjoint from `state.backend` (which
    // roots `surface`), so this coexists with the `surface` borrow.
    if let Some(fence) = render_fence {
        state.last_render_fence.insert(surface.output_id, fence);
    }
    let post_present = surface.render_state.on_present(presented, client_committed || animating);

    // ext-session-lock ack: a frame rendered while locked shows ONLY locked
    // content (blank or lock surface). Queued → tag it so its vblank confirms
    // presentation (`frame_finished`). Rendered fine but EMPTY (no damage) →
    // renders serialize with vblanks, so the frame already on glass is
    // identical to this locked content — count it presented right here.
    // `state.pending_lock_ack`/`state.trace` are field-disjoint from
    // `state.backend` (which roots `surface`), same pattern as the screencopy
    // call below.
    if state.locked {
        if presented {
            surface.lock_frame_queued = true;
        } else if render_ok
            && crate::handlers::session_lock::note_locked_frame(
                &mut state.pending_lock_ack,
                &conn_name,
            )
        {
            state.trace.log("session locked (all outputs presented)");
        }
    }

    // Scanout observability: log a per-crtc transition only (quiet at steady
    // state). `state.trace` is field-disjoint from `state.backend` (which roots
    // `surface`), the same disjoint-borrow pattern the screencopy call below
    // uses with `state.screencopy_pending`. No render decision reads this.
    if let Some(new) = scanout_this_frame {
        if trace_on && surface.last_scanout != Some(new) {
            let prev = surface.last_scanout.map_or_else(|| "none".to_string(), |s| s.to_string());
            state.trace.log(&format!("scanout {conn_name}: {new}   (was {prev})"));
        }
        surface.last_scanout = Some(new);
    }

    // wlr-screencopy: fill any parked captures for THIS output from the frame
    // we just composited. `state.screencopy_pending` is field-disjoint from
    // `state.backend` (which roots `device.renderer`), so both borrow at once
    // (same pattern as state.space/tab_strips above). `elements` and `output`
    // are locals still in scope.
    let had_pending_screencopy = !state.screencopy_pending.is_empty();
    crate::screencopy::service_screencopy(
        &mut device.renderer,
        &output,
        &elements,
        cursor_count,
        &mut state.screencopy_pending,
    );
    // Only the screencopy `ready` events `service_screencopy` may have just
    // queued need prompt delivery; the end-of-frame flush below covers
    // everything else. On the common no-capture frame (no active screencast)
    // skip this extra full client flush. (PERF-14.)
    if had_pending_screencopy {
        let _ = state.display_handle.flush_clients();
    }

    // Frame callbacks after ANY successful composite (`render_ok`), empty
    // frames included — NOT only presented/damaged ones. A callback-driven
    // client (Firefox/WebRender, swaylock, many GTK apps) renders its next
    // frame only after receiving `wl_surface.frame`; it commits each cycle (often
    // no-damage, just to request the next callback). Gating on `presented`
    // withheld that callback on the resulting empty frame, so the client starved
    // until some unrelated damage (waybar's 5 s tick, a cursor move) forced a
    // present — the "type in Slack, word appears ~5 s later / move mouse to
    // refresh" bug, and a frozen swaylock when locked (no waybar to bail it out).
    //
    // The busy loop that reverted the earlier `render_ok` attempt (6d9520c) is
    // avoided by PACING: an empty frame here re-arms at the refresh interval via
    // `post_present == PaceRepaint` below (not `Timer::immediate`), and only when
    // a client actually committed this cycle — so an idle desktop where nothing
    // requests callbacks still sends none and sleeps (the #22 win holds). A
    // failed composite (`render_ok == false`) still sends nothing.
    if render_ok {
        // Send to EVERY window, not just the active plane's (state.space), so a
        // non-active output's directly-rendered plane (Phase 3d) stays live too.
        // Reuse the `now` captured at the top of render_surface (microseconds
        // difference from re-querying, and avoids a shadowing warning).
        state.windows.iter().for_each(|(_, window)| {
            window.send_frame(&output, now, Some(std::time::Duration::ZERO), |_, _| {
                Some(output.clone())
            })
        });
        // XWayland override-redirect menus/tooltips live in `x11_unmanaged`, not
        // `state.windows`, so they need frame callbacks here too (issue #20) or a
        // menu that throttles on them would stall after its first frame.
        state.x11_unmanaged.iter().for_each(|window| {
            window.send_frame(&output, now, Some(std::time::Duration::ZERO), |_, _| {
                Some(output.clone())
            })
        });
        // Layer-shell clients (bars / panels) need frame callbacks too, or a
        // GTK bar like waybar paints once on map and never redraws.
        for layer in smithay::desktop::layer_map_for_output(&output).layers() {
            layer.send_frame(&output, now, Some(std::time::Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        // The lock surface (ext-session-lock) needs frame callbacks too, or an
        // animated/feedback locker stalls after its first frame.
        if state.locked {
            if let Some(lock) = state.lock_surface_for(&output.name()) {
                smithay::desktop::utils::send_frames_surface_tree(
                    lock.wl_surface(),
                    &output,
                    now,
                    Some(std::time::Duration::ZERO),
                    |_, _| Some(output.clone()),
                );
            }
        }
    }
    state.space.refresh();
    state.popups.cleanup();
    let _ = state.display_handle.flush_clients();

    // Animation driver: drop finished glides; if anything is still animating,
    // schedule the next frame. On a presented frame the surface is
    // WaitingForVblank, so this sets `pending` and the vblank re-renders →
    // vblank-paced glide. Stops when the glide ends → back to idle.
    // Per-output (PERF-01): arm ONLY the outputs actually animating, not every
    // crtc on every GPU — a pan/window glide on monitor A no longer drives a
    // static monitor B through a full empty render each frame for the glide's
    // duration. Complex view modes fall back to all outputs (see the method).
    state.advance_animations(now);
    let animating_outputs = state.animating_output_ids(now);
    if !animating_outputs.is_empty() {
        schedule_render_for_outputs(state, &animating_outputs);
    }

    // Frame-callback pacing: an empty frame that a client drove this cycle
    // (`PaceRepaint`) re-arms a render at the refresh interval, so a
    // callback-driven client (Firefox/swaylock) keeps getting `wl_surface.frame`
    // at ≤ vblank rate without the `Timer::immediate` busy loop. `on_present`
    // set the state to `Queued`, so the animation `schedule_render` above (if
    // any) coalesced into this single armed timer — no double-arm. `AwaitVblank`
    // (vblank drives it) and `Idle` (nothing wants callbacks → sleep) do nothing.
    if post_present == PostPresent::PaceRepaint {
        if let Err(err) = state.loop_handle.insert_source(
            Timer::from_duration(frame_duration),
            move |_, _, data: &mut AtlasState| {
                render_surface(data, node, crtc);
                TimeoutAction::Drop
            },
        ) {
            tracing::warn!(?node, ?crtc, "failed to arm paced frame-callback timer: {err}");
        }
    }

    // GPU-hang resilience: only a RENDERER error (`gpu_rendered == false`) counts
    // — a rendered-but-unflipped frame (connector-local queue_frame failure) does
    // NOT, so one bad monitor can't log the session out (BUG-13). If rendering
    // has failed continuously past the window the GPU is wedged (e.g. an nvidia
    // Xid fault) — staying up just yields an opaque frozen session, so exit
    // cleanly to greetd (releases DRM master + logs the cause). This does NOT
    // recover the GPU; a reboot is still needed.
    if gpu_rendered {
        state.gpu_health.record_success();
    } else if state.gpu_health.record_failure(state.start_time.elapsed(), GPU_GIVE_UP) {
        tracing::error!(
            "GPU appears unrecoverable: rendering has failed continuously for over {}s \
             — exiting to the login manager. Most likely an nvidia Xid GPU fault (check \
             `journalctl -k` for 'Xid'); the GPU needs a reboot.",
            GPU_GIVE_UP.as_secs()
        );
        crate::trace::dump_recent("GPU watchdog exit");
        // On a GPU-wide wedge every output's surface fails in the same calloop
        // dispatch, so each failing surface reaches this branch before the loop
        // checks the stop flag — `shutdown()` runs more than once. That is
        // harmless: it is idempotent (children already drained, ipc path taken,
        // loop_signal.stop() set again), and nothing runs after it here.
        state.shutdown();
    }
}

/// Remove one camera (its DRM surface, wl_output global, Space mapping, and
/// OutputState). The scene (planes/windows) is untouched. If the removed
/// camera was active, focus moves to the first surviving camera in creation
/// order WITHOUT changing that camera's view (pure model).
fn teardown_camera(
    state: &mut crate::AtlasState,
    node: DrmNode,
    crtc: crtc::Handle,
    id: crate::state::OutputId,
) {
    let Some(idx) = state.index_of_output(id) else { return }; // idempotent
    let out = &state.outputs[idx];
    let name = out.output.name();
    // 1. Snapshot last-known view for replug restore.
    state.remembered.insert(
        name.clone(),
        crate::state::RememberedView { attached: out.attached, viewport: out.viewport },
    );
    let output = out.output.clone();
    let global = out.global.clone();
    // 2. Fix active BEFORE removal so active_output never dangles.
    if state.active_output == id {
        if let Some(surv) = state.survivor_after_removing(id) {
            state.active_output = surv;
            // Keep the invariant active.attached == survivor.attached.
            if let Some(s) = state.output_by_id(surv) {
                state.active = s.attached;
            }
            // active_output changed — re-point the tiling reference at the
            // survivor's size, or maximize / width-set / column defaults keep
            // sizing to the (now-gone) unplugged monitor until an unrelated
            // event resets them. Reference size is a layout property, not the
            // camera view, so this doesn't move the survivor's pan (pure model).
            // (BUG-07.)
            state.sync_reference_to_active_output();
        }
    }
    // 3. Drop the DRM surface (frees the crtc for reuse).
    if let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_mut() {
        if let Some(device) = backend.devices.get_mut(&node) {
            device.surfaces.remove(&crtc);
        }
    }
    // Clear this output's recorded render fence: once the surface/device is
    // gone its EGL fence can never signal, and a lingering unreached entry
    // would gate every explicit-sync release forever (freeze after a GPU
    // re-add). See `handlers::syncobj`.
    state.last_render_fence.remove(&id);
    // 4. Unmap from the Space, retire the wl_output global, and remove the
    //    camera. remove_global is REQUIRED: dropping the OutputState does not
    //    retire the global (smithay's global user-data holds a strong Output
    //    clone), so without this the monitor stays advertised to every client
    //    and a replug adds a duplicate stale global. (BUG-03.)
    state.space.unmap_output(&output);
    state.display_handle.remove_global::<crate::AtlasState>(global);
    state.outputs.remove(idx);
    // Parked screencopy captures for this output can never be serviced now —
    // fail them so the client (grim, xdg-desktop-portal-wlr) errors instead of
    // hanging forever on a frame whose render loop is gone.
    crate::screencopy::fail_pending_for_output(&mut state.screencopy_pending, &name);
    // A pending ext-session-lock ack can't keep waiting on a monitor that no
    // longer exists — drain it (and ack if it was the last one owed).
    if crate::handlers::session_lock::note_lock_output_removed(&mut state.pending_lock_ack, &name) {
        state.trace.log("session locked (last pending output unplugged)");
    }
    // 5. Truth back into Wayland + redraw survivors.
    state.sync_layout();
    state.schedule_render();
}

/// Pure hotplug diff by connector NAME: which live cameras vanished, which
/// connected connectors are new. Connectivity is the ONLY input — crtc
/// assignability must play no part (a connected monitor that can't get a free
/// crtc is still connected; treating "no assignment" as "unplugged" tore down
/// live monitors whenever connected connectors outnumbered free crtcs).
fn hotplug_diff(connected: &[String], live: &[String]) -> (Vec<String>, Vec<String>) {
    let vanished = live.iter().filter(|n| !connected.contains(n)).cloned().collect();
    let new = connected.iter().filter(|n| !live.contains(n)).cloned().collect();
    (vanished, new)
}

/// A connector on an already-open device changed (monitor plugged/unplugged).
/// Diff the currently-connected set against the live cameras for this device:
/// bring up newly-connected connectors, tear down vanished ones.
fn hotplug_rescan(state: &mut crate::AtlasState, node: DrmNode) {
    // (a) currently-connected connectors for this device — connectivity comes
    // from connector STATE only, never from crtc assignability (hotplug_diff).
    // An enumeration error aborts the WHOLE rescan: this function tears down
    // whatever the list is missing, and an incomplete read must never blank a
    // live monitor. The next hotplug event retries.
    let connected: Vec<connector::Info> = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else { return };
        let Some(device) = backend.devices.get(&node) else { return };
        match connected_connectors(&device.drm) {
            Ok(connected) => connected,
            Err(err) => {
                tracing::warn!(?node, "hotplug rescan skipped: {err}");
                return;
            }
        }
    };
    let connected_names: Vec<String> = connected.iter().map(connector_name).collect();

    // (b) live cameras whose surface is on THIS device, by (OutputId, crtc, name).
    let live: Vec<(OutputId, crtc::Handle, String)> = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else { return };
        let Some(device) = backend.devices.get(&node) else { return };
        device
            .surfaces
            .iter()
            .filter_map(|(crtc, s)| {
                state.output_by_id(s.output_id).map(|o| (s.output_id, *crtc, o.output.name()))
            })
            .collect()
    };
    let live_names: Vec<String> = live.iter().map(|(_, _, n)| n.clone()).collect();

    let (vanished, new) = hotplug_diff(&connected_names, &live_names);

    // (b2) a pending session-lock ack must learn about the incoming outputs
    // BEFORE any teardown below — in a monitor swap, the outgoing output's
    // removal could otherwise complete the ack while the newcomer (which owes
    // its own locked frame) is still being brought up.
    if let Some(pending) = state.pending_lock_ack.as_mut() {
        for name in &new {
            pending.ack.output_added(name);
        }
    }

    // (c) tear down vanished cameras FIRST — that frees their crtcs, so a
    // simultaneous unplug+replug can hand the vacated crtc straight to the
    // newcomer in (d).
    for (id, crtc, name) in &live {
        if vanished.contains(name) {
            teardown_camera(state, node, *crtc, *id);
        }
    }

    // (d) assign crtcs to the NEW connectors only, seeded with the
    // (post-teardown) live surfaces (BUG-05: never hand a newcomer a crtc a
    // survivor is scanning out on). Survivors are not re-assigned — they keep
    // driving the crtc they already own.
    let assignment: Vec<(connector::Info, crtc::Handle)> = {
        let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() else { return };
        let Some(device) = backend.devices.get(&node) else { return };
        let occupied: Vec<crtc::Handle> = device.surfaces.keys().copied().collect();
        let new_connectors: Vec<connector::Info> =
            connected.into_iter().filter(|c| new.contains(&connector_name(c))).collect();
        assign_crtcs(&device.drm, &new_connectors, &occupied)
    };
    let mut brought_up: Vec<String> = Vec::new();
    for (connector, crtc) in assignment {
        let name = connector_name(&connector);
        match connector_connected(state, node, connector, crtc) {
            Ok(()) => brought_up.push(name),
            Err(err) => tracing::error!(?node, ?crtc, "hotplug bring-up failed: {err}"),
        }
    }
    // (e) a newcomer registered with the lock barrier in (b2) that then failed
    // to come up (no free crtc, bring-up error) will never present a frame —
    // drain it so the ack isn't stuck waiting on a camera that doesn't exist.
    for name in &new {
        if !brought_up.contains(name)
            && crate::handlers::session_lock::note_lock_output_removed(
                &mut state.pending_lock_ack,
                name,
            )
        {
            state.trace.log("session locked (failed hotplug bring-up drained)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hotplug_diff, pointer_kind, PointerKind};

    #[test]
    fn tap_capable_pointers_are_touchpads() {
        assert_eq!(pointer_kind(0), PointerKind::Mouse);
        assert_eq!(pointer_kind(2), PointerKind::Touchpad);
        assert_eq!(pointer_kind(5), PointerKind::Touchpad);
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn hotplug_steady_state_changes_nothing() {
        let (vanished, new) = hotplug_diff(&names(&["DP-1", "DP-3"]), &names(&["DP-1", "DP-3"]));
        assert!(vanished.is_empty());
        assert!(new.is_empty());
    }

    #[test]
    fn hotplug_unplug_is_vanished() {
        let (vanished, new) = hotplug_diff(&names(&["DP-1"]), &names(&["DP-1", "DP-3"]));
        assert_eq!(vanished, names(&["DP-3"]));
        assert!(new.is_empty());
    }

    #[test]
    fn hotplug_plug_is_new() {
        let (vanished, new) = hotplug_diff(&names(&["DP-1", "HDMI-A-1"]), &names(&["DP-1"]));
        assert!(vanished.is_empty());
        assert_eq!(new, names(&["HDMI-A-1"]));
    }

    #[test]
    fn hotplug_simultaneous_swap_reports_both() {
        let (vanished, new) = hotplug_diff(&names(&["HDMI-A-1"]), &names(&["DP-3"]));
        assert_eq!(vanished, names(&["DP-3"]));
        assert_eq!(new, names(&["HDMI-A-1"]));
    }

    #[test]
    fn hotplug_still_connected_is_never_vanished() {
        // The regression this diff exists to prevent: connectivity is by
        // NAME — a connected monitor must never be reported vanished just
        // because something else (e.g. crtc assignability) failed for it.
        let (vanished, _) = hotplug_diff(&names(&["DP-1"]), &names(&["DP-1"]));
        assert!(vanished.is_empty());
    }
}
