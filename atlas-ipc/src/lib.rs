//! atlaswm's IPC wire protocol: newline-delimited JSON over a Unix
//! socket. This crate is the single definition of the wire format —
//! the compositor and atlasctl both speak through these types, and
//! the round-trip tests double as the format documentation.

use std::path::{Path, PathBuf};

/// One request line from a client.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Request {
    /// Dispatch a bindable action string (same vocabulary as config binds).
    Action { action: String },
    /// Read state. The set of query names is open-ended (see the spec).
    Query { query: String },
    /// Convert this connection into a one-way event stream.
    Subscribe { subscribe: bool },
}

/// One response line. Every request gets exactly one (subscribe gets
/// a snapshot Event instead).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Response {
    Ok { ok: serde_json::Value },
    Err { error: String },
}

/// One event line on a subscribed connection.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    /// First line every subscriber receives: current state, so bars
    /// need no query-then-subscribe dance. `gather` is the active gather
    /// tag (null when not gathering).
    Snapshot {
        submap: Option<String>,
        r#mod: String,
        focused: Option<u64>,
        active_plane: u64,
        gather: Option<String>,
        summon: Option<String>,
        overview: bool,
        /// The whole plane pool, raw PlaneId ordinals in pool order. Lets a
        /// bar render every available plane (highlighting the active one),
        /// kept fresh by the `plane` created/closed events. Empty only before
        /// any plane exists.
        #[serde(default)]
        planes: Vec<u64>,
        /// Per-output attached plane (M5 Phase 3d), so a per-monitor bar can
        /// show its own output's plane. Empty until a backend brings outputs
        /// up.
        #[serde(default)]
        outputs: Vec<OutputPlaneInfo>,
    },
    /// state: "enter" (with name) or "exit" (name omitted).
    Submap {
        state: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    Focus {
        id: Option<u64>,
    },
    /// change: "mapped" | "closed" | "float-on" | "float-off"
    ///       | "fullscreen-on" | "fullscreen-off"
    Window {
        id: u64,
        change: String,
    },
    /// change: "switch" | "created" | "closed" — active-plane changes.
    Plane {
        change: String,
        id: u64,
    },
    /// An output's attached plane changed (M5 Phase 3d): `output` is the
    /// connector name, `plane` the raw PlaneId it now shows. Lets a
    /// per-monitor bar track its own output's plane.
    OutputPlane {
        output: String,
        plane: u64,
    },
    /// change: "reloaded" | "error". On "error", `message` says why; the
    /// previous (last-good) config stays in effect. Absent on "reloaded".
    Config {
        change: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// A tag was added to or removed from a window. change: "added" |
    /// "removed" — one event per tag changed (`tag-clear` emits one
    /// `removed` per tag it dropped).
    Tag {
        id: u64,
        tag: String,
        change: String,
    },
    /// The gather view changed. change: "enter" | "dismiss" — on dismiss
    /// the `tag` is the one being left.
    Gather {
        tag: String,
        change: String,
    },
    /// The summon overlay changed. change: "enter" | "dismiss" — on
    /// dismiss the `tag` is the one being left.
    Summon {
        tag: String,
        change: String,
    },
    /// The global overview changed. change: "enter" | "exit".
    Overview {
        change: String,
    },
    /// A plane anchor changed. change: "set" | "cleared" — `cleared`
    /// carries the point the anchor had. `plane` is the raw PlaneId
    /// ordinal.
    Anchor {
        plane: u64,
        name: String,
        x: i32,
        y: i32,
        change: String,
    },
    /// A window mark changed. change: "set" | "cleared". `scope` is
    /// "global" | "local"; `name` is the mark name.
    Mark {
        scope: String,
        name: String,
        change: String,
    },
}

/// `query windows` row. Hidden tabs have no on-screen rect → None.
/// title/app_id come from the client's xdg toplevel state and are
/// null until the client sets them (always serialized, never skipped —
/// bars want stable columns).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub w: Option<i32>,
    pub h: Option<i32>,
    pub floating: bool,
    pub fullscreen: bool,
    pub focused: bool,
    pub title: Option<String>,
    pub app_id: Option<String>,
    /// The PlaneId (raw) of the window's home plane — lets a bar group
    /// windows by plane.
    pub plane: u64,
    /// The window's tags, sorted (empty for untagged). Free-form labels
    /// independent of plane/geometry.
    pub tags: Vec<String>,
}

