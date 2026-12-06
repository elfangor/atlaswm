//! Ending atlaswm with a signal runs the same clean exit as the `quit`
//! action's last step (`AtlasState::shutdown`): SIGTERM (`kill`, logind at
//! logout or shutdown), SIGINT (Ctrl+C in the terminal running a nested
//! atlaswm) and SIGHUP (that terminal closing). Without this the default
//! action ended the process on the spot: the programs it started kept
//! running, the IPC and Wayland sockets stayed behind (a stale IPC socket
//! makes `atlasctl` outside the session see "multiple atlaswm sockets"), and
//! `atlaswm-session.target` was never stopped.
//!
//! A handler that writes one byte to a pipe, not a blocked signal read
//! through signalfd: a blocked signal stays blocked in every child, so a
//! terminal started by atlaswm would ignore SIGTERM. A caught signal goes
//! back to its default in a child when it starts a program. Each handler
//! runs once (`SA_RESETHAND`): a second signal gets the default action and
//! ends atlaswm at once, the way out if the clean exit hangs.

use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicI32, Ordering};

/// The pipe's write end, for the handler; -1 until [`watch`] runs.
static WRITE_END: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(sig: libc::c_int) {
    let fd = WRITE_END.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte = sig as u8;
        // SAFETY: write(2) is async-signal-safe, and `byte` is a valid local.
        // The pipe is non-blocking: if it is full the byte is dropped, and
        // the one already there is enough.
        unsafe { libc::write(fd, (&raw const byte).cast(), 1) };
    }
}

/// Catch each of `signals` once. Returns the read end of a pipe that becomes
/// readable when one arrives; each byte on it is the signal's number.
pub fn watch(signals: &[libc::c_int]) -> std::io::Result<OwnedFd> {
    let mut fds = [-1; 2];
    // SAFETY: pipe2 writes two fds into the array we pass.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: pipe2 succeeded, so fds[0] is an open fd that nothing else owns.
    let read_end = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    // The write end stays open for the life of the process: the handler may
    // run at any time.
    WRITE_END.store(fds[1], Ordering::Relaxed);
    let handler: extern "C" fn(libc::c_int) = on_signal;
    for &sig in signals {
        // SAFETY: an all-zero sigaction is valid; we set the fields we use.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = handler as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART | libc::SA_RESETHAND;
        // SAFETY: sigemptyset on a valid local; sigaction with a valid new
        // action and no old one.
        let ok = unsafe {
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(sig, &action, std::ptr::null_mut())
        };
        if ok != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(read_end)
}

/// The signal's name for the log.
pub fn name(sig: libc::c_int) -> &'static str {
    match sig {
        libc::SIGTERM => "SIGTERM",
        libc::SIGINT => "SIGINT",
        libc::SIGHUP => "SIGHUP",
        _ => "a signal",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_watched_signal_lands_on_the_pipe_once_then_gets_its_default_back() {
        // SIGUSR2: nothing else in the test binary uses it.
        let fd = watch(&[libc::SIGUSR2]).expect("watch SIGUSR2");
        // SAFETY: raise runs our handler on this thread before it returns.
        unsafe { libc::raise(libc::SIGUSR2) };
        let mut pipe = std::fs::File::from(fd);
        let mut buf = [0u8; 8];
        assert_eq!(pipe.read(&mut buf).expect("a byte after the signal"), 1);
        assert_eq!(buf[0], libc::SIGUSR2 as u8, "the byte names the signal");
        // SA_RESETHAND: a second one gets the default action (ends atlaswm
        // at once, the way out if the clean exit hangs).
        // SAFETY: a zeroed sigaction is a valid out-parameter.
        let mut now: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: querying only (null new action), into a valid local.
        unsafe { libc::sigaction(libc::SIGUSR2, std::ptr::null(), &mut now) };
        assert_eq!(now.sa_sigaction, libc::SIG_DFL);
    }
}
