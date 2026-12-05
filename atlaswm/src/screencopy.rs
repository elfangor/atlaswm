//! wlr-screencopy-unstable-v1: lets a wlroots-style screencast client
//! (xdg-desktop-portal-wlr, wf-recorder, grim) capture a monitor — whole
//! output or a sub-region (shm). Smithay 0.7 has no helper, so the two globals
//! are hand-wired here (the pattern `system_bell.rs` uses). Frames are serviced
//! in the DRM render path. dmabuf zero-copy is full-output only; a sub-region
//! dmabuf falls back to shm.

use smithay::backend::allocator::{Buffer as _, Fourcc};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{buffer_type, Bind, BufferType, ExportMem, Offscreen, Renderer};
use smithay::output::Output;
use smithay::reexports::wayland_protocols_wlr::screencopy::v1::server::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};
use smithay::reexports::wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Buffer as BufferCoord, Logical, Point, Rectangle, Size};

use crate::AtlasState;

/// Per-frame resource data: which output to capture, and whether the client
/// requested the cursor be composited into the capture. `Option<Output>`
/// because a capture for an unresolvable wl_output still must init the
/// new_id, then `failed()`.
pub struct ScreencopyFrameData {
    pub output: Option<Output>,
    pub overlay_cursor: bool,
    pub region: Rectangle<i32, BufferCoord>,
}

/// A capture awaiting service: the client has called `copy` with a valid
/// buffer; the next render of `output` fills it and sends `ready`. Only
/// created when the output resolved (so `output` is concrete here).
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub output: Output,
    pub buffer: WlBuffer,
    pub kind: CaptureKind,
    pub overlay_cursor: bool,
    pub region: Rectangle<i32, BufferCoord>,
}

/// Create + advertise the manager global (version 3). No per-session state.
pub fn init(dh: &DisplayHandle) {
    dh.create_global::<AtlasState, ZwlrScreencopyManagerV1, ()>(3, ());
}

/// Whether a client's shm buffer geometry matches the advertised capture
/// (the output's full size). Stride may be padded (>=). Format equality is
/// checked separately by the caller against the advertised wl_shm format.
pub fn shm_dims_ok(buf_w: i32, buf_h: i32, buf_stride: i32, out_w: i32, out_h: i32) -> bool {
    out_w > 0 && out_h > 0 && buf_w == out_w && buf_h == out_h && buf_stride >= out_w * 4
}

/// Which buffer kind a parked capture targets — decided at `copy` time from
/// `buffer_type`, dispatched in `copy_one`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureKind {
    Shm,
    Dmabuf,
}

/// Whether a client's dmabuf matches the advertised capture: exact output size
/// and the advertised `Xrgb8888` fourcc.
pub fn dmabuf_dims_ok(buf_w: i32, buf_h: i32, buf_fourcc: Fourcc, out_w: i32, out_h: i32) -> bool {
    out_w > 0 && out_h > 0 && buf_w == out_w && buf_h == out_h && buf_fourcc == Fourcc::Xrgb8888
}

/// Whether a requested capture region is non-empty and fully within the output.
/// Coordinates are ADVERSARIAL client i32s: the loc + size sums are checked —
/// unchecked they panicked debug builds, and a wrapped-negative sum PASSED the
/// `<=` bound in release.
pub fn region_in_output(region: Rectangle<i32, BufferCoord>, out_w: i32, out_h: i32) -> bool {
    region.size.w > 0
        && region.size.h > 0
        && region.loc.x >= 0
        && region.loc.y >= 0
        && region.loc.x.checked_add(region.size.w).is_some_and(|right| right <= out_w)
        && region.loc.y.checked_add(region.size.h).is_some_and(|bottom| bottom <= out_h)
}

