//! DRM/KMS backend — atlaswm as a standalone session driving the GPU.
//! Modeled on Smithay 0.7's anvil `udev.rs`, heavily simplified for a
//! single GPU and a single `GlesRenderer`.
//!
//! M5 Phase 1+2 Part B **Task 4** scope: open the real libseat session,
//! find the primary GPU via udev, open the DRM device + GBM + EGL +
//! `GlesRenderer`, then enumerate and LOG the connectors (name,
//! connected?, preferred mode). No modeset, no `Output`, no rendering,
//! no libinput, no VT handling — those are Tasks 5–7. The DRM device
//! event source is inserted with a stub handler that only logs vblank /
//! error events; real frame submission lands in Task 5.
//!
//! Hardware gate (does the GPU actually open) is the user's to run on a
//! TTY; this file is structurally complete and compiles, but has not
//! been exercised against real hardware.
use std::collections::HashMap;
use std::path::Path;

use smithay::backend::{
    allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
    drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmNode},
    egl::{EGLContext, EGLDisplay},
    renderer::gles::GlesRenderer,
    session::{libseat::LibSeatSession, Event as SessionEvent, Session},
    udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent},
};
use smithay::reexports::{
    calloop::{EventLoop, LoopHandle},
    drm::control::{connector, Device as _},
    rustix::fs::OFlags,
};
use smithay::utils::DeviceFd;

use crate::CalloopData;

/// The DRM session backend state. Single GPU, single renderer — no
/// `GpuManager`/multi-GPU (anvil's complexity is deferred; see the
/// module docs). `dmabuf`/lease/syncobj state is deferred to later tasks.
pub struct DrmBackend {
    pub session: LibSeatSession,
    pub primary_gpu: DrmNode,
    pub devices: HashMap<DrmNode, DeviceData>,
}

