# Action trace log — design

**Date:** 2026-06-12 · **Status:** approved by user (this session)

## Why

Post-M3c daily testing produces "weird results" that can't be attributed:
unfamiliarity, missing visual feedback, or a real bug. The compositor
needs to record what it *thought* it did, to a file the assistant can
read after a test session. (Sibling of the interaction-feedback UX
roadmap item — this is the diagnostic half; the visual half comes
later.)

## What

A per-session plain-text trace of every user-initiated action and the
target the compositor resolved it to.

- **Switch:** new config section `debug { trace #false }` (default
  off). Live reload toggles it mid-session: enabling opens the file
  fresh (truncate), disabling closes it.
- **Path:** `$XDG_STATE_HOME/atlaswm/trace.log`
  (`~/.local/state/atlaswm/trace.log` fallback); directory created on
  enable.
- **Format:** one line per event, `[HH:MM:SS.mmm] message`, wall-clock
  local time (matches "it happened around 12:03").

## Logged events

| Event | Example line |
|---|---|
| Bind dispatched (with submap context) | `key grow-x (submap: resize)` |
| Resize verb outcome (from the layout) | `→ split share (h), child 1 of cell (r0, c1)` / `→ column 1 width 690px` / `→ row 0 height 850px` / `→ float 690x400` / `→ no-op (no focus)` |
| Pointer grab start | `grab move-float id=7` / `grab resize-float id=7 edges=(-1,1)` / `grab seam x=ColumnWidth{c:0,sign:1,..} y=CellBoundary{idx:1,..}` |
| Pointer grab end | `grab end` |
| Submap enter/exit | `submap enter resize` / `submap exit` |
| Window lifecycle | `window 7 mapped` / `window 7 closed` / `window 7 float on` |
| Config reload | `config reloaded` / `config error, kept last-good: <e>` |

NOT logged: per-motion drag events (the grab-start line carries the
resolved targets, which is what diagnosis needs), focus-only changes,
render/frame noise.

## How

- **`atlaswm/src/trace.rs` (new):** `pub struct Trace(Option<File>)` on
  `AtlasState`. `enable()` (mkdir + create/truncate + header line),
  `disable()`, `log(msg: impl AsRef<str>)`. Any IO error emits ONE
  `tracing::warn!` and self-disables — the trace must never take the
  session down. Timestamps via `std::time` + a small local-time
  formatter (no new heavy deps; if local-time needs a crate, use
  elapsed-since-start `[+SS.mmm]` instead and note the session start
  wall-clock in the header line).
- **Layout outcomes, pure-crate boundary preserved:** `atlas-layout`
  stays IO-free. `resize_focused` and `resize_row` return
  `Option<ResizeTarget>` (new `pub enum ResizeTarget` in resize.rs:
  `SplitShare { horizontal, child }`, `ColumnWidth { r, c, px }`,
  `CellShare { r, c, i }`, `RowHeight { r, px }`, `Float { w, h }`;
  `None` = no-op). Derives Debug; the compositor formats the lines.
  Existing callers/tests may ignore the return value; a few layout
  tests gain outcome assertions to pin the reporting.
- **Call sites (compositor):** `handle_action` (bind + outcome lines),
  pointer-button dispatch and `PlaneDragGrab` unset (grab lines),
  submap set/clear, window map/close handlers, `apply_config` /
  `maybe_reload_config` (reload lines + trace enable/disable on
  toggle).
- **Config:** `debug { trace #false }` parsed like the other sections
  (unknown children error; KDL bool). Live reload diffs the flag and
  calls enable/disable.

## Out of scope

- Per-motion drag traces, frame/render events
- Log rotation (truncate-on-enable bounds growth per session)
- `atlasctl query` / IPC state dumps (M3d)
- On-screen target highlighting (interaction-feedback UX item)

## Acceptance

1. `debug { trace #true }` in the user config (live reload) creates a
   fresh `~/.local/state/atlaswm/trace.log` with a header line.
2. A resize-submap session produces matching key/outcome lines; a
   Mod+RightClick seam drag produces one grab-start line with both
   seam targets and one `grab end`.
3. Disabling the flag stops writes; re-enabling truncates.
4. `chmod -w` the state dir → one warning, session unaffected.
