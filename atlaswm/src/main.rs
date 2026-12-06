#![allow(irrefutable_let_patterns)]

mod anchors;
mod autolock;
mod backend;
mod child;
mod config;
mod cursor;
mod focus;
mod gather;
mod gestures;
mod grabs;
mod handlers;
mod input;
mod ipc;
mod labels;
mod lockack;
mod marks;
mod output_target;
mod overlay;
mod overview;
mod release_gate;
mod render;
mod rules;
mod screencopy;
mod signals;
mod state;
mod summon;
mod system_bell;
mod tags;
mod text;
mod trace;
mod winit;

#[cfg(test)]
mod docs_tests;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};
pub use state::AtlasState;

/// Point stderr (fd 2) at `$XDG_STATE_HOME/atlaswm/session.log` so a session's
/// logs/panics survive (the display manager throws stderr away). The previous
/// session's log is kept as `session.log.old` (a fresh launch truncates the
/// live one). Best-effort: any failure leaves stderr as-is.
/// The git revision this binary was built from. The flake passes it in as
/// `ATLASWM_GIT_REV`; a plain `cargo build` has none, so it reports "dev".
pub(crate) const GIT_REV: &str = match option_env!("ATLASWM_GIT_REV") {
    Some(rev) => rev,
    None => "dev",
};

/// One startup line tying session.log to a build and a system (TECH-03): the
/// version + git rev, the kernel, and the NVIDIA driver when present.
fn log_build_identity() {
    let first_line = |path: &str| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| s.lines().next().map(|l| l.trim().to_owned()))
            .unwrap_or_else(|| "-".into())
    };
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        rev = GIT_REV,
        kernel = %first_line("/proc/sys/kernel/osrelease"),
        nvidia = %first_line("/proc/driver/nvidia/version"),
        "atlaswm starting"
    );
}

fn redirect_session_log() {
    use std::os::unix::io::AsRawFd;
    let dir = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join(".local/state")
        })
        .join("atlaswm");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("session.log");
    let _ = std::fs::rename(&path, dir.join("session.log.old"));
    if let Ok(file) = std::fs::File::create(&path) {
        // dup2 onto fd 2: fd 2 keeps referring to the file after `file` drops.
        unsafe {
            libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO);
        }
    }
}

/// Push the session identity (`WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP`, …) into
/// the D-Bus + systemd-user activation environment, so services started later by
/// D-Bus/systemd activation — notably `xdg-desktop-portal` — inherit them.
///
/// The portal does NOT inherit our process env (it is activated separately). If
/// it starts with an empty `XDG_CURRENT_DESKTOP` it can't match
/// `atlaswm-portals.conf`, so it never routes `ScreenCast` to the wlr backend and
/// never even exposes the ScreenCast interface — screen-sharing (Meet/OBS/…)
/// silently fails ("must be authorized to share your screen"). This is what sway
/// / Hyprland sessions do at startup. Best-effort: a failure is logged and the
/// session continues (screen-share just stays broken). `--systemd` updates both
/// the D-Bus activation env and the systemd user manager env.
fn update_activation_environment() {
    let status = child::command("dbus-update-activation-environment")
        .arg("--systemd")
        .args(["WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE", "XDG_SESSION_DESKTOP"])
        .status();
    match status {
        Ok(s) if s.success() => {
            tracing::info!("pushed session env to the D-Bus/systemd activation environment")
        }
        Ok(s) => tracing::warn!("dbus-update-activation-environment exited with {s}"),
        Err(e) => tracing::warn!(
            "could not run dbus-update-activation-environment ({e}); \
            D-Bus-activated portals may be misconfigured (screen-sharing may fail)"
        ),
    }
}