/// Per-DRM-device resources. `surfaces` (one `DrmCompositor` per output)
/// land in Task 5; for Task 4 we only open the device and keep the
/// renderer + allocator alive.
///
/// NOTE: anvil keeps a `smithay_drm_extras::drm_scanner::DrmScanner`
/// here to track connector connect/disconnect across hotplug. That crate
/// is published only as an old `0.1.0` that pins an incompatible smithay,
/// so it is NOT used; Task 4 logs connectors via the raw `drm-control`
/// API instead (see `log_connectors`). Task 5 should either vendor the
/// ~150-line `DrmScanner` or track connectors directly.
#[allow(dead_code)] // gbm/renderer/allocator are consumed in Task 5 (modeset + render).
pub struct DeviceData {
    pub drm: DrmDevice,
    pub gbm: GbmDevice<DrmDeviceFd>,
    pub renderer: GlesRenderer,
    pub gbm_allocator: GbmAllocator<DrmDeviceFd>,
    /// calloop token for the DRM device event source (kept so the source
    /// can be removed on device-removed in a later task).
    pub drm_token: smithay::reexports::calloop::RegistrationToken,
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
    event_loop: &mut EventLoop<'static, CalloopData>,
    data: &mut CalloopData,
) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!("DRM backend: starting libseat session");

    // 1. Open the real session via libseat. The notifier delivers
    //    pause/activate (VT switch) events — Task 7 fills the handler in;
    //    for now we only log.
    let (session, notifier) = LibSeatSession::new()
        .map_err(|e| format!("could not initialize a libseat session: {e}"))?;

    let handle = event_loop.handle();

    handle
        .insert_source(notifier, |event, _, _data: &mut CalloopData| match event {
            SessionEvent::PauseSession => {
                tracing::info!("DRM session: paused (VT switch away) — handling is Task 7");
            }
            SessionEvent::ActivateSession => {
                tracing::info!("DRM session: activated (VT switch back) — handling is Task 7");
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
        .or_else(|| {
            all_gpus(&seat)
                .ok()
                .and_then(|gpus| gpus.into_iter().next())
        })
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
        .insert_source(udev_backend, move |event, _, data: &mut CalloopData| {
            let drm = match data.state.backend.as_mut() {
                Some(crate::backend::Backend::Drm(drm)) => drm,
                _ => return,
            };
            match event {
                UdevEvent::Added { device_id, path } => {
                    match DrmNode::from_dev_id(device_id) {
                        Ok(node) => {
                            if let Err(err) = device_added(drm, node, &path, &loop_handle) {
                                tracing::error!("skipping DRM device {device_id}: {err}");
                            }
                        }
                        Err(err) => {
                            tracing::error!("ignoring udev device {device_id}: {err}");
                        }
                    }
                }
                UdevEvent::Changed { device_id } => {
                    tracing::debug!("udev device changed: {device_id} (rescan is Task 5)");
                }
                UdevEvent::Removed { device_id } => {
                    tracing::debug!("udev device removed: {device_id} (teardown is Task 5)");
                }
            }
        })
        .map_err(|e| format!("failed to insert the udev backend source: {e}"))?;

    // 4. Stash the backend so the udev handler (and later tasks) can
    //    reach it, then open the primary device immediately.
    let mut drm_backend = DrmBackend {
        session,
        primary_gpu,
        devices: HashMap::new(),
    };

    if let Some((device_id, path)) = primary_device {
        match DrmNode::from_dev_id(device_id) {
            Ok(node) => {
                if let Err(err) = device_added(&mut drm_backend, node, &path, &handle) {
                    // The primary failing is fatal for a real session, but
                    // Task 4 only needs structural correctness — surface it
                    // and keep the loop alive so the log is useful.
                    tracing::error!("failed to open the primary DRM device {path:?}: {err}");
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

    data.state.backend = Some(crate::backend::Backend::Drm(drm_backend));

    tracing::info!("DRM backend: session up, connectors scanned — render is Task 5");
    Ok(())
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
    loop_handle: &LoopHandle<'static, CalloopData>,
) -> Result<(), DeviceAddError> {
    tracing::info!(?node, ?path, "DRM backend: opening device");

    // libseat hands us a privileged, master-capable fd.
    let fd = backend
        .session
        .open(
            path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(DeviceAddError::DeviceOpen)?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));

    // disable_connectors=true: we take over the outputs cleanly.
    let (drm, drm_notifier) =
        DrmDevice::new(fd.clone(), true).map_err(DeviceAddError::DrmDevice)?;
    let gbm = GbmDevice::new(fd).map_err(DeviceAddError::GbmDevice)?;

    // GBM → EGL display → context → single GlesRenderer (no GpuManager).
    // SAFETY: the GBM device outlives the EGLDisplay (both live in
    // DeviceData), as smithay's EGLDisplay::new requires.
    let egl_display =
        unsafe { EGLDisplay::new(gbm.clone()).map_err(DeviceAddError::Egl)? };
    let egl_context = EGLContext::new(&egl_display).map_err(DeviceAddError::Egl)?;
    // SAFETY: the context is current to this thread for the renderer's
    // lifetime (single-threaded calloop session).
    let renderer =
        unsafe { GlesRenderer::new(egl_context).map_err(DeviceAddError::Renderer)? };

    let gbm_allocator = GbmAllocator::new(
        gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );

    // Insert the DRM event source. Stub handler: real frame_finish lands
    // in Task 5. We log vblank/error so a TTY run shows the device is live.
    let drm_token = loop_handle
        .insert_source(drm_notifier, move |event, _meta, _data: &mut CalloopData| {
            match event {
                DrmEvent::VBlank(crtc) => {
                    tracing::trace!(?node, ?crtc, "DRM vblank (render is Task 5)");
                }
                DrmEvent::Error(error) => {
                    tracing::error!(?node, "DRM error: {error}");
                }
            }
        })
        .map_err(|e| DeviceAddError::InsertSource(e.to_string()))?;

    // LOG connectors (Task 4 deliverable). Task 5 turns connected
    // connectors into Outputs + DrmCompositors.
    log_connectors(&drm);

    backend.devices.insert(
        node,
        DeviceData {
            drm,
            gbm,
            renderer,
            gbm_allocator,
            drm_token,
        },
    );

    Ok(())
}

/// Log every connector on the device: name, connection state, and the
/// preferred mode if any. This is the human-visible proof the device
/// opened (the Task 4 deliverable).
fn log_connectors(drm: &DrmDevice) {
    let resources = match drm.resource_handles() {
        Ok(r) => r,
        Err(err) => {
            tracing::warn!("failed to read DRM resource handles: {err}");
            return;
        }
    };

    for conn_handle in resources.connectors() {
        let info = match drm.get_connector(*conn_handle, false) {
            Ok(info) => info,
            Err(err) => {
                tracing::warn!(?conn_handle, "failed to read connector info: {err}");
                continue;
            }
        };

        let name = format!(
            "{}-{}",
            info.interface().as_str(),
            info.interface_id()
        );
        let connected = info.state() == connector::State::Connected;
        let preferred = info.modes().iter().find(|m| {
            m.mode_type()
                .contains(smithay::reexports::drm::control::ModeTypeFlags::PREFERRED)
        });

        match preferred {
            Some(mode) => {
                let (w, h) = mode.size();
                tracing::info!(
                    connector = %name,
                    connected,
                    preferred_mode = %format!("{w}x{h}@{}", mode.vrefresh()),
                    "DRM connector"
                );
            }
            None => {
                tracing::info!(connector = %name, connected, "DRM connector (no preferred mode)");
            }
        }
    }
}
