//! IPC: newline-delimited JSON over a Unix socket (spec:
//! docs/superpowers/specs/2026-06-12-m3d-ipc-design.md). The listener
//! and every client are calloop sources — single-threaded, no locks.
//! Wire types live in atlas-ipc; this module is dispatch + fan-out.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};

use atlas_ipc::{Event, Request, Response, WindowInfo};
use atlas_layout::{Layout, WindowId};
use smithay::reexports::calloop::{generic::Generic, Interest, LoopHandle, Mode, PostAction};

use crate::state::AtlasState;
use crate::CalloopData;

/// Per-subscriber bounded outbox: a bar that stops reading gets
/// disconnected rather than stalling the compositor.
const MAX_OUTBOX: usize = 256;

#[derive(Default)]
pub struct Ipc {
    /// Bound socket path, for unlink on shutdown. None = IPC disabled.
    pub path: Option<std::path::PathBuf>,
    next_client: u64,
    subscribers: Vec<Subscriber>,
    /// Last focus emitted, to diff in sync_layout without spamming.
    pub last_focus: Option<Option<WindowId>>,
}

struct Subscriber {
    id: u64,
    stream: UnixStream,
    outbox: VecDeque<String>,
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
            // Best-effort goodbye; then gone.
            let _ = self.stream.write_all(b"{\"error\":\"lagged\"}\n");
            return false;
        }
        self.outbox.push_back(format!("{line}\n"));
        self.flush()
    }

    fn flush(&mut self) -> bool {
        while let Some(front) = self.outbox.front() {
            match self.stream.write(front.as_bytes()) {
                Ok(n) if n == front.len() => {
                    self.outbox.pop_front();
                }
                Ok(n) => {
                    let rest = front[n..].to_string();
                    *self.outbox.front_mut().unwrap() = rest;
                    return true; // partial write: stop, stay alive
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return true,
                Err(_) => return false,
            }
        }
        true
    }
}

pub fn windows_json(
    ids: &[WindowId],
    layout: &Layout,
    fullscreen: Option<WindowId>,
) -> serde_json::Value {
    let focused = layout.focused();
    let rows: Vec<WindowInfo> = ids
        .iter()
        .map(|&id| {
            let rect = layout.rect_of(id);
            WindowInfo {
                id: id.raw(),
                x: rect.map(|r| r.x),
                y: rect.map(|r| r.y),
                w: rect.map(|r| r.w),
                h: rect.map(|r| r.h),
                floating: layout.is_floating(id),
                fullscreen: fullscreen == Some(id),
                focused: focused == Some(id),
            }
        })
        .collect();
    serde_json::to_value(rows).expect("WindowInfo serializes")
}

pub fn viewport_json(layout: &Layout) -> serde_json::Value {
    let vp = layout.viewport();
    let size = layout.viewport_size();
    serde_json::json!({"x": vp.x, "y": vp.y, "w": size.w, "h": size.h})
}

/// Bind the socket and register the accept source. Failures warn and
/// leave IPC disabled — never the session's problem.
pub fn init(state: &mut AtlasState, loop_handle: &LoopHandle<'static, CalloopData>) {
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
    std::env::set_var("ATLASWM_SOCKET", &path);
    state.ipc.path = Some(path.clone());

    let handle = loop_handle.clone();
    if let Err(e) = loop_handle.insert_source(
        Generic::new(listener, Interest::READ, Mode::Level),
        move |_, listener, data| {
            // Accept every pending client; register each as its own source.
            // (NoIoDrop derefs to &UnixListener; accept takes &self.)
            while let Ok((stream, _)) = listener.accept() {
                let _ = stream.set_nonblocking(true);
                let id = data.state.ipc.next_client;
                data.state.ipc.next_client += 1;
                register_client(&handle, stream, id);
            }
            Ok(PostAction::Continue)
        },
    ) {
        tracing::warn!("IPC disabled, accept source failed: {e}");
        state.ipc.path = None;
        let _ = std::fs::remove_file(&path);
        return;
    }
    tracing::info!("IPC listening on {}", path.display());
}

