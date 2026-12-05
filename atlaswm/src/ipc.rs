//! IPC: newline-delimited JSON over a Unix socket (spec:
//! docs/superpowers/specs/2026-06-12-m3d-ipc-design.md). The listener
//! and every client are calloop sources — single-threaded, no locks.
//! Wire types live in atlas-ipc; this module is dispatch + fan-out.

use std::cell::Cell;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::rc::Rc;
use std::time::Duration;

use atlas_ipc::{AnchorInfo, Event, MarkInfo, PlaneInfo, Request, Response, TagInfo, WindowInfo};
use atlas_layout::{Layout, WindowId};
use smithay::reexports::calloop::{
    generic::Generic,
    timer::{TimeoutAction, Timer},
    Interest, LoopHandle, Mode, PostAction, RegistrationToken,
};

use crate::state::AtlasState;

/// Per-subscriber bounded outbox: a bar that stops reading gets
/// disconnected rather than stalling the compositor.
const MAX_OUTBOX: usize = 256;

/// Per-client read buffer cap, generously above any legal request line;
/// a client streaming newline-free garbage is cut, per the spec's
/// a-client-can-never-hurt-the-session rule.
const MAX_REQUEST_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub struct Ipc {
    /// Bound socket path, for unlink on shutdown. None = IPC disabled.
    pub path: Option<std::path::PathBuf>,
    next_client: u64,
    subscribers: Vec<Subscriber>,
    /// Last focus emitted, to diff in sync_layout without spamming.
    pub last_focus: Option<Option<WindowId>>,
    /// Last per-output plane mapping emitted, to diff in sync_layout without
    /// spamming. Keyed by stable `OutputId` (NOT connector name): the fast
    /// no-change path must not call `Output::name()`, which locks the Output
    /// mutex and clones a String per output per sync (cf. PERF-11).
    pub last_output_planes: Vec<(crate::state::OutputId, crate::state::PlaneId)>,
    /// The event loop, to watch a subscriber's socket for writability while
    /// it has a backlog (BUG-51). Set by `init`; None in unit tests.
    handle: Option<LoopHandle<'static, AtlasState>>,
}

struct Subscriber {
    id: u64,
    stream: UnixStream,
    /// Queued bytes (NOT `String`): a partial nonblocking `write` returns a
    /// BYTE count, and advancing a `String` by a byte offset that lands inside
    /// a multibyte UTF-8 char (window titles/tags are UTF-8) panics. Bytes make
    /// the advance (`drain(..n)`) always valid.
    outbox: VecDeque<Vec<u8>>,
    /// A write watch is registered for this subscriber's backlog.
    write_watch: bool,
}

/// What a backlog flush left (`Ipc::flush_backlog`).
#[derive(Debug, PartialEq, Eq)]
enum Backlog {
    /// Bytes still wait for the socket.
    Pending,
    /// Everything went out; the write watch can go.
    Drained,
    /// The subscriber was dropped (or already gone).
    Gone,
}

impl Ipc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue an event to every subscriber and flush what fits.
    pub fn emit(&mut self, ev: &Event) {
        if self.subscribers.is_empty() {
            return;
        }
        let line = match serde_json::to_string(ev) {
            Ok(l) => l,
            Err(_) => return,
        };
        self.subscribers.retain_mut(|s| s.push_line(&line));
        self.watch_backlogs();
    }

    /// Watch the socket of each subscriber left with a backlog (WouldBlock or
    /// a partial write) for writability, so its tail goes out as soon as it
    /// reads again, not on the next event (BUG-51). The watch flushes and
    /// removes itself once the backlog is empty, so an idle session has none.
    fn watch_backlogs(&mut self) {
        let Some(handle) = self.handle.as_ref() else {
            return;
        };
        for sub in &mut self.subscribers {
            if sub.write_watch || sub.outbox.is_empty() {
                continue;
            }
            let Ok(stream) = sub.stream.try_clone() else {
                continue;
            };
            let id = sub.id;
            let source = Generic::new(stream, Interest::WRITE, Mode::Level);
            if handle
                .insert_source(source, move |_, _, data: &mut AtlasState| {
                    Ok(match data.ipc.flush_backlog(id) {
                        Backlog::Pending => PostAction::Continue,
                        Backlog::Drained | Backlog::Gone => PostAction::Remove,
                    })
                })
                .is_ok()
            {
                sub.write_watch = true;
            }
        }
    }

    /// Flush subscriber `id`'s backlog (its socket became writable).
    fn flush_backlog(&mut self, id: u64) -> Backlog {
        let Some(i) = self.subscribers.iter().position(|s| s.id == id) else {
            return Backlog::Gone;
        };
        let sub = &mut self.subscribers[i];
        if !sub.flush() {
            self.subscribers.remove(i);
            return Backlog::Gone;
        }
        if sub.outbox.is_empty() {
            sub.write_watch = false;
            Backlog::Drained
        } else {
            Backlog::Pending
        }
    }

    fn drop_subscriber(&mut self, id: u64) {
        self.subscribers.retain(|s| s.id != id);
    }
}

