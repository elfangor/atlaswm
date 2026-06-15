#![allow(irrefutable_let_patterns)]

mod anchors;
mod backend;
mod config;
mod cursor;
mod gather;
mod grabs;
mod handlers;
mod input;
mod ipc;
mod labels;
mod marks;
mod overview;
mod rules;
mod state;
mod summon;
mod system_bell;
mod tags;
mod text;
mod trace;
mod winit;

use smithay::reexports::{
    calloop::EventLoop,
    wayland_server::{Display, DisplayHandle},
};
pub use state::AtlasState;

pub struct CalloopData {
    state: AtlasState,
    display_handle: DisplayHandle,
}

/// Point stderr (fd 2) at `$XDG_STATE_HOME/atlaswm/session.log` so a session's
/// logs/panics survive (the display manager throws stderr away). The previous
/// session's log is kept as `session.log.old` (a fresh launch truncates the
/// live one). Best-effort: any failure leaves stderr as-is.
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // In a real session (DRM) the display manager discards our stderr, so any
    // warning/error/panic is lost. Redirect stderr to a log file FIRST, before
    // tracing init, so it captures everything (including panics — the default
    // panic hook writes to stderr). Nested (winit) dev runs keep their
    // terminal output untouched.
    if std::env::args().any(|a| a == "--session") {
        redirect_session_log();
    }

    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let mut event_loop: EventLoop<CalloopData> = EventLoop::try_new()?;

    let display: Display<AtlasState> = Display::new()?;
    let display_handle = display.handle();

    let (config, config_error) = config::Config::load_from(&config::Config::path());
    if let Some(e) = &config_error {
        tracing::error!("config error, using defaults: {e}");
    }

    let state = AtlasState::new(&mut event_loop, display, config);

    let mut data = CalloopData {
        state,
        display_handle,
    };

    let handle = event_loop.handle();
    ipc::init(&mut data.state, &handle);

    // DRM (real session) when launched from a TTY (no nesting host) or
    // forced with `--session`; winit (nested dev) otherwise.
    let force_session = std::env::args().any(|a| a == "--session");
    let nested = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("DISPLAY").is_some();
    if force_session || !nested {
        crate::backend::drm::init_drm(&mut event_loop, &mut data)?;
    } else {
        crate::winit::init_winit(&mut event_loop, &mut data)?;
    }

    // Embed an XWayland server so X11 apps (Discord, Steam, games, …) run.
    // After backend init so it can't flip the nested/session choice above
    // (it sets DISPLAY=:N once ready, for spawned children). Backend-agnostic
    // — works nested (winit) and in a real DRM session. Never the session's
    // problem: a failure just disables X11.
    crate::handlers::xwayland::start_xwayland(&event_loop.handle(), &mut data.state);

    data.state.config_mtime = std::fs::metadata(config::Config::path())
        .and_then(|m| m.modified())
        .ok();
    let timer = smithay::reexports::calloop::timer::Timer::from_duration(
        std::time::Duration::from_secs(1),
    );
    event_loop
        .handle()
        .insert_source(timer, |_, _, data| {
            data.state.maybe_reload_config();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                std::time::Duration::from_secs(1),
            )
        })
        .map_err(|e| format!("failed to set up the config reload timer: {e}"))?;

    let child = input::spawn_terminal();
    data.state.adopt_child(child);

    // `spawn-at-startup` commands (a bar, wallpaper, …) — once, after init.
    // NOT re-run on live reload (the timer above only reloads config values).
    let startup = data.state.config.startup.clone();
    for argv in &startup {
        let child = input::spawn_command(argv);
        data.state.adopt_child(child);
    }

    event_loop.run(None, &mut data, move |_| {
        // atlaswm is running
    })?;

    Ok(())
}