/// Scale a client-supplied logical capture region up to physical (buffer)
/// coordinates. Client values are ADVERSARIAL i32s — `None` on any overflow
/// (the caller rejects the frame) rather than wrapping.
pub fn scale_region(
    region: Rectangle<i32, smithay::utils::Logical>,
    scale: i32,
) -> Option<Rectangle<i32, BufferCoord>> {
    Some(Rectangle::new(
        Point::from((region.loc.x.checked_mul(scale)?, region.loc.y.checked_mul(scale)?)),
        Size::from((region.size.w.checked_mul(scale)?, region.size.h.checked_mul(scale)?)),
    ))
}

/// Whether the region covers the entire output (the only region a dmabuf capture
/// supports — a sub-region dmabuf falls back to shm).
pub fn is_full_output(region: Rectangle<i32, BufferCoord>, out_w: i32, out_h: i32) -> bool {
    region.loc.x == 0 && region.loc.y == 0 && region.size.w == out_w && region.size.h == out_h
}

/// The output's capture buffer size: the raw mode rotated by the output
/// transform (a 90/270 panel captures H×W). `OutputDamageTracker::from_output`
/// renders at exactly this size, so the advertised + allocated buffers must
/// match it. Normal/180 = the raw mode.
///
/// This is deliberately PHYSICAL (full-resolution), not logical: the raw
/// `current_mode()` size is never divided by the output scale (unlike
/// `AtlasState::output_size`). wlr-screencopy captures at native output
/// resolution regardless of scale — that's the convention every wlr-screencopy
/// client (grim, wf-recorder, xdg-desktop-portal-wlr) expects, and matches
/// what `OutputDamageTracker::from_output` renders into (it also reads the
/// raw mode). At scale 1, physical == logical (no-op).
fn capture_size(output: &Output) -> Option<Size<i32, BufferCoord>> {
    let mode = output.current_mode()?;
    let t = output.current_transform();
    let s = t.transform_size(Size::<i32, Logical>::from((mode.size.w, mode.size.h)));
    Some(Size::from((s.w, s.h)))
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for AtlasState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }

    /// Sandboxed clients don't see screencopy (SEC-11).
    fn can_view(client: Client, _global_data: &()) -> bool {
        crate::handlers::security_context::may_use_privileged(&client)
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for AtlasState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                state.begin_screencopy(frame, overlay_cursor != 0, output, None, data_init);
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => {
                // Per wlr-screencopy-unstable-v1: "The region is given in
                // output logical coordinates, see xdg_output.logical_size" —
                // NOT buffer/physical coordinates. Tagged `Logical` here;
                // `begin_screencopy` converts to the physical capture buffer's
                // `BufferCoord` space once the output (and its scale) resolves.
                let region = Rectangle::<i32, Logical>::new(
                    Point::from((x, y)),
                    Size::from((width, height)),
                );
                state.begin_screencopy(frame, overlay_cursor != 0, output, Some(region), data_init);
            }
            zwlr_screencopy_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl AtlasState {
    /// Handle `capture_output`: resolve the output, init the frame, and either
    /// advertise the shm buffer (+ buffer_done) or fail it (unresolved output /
    /// winit / locked / no mode). `ScreencopyFrameData.output` is `Option`, so
    /// the new_id is always initialized and we never need a dummy Output.
    pub fn begin_screencopy(
        &mut self,
        frame: New<ZwlrScreencopyFrameV1>,
        overlay_cursor: bool,
        output: smithay::reexports::wayland_server::protocol::wl_output::WlOutput,
        region_req: Option<Rectangle<i32, Logical>>,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let resolved = Output::from_resource(&output);
        // Region defaults to the whole output (capture_output); a request
        // (capture_output_region) overrides it. Needs the mode for the full
        // case; with no mode we still init the frame, then fail below.
        let full = resolved
            .as_ref()
            .and_then(capture_size)
            .map(|s| Rectangle::new(Point::from((0, 0)), s))
            .unwrap_or_else(|| Rectangle::new(Point::from((0, 0)), Size::from((0, 0))));
        // `region_req` arrives in OUTPUT LOGICAL coordinates (the protocol's
        // contract — see the comment at the `CaptureOutputRegion` match arm);
        // `capture_size`/`full` above are PHYSICAL (buffer) coordinates. Scale
        // the request up by the output's integer scale before using it as a
        // `BufferCoord` region against the physical capture. Unresolved output
        // → 1 (irrelevant: `resolved` being `None` fails the frame right below
        // regardless of what `region` computed to). At scale 1 this is the
        // identity — logical == physical.
        let scale = resolved.as_ref().map(|o| o.current_scale().integer_scale()).unwrap_or(1);
        let region = match region_req {
            // A scale overflow (adversarial coordinates) degrades to the empty
            // region, which `region_in_output` below rejects → frame.failed().
            Some(r) => scale_region(r, scale)
                .unwrap_or_else(|| Rectangle::new(Point::from((0, 0)), Size::from((0, 0)))),
            None => full,
        };
        let frame = data_init
            .init(frame, ScreencopyFrameData { output: resolved.clone(), overlay_cursor, region });
        // Reject: unresolved output, nested winit (no service path → would hang
        // xdpw), or a locked session (best-effort; see spec edge cases).
        let Some(out) = resolved else {
            frame.failed();
            return;
        };
        if !self.is_session() || self.locked {
            frame.failed();
            return;
        }
        let Some(cap) = capture_size(&out) else {
            frame.failed();
            return;
        };
        if !region_in_output(region, cap.w, cap.h) {
            frame.failed();
            return;
        }
        let (w, h) = (region.size.w, region.size.h);
        let stride = w * 4;
        // shm buffer (event 0) is valid at every version. Advertise at the
        // REGION size.
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, stride as u32);
        // linux_dmabuf (event 5) + buffer_done (event 6) are v3-only — sending
        // them to a v1/v2 client (e.g. grim binds v1) is a protocol error
        // ("no event 5"). Gate on the negotiated frame version.
        if frame.version() >= 3 {
            frame.linux_dmabuf(Fourcc::Xrgb8888 as u32, w as u32, h as u32);
            frame.buffer_done();
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ScreencopyFrameData> for AtlasState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &ScreencopyFrameData,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer }
            | zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => {
                // Output must have resolved + still be capturable.
                let Some(out) = data.output.clone() else {
                    resource.failed();
                    return;
                };
                let Some(cap) = capture_size(&out) else {
                    resource.failed();
                    return;
                };
                if !state.is_session() || state.locked {
                    resource.failed();
                    return;
                }
                // Validate by buffer kind, against the capture REGION size.
                let region = data.region;
                let kind = match buffer_type(&buffer) {
                    Some(BufferType::Dma) => {
                        // dmabuf only for a full-output capture; a sub-region
                        // dmabuf falls back to shm.
                        if !is_full_output(region, cap.w, cap.h) {
                            resource.failed();
                            return;
                        }
                        let valid = smithay::wayland::dmabuf::get_dmabuf(&buffer)
                            .map(|d| {
                                dmabuf_dims_ok(
                                    d.width() as i32,
                                    d.height() as i32,
                                    d.format().code,
                                    region.size.w,
                                    region.size.h,
                                )
                            })
                            .unwrap_or(false);
                        if !valid {
                            resource.failed();
                            return;
                        }
                        CaptureKind::Dmabuf
                    }
                    Some(BufferType::Shm) => {
                        // Re-validate the region against the CURRENT capture size
                        // (the dmabuf arm above does the equivalent via
                        // is_full_output). A live output transform/mode change
                        // between buffer negotiation and this copy can shrink
                        // `cap`; copy_one_shm renders into a freshly-`cap`-sized
                        // offscreen and reads `region` from it, so a now-oversized
                        // stale region would read past the framebuffer and leak
                        // undefined GPU memory to the client (BUG-19).
                        if !region_in_output(region, cap.w, cap.h) {
                            resource.failed();
                            return;
                        }
                        let valid = smithay::wayland::shm::with_buffer_contents(
                            &buffer,
                            |_ptr, _len, spec| {
                                spec.format == wl_shm::Format::Xrgb8888
                                    && shm_dims_ok(
                                        spec.width,
                                        spec.height,
                                        spec.stride,
                                        region.size.w,
                                        region.size.h,
                                    )
                            },
                        )
                        .unwrap_or(false);
                        if !valid {
                            resource.failed();
                            return;
                        }
                        CaptureKind::Shm
                    }
                    _ => {
                        resource.failed();
                        return;
                    }
                };
                // One parked copy per client and output (SEC-14): a client
                // asking for more before the last is `ready` is flooding.
                let client = resource.client().map(|c| c.id());
                let parked = state
                    .screencopy_pending
                    .iter()
                    .map(|p| (p.frame.client().map(|c| c.id()), p.output.name()));
                if state.screencopy_pending.iter().any(|p| p.frame == *resource)
                    || has_parked_copy(parked, &client, &out.name())
                {
                    resource.failed();
                    return;
                }
                state.screencopy_pending.push(PendingScreencopy {
                    frame: resource.clone(),
                    output: out,
                    buffer,
                    kind,
                    overlay_cursor: data.overlay_cursor,
                    region,
                });
                // Drive a render so the parked capture is serviced even on a
                // static desktop (keeps a screen-share live now that the idle
                // poll is gone). The client's next `copy` drives the next frame.
                state.schedule_render();
            }
            zwlr_screencopy_frame_v1::Request::Destroy => {
                state.screencopy_pending.retain(|p| p.frame != *resource);
            }
            _ => {}
        }
    }
}