impl Subscriber {
    /// Returns false when the subscriber must be dropped (overflow or
    /// hard IO error).
    fn push_line(&mut self, line: &str) -> bool {
        if self.outbox.len() >= MAX_OUTBOX {
            // Best-effort goodbye; then gone. Shut the socket down so
            // the calloop read source (holding the original fd) wakes
            // with EOF and removes itself — dropping our clone alone
            // would leave a resumed-but-lagged bar hanging forever.
            let _ = self.stream.write_all(b"{\"error\":\"lagged\"}\n");
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
            return false;
        }
        self.outbox.push_back(format!("{line}\n").into_bytes());
        self.flush()
    }

    fn flush(&mut self) -> bool {
        while let Some(front) = self.outbox.front() {
            match self.stream.write(front) {
                Ok(n) if n == front.len() => {
                    self.outbox.pop_front();
                }
                Ok(0) => {
                    // Wrote nothing but bytes remain: the peer isn't accepting
                    // (and it's not WouldBlock) — treat as a hard failure and
                    // drop, not as live progress (else a stalled subscriber
                    // lingers with unchanged queued output forever).
                    tracing::warn!(
                        subscriber = self.id,
                        "IPC subscriber flush wrote 0 bytes (peer not accepting), dropping"
                    );
                    let _ = self.stream.shutdown(std::net::Shutdown::Both);
                    return false;
                }
                Ok(n) => {
                    // Partial write: drop the n bytes sent. Byte-indexed drain —
                    // safe regardless of UTF-8 char boundaries (see `outbox`).
                    self.outbox.front_mut().unwrap().drain(..n);
                    return true; // partial write: stop, stay alive
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return true,
                Err(e) => {
                    // Hard write error: shut down so the read source
                    // sees EOF and removes itself (see push_line).
                    tracing::warn!(
                        subscriber = self.id,
                        "IPC subscriber flush write failed, dropping: {e}"
                    );
                    let _ = self.stream.shutdown(std::net::Shutdown::Both);
                    return false;
                }
            }
        }
        true
    }
}

/// One `query windows` row's pre-rendered metadata: (id, title, app_id,
/// plane, tags). Read by the caller from the xdg toplevel role data,
/// `window_plane`, and `window_tags` so `windows_json` stays pure on Layout.
pub type WindowEntry = (WindowId, Option<String>, Option<String>, u64, Vec<String>);

/// Build the `query windows` JSON from pre-read [`WindowEntry`] metadata.
///
/// Each row's geometry/floating come from that window's HOME-plane layout
/// (looked up by plane id in `layouts`), so windows on non-active planes
/// report their real slot instead of null/false. `focused` is the single
/// globally-focused window (the active view's focus), not per-plane.
pub fn windows_json(
    entries: &[WindowEntry],
    layouts: &[(u64, &Layout)],
    focused: Option<WindowId>,
    fullscreen: Option<WindowId>,
) -> serde_json::Value {
    // One placement walk per plane, not one `rect_of` walk per window (that
    // was quadratic in the window count: ~12 ms at 512 windows).
    let placed: Vec<(u64, &Layout, std::collections::HashMap<WindowId, atlas_layout::Rect>)> =
        layouts.iter().map(|(plane, l)| (*plane, *l, l.placement_map())).collect();
    let rows: Vec<WindowInfo> = entries
        .iter()
        .map(|(id, title, app_id, plane, tags)| {
            let id = *id;
            let home = placed.iter().find(|entry| entry.0 == *plane);
            let layout = home.map(|entry| entry.1);
            let rect = home.and_then(|entry| entry.2.get(&id).copied());
            WindowInfo {
                id: id.raw(),
                x: rect.map(|r| r.x),
                y: rect.map(|r| r.y),
                w: rect.map(|r| r.w),
                h: rect.map(|r| r.h),
                floating: layout.map(|l| l.is_floating(id)).unwrap_or(false),
                fullscreen: fullscreen == Some(id),
                focused: focused == Some(id),
                title: title.clone(),
                app_id: app_id.clone(),
                plane: *plane,
                tags: tags.clone(),
            }
        })
        .collect();
    serde_json::to_value(rows).expect("WindowInfo serializes")
}

/// Title/app_id from a window's xdg toplevel role data. Both None for
/// a never-set title or a surface without the toplevel role data.
pub(crate) fn toplevel_meta(window: &smithay::desktop::Window) -> (Option<String>, Option<String>) {
    use smithay::wayland::compositor;
    use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
    // X11 windows have no xdg toplevel — read their title + WM_CLASS directly so
    // `query windows` reports them. The WM_CLASS class is the app-id analogue
    // (window rules match against it). Empty strings (unset) become None.
    if let Some(x11) = window.x11_surface() {
        let non_empty = |s: String| (!s.is_empty()).then_some(s);
        return (non_empty(x11.title()), non_empty(x11.class()));
    }
    let Some(toplevel) = window.toplevel() else {
        return (None, None);
    };
    compositor::with_states(toplevel.wl_surface(), |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|d| d.lock().ok())
            .map(|attrs| (attrs.title.clone(), attrs.app_id.clone()))
            .unwrap_or((None, None))
    })
}

