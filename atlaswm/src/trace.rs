//! Per-session action trace: one line per user action with the target
//! the compositor resolved it to. Diagnostic aid — lets a post-session
//! reader distinguish "bug" from "surprising but intended".

use std::io::Write;

pub struct Trace {
    file: Option<std::fs::File>,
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

    pub fn is_enabled(&self) -> bool {
        self.file.is_some()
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
                self.file = Some(f);
                self.start = std::time::Instant::now();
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

    /// Append one stamped line. On IO error: warn once, self-disable.
    pub fn log(&mut self, msg: &str) {
        let Some(f) = self.file.as_mut() else { return };
        let t = self.start.elapsed();
        if let Err(e) = writeln!(f, "[+{:>7.3}] {msg}", t.as_secs_f64()) {
            tracing::warn!("action trace write failed, disabling: {e}");
            self.file = None;
        }
    }
}