/// CLOCK_MONOTONIC now, split for `zwlr_screencopy_frame_v1.ready`.
fn monotonic_now() -> (u32, u32, u32) {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime with a valid clock id + our stack timespec.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    let secs = ts.tv_sec as u64;
    (((secs >> 32) as u32), (secs as u32), ts.tv_nsec as u32)
}

/// Service every parked capture whose output is `output`. `elements` is the
/// composited list, built cursor-first (the first `cursor_count` are the cursor,
/// the rest content). Per frame, `overlay_cursor` selects the full slice (cursor
/// + content) or just the content tail — no clone (`LayerElement` isn't Clone).
///
/// `pending` is `&mut state.screencopy_pending` (disjoint from the renderer).
///
/// Services at most [`MAX_COPIES_PER_FRAME`] captures and returns whether more
/// wait for this output: the caller schedules another frame for them.
pub fn service_screencopy(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::render::LayerElement],
    cursor_count: usize,
    pending: &mut Vec<PendingScreencopy>,
) -> bool {
    pending.retain(|p| p.frame.is_alive());
    let out_name = output.name();
    let (batch, more) = take_batch(pending, |p| p.output.name() == out_name, MAX_COPIES_PER_FRAME);
    for p in batch {
        // Honor the per-capture overlay_cursor: the cursor is the first
        // `cursor_count` elements (topmost). Drop them when not wanted. On a
        // non-pointed output `cursor_count == 0`, so both cases are the full
        // slice (no cursor there anyway).
        let frame_elements: &[crate::render::LayerElement] =
            if p.overlay_cursor { elements } else { &elements[cursor_count..] };
        match copy_one(renderer, output, frame_elements, &p) {
            Ok(()) => {}
            Err(e) => {
                tracing::warn!("screencopy capture failed: {e}");
                p.frame.failed();
            }
        }
    }
    more
}