pub fn viewport_json(viewport: &atlas_layout::Viewport) -> serde_json::Value {
    let vp = viewport.pan_point();
    let size = viewport.size();
    serde_json::json!({"x": vp.x, "y": vp.y, "w": size.w, "h": size.h, "zoom": viewport.zoom()})
}

/// Bind the socket and register the accept source. Failures warn and
/// leave IPC disabled — never the session's problem.
pub fn init(state: &mut AtlasState, loop_handle: &LoopHandle<'static, AtlasState>) {
    state.ipc.handle = Some(loop_handle.clone());
    let name = state.socket_name.to_string_lossy().into_owned();
    let Some(path) = atlas_ipc::socket_path(&name) else {
        tracing::warn!("XDG_RUNTIME_DIR unset: IPC disabled");
        return;
    };
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            tracing::warn!("IPC disabled, cannot create {}: {e}", dir.display());
            return;
        }
    }
    let _ = std::fs::remove_file(&path); // stale socket from a crash
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("IPC disabled, cannot bind {}: {e}", path.display());
            return;
        }
    };
    if let Err(e) = listener.set_nonblocking(true) {
        tracing::warn!("IPC disabled, cannot set nonblocking: {e}");
        let _ = std::fs::remove_file(&path);
        return;
    }
    // Children (terminals → scripts → atlasctl) find us without discovery.
    // Must run before any thread exists (winit/EGL spawn later in main):
    // set_var is only sound single-threaded.
    std::env::set_var("ATLASWM_SOCKET", &path);
    state.ipc.path = Some(path.clone());

    let handle = loop_handle.clone();
    // On fd exhaustion (EMFILE/ENFILE) the pending connection can't be drained,
    // so this Level-triggered source's fd stays readable and calloop would
    // re-fire it every loop iteration — a 100% CPU spin plus a per-iteration log
    // flood — until fds free up. Instead we DISABLE the source and re-enable it
    // after a 1s backoff, so accept is retried at most once a second (BUG-17).
    // The callback learns its own token via `accept_token`, set right after
    // `insert_source` returns (before any event is dispatched).
    let accept_token: Rc<Cell<Option<RegistrationToken>>> = Rc::new(Cell::new(None));
    let token_for_cb = accept_token.clone();
    let insert = loop_handle.insert_source(
        Generic::new(listener, Interest::READ, Mode::Level),
        move |_, listener, data| {
            // Accept every pending client; register each as its own source.
            // (NoIoDrop derefs to &UnixListener; accept takes &self.)
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // The socket already lives in a 0700 runtime dir, but
                        // verify the peer's uid too (defence in depth): the IPC
                        // can quit/close/spawn, so a process under another uid
                        // must never drive it. Fails closed on any mismatch.
                        if !peer_uid_ok(&stream) {
                            continue;
                        }
                        let _ = stream.set_nonblocking(true);
                        let id = data.ipc.next_client;
                        data.ipc.next_client += 1;
                        register_client(&handle, stream, id);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => {
                        // fd exhaustion and friends: disable the source and
                        // re-enable it after a backoff so we stop hammering.
                        tracing::warn!("IPC accept error, backing off 1s: {e}");
                        if let Some(token) = token_for_cb.get() {
                            let _ = data.loop_handle.insert_source(
                                Timer::from_duration(Duration::from_secs(1)),
                                move |_, _, data: &mut AtlasState| {
                                    let _ = data.loop_handle.enable(&token);
                                    TimeoutAction::Drop
                                },
                            );
                            return Ok(PostAction::Disable);
                        }
                        // Token not recorded yet (can't happen post-startup) —
                        // fall back to Continue rather than a permanent disable.
                        break;
                    }
                }
            }
            Ok(PostAction::Continue)
        },
    );
    match insert {
        Ok(token) => accept_token.set(Some(token)),
        Err(e) => {
            tracing::warn!("IPC disabled, accept source failed: {e}");
            state.ipc.path = None;
            let _ = std::fs::remove_file(&path);
            return;
        }
    }
    tracing::info!("IPC listening on {}", path.display());
}

/// True if the connecting peer's uid is our own euid. Defence in depth on top
/// of the 0700 runtime dir, via SO_PEERCRED — so a process under another uid
/// can never drive quit/close/spawn. (std's `UnixStream::peer_cred` is still
/// nightly-only, so go through libc.) Fails closed: any error → reject.
fn peer_uid_ok(stream: &UnixStream) -> bool {
    use std::os::unix::io::AsRawFd;
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut libc::ucred as *mut libc::c_void,
            &mut len,
        )
    };
    if rc != 0 {
        tracing::warn!("IPC: SO_PEERCRED failed, rejecting connection");
        return false;
    }
    let ours = unsafe { libc::geteuid() };
    if cred.uid != ours {
        tracing::warn!("IPC: rejecting connection from uid {} (expected {ours})", cred.uid);
        return false;
    }
    true
}

