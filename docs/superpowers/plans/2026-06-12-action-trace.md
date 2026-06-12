# Action Trace Log Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A per-session diagnostic file (`~/.local/state/atlaswm/trace.log`, toggled by `debug { trace #true }`) recording every user action and the target the compositor resolved it to.

**Architecture:** The pure layout crate returns a `ResizeTarget` outcome from the resize verbs (no IO there); a tiny `trace.rs` module in the compositor owns the file (self-disabling on IO errors); call sites in `handle_action`, the pointer dispatch, the grab, and the window/config handlers write one line each. Spec: `docs/superpowers/specs/2026-06-12-action-trace-design.md`.

**Tech Stack:** Rust, std only (no new deps). Timestamps are `[+SSS.mmm]` elapsed-since-enable; the header line carries the wall-clock unix time (std has no local-tz formatter — spec-sanctioned fallback).

**Gate (every task):** `nix develop -c cargo test --workspace` and `nix develop -c cargo clippy --workspace --all-targets` — green, no new warnings. Work on master.

---

### Task 1: `ResizeTarget` outcomes from the layout verbs

**Files:**
- Modify: `atlas-layout/src/resize.rs`
- Modify: `atlas-layout/src/lib.rs`

- [ ] **Step 1: Extend existing tests with outcome assertions (red)**

In resize.rs tests, capture and assert the return value in these existing tests (add the `let target = ...` binding and the one assert; change nothing else):

- `grow_x_widens_column_and_slides_later_columns`: `assert_eq!(target, Some(ResizeTarget::ColumnWidth { r: 0, c: 0, px: 690 }));`
- `grow_x_inside_h_split_adjusts_split_share`: `assert_eq!(target, Some(ResizeTarget::SplitShare { horizontal: true, child: 0 }));`
- `grow_y_adjusts_cell_share_in_column`: `assert_eq!(target, Some(ResizeTarget::CellShare { r: 0, c: 0, i: 0 }));`
- `grow_y_single_cell_falls_through_to_row_height`: `assert_eq!(target, Some(ResizeTarget::RowHeight { r: 0, px: 850 }));`
- `float_resize_steps_and_clamps` (first grow): `assert_eq!(target, Some(ResizeTarget::Float { w: before.w + 50, h: before.h }));`
- `resize_row_grows_and_rows_below_slide`: `assert_eq!(target, Some(ResizeTarget::RowHeight { r: 0, px: 850 }));`

Run: `nix develop -c cargo test -p atlas-layout resize` — FAILS to compile (no return value / no type).

- [ ] **Step 2: Implement (green)**

In resize.rs:

```rust
/// What a resize verb resolved to (innermost-first), so the shell can
/// trace or visualize the action. `None` from the verbs = no-op (no
/// focus / unknown id).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeTarget {
    /// Share shifted inside the nearest matching-orientation split.
    SplitShare { horizontal: bool, child: usize },
    /// Column width changed (push-X); px is the new width.
    ColumnWidth { r: usize, c: usize, px: i32 },
    /// Cell share shifted within the column.
    CellShare { r: usize, c: usize, i: usize },
    /// Row height changed (ripple-Y); px is the new height.
    RowHeight { r: usize, px: i32 },
    /// Float resized; the new size.
    Float { w: i32, h: i32 },
}
```

Change signatures: `pub fn resize_focused(...) -> Option<ResizeTarget>` and `pub fn resize_row(...) -> Option<ResizeTarget>`. Each existing branch returns its variant: float branch → `Some(Float { w: rect.w, h: rect.h })` (post-clamp values); split-walk hit → `Some(SplitShare { horizontal: want_horizontal, child: path[depth] })`; X fall-through → `Some(ColumnWidth { r, c, px: col.width })` (post-clamp); Y cell branch → `Some(CellShare { r, c, i })`; Y row branch and `resize_row` → `Some(RowHeight { r, px: row.height })`; every early-return guard → `None`. Export: add `ResizeTarget` to lib.rs's `pub use resize::{...}`.

- [ ] **Step 3: Gate + commit**