/// How many parked captures one output frame services; the rest wait for the
/// next frame (SEC-14). Each costs a full offscreen render, so a flood of
/// frames used to stall the event loop for seconds.
const MAX_COPIES_PER_FRAME: usize = 4;

/// Whether `client` already has a capture parked for `output` (SEC-14). A
/// client gets one at a time per output: real capturers (the portal, grim,
/// wf-recorder) wait for `ready` before their next `copy`.
pub(crate) fn has_parked_copy<C: PartialEq, O: PartialEq>(
    parked: impl IntoIterator<Item = (C, O)>,
    client: &C,
    output: &O,
) -> bool {
    parked.into_iter().any(|(c, o)| c == *client && o == *output)
}

/// Remove and return the first `cap` items `is_for` selects, in order, and
/// whether selected items remain after them.
pub(crate) fn take_batch<T>(
    pending: &mut Vec<T>,
    is_for: impl Fn(&T) -> bool,
    cap: usize,
) -> (Vec<T>, bool) {
    let mut batch = Vec::new();
    let mut i = 0;
    while i < pending.len() {
        if !is_for(&pending[i]) {
            i += 1;
        } else if batch.len() == cap {
            return (batch, true);
        } else {
            batch.push(pending.remove(i));
        }
    }
    (batch, false)
}