/// Per-output plane state in the `Snapshot` (M5 Phase 3d): which plane each
/// monitor shows. `name` is the connector (e.g. "DP-1"), `plane` the raw
/// PlaneId, `active` marks the output the pointer/keyboard is on.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OutputPlaneInfo {
    pub name: String,
    pub plane: u64,
    pub active: bool,
}

/// `query tags` row: a tag in use and how many windows carry it. The
/// list is a live aggregation over the tagged windows, sorted by name.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TagInfo {
    pub name: String,
    pub windows: u32,
}

/// `query planes` row, in pool order. `active` marks the plane the
/// viewport currently shows; `windows` is its window count; `focused`
/// is that plane's focused window id (None if empty).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlaneInfo {
    pub id: u64,
    pub name: Option<String>,
    pub active: bool,
    pub windows: u32,
    pub focused: Option<u64>,
}

/// `query anchors` row: a named viewport position on a plane. `plane` is
/// the raw PlaneId ordinal.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AnchorInfo {
    pub plane: u64,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// `query marks` row: a window mark. `scope` is "global"|"local"; `window`
/// is the marked window's raw id; `plane` is the owning plane for a local
/// mark, or the window's current home plane for a global mark.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MarkInfo {
    pub scope: String,
    pub name: String,
    pub window: u64,
    pub plane: u64,
}

/// The socket path for a session, under the runtime dir.
pub fn socket_path_in(runtime_dir: &Path, wayland_socket: &str) -> PathBuf {
    runtime_dir.join("atlaswm").join(format!("{wayland_socket}.sock"))
}

/// Compositor-side: resolve from $XDG_RUNTIME_DIR. None (with no
/// runtime dir) means IPC stays disabled.
pub fn socket_path(wayland_socket: &str) -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| socket_path_in(Path::new(&d), wayland_socket))
}

/// Client-side discovery: $ATLASWM_SOCKET wins; otherwise the runtime
/// dir must contain exactly one socket. Pure on its inputs for
/// testability — `discover_socket()` is the env-reading wrapper.
pub fn discover_socket_from(
    socket_env: Option<std::ffi::OsString>,
    runtime_dir: Option<std::ffi::OsString>,
) -> Result<PathBuf, String> {
    if let Some(p) = socket_env {
        return Ok(PathBuf::from(p));
    }
    let dir = PathBuf::from(runtime_dir.ok_or("XDG_RUNTIME_DIR is not set; set ATLASWM_SOCKET")?)
        .join("atlaswm");
    let socks: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("cannot read {}: {e}; set ATLASWM_SOCKET", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "sock"))
        .collect();
    match socks.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("no atlaswm socket in {}; is atlaswm running?", dir.display())),
        _ => Err(format!("multiple atlaswm sockets in {}; set ATLASWM_SOCKET", dir.display())),
    }
}

