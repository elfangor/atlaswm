//! Per-session action trace: one line per user action with the target
//! the compositor resolved it to. Diagnostic aid — lets a post-session
//! reader distinguish "bug" from "surprising but intended".
//!
//! Two sinks (TECH-03):
//! - **Flight recorder, always on.** The last [`RING_CAP`] lines live in
//!   memory and are dumped to stderr (`session.log`) on a panic or a fatal
//!   exit, so a crash in daily use comes with its action history.
//! - **`trace.log`, opt-in** via `debug { trace #true }`. Every line, to a
//!   file. Per-frame lines are NOT trace lines: they're
//!   `tracing::trace!(target: "atlaswm::render")`, behind `RUST_LOG`, so the
//!   file stays action-rate and safe to leave on.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::Mutex;

/// How many recent lines the flight recorder keeps.
const RING_CAP: usize = 256;

/// A bounded FIFO of recent lines.
struct Recorder {
    lines: VecDeque<String>,
    cap: usize,
}

impl Recorder {
    const fn new(cap: usize) -> Self {
        Recorder { lines: VecDeque::new(), cap }
    }

    fn push(&mut self, line: String) {
        if self.lines.len() == self.cap {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn snapshot(&self) -> Vec<String> {
        self.lines.iter().cloned().collect()
    }
}

/// Global because the panic hook can't borrow `AtlasState`.
static RING: Mutex<Recorder> = Mutex::new(Recorder::new(RING_CAP));

/// Dump the flight recorder to stderr (`session.log` in a real session),
/// oldest line first, under a header naming `why`. Never blocks: if the
/// ring is mid-write (a panic inside `Trace::log` itself), it says so.
pub fn dump_recent(why: &str) {
    let lines = match RING.try_lock() {
        Ok(r) => r.snapshot(),
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().snapshot(),
        Err(std::sync::TryLockError::WouldBlock) => {
            eprintln!("---- atlaswm flight recorder ({why}): busy, skipped ----");
            return;
        }
    };
    eprintln!("---- atlaswm flight recorder ({why}): last {} trace lines ----", lines.len());
    for line in lines {
        eprintln!("{line}");
    }
    eprintln!("---- end of flight recorder ----");
}

/// Chain a panic hook that dumps the flight recorder after the default
/// report (message + backtrace). Install once, early in `main`.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        dump_recent("panic");
    }));
}

pub struct Trace {
    file: Option<std::io::LineWriter<std::fs::File>>,
    start: std::time::Instant,
}

impl Default for Trace {
    fn default() -> Self {
        Self::new()
    }
}

impl Trace {
    pub fn new() -> Self {
        Trace { file: None, start: std::time::Instant::now() }
    }

    /// Whether trace lines are worth formatting: always, since the flight
    /// recorder keeps every line (callers still guard their `format!` with
    /// this, which keeps the door open to a cheap off-switch later).
    pub fn is_enabled(&self) -> bool {
        true
    }

    /// Open the trace file fresh (truncating). IO failures warn once
    /// and leave the trace disabled — never the session's problem.
    pub fn enable(&mut self) {
        let dir = std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                    .join(".local/state")
            })
            .join("atlaswm");
        let path = dir.join("trace.log");
        let opened = std::fs::create_dir_all(&dir).and_then(|_| std::fs::File::create(&path));
        match opened {
            Ok(mut f) => {
                let unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let _ = writeln!(f, "atlaswm action trace; session start unix={unix}; stamps are seconds since start");
                self.file = Some(std::io::LineWriter::new(f));
                tracing::info!("action trace enabled: {}", path.display());
            }
            Err(e) => {
                tracing::warn!("action trace disabled, cannot open {}: {e}", path.display());
                self.file = None;
            }
        }
    }

    pub fn disable(&mut self) {
        if self.file.take().is_some() {
            tracing::info!("action trace disabled");
        }
    }

    /// Record one stamped line in the flight recorder and, when enabled,
    /// append it to `trace.log`. On a file IO error: warn once and stop
    /// writing the file (the recorder keeps going).
    pub fn log(&mut self, msg: &str) {
        let line = format!("[+{:>7.3}] {msg}", self.start.elapsed().as_secs_f64());
        if let Ok(mut ring) = RING.lock() {
            ring.push(line.clone());
        }
        let Some(f) = self.file.as_mut() else { return };
        if let Err(e) = writeln!(f, "{line}") {
            tracing::warn!("action trace write failed, disabling: {e}");
            self.file = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorder_keeps_the_newest_lines_oldest_first() {
        let mut r = Recorder::new(3);
        for i in 0..5 {
            r.push(format!("line {i}"));
        }
        assert_eq!(r.snapshot(), vec!["line 2", "line 3", "line 4"]);
    }

    #[test]
    fn recorder_starts_empty() {
        assert!(Recorder::new(4).snapshot().is_empty());
    }
}