Both gates green (the compositor's `handle_action` ignores the new return values until Task 3 — `let _ = ...` is NOT needed; Rust only lints unused `#[must_use]`; verify no new warnings).

```bash
git add -A && git commit -m "atlas-layout: resize verbs report their resolved target (ResizeTarget)"
```

---

### Task 2: `trace.rs` module + `debug { trace }` config

**Files:**
- Create: `atlaswm/src/trace.rs`
- Modify: `atlaswm/src/main.rs` (mod decl)
- Modify: `atlaswm/src/config.rs`
- Modify: `atlaswm/src/state.rs`

- [ ] **Step 1: Config tests (red)**

```rust
    #[test]
    fn debug_trace_defaults_off_and_overrides() {
        assert!(!Config::default().debug_trace);
        assert!(Config::parse(r#"debug { trace #true }"#).unwrap().debug_trace);
    }

    #[test]
    fn debug_rejects_non_bool_and_unknown_keys() {
        assert!(Config::parse(r#"debug { trace 1 }"#).is_err());
        assert!(Config::parse(r#"debug { tracee #true }"#).is_err());
    }
```

Run config tests — FAIL (no field).

- [ ] **Step 2: Config implementation**

`Config.debug_trace: bool` (default false), threaded through `ScalarOverrides` (Option<bool>, empty/merged_with/resolve). `collect()` gains a `"debug"` section arm in the style of `resize`: child `trace` reads `val.as_bool()` (`ok_or("debug trace: expected a boolean (#true / #false)")`), unknown children error. DEFAULT_CONFIG gains, next to the resize section:

```kdl
// Diagnostics: when on, every action and its resolved target is
// appended to $XDG_STATE_HOME/atlaswm/trace.log (fresh per session).
debug {
    trace #false
}
```

- [ ] **Step 3: trace.rs**

```rust
//! Per-session action trace: one line per user action with the target
//! the compositor resolved it to. Diagnostic aid — lets a post-session
//! reader distinguish "bug" from "surprising but intended".

use std::io::Write;

pub struct Trace {
    file: Option<std::fs::File>,
    start: std::time::Instant,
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
```

`mod trace;` in main.rs. `pub trace: trace::Trace` field on AtlasState, initialized `Trace::new()` in `AtlasState::new` — and right after the initial config is loaded there (find where `config` is first set), `if config.debug_trace { trace.enable() }` so a startup-enabled trace needs no reload.

- [ ] **Step 4: Live-reload toggle**

In `apply_config` (state.rs): before `self.config = new`, capture `let trace_was = self.config.debug_trace;`. After the assignment: `if self.config.debug_trace != trace_was { if self.config.debug_trace { self.trace.enable() } else { self.trace.disable() } }`, then `self.trace.log("config reloaded");`. In `maybe_reload_config`'s parse-error branch, add `self.trace.log(&format!("config error, kept last-good: {e}"));` — note the borrow: format first if needed.

- [ ] **Step 5: Gate + commit**

```bash
git add -A && git commit -m "atlaswm: action trace module behind debug { trace } config"
```

---

### Task 3: Call sites + docs

**Files:**
- Modify: `atlaswm/src/input.rs`
- Modify: `atlaswm/src/grabs.rs`
- Modify: `atlaswm/src/handlers/xdg_shell.rs`
- Modify: `README.md`, `CLAUDE.md`

- [ ] **Step 1: handle_action lines**

At the top of `handle_action`, log every dispatched action with submap context (cheap guard so the format! only runs when enabled):

```rust
        if self.trace.is_enabled() {
            let ctx = match &self.active_submap {
                Some(name) => format!(" (submap: {name})"),
                None => String::new(),
            };
            self.trace.log(&format!("key {action:?}{ctx}"));
        }
```

The three Resize arms additionally log the outcome: `let target = self.layout.resize_focused(...); if self.trace.is_enabled() { self.trace.log(&format!("  -> {target:?}")); }` (same for resize_row). The Submap arm logs `submap enter {name}` (log BEFORE moving `name` into self.active_submap), SubmapExit logs `submap exit`; in `process_input_event`, the `SubmapInput::Exit` (Escape hatch) branch logs `submap exit (escape)`. The ToggleFloat arm logs `float toggle` followed by the focused id.

- [ ] **Step 2: Grab lines**

In the pointer dispatch (input.rs), just before each `pointer.set_grab`: `self.trace.log(&format!("grab move-float id={id:?}"))` / `grab resize-float id={id:?} edges=({edge_x},{edge_y})` / `grab seam x={:?} y={:?}` with the SeamGrab fields. In `PlaneDragGrab::unset` (grabs.rs): `data.trace.log("grab end");` (before the existing anchor clear). In xdg_shell.rs `move_request`/`resize_request`, log `grab move-float (client request) ...` / `grab resize-float (client request) ...` similarly.

- [ ] **Step 3: Window lifecycle lines**

Find where a new toplevel receives its layout id (follow `new_toplevel` in xdg_shell.rs to the insert call — it may be in the commit-mapping path; log at the point the WindowId exists): `window {id:?} mapped`. In `toplevel_destroyed`: `window {id:?} closed` (resolve the id BEFORE the window list is pruned; if the handler removes it, capture first).

- [ ] **Step 4: Docs**

README: one bullet in the config/features area: `debug { trace #true }` writes a per-session action trace to `~/.local/state/atlaswm/trace.log` — turn it on when something behaves oddly and share the file. CLAUDE.md: in the interaction-feedback UX roadmap bullet, note the diagnostic half shipped (action trace, 2026-06-12) and the visual half remains; add one line to "Current state"/Next-step section: action trace shipped (spec + plan paths).

- [ ] **Step 5: Gate + commit**

```bash
git add -A && git commit -m "atlaswm: trace every action, grab, and window event to the session log"
```

---

## Acceptance (manual, user)

Spec's acceptance list: enable via live reload → fresh file with header; resize-submap session shows key+outcome pairs; seam drag shows grab-start with both targets + grab end; disable stops writes; unwritable state dir → one warning, session fine.

## Self-review notes

- Spec table ↔ tasks: bind lines + outcomes (T3S1), grab start/end (T3S2), submap enter/exit incl. Escape (T3S1), window lifecycle (T3S3), config reload + kept-last-good (T2S4), switch + path + truncate + self-disable (T2S3). Per-motion events: nowhere logged — matches out-of-scope.
- ResizeTarget px values are post-clamp — matches the spec's example lines.
- No new dependencies; elapsed-stamp fallback is the spec's sanctioned variant.