/// Fail + drop every parked capture targeting `output_name` — called when that
/// output is torn down (unplug mid-capture). Its render loop is gone, so the
/// frames would otherwise wait forever, keeping the client hung and the
/// `Output` + client buffer alive.
pub fn fail_pending_for_output(pending: &mut Vec<PendingScreencopy>, output_name: &str) {
    pending.retain(|p| {
        if p.output.name() != output_name {
            return true;
        }
        if p.frame.is_alive() {
            p.frame.failed();
        }
        false
    });
}

fn copy_one(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::render::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    match p.kind {
        CaptureKind::Shm => copy_one_shm(renderer, output, elements, p),
        CaptureKind::Dmabuf => copy_one_dmabuf(renderer, output, elements, p),
    }
}

/// Zero-copy: render the composited `elements` directly into the client's
/// dmabuf, wait for the GPU, then `ready`. No `YInvert` — a direct render is
/// upright (unlike the shm `glReadPixels` path).
fn copy_one_dmabuf(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::render::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    // Own the dmabuf for the duration of the render+wait (Arc-cheap clone).
    let mut dmabuf = smithay::wayland::dmabuf::get_dmabuf(&p.buffer)
        .map_err(|e| format!("get_dmabuf: {e:?}"))?
        .clone();
    // Render into it; extract the owned SyncPoint before the framebuffer/tracker
    // borrows end.
    let sync = {
        let mut fb = renderer.bind(&mut dmabuf).map_err(|e| format!("bind dmabuf: {e}"))?;
        let mut dt = OutputDamageTracker::from_output(output);
        dt.render_output(renderer, &mut fb, 0, elements, [0.0, 0.0, 0.0, 1.0])
            .map_err(|e| format!("render_output: {e:?}"))?
            .sync
    };
    // The client reads the dmabuf after `ready`; make sure the GPU is done.
    renderer.wait(&sync).map_err(|e| format!("wait: {e}"))?;
    let (hi, lo, nsec) = monotonic_now();
    p.frame.ready(hi, lo, nsec);
    Ok(())
}