fn register_client(handle: &LoopHandle<'static, CalloopData>, stream: UnixStream, id: u64) {
    let mut buf = String::new(); // the closure owns this client's read buffer
    let mut subscribed = false;
    if handle
        .insert_source(
            Generic::new(stream, Interest::READ, Mode::Level),
            move |_, stream, data| {
                // calloop 0.14 hands the IO object as &mut NoIoDrop<T>;
                // &UnixStream implements Read/Write, so deref safely.
                let mut reader: &UnixStream = stream;
                let mut chunk = [0u8; 4096];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) => {
                            data.state.ipc.drop_subscriber(id);
                            return Ok(PostAction::Remove);
                        }
                        Ok(n) => buf.push_str(&String::from_utf8_lossy(&chunk[..n])),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            data.state.ipc.drop_subscriber(id);
                            return Ok(PostAction::Remove);
                        }
                    }
                }
                while let Some(nl) = buf.find('\n') {
                    let line: String = buf.drain(..=nl).collect();
                    let line = line.trim();
                    if line.is_empty() || subscribed {
                        continue; // subscribed connections are one-way
                    }
                    let reply = handle_request(&mut data.state, line, stream, id, &mut subscribed);
                    if let Some(reply) = reply {
                        let mut out = serde_json::to_string(&reply).expect("Response serializes");
                        out.push('\n');
                        let mut writer: &UnixStream = stream;
                        if writer.write_all(out.as_bytes()).is_err() {
                            data.state.ipc.drop_subscriber(id);
                            return Ok(PostAction::Remove);
                        }
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .is_err()
    {
        tracing::warn!("IPC client {id}: source registration failed");
    }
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
                Ok(a) => {
                    state.handle_action(a, crate::input::ActionSource::Ipc);
                    Some(Response::Ok { ok: serde_json::Value::Null })
                }
                Err(e) => Some(Response::Err { error: e }),
            }
        }
        Request::Query { query } => Some(run_query(state, &query)),
        Request::Subscribe { subscribe: true } => {
            let Ok(clone) = stream.try_clone() else {
                return Some(Response::Err { error: "cannot clone stream".into() });
            };
            let mut sub = Subscriber { id, stream: clone, outbox: VecDeque::new() };
            let snap = snapshot(state);
            let line = serde_json::to_string(&snap).expect("Event serializes");
            if sub.push_line(&line) {
                state.ipc.subscribers.push(sub);
            }
            *subscribed = true;
            None
        }
        Request::Subscribe { subscribe: false } => {
            Some(Response::Err { error: "subscribe must be true".into() })
        }
    }
}

pub fn snapshot(state: &AtlasState) -> Event {
    Event::Snapshot {
        submap: state.active_submap.clone(),
        r#mod: mod_name(&state.config),
        focused: state.layout.focused().map(|w| w.raw()),
    }
}

pub fn mod_name(config: &crate::config::Config) -> String {
    match config.resolved_mod() {
        crate::config::ModKey::Super => "super".into(),
        _ => "alt".into(),
    }
}

fn run_query(state: &mut AtlasState, query: &str) -> Response {
    let ids: Vec<WindowId> = state.windows.iter().map(|(id, _)| *id).collect();
    let ok = match query {
        "windows" => windows_json(&ids, &state.layout, state.fullscreen),
        "focused" => serde_json::json!(state.layout.focused().map(|w| w.raw())),
        "viewport" => viewport_json(&state.layout),
        "submap" => serde_json::json!(state.active_submap),
        "mod" => serde_json::json!(mod_name(&state.config)),
        "version" => serde_json::json!(env!("CARGO_PKG_VERSION")),
        "default-config" => serde_json::json!(crate::config::DEFAULT_CONFIG),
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
        let v = windows_json(&ids, &l, None);
        let rows: Vec<atlas_ipc::WindowInfo> = serde_json::from_value(v).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, ids[0].raw());
        assert_eq!((rows[0].x, rows[0].w), (Some(0), Some(640)));
        assert!(!rows[0].floating && !rows[0].fullscreen && !rows[0].focused);
        assert!(rows[1].focused, "second insert holds focus");
    }

    #[test]
    fn windows_query_marks_fullscreen_and_hidden_tabs() {
        // a; b below a; toggle_tabbed → one Tabs cell, b the active tab.
        let mut l = Layout::new(Size { w: 1280, h: 800 });
        let a = l.insert_window();
        let b = l.insert_window_below();
        l.toggle_tabbed();
        let v = windows_json(&[a, b], &l, Some(a));
        let rows: Vec<atlas_ipc::WindowInfo> = serde_json::from_value(v).unwrap();
        let ra = &rows[0];
        assert!(ra.fullscreen);
        assert_eq!(ra.x, None, "hidden tab has no rect");
        assert!(rows[1].x.is_some(), "active tab is placed");
    }

    #[test]
    fn viewport_query_shape() {
        let (l, _) = layout();
        assert_eq!(
            viewport_json(&l),
            serde_json::json!({"x": 0, "y": 0, "w": 1280, "h": 800})
        );
    }
}