fn register_client(handle: &LoopHandle<'static, AtlasState>, stream: UnixStream, id: u64) {
    let mut buf: Vec<u8> = Vec::new(); // the closure owns this client's read buffer
    let mut subscribed = false;
    if handle
        .insert_source(Generic::new(stream, Interest::READ, Mode::Level), move |_, stream, data| {
            // calloop 0.14 hands the IO object as &mut NoIoDrop<T>;
            // &UnixStream implements Read/Write, so deref safely.
            let mut reader: &UnixStream = stream;
            let mut chunk = [0u8; 4096];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => {
                        // EOF: a fire-and-forget client (`echo .. | nc -U`)
                        // may have shut down before we read — still
                        // process its buffered lines; its reply write
                        // may fail, which is fine on this path.
                        let _ = process_lines(&mut buf, &mut subscribed, data, stream, id);
                        data.ipc.drop_subscriber(id);
                        return Ok(PostAction::Remove);
                    }
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.len() > MAX_REQUEST_BYTES {
                            let mut writer: &UnixStream = stream;
                            let _ = writer.write_all(b"{\"error\":\"request line too long\"}\n");
                            data.ipc.drop_subscriber(id);
                            return Ok(PostAction::Remove);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        data.ipc.drop_subscriber(id);
                        return Ok(PostAction::Remove);
                    }
                }
            }
            if !process_lines(&mut buf, &mut subscribed, data, stream, id) {
                data.ipc.drop_subscriber(id);
                return Ok(PostAction::Remove);
            }
            Ok(PostAction::Continue)
        })
        .is_err()
    {
        tracing::warn!("IPC client {id}: source registration failed");
    }
}

/// Dispatch every complete line in `buf`, writing each reply in order.
/// Bytes are framed on b'\n' BEFORE utf-8 conversion, so a multi-byte
/// char split across read chunks stays intact in the buffer. Returns
/// false when a reply write failed (caller drops the client).
fn process_lines(
    buf: &mut Vec<u8>,
    subscribed: &mut bool,
    state: &mut AtlasState,
    stream: &UnixStream,
    id: u64,
) -> bool {
    while let Some(nl) = buf.iter().position(|&b| b == b'\n') {
        let raw: Vec<u8> = buf.drain(..=nl).collect();
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim();
        if line.is_empty() || *subscribed {
            continue; // subscribed connections are one-way
        }
        let reply = handle_request(state, line, stream, id, subscribed);
        if let Some(reply) = reply {
            let mut out = serde_json::to_string(&reply).expect("Response serializes");
            out.push('\n');
            let mut writer: &UnixStream = stream;
            if let Err(e) = writer.write_all(out.as_bytes()) {
                // A one-shot query client that won't accept its reply
                // (near-unreachable: tiny reply, large socket buffer). Fast-fail
                // by dropping — there's no outbox to retry into, so keeping it
                // would only hang the client on a partial reply. WouldBlock is
                // logged distinctly so a real occurrence is diagnosable.
                tracing::warn!(client = id, "IPC reply write failed, dropping client: {e}");
                return false;
            }
        }
    }
    true
}

/// None = no response line (the subscribe path answers with a snapshot
/// Event instead).
fn handle_request(
    state: &mut AtlasState,
    line: &str,
    stream: &UnixStream,
    id: u64,
    subscribed: &mut bool,
) -> Option<Response> {
    let req: Request = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => {
            return Some(Response::Err {
                error: format!(
                    "bad request: {e}; expected one of {{\"action\":..}}, {{\"query\":..}}, {{\"subscribe\":true}}"
                ),
            })
        }
    };
    match req {
        Request::Action { action } => {
            match crate::config::parse_action(&action, state.config.pan_step) {
                Ok(a) => match action_rejection(&a, &state.config) {
                    Some(error) => Some(Response::Err { error }),
                    // The session state refuses it (locked, no monitor,
                    // overview): say so instead of OK (external review A3).
                    None => match state.action_blocked(&a) {
                        Some(reason) => Some(Response::Err { error: reason.into() }),
                        None => {
                            state.handle_action(a, crate::input::ActionSource::Ipc);
                            Some(Response::Ok { ok: serde_json::Value::Null })
                        }
                    },
                },
                Err(e) => Some(Response::Err { error: e }),
            }
        }
        Request::Query { query } => Some(run_query(state, &query)),
        Request::Subscribe { subscribe: true } => {
            let Ok(clone) = stream.try_clone() else {
                return Some(Response::Err { error: "cannot clone stream".into() });
            };
            let mut sub =
                Subscriber { id, stream: clone, outbox: VecDeque::new(), write_watch: false };
            let snap = snapshot(state);
            let line = serde_json::to_string(&snap).expect("Event serializes");
            if sub.push_line(&line) {
                state.ipc.subscribers.push(sub);
                state.ipc.watch_backlogs();
            }
            *subscribed = true;
            None
        }
        Request::Subscribe { subscribe: false } => {
            Some(Response::Err { error: "subscribe must be true".into() })
        }
    }
}