pub fn discover_socket() -> Result<PathBuf, String> {
    discover_socket_from(std::env::var_os("ATLASWM_SOCKET"), std::env::var_os("XDG_RUNTIME_DIR"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt<T: serde::Serialize + for<'a> serde::Deserialize<'a> + PartialEq + std::fmt::Debug>(
        v: &T,
        json: &str,
    ) {
        assert_eq!(serde_json::to_string(v).unwrap(), json, "serialize");
        assert_eq!(&serde_json::from_str::<T>(json).unwrap(), v, "deserialize");
    }

    #[test]
    fn request_wire_format() {
        rt(
            &Request::Action { action: "window-width:grow".into() },
            r#"{"action":"window-width:grow"}"#,
        );
        rt(&Request::Query { query: "windows".into() }, r#"{"query":"windows"}"#);
        rt(&Request::Subscribe { subscribe: true }, r#"{"subscribe":true}"#);
    }

    #[test]
    fn response_wire_format() {
        rt(&Response::Ok { ok: serde_json::json!(null) }, r#"{"ok":null}"#);
        rt(&Response::Err { error: "unknown action".into() }, r#"{"error":"unknown action"}"#);
    }

    #[test]
    fn event_wire_format() {
        rt(
            &Event::Snapshot {
                submap: None,
                r#mod: "alt".into(),
                focused: Some(3),
                active_plane: 0,
                gather: None,
                summon: None,
                overview: false,
                planes: vec![0, 1],
                outputs: vec![OutputPlaneInfo { name: "DP-1".into(), plane: 0, active: true }],
            },
            r#"{"event":"snapshot","submap":null,"mod":"alt","focused":3,"active_plane":0,"gather":null,"summon":null,"overview":false,"planes":[0,1],"outputs":[{"name":"DP-1","plane":0,"active":true}]}"#,
        );
        rt(
            &Event::Submap { state: "enter".into(), name: Some("resize".into()) },
            r#"{"event":"submap","state":"enter","name":"resize"}"#,
        );
        rt(
            &Event::Submap { state: "exit".into(), name: None },
            r#"{"event":"submap","state":"exit"}"#,
        );
        rt(&Event::Focus { id: None }, r#"{"event":"focus","id":null}"#);
        rt(
            &Event::Window { id: 3, change: "float-on".into() },
            r#"{"event":"window","id":3,"change":"float-on"}"#,
        );
        rt(
            &Event::Config { change: "reloaded".into(), message: None },
            r#"{"event":"config","change":"reloaded"}"#,
        );
        rt(
            &Event::Config { change: "error".into(), message: Some("line 3: oops".into()) },
            r#"{"event":"config","change":"error","message":"line 3: oops"}"#,
        );
        rt(
            &Event::OutputPlane { output: "HDMI-A-1".into(), plane: 2 },
            r#"{"event":"output-plane","output":"HDMI-A-1","plane":2}"#,
        );
    }

    #[test]
    fn window_info_wire_format() {
        rt(
            &WindowInfo {
                id: 1,
                x: Some(0),
                y: Some(0),
                w: Some(640),
                h: Some(800),
                floating: false,
                fullscreen: false,
                focused: true,
                title: Some("vim".into()),
                app_id: Some("kitty".into()),
                plane: 0,
                tags: vec![],
            },
            r#"{"id":1,"x":0,"y":0,"w":640,"h":800,"floating":false,"fullscreen":false,"focused":true,"title":"vim","app_id":"kitty","plane":0,"tags":[]}"#,
        );
        // Never-set title/app_id serialize as nulls, not skipped.
        rt(
            &WindowInfo {
                id: 2,
                x: None,
                y: None,
                w: None,
                h: None,
                floating: false,
                fullscreen: false,
                focused: false,
                title: None,
                app_id: None,
                plane: 0,
                tags: vec![],
            },
            r#"{"id":2,"x":null,"y":null,"w":null,"h":null,"floating":false,"fullscreen":false,"focused":false,"title":null,"app_id":null,"plane":0,"tags":[]}"#,
        );
        // Populated tags serialize as a JSON array, sorted by the producer.
        rt(
            &WindowInfo {
                id: 3,
                x: Some(0),
                y: Some(0),
                w: Some(640),
                h: Some(800),
                floating: false,
                fullscreen: false,
                focused: false,
                title: None,
                app_id: None,
                plane: 0,
                tags: vec!["a".into(), "b".into()],
            },
            r#"{"id":3,"x":0,"y":0,"w":640,"h":800,"floating":false,"fullscreen":false,"focused":false,"title":null,"app_id":null,"plane":0,"tags":["a","b"]}"#,
        );
    }

    #[test]
    fn gather_event_and_snapshot_field() {
        rt(
            &Event::Gather { tag: "work".into(), change: "enter".into() },
            r#"{"event":"gather","tag":"work","change":"enter"}"#,
        );
        rt(
            &Event::Snapshot {
                submap: None,
                r#mod: "alt".into(),
                focused: Some(3),
                active_plane: 1,
                gather: Some("work".into()),
                summon: None,
                overview: false,
                planes: vec![],
                outputs: vec![],
            },
            r#"{"event":"snapshot","submap":null,"mod":"alt","focused":3,"active_plane":1,"gather":"work","summon":null,"overview":false,"planes":[],"outputs":[]}"#,
        );
    }

    #[test]
    fn summon_event_and_snapshot_field() {
        rt(
            &Event::Summon { tag: "comms".into(), change: "enter".into() },
            r#"{"event":"summon","tag":"comms","change":"enter"}"#,
        );
        rt(
            &Event::Snapshot {
                submap: None,
                r#mod: "alt".into(),
                focused: Some(3),
                active_plane: 1,
                gather: None,
                summon: Some("comms".into()),
                overview: false,
                planes: vec![],
                outputs: vec![],
            },
            r#"{"event":"snapshot","submap":null,"mod":"alt","focused":3,"active_plane":1,"gather":null,"summon":"comms","overview":false,"planes":[],"outputs":[]}"#,
        );
    }

    #[test]
    fn overview_event_and_snapshot_field() {
        rt(&Event::Overview { change: "enter".into() }, r#"{"event":"overview","change":"enter"}"#);
        rt(
            &Event::Snapshot {
                submap: None,
                r#mod: "alt".into(),
                focused: Some(3),
                active_plane: 1,
                gather: None,
                summon: None,
                overview: true,
                planes: vec![],
                outputs: vec![],
            },
            r#"{"event":"snapshot","submap":null,"mod":"alt","focused":3,"active_plane":1,"gather":null,"summon":null,"overview":true,"planes":[],"outputs":[]}"#,
        );
    }

    #[test]
    fn tag_info_and_event_wire_format() {
        rt(&TagInfo { name: "work".into(), windows: 2 }, r#"{"name":"work","windows":2}"#);
        rt(
            &Event::Tag { id: 3, tag: "work".into(), change: "added".into() },
            r#"{"event":"tag","id":3,"tag":"work","change":"added"}"#,
        );
    }

    #[test]
    fn plane_info_and_event_wire_format() {
        rt(
            &PlaneInfo { id: 0, name: None, active: true, windows: 2, focused: Some(3) },
            r#"{"id":0,"name":null,"active":true,"windows":2,"focused":3}"#,
        );
        rt(
            &Event::Plane { change: "switch".into(), id: 1 },
            r#"{"event":"plane","change":"switch","id":1}"#,
        );
    }

    #[test]
    fn anchor_event_round_trips() {
        rt(
            &Event::Anchor { plane: 0, name: "mail".into(), x: 4000, y: 0, change: "set".into() },
            r#"{"event":"anchor","plane":0,"name":"mail","x":4000,"y":0,"change":"set"}"#,
        );
    }

    #[test]
    fn anchor_info_round_trips() {
        rt(
            &AnchorInfo { plane: 1, name: "code".into(), x: 0, y: 0 },
            r#"{"plane":1,"name":"code","x":0,"y":0}"#,
        );
    }

    #[test]
    fn mark_event_and_info_round_trip() {
        rt(
            &Event::Mark { scope: "local".into(), name: "a".into(), change: "set".into() },
            r#"{"event":"mark","scope":"local","name":"a","change":"set"}"#,
        );
        rt(
            &MarkInfo { scope: "global".into(), name: "A".into(), window: 7, plane: 2 },
            r#"{"scope":"global","name":"A","window":7,"plane":2}"#,
        );
    }

    #[test]
    fn socket_path_resolution() {
        let p = socket_path_in("/run/user/1000".as_ref(), "wayland-1");
        assert_eq!(p, std::path::PathBuf::from("/run/user/1000/atlaswm/wayland-1.sock"));
    }

    #[test]
    fn discovery_prefers_env_then_single_entry() {
        let dir = std::env::temp_dir().join(format!("atlas-ipc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("atlaswm")).unwrap();
        // env wins
        let explicit = dir.join("explicit.sock");
        assert_eq!(
            discover_socket_from(Some(explicit.clone().into()), Some(dir.clone().into())).unwrap(),
            explicit
        );
        // no env, empty dir → error
        assert!(discover_socket_from(None, Some(dir.clone().into())).is_err());
        // exactly one .sock → found
        let one = dir.join("atlaswm/wayland-9.sock");
        std::fs::write(&one, b"").unwrap();
        assert_eq!(discover_socket_from(None, Some(dir.clone().into())).unwrap(), one);
        // two .socks → error
        std::fs::write(dir.join("atlaswm/wayland-8.sock"), b"").unwrap();
        assert!(discover_socket_from(None, Some(dir.clone().into())).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