/// Fallback: render into an offscreen texture, read it back via ExportMem into
/// the client's shm buffer (with `YInvert`, since GL readback is bottom-up).
fn copy_one_shm(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::render::LayerElement],
    p: &PendingScreencopy,
) -> Result<(), String> {
    let full_size: Size<i32, BufferCoord> = capture_size(output).ok_or("output has no mode")?;
    let fourcc = Fourcc::Xrgb8888;
    let region = p.region;
    let (rw, rh) = (region.size.w, region.size.h);

    // Offscreen sized to the FULL output; render the full frame, then read back
    // only the requested region.
    let mut texture: GlesTexture =
        renderer.create_buffer(fourcc, full_size).map_err(|e| format!("create_buffer: {e}"))?;
    let mapping;
    {
        let mut fb = renderer.bind(&mut texture).map_err(|e| format!("bind: {e}"))?;
        let mut dt = OutputDamageTracker::from_output(output);
        dt.render_output(renderer, &mut fb, 0, elements, [0.0, 0.0, 0.0, 1.0])
            .map_err(|e| format!("render_output: {e:?}"))?;
        mapping = renderer
            .copy_framebuffer(&fb, region, fourcc)
            .map_err(|e| format!("copy_framebuffer: {e}"))?;
    }
    let pixels = renderer.map_texture(&mapping).map_err(|e| format!("map_texture: {e}"))?;

    // Copy the region into the client's (region-sized) shm buffer, honoring stride.
    let src_stride = (rw * 4) as usize;
    let copied = smithay::wayland::shm::with_buffer_contents_mut(&p.buffer, |ptr, len, spec| {
        let dst_stride = spec.stride as usize;
        let base = spec.offset as usize;
        // SAFETY: `ptr`/`len` describe the shm pool mapping for this buffer.
        let dst = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        for row in 0..rh as usize {
            let s = row * src_stride;
            let d = base + row * dst_stride;
            if s + src_stride > pixels.len() || d + src_stride > dst.len() {
                return false;
            }
            dst[d..d + src_stride].copy_from_slice(&pixels[s..s + src_stride]);
        }
        true
    })
    .map_err(|e| format!("shm access: {e}"))?;
    if !copied {
        return Err("buffer too small for copy".into());
    }

    // No YInvert: `render_output` produces an upright framebuffer and the
    // `copy_framebuffer` readback preserves that orientation here, so the buffer
    // we filled is already upright. (Hardware-verified: `GlesMapping::flipped()`
    // hardcodes `true`, but sending YInvert flipped grim's screenshot
    // upside-down — grim flips on the flag, and flip(upright) = upside-down.)
    // This matches the dmabuf path, which also sends no YInvert.
    let (hi, lo, nsec) = monotonic_now();
    p.frame.ready(hi, lo, nsec);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_waits_for_one_copy_per_output_at_a_time() {
        let parked = [(1, "DP-1"), (2, "DP-1")];
        assert!(has_parked_copy(parked, &1, &"DP-1"), "client 1 already waits on DP-1");
        assert!(!has_parked_copy(parked, &1, &"HDMI-A-1"), "another output is fine");
        assert!(!has_parked_copy(parked, &3, &"DP-1"), "another client is fine");
    }

    #[test]
    fn a_frame_services_a_bounded_batch_in_arrival_order() {
        // (output, frame) pairs; the frame for output 0 takes at most 2.
        let mut pending = vec![(0, 'a'), (1, 'x'), (0, 'b'), (0, 'c')];
        let (batch, more) = take_batch(&mut pending, |p| p.0 == 0, 2);
        assert_eq!(batch, vec![(0, 'a'), (0, 'b')]);
        assert!(more, "c still waits for the next frame");
        assert_eq!(pending, vec![(1, 'x'), (0, 'c')]);
        let (batch, more) = take_batch(&mut pending, |p| p.0 == 0, 2);
        assert_eq!(batch, vec![(0, 'c')]);
        assert!(!more);
        assert_eq!(pending, vec![(1, 'x')]);
    }

    #[test]
    fn matching_buffer_ok() {
        assert!(shm_dims_ok(1920, 1080, 1920 * 4, 1920, 1080));
    }

    #[test]
    fn padded_stride_ok() {
        assert!(shm_dims_ok(1920, 1080, 1920 * 4 + 64, 1920, 1080));
    }

    #[test]
    fn wrong_size_rejected() {
        assert!(!shm_dims_ok(1280, 1080, 1280 * 4, 1920, 1080));
        assert!(!shm_dims_ok(1920, 720, 1920 * 4, 1920, 1080));
    }

    #[test]
    fn short_stride_rejected() {
        assert!(!shm_dims_ok(1920, 1080, 1920 * 4 - 4, 1920, 1080));
    }

    #[test]
    fn zero_output_rejected() {
        assert!(!shm_dims_ok(0, 0, 0, 0, 0));
    }

    #[test]
    fn dmabuf_matching_ok() {
        assert!(dmabuf_dims_ok(1920, 1080, Fourcc::Xrgb8888, 1920, 1080));
    }

    #[test]
    fn dmabuf_wrong_format_rejected() {
        assert!(!dmabuf_dims_ok(1920, 1080, Fourcc::Argb8888, 1920, 1080));
    }

    #[test]
    fn dmabuf_wrong_size_rejected() {
        assert!(!dmabuf_dims_ok(1280, 1080, Fourcc::Xrgb8888, 1920, 1080));
        assert!(!dmabuf_dims_ok(1920, 720, Fourcc::Xrgb8888, 1920, 1080));
    }

    #[test]
    fn region_within_output_ok() {
        let r = Rectangle::new(Point::from((100, 50)), Size::from((200, 100)));
        assert!(region_in_output(r, 1920, 1080));
    }

    #[test]
    fn full_region_ok() {
        let r = Rectangle::new(Point::from((0, 0)), Size::from((1920, 1080)));
        assert!(region_in_output(r, 1920, 1080));
        assert!(is_full_output(r, 1920, 1080));
    }

    #[test]
    fn region_out_of_bounds_rejected() {
        assert!(!region_in_output(
            Rectangle::new(Point::from((0, 0)), Size::from((2000, 1080))),
            1920,
            1080
        ));
        assert!(!region_in_output(
            Rectangle::new(Point::from((-1, 0)), Size::from((100, 100))),
            1920,
            1080
        ));
        assert!(!region_in_output(
            Rectangle::new(Point::from((1900, 0)), Size::from((100, 100))),
            1920,
            1080
        ));
    }

    #[test]
    fn empty_region_rejected() {
        assert!(!region_in_output(
            Rectangle::new(Point::from((0, 0)), Size::from((0, 1080))),
            1920,
            1080
        ));
        assert!(!region_in_output(
            Rectangle::new(Point::from((0, 0)), Size::from((1920, 0))),
            1920,
            1080
        ));
    }

    #[test]
    fn sub_region_is_not_full_output() {
        assert!(!is_full_output(
            Rectangle::new(Point::from((10, 0)), Size::from((1910, 1080))),
            1920,
            1080
        ));
        assert!(!is_full_output(
            Rectangle::new(Point::from((0, 0)), Size::from((1280, 720))),
            1920,
            1080
        ));
    }

    #[test]
    fn region_i32_extremes_rejected_not_overflowed() {
        // Adversarial client coordinates: loc + size must not wrap. Unchecked,
        // x = i32::MAX, w = 1 panicked debug builds and wrapped NEGATIVE in
        // release — which PASSED the `<= out_w` bound.
        assert!(!region_in_output(
            Rectangle::new(Point::from((i32::MAX, 0)), Size::from((1, 1))),
            1920,
            1080
        ));
        assert!(!region_in_output(
            Rectangle::new(Point::from((0, i32::MAX)), Size::from((1, 1))),
            1920,
            1080
        ));
        assert!(!region_in_output(
            Rectangle::new(Point::from((1, 1)), Size::from((i32::MAX, i32::MAX))),
            1920,
            1080
        ));
    }

    #[test]
    fn scale_region_multiplies_each_component() {
        let r = Rectangle::<i32, smithay::utils::Logical>::new(
            Point::from((10, 20)),
            Size::from((30, 40)),
        );
        let scaled = scale_region(r, 2).expect("in-range scale");
        assert_eq!(scaled.loc, Point::from((20, 40)));
        assert_eq!(scaled.size, Size::from((60, 80)));
    }

    #[test]
    fn scale_region_overflow_is_none() {
        let r = Rectangle::<i32, smithay::utils::Logical>::new(
            Point::from((i32::MAX / 2, 0)),
            Size::from((100, 100)),
        );
        assert!(scale_region(r, 3).is_none());
    }
}
