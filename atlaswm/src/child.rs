//! How atlaswm starts other programs (terminals, `spawn:`, `spawn-at-startup`,
//! the idle command, session helpers).
//!
//! Every child gets:
//! - **its own session** (`setsid`), so it has no controlling terminal. On a
//!   real session atlaswm's controlling terminal is the VT, and a process
//!   whose controlling terminal is the VT may switch its keyboard back on and
//!   read every keystroke, lock-screen password included (SEC-13);
//! - **stdin from `/dev/null`** and **stdout into atlaswm's stderr** (the
//!   session log), instead of the VT;
//! - **the fd limit atlaswm started with**: atlaswm raises its own soft
//!   `RLIMIT_NOFILE` (see [`raise_fd_limit`]), but programs that still use
//!   `select()` break on fds above 1024 (SEC-10).

use std::ffi::OsStr;
use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// The `RLIMIT_NOFILE` atlaswm started with, restored in every child.
static ORIGINAL_NOFILE: OnceLock<libc::rlimit> = OnceLock::new();

/// The soft fd limit to raise to: the hard limit, when it is higher.
pub(crate) fn raised_soft_limit(soft: libc::rlim_t, hard: libc::rlim_t) -> Option<libc::rlim_t> {
    (soft < hard).then_some(hard)
}

/// Raise atlaswm's soft `RLIMIT_NOFILE` to the hard limit. Every client
/// connection, shm pool, dmabuf and fence costs atlaswm an fd, and a session
/// started at the usual soft limit of 1024 could run out: the Wayland socket
/// then stops accepting (SEC-10). Call once at startup; children get the
/// original limit back.
pub fn raise_fd_limit() {
    let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit writes into the rlimit we pass, a valid local.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } != 0 {
        tracing::warn!("getrlimit(NOFILE) failed: {}", std::io::Error::last_os_error());
        return;
    }
    let _ = ORIGINAL_NOFILE.set(lim);
    if let Some(soft) = raised_soft_limit(lim.rlim_cur, lim.rlim_max) {
        let raised = libc::rlimit { rlim_cur: soft, rlim_max: lim.rlim_max };
        // SAFETY: setrlimit reads the rlimit we pass, a valid local.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raised) } == 0 {
            tracing::info!(from = lim.rlim_cur, to = soft, "raised the open-file limit");
        } else {
            tracing::warn!("setrlimit(NOFILE) failed: {}", std::io::Error::last_os_error());
        }
    }
}

/// A `Command` for a child program, set up as the module doc describes.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    cmd.stdout(stdout_to_log());
    let original = ORIGINAL_NOFILE.get().copied();
    // SAFETY: the closure runs in the child between fork and exec. It calls
    // only async-signal-safe functions (setsid, setrlimit) on a copied value,
    // and allocates nothing.
    unsafe {
        cmd.pre_exec(move || {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            if let Some(lim) = original {
                libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
            }
            Ok(())
        });
    }
    cmd
}

/// The child's stdout: a copy of our stderr (the session log in a session),
/// or `/dev/null` if it can't be duplicated.
fn stdout_to_log() -> Stdio {
    std::io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    #[test]
    fn the_soft_fd_limit_rises_to_the_hard_one() {
        assert_eq!(raised_soft_limit(1024, 524_288), Some(524_288));
        assert_eq!(raised_soft_limit(4096, 4096), None);
    }

    #[test]
    fn a_child_runs_in_its_own_session_with_no_terminal_input() {
        let out = command("sh")
            .args(["-c", "cut -d' ' -f6 /proc/$$/stat; readlink /proc/$$/fd/0"])
            .stdout(Stdio::piped())
            .output()
            .expect("sh runs");
        let text = String::from_utf8(out.stdout).expect("utf-8");
        let mut lines = text.lines();
        let child_sid: i32 = lines.next().expect("sid line").parse().expect("a number");
        // SAFETY: getsid(0) only reads the calling process's session id.
        let our_sid = unsafe { libc::getsid(0) };
        assert_ne!(child_sid, our_sid, "the child must lead its own session");
        assert_eq!(lines.next(), Some("/dev/null"), "stdin must not be our terminal");
    }
}