/// SIGTERM, SIGINT and SIGHUP end atlaswm through `shutdown`, like the last
/// step of `quit`, so the sockets, the programs it started and the session
/// target are cleaned up (see `signals`). A byte that arrives before the loop
/// runs waits in the pipe until it does.
fn catch_exit_signals(handle: &smithay::reexports::calloop::LoopHandle<'static, AtlasState>) {
    use smithay::reexports::calloop::{generic::Generic, Interest, Mode, PostAction};
    use std::os::fd::AsRawFd;
    let fd = match signals::watch(&[libc::SIGTERM, libc::SIGINT, libc::SIGHUP]) {
        Ok(fd) => fd,
        Err(e) => {
            tracing::warn!("cannot catch SIGTERM/SIGINT/SIGHUP ({e}): a kill skips the clean exit");
            return;
        }
    };
    let source = Generic::new(fd, Interest::READ, Mode::Level);
    let inserted = handle.insert_source(source, |_, fd, state| {
        let mut byte = 0u8;
        // SAFETY: reads at most one byte into a valid local from an open fd.
        let n = unsafe { libc::read(fd.as_raw_fd(), (&raw mut byte).cast(), 1) };
        let sig = if n == 1 { libc::c_int::from(byte) } else { 0 };
        tracing::info!("{} received: ending the session", signals::name(sig));
        state.trace.log(&format!("{} -> shutdown", signals::name(sig)));
        state.shutdown();
        Ok(PostAction::Remove)
    });
    if let Err(e) = inserted {
        tracing::warn!("cannot watch the signal pipe ({e}): a kill skips the clean exit");
    }
}