/// Config-aware validation `parse_action` can't do alone: config-file
/// binds to unknown submaps are rejected at parse time, but IPC actions
/// arrive later — dispatching `submap:typo` would put the keyboard in a
/// modal state with no bind table (everything swallowed until Escape).
fn action_rejection(
    action: &crate::input::KeyAction,
    config: &crate::config::Config,
) -> Option<String> {
    match action {
        crate::input::KeyAction::Submap(name) if config.submap(name).is_none() => {
            Some(format!("unknown submap {name:?}"))
        }
        _ => None,
    }
}

pub fn snapshot(state: &AtlasState) -> Event {
    Event::Snapshot {
        submap: state.active_submap.clone(),
        r#mod: mod_name(state.resolved_mod()),
        focused: state.active_layout().focused().map(|w| w.raw()),
        active_plane: state.active.0,
        gather: state.gather.as_ref().map(|g| g.tag.clone()),
        summon: state.summon.as_ref().map(|s| s.tag.clone()),
        overview: state.overview,
        planes: state.planes.iter().map(|p| p.id.0).collect(),
        outputs: output_plane_infos(state),
    }
}

/// Per-output attached-plane rows for the snapshot (M5 Phase 3d): each
/// monitor's connector name + the plane it shows, with the active output
/// flagged. A per-monitor bar reads its own row by connector name.
fn output_plane_infos(state: &AtlasState) -> Vec<atlas_ipc::OutputPlaneInfo> {
    state
        .outputs
        .iter()
        .map(|o| atlas_ipc::OutputPlaneInfo {
            name: o.output.name(),
            plane: o.attached.0,
            active: o.id == state.active_output,
        })
        .collect()
}

pub fn mod_name(m: crate::config::ModKey) -> String {
    match m {
        crate::config::ModKey::Super => "super".into(),
        _ => "alt".into(),
    }
}