/// Start (login) or stop (exit) `atlaswm-session.target`, which binds
/// `graphical-session.target`. xdg-desktop-portal carries
/// `Requisite=graphical-session.target` (since the 2026-11 nixpkgs bump): with
/// no active graphical session it refuses to start, so screen-sharing dies.
/// Stopping it at exit also stops the portals, so the next login starts them
/// with fresh env. `--no-block` queues the job before systemctl returns, so a
/// portal activated by a startup client still waits for it, and a slow
/// `graphical-session-pre` unit can't stall login or logout. Best-effort.
fn session_target(action: &str) {
    let status = child::command("systemctl")
        .args(["--user", "--no-block", action, "atlaswm-session.target"])
        .status();
    match status {
        Ok(s) if s.success() => tracing::info!("atlaswm-session.target: {action} queued"),
        Ok(s) => tracing::warn!(
            "systemctl --user {action} atlaswm-session.target exited with {s}; \
            is systemd/atlaswm-session.target installed? (screen-sharing may fail)"
        ),
        Err(e) => tracing::warn!("could not run systemctl ({e}); screen-sharing may fail"),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `atlaswm --check-config [path]`: validate a config (parse + XKB keymap)
    // and exit 0/1 without starting a compositor (FUNC-02). Default path is the
    // live config. Handy from an editor hook, or before relogging in.
    let args: Vec<String> = std::env::args().collect();
    // `atlaswm --version`: the release, and the commit it was built from.
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("atlaswm {} ({GIT_REV})", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--check-config") {
        let path =
            args.get(i + 1).map(std::path::PathBuf::from).unwrap_or_else(config::Config::path);
        let result = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| config::Config::parse(&text))
            .and_then(|cfg| cfg.check_xkb());
        return match result {
            Ok(()) => {
                println!("{}: ok", path.display());
                Ok(())
            }
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                std::process::exit(1);
            }
        };
    }

    // In a real session (DRM) the display manager discards our stderr, so any
    // warning/error/panic is lost. Redirect stderr to a log file FIRST, before
    // tracing init, so it captures everything (including panics — the default
    // panic hook writes to stderr). Nested (winit) dev runs keep their
    // terminal output untouched.
    if std::env::args().any(|a| a == "--session") {
        redirect_session_log();
    }

    // Log to STDERR: --session redirects fd 2 to session.log, and display
    // managers throw stdout away — fmt()'s default stdout writer made the
    // compositor's tracing invisible in a GDM session (found on the laptop:
    // session.log had client output but zero atlaswm lines).
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).with_writer(std::io::stderr).init();
    } else {
        tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    }
    // A panic report is followed by the last trace lines (TECH-03).
    trace::install_panic_hook();
    log_build_identity();
    // Before anything opens fds or starts a thread (SEC-10).
    child::raise_fd_limit();

    let mut event_loop: EventLoop<AtlasState> = EventLoop::try_new()?;

    let display: Display<AtlasState> = Display::new()?;

    let (config, config_error) = config::Config::load_from(&config::Config::path());
    // At startup there is no last-good config: a parse error means defaults,
    // and a layout that won't compile means the default keymap (see the
    // add_keyboard fallback). Either way, say so on screen (FUNC-02).
    let startup_error = match config_error {
        Some(e) => Some(format!("{e} (using the built-in defaults)")),
        None => config.check_xkb().err().map(|e| format!("{e} (using the default layout)")),
    };

    let mut state = AtlasState::new(&mut event_loop, display, config);

    let handle = event_loop.handle();
    ipc::init(&mut state, &handle);
    catch_exit_signals(&handle);
    if let Some(e) = startup_error {
        state.config_failed(e);
    }

    // DRM (real session) when launched from a TTY (no nesting host) or
    // forced with `--session`; winit (nested dev) otherwise.
    let force_session = std::env::args().any(|a| a == "--session");
    let nested =
        std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    let is_session = force_session || !nested;
    if is_session {
        crate::backend::drm::init_drm(&mut event_loop, &mut state)?;
    } else {
        crate::winit::init_winit(&mut event_loop, &mut state)?;
    }

    // Real session only, AFTER backend init (which sets WAYLAND_DISPLAY): hand
    // our session env to the D-Bus/systemd activation environment so the portal
    // matches `atlaswm-portals.conf` and screen-sharing works. Nested dev (winit)
    // must NOT clobber the host session's activation environment.
    if is_session {
        update_activation_environment();
        session_target("start");
    }

    // Embed an XWayland server so X11 apps (Discord, Steam, games, …) run.
    // After backend init so it can't flip the nested/session choice above
    // (it sets DISPLAY=:N once ready, for spawned children). Backend-agnostic
    // — works nested (winit) and in a real DRM session. Never the session's
    // problem: a failure just disables X11.
    crate::handlers::xwayland::start_xwayland(&event_loop.handle(), &mut state);

    state.config_mtime = std::fs::metadata(config::Config::path()).and_then(|m| m.modified()).ok();
    let timer =
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_secs(1));
    event_loop
        .handle()
        .insert_source(timer, |_, _, data| {
            data.reap_children();
            data.maybe_reload_config();
            data.prune_dead_idle_inhibitors();
            data.prune_activation_tokens();
            data.maybe_autolock();
            data.maybe_cancel_dead_lock();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                std::time::Duration::from_secs(1),
            )
        })
        .map_err(|e| format!("failed to set up the config reload timer: {e}"))?;

    // `spawn-at-startup` commands (a bar, wallpaper, …) — once, after init.
    // NOT re-run on live reload (the timer above only reloads config values).
    // xdisplay is still None here (XWayland's Ready fires inside the loop
    // below), so these children don't get DISPLAY; they're Wayland-native.
    let startup = state.config.startup.clone();
    for argv in &startup {
        let child = input::spawn_command(argv, state.xdisplay.as_deref());
        state.adopt_child(child);
    }

    let result = event_loop.run(None, &mut state, move |state| {
        // Flush queued protocol events to clients every loop iteration.
        // `flush_clients` otherwise only runs inside `render_surface`, which
        // only happens on a surface commit — but the INITIAL handshake (a
        // client's `get_registry` → the compositor advertising its globals,
        // incl. xdg-shell → the first `xdg` configure) all happens BEFORE any
        // surface commit. Without an unconditional flush those responses sit
        // queued forever: the client hits "failed to find xdg-shell", never
        // creates a surface, never commits, so nothing maps (grey screen) until
        // an input event forces a render+flush. The Ping renders committed
        // buffers on an idle loop; this delivers the handshake that gets a
        // client to that first commit.
        let _ = state.display_handle.flush_clients();
    });

    if is_session {
        session_target("stop");
    }
    result?;
    Ok(())
}