fn run_query(state: &mut AtlasState, query: &str) -> Response {
    let ok = match query {
        "windows" => {
            // Window metadata (title/app_id/tags clones) is built ONLY for the
            // "windows" query — cheap queries (focused/viewport/submap/mod/…)
            // must not scan + clone every window.
            let entries: Vec<WindowEntry> = state
                .windows
                .iter()
                .map(|(id, win)| {
                    let (title, app_id) = toplevel_meta(win);
                    let plane = state.window_plane.get(id).map(|p| p.0).unwrap_or(0);
                    let tags = crate::tags::window_tags_vec(&state.window_tags, *id);
                    (*id, title, app_id, plane, tags)
                })
                .collect();
            // Each window's geometry comes from its home-plane layout, so
            // non-active-plane windows report their real slot (not null).
            let layouts: Vec<(u64, &Layout)> =
                state.planes.iter().map(|p| (p.id.0, &p.layout)).collect();
            let focused = state.active_layout().focused();
            windows_json(&entries, &layouts, focused, state.fullscreen)
        }
        "focused" => serde_json::json!(state.active_layout().focused().map(|w| w.raw())),
        // viewport() returns None when headless (last monitor unplugged).
        // Bar clients (waybar/noctalia) poll IPC continuously, so this arm
        // is the most reachable path while the last monitor is disconnected.
        "viewport" => match state.viewport() {
            Some(vp) => viewport_json(vp),
            None => serde_json::Value::Null,
        },
        "submap" => serde_json::json!(state.active_submap),
        "mod" => serde_json::json!(mod_name(state.resolved_mod())),
        "planes" => {
            let rows: Vec<PlaneInfo> = state
                .planes
                .iter()
                .map(|p| PlaneInfo {
                    id: p.id.0,
                    name: p.name.clone(),
                    active: p.id == state.active,
                    windows: state.window_plane.values().filter(|&&pl| pl == p.id).count() as u32,
                    focused: p.layout.focused().map(|w| w.raw()),
                })
                .collect();
            serde_json::to_value(rows).expect("PlaneInfo serializes")
        }
        "tags" => {
            let rows: Vec<TagInfo> = crate::tags::aggregate(&state.window_tags)
                .into_iter()
                .map(|(name, windows)| TagInfo { name, windows: windows as u32 })
                .collect();
            serde_json::to_value(rows).expect("TagInfo serializes")
        }
        "anchors" => {
            let rows =
                crate::anchors::anchors_vec(state.planes.iter().map(|p| (p.id.0, &p.anchors)));
            let infos: Vec<AnchorInfo> = rows
                .into_iter()
                .map(|r| AnchorInfo { plane: r.plane, name: r.name, x: r.x, y: r.y })
                .collect();
            serde_json::to_value(infos).expect("AnchorInfo serializes")
        }
        "marks" => {
            let rows = crate::marks::marks_vec(
                &state.global_marks,
                state.planes.iter().map(|p| (p.id.0, &p.marks)),
                |id| state.window_plane.get(&id).map(|p| p.0).unwrap_or(0),
            );
            let infos: Vec<MarkInfo> = rows
                .into_iter()
                .map(|r| MarkInfo {
                    scope: r.scope,
                    name: r.name,
                    window: r.window,
                    plane: r.plane,
                })
                .collect();
            serde_json::to_value(infos).expect("MarkInfo serializes")
        }
        "gather" => serde_json::json!(state.gather.as_ref().map(|g| g.tag.clone())),
        "summon" => serde_json::json!(state.summon.as_ref().map(|s| s.tag.clone())),
        "overview" => serde_json::json!(state.overview),
        "version" => serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "rev": crate::GIT_REV,
        }),
        "default-config" => serde_json::json!(crate::config::DEFAULT_CONFIG),
        // The resolved bind table (FUNC-08 discoverability): what a bar, rofi
        // or wofi needs to render a cheatsheet. Keys and verbs as written in
        // the config; `mod` says what `Mod` means on this backend.
        "binds" => crate::config::binds_json(&state.config, state.is_session()),
        "scanout" => {
            // Per-output direct-scanout state (DRM only; empty nested/winit).
            // `rendered=false` means no frame observed yet for that output.
            let mut rows = Vec::new();
            if let Some(crate::backend::Backend::Drm(backend)) = state.backend.as_ref() {
                for dev in backend.devices.values() {
                    for surf in dev.surfaces.values() {
                        let output = state
                            .index_of_output(surf.output_id)
                            .and_then(|i| state.outputs.get(i))
                            .map(|o| o.output.name())
                            .unwrap_or_default();
                        let s = surf.last_scanout;
                        rows.push(serde_json::json!({
                            "output": output,
                            "primary_scanout": s.map(|s| s.primary_scanout).unwrap_or(false),
                            "overlays": s.map(|s| s.overlays).unwrap_or(0),
                            "cursor_plane": s.map(|s| s.cursor_plane).unwrap_or(false),
                            "rendered": s.is_some(),
                        }));
                    }
                }
            }
            // Fullscreen scanout diagnostic: why is the fullscreen window not
            // directly scanned out? Null when no window is fullscreen.
            // Read-only; behaviour-neutral (no render decision uses this).
            let fullscreen = state.fullscreen_diag().map(|d| {
                serde_json::json!({
                    "id": d.id,
                    "buffer": [d.buffer.0, d.buffer.1],
                    "output": [d.output.0, d.output.1],
                    "spans": d.spans,
                    "opaque": d.opaque,
                    "format": d.format,
                    "modifier": d.modifier,
                })
            });
            serde_json::json!({ "outputs": rows, "fullscreen": fullscreen })
        }
        other => return Response::Err { error: format!("unknown query {other:?}") },
    };
    Response::Ok { ok }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_layout::{Layout, Size};

    fn layout() -> (Layout, Vec<atlas_layout::WindowId>) {
        let mut l = Layout::new(Size { w: 1280, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window();
        (l, vec![a, b])
    }

    #[test]
    fn windows_query_reports_rects_flags_and_focus() {
        let (l, ids) = layout();
        // First window carries a tag; second is untagged.
        let entries: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let tags = if i == 0 { vec!["x".to_string()] } else { vec![] };
                (id, None, None, 0u64, tags)
            })
            .collect();
        let v = windows_json(&entries, &[(0, &l)], l.focused(), None);
        let rows: Vec<atlas_ipc::WindowInfo> = serde_json::from_value(v).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, ids[0].raw());
        assert_eq!((rows[0].x, rows[0].w), (Some(0), Some(640)));
        assert!(!rows[0].floating && !rows[0].fullscreen && !rows[0].focused);
        assert!(rows[1].focused, "second insert holds focus");
        assert_eq!((rows[0].title.as_deref(), rows[0].app_id.as_deref()), (None, None));
        assert_eq!(rows[0].tags, vec!["x".to_string()], "tags ride through to the row");
        assert!(rows[1].tags.is_empty(), "untagged window has an empty tags vec");
    }

    #[test]
    fn windows_query_marks_fullscreen_and_hidden_tabs() {
        // a; b below a; toggle_tabbed → one Tabs cell, b the active tab.
        let mut l = Layout::new(Size { w: 1280, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed();
        let v = windows_json(
            &[
                (a, Some("kitty".into()), Some("kitty".into()), 0, vec![]),
                (b, None, None, 0, vec![]),
            ],
            &[(0, &l)],
            l.focused(),
            Some(a),
        );
        let rows: Vec<atlas_ipc::WindowInfo> = serde_json::from_value(v.clone()).unwrap();
        let ra = &rows[0];
        assert!(ra.fullscreen);
        assert_eq!(ra.x, None, "hidden tab has no rect");
        assert!(rows[1].x.is_some(), "active tab is placed");
        // Metadata rides through to the wire JSON, nulls included.
        assert_eq!(v[0]["title"], serde_json::json!("kitty"));
        assert_eq!(v[0]["app_id"], serde_json::json!("kitty"));
        assert_eq!(v[1]["title"], serde_json::Value::Null);
        assert_eq!(v[1]["app_id"], serde_json::Value::Null);
    }

    #[test]
    fn windows_query_reports_geometry_per_home_plane() {
        // Two planes, one window on each. A window must report the geometry of
        // ITS home plane's layout, not whichever layout happens to be active —
        // the non-active-plane window used to come back with null x/y/w/h.
        let mut p0 = Layout::new(Size { w: 1280, h: 800 });
        let a = p0.insert_window();
        let mut p1 = Layout::new(Size { w: 1280, h: 800 });
        let b = p1.insert_window();
        let entries = vec![(a, None, None, 0u64, vec![]), (b, None, None, 1u64, vec![])];
        // p0 is "active" (focus + the layout that would have been passed
        // before). The fix resolves each row against its own plane.
        let v = windows_json(&entries, &[(0, &p0), (1, &p1)], p0.focused(), None);
        let rows: Vec<atlas_ipc::WindowInfo> = serde_json::from_value(v).unwrap();
        assert_eq!(rows[0].plane, 0);
        assert!(rows[0].x.is_some() && rows[0].w.is_some(), "active-plane window placed");
        assert_eq!(rows[1].plane, 1);
        assert!(
            rows[1].x.is_some() && rows[1].w.is_some(),
            "non-active-plane window reports its real slot, not null"
        );
    }

    #[test]
    fn viewport_query_shape() {
        let v = atlas_layout::Viewport::new(Size { w: 1280, h: 800 });
        assert_eq!(
            viewport_json(&v),
            serde_json::json!({"x": 0, "y": 0, "w": 1280, "h": 800, "zoom": 1.0})
        );
    }

    #[test]
    fn mod_name_reflects_resolved_mod() {
        use crate::config::ModKey;
        // Default config: mod is Auto → Alt nested (winit), Super on a
        // real session (DRM).
        let c = crate::config::Config::default();
        assert_eq!(c.resolved_mod_for(false), ModKey::Alt);
        assert_eq!(c.resolved_mod_for(true), ModKey::Super);
        assert_eq!(mod_name(c.resolved_mod_for(false)), "alt");
        assert_eq!(mod_name(c.resolved_mod_for(true)), "super");
        // An explicit override wins regardless of backend.
        let c = crate::config::Config::parse(r#"mod "super""#).unwrap();
        assert_eq!(c.resolved_mod_for(false), ModKey::Super);
        assert_eq!(mod_name(c.resolved_mod_for(false)), "super");
        let c = crate::config::Config::parse(r#"mod "alt""#).unwrap();
        assert_eq!(c.resolved_mod_for(true), ModKey::Alt);
        assert_eq!(mod_name(c.resolved_mod_for(true)), "alt");
    }

    #[test]
    fn subscriber_outbox_clamps_and_survives_wouldblock() {
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        a.set_nonblocking(true).unwrap();
        b.set_nonblocking(true).unwrap();
        let mut sub = Subscriber { id: 0, stream: a, outbox: VecDeque::new(), write_watch: false };

        // A small line writes straight through the kernel buffer.
        assert!(sub.push_line("{\"hello\":1}"));
        assert!(sub.outbox.is_empty(), "small line written through");

        // Nobody reads from `b`: large lines eventually hit WouldBlock
        // and start queueing — the subscriber must stay alive.
        let big = "x".repeat(8 * 1024);
        let mut queued = false;
        for _ in 0..10_000 {
            assert!(sub.push_line(&big), "WouldBlock must not kill the subscriber");
            if !sub.outbox.is_empty() {
                queued = true;
                break;
            }
        }
        assert!(queued, "kernel buffer should fill well before 10k pushes");

        // Keep pushing: once MAX_OUTBOX is exceeded the push reports dead.
        let mut overflowed = false;
        for _ in 0..=MAX_OUTBOX {
            if !sub.push_line(&big) {
                overflowed = true;
                break;
            }
        }
        assert!(overflowed, "overflowing push must return false");

        // The overflow path must shut the connection down, not just
        // report dead: drain the peer's pending bytes until EOF.
        // Nonblocking read: retry briefly on WouldBlock.
        let mut reader: &std::os::unix::net::UnixStream = &b;
        let mut chunk = [0u8; 16 * 1024];
        let mut eof = false;
        for _ in 0..10_000 {
            match reader.read(&mut chunk) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(_) => {} // draining buffered data
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => panic!("unexpected read error: {e}"),
            }
        }
        assert!(eof, "peer must observe EOF: overflow shuts the socket down");
    }

    #[test]
    fn a_backlog_drains_when_the_reader_resumes_without_a_new_event() {
        // BUG-51: a subscriber that stopped reading (WouldBlock) used to get
        // its queued tail only on the NEXT event. Once it reads again, a
        // flush (driven by the write watch) must deliver everything.
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        a.set_nonblocking(true).unwrap();
        b.set_nonblocking(true).unwrap();
        let mut ipc = Ipc::new();
        ipc.subscribers.push(Subscriber {
            id: 7,
            stream: a,
            outbox: VecDeque::new(),
            write_watch: false,
        });
        let big = "x".repeat(8 * 1024);
        let mut sent = 0usize;
        while ipc.subscribers[0].outbox.is_empty() {
            ipc.emit(&Event::Plane { change: big.clone(), id: 0 });
            sent += 1;
            assert!(sent < 10_000, "the kernel buffer should fill");
        }
        // The reader resumes: read until it would block, then flush.
        let mut reader: &std::os::unix::net::UnixStream = &b;
        let mut chunk = [0u8; 64 * 1024];
        let mut got: Vec<u8> = Vec::new();
        let mut read_all = |got: &mut Vec<u8>| loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => got.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("unexpected read error: {e}"),
            }
        };
        let mut rounds = 0;
        loop {
            read_all(&mut got);
            match ipc.flush_backlog(7) {
                Backlog::Pending => {}
                Backlog::Drained => break,
                Backlog::Gone => panic!("the subscriber must survive"),
            }
            rounds += 1;
            assert!(rounds < 10_000, "the backlog must drain");
        }
        read_all(&mut got);
        let lines = got.iter().filter(|&&c| c == b'\n').count();
        assert_eq!(lines, sent, "every emitted line arrives, the last one whole");
        assert!(!ipc.subscribers[0].write_watch, "the watch is off once drained");
    }

    #[test]
    fn flushing_a_gone_subscriber_reports_it() {
        let mut ipc = Ipc::new();
        assert_eq!(ipc.flush_backlog(42), Backlog::Gone);
    }

    #[test]
    fn subscriber_outbox_multibyte_partial_write_no_panic() {
        // Regression for the `String[n..]` byte-slice panic: a partial
        // nonblocking write returns a BYTE count that can land inside a
        // multibyte UTF-8 char. With a bytes outbox + `drain(..n)` this must
        // never panic, and the content must arrive intact.
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        a.set_nonblocking(true).unwrap();
        b.set_nonblocking(true).unwrap();
        let mut sub = Subscriber { id: 0, stream: a, outbox: VecDeque::new(), write_watch: false };

        // All 3-byte chars (U+20AC '€' = E2 82 AC): a partial write at any byte
        // offset not divisible by 3 splits a char. Push until the kernel buffer
        // fills and partial writes/queueing begin — must not panic.
        let line = "€".repeat(4096); // 12 KiB of 3-byte chars
        let mut queued = false;
        for _ in 0..10_000 {
            assert!(
                sub.push_line(&line),
                "partial multibyte write must neither kill nor panic the subscriber"
            );
            if !sub.outbox.is_empty() {
                queued = true;
                break;
            }
        }
        assert!(queued, "kernel buffer should fill and queue (exercising partial writes)");

        // Drain the peer (flushing as space frees) and verify the first line
        // arrives byte-for-byte intact — i.e. no partial write corrupted a char.
        let mut reader: &std::os::unix::net::UnixStream = &b;
        let mut got: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 64 * 1024];
        for _ in 0..10_000 {
            if got.len() > line.len() {
                break;
            }
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    got.extend_from_slice(&chunk[..n]);
                    let _ = sub.flush();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    let _ = sub.flush();
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => panic!("unexpected read error: {e}"),
            }
        }
        assert!(got.len() >= line.len(), "should have received at least one full line");
        assert!(
            std::str::from_utf8(&got[..line.len()]).is_ok(),
            "delivered bytes must be valid UTF-8 (no char split corrupted the stream)"
        );
        assert_eq!(&got[..line.len()], line.as_bytes(), "first line delivered intact");
    }

    #[test]
    fn unknown_submap_actions_are_rejected() {
        let config = crate::config::Config::parse(
            r#"
            submaps {
                resize {
                    "h" "window-width:grow"
                    "Escape" "submap-exit"
                }
            }
            "#,
        )
        .unwrap();
        let known = crate::input::KeyAction::Submap("resize".into());
        assert_eq!(action_rejection(&known, &config), None);
        let unknown = crate::input::KeyAction::Submap("typo".into());
        assert_eq!(action_rejection(&unknown, &config), Some("unknown submap \"typo\"".into()));
        // Non-submap actions pass through untouched.
        assert_eq!(action_rejection(&crate::input::KeyAction::SubmapExit, &config), None);
    }
}
