# Screen sharing #3 — wlr-screencopy cursor-exclusion (`overlay_cursor`) — design

**Date:** 2026-06-16
**Status:** approved (brainstorm), pending implementation
**Roadmap item:** Screen sharing, Route A (wlr-screencopy + xdg-desktop-portal-wlr).
Sub-project **#3 of 4**, **scoped to cursor-exclusion only** (region capture and
`copy_with_damage` damage events were deliberately dropped — see Scope below).

1. wlr-screencopy output capture (shm) — SHIPPED (#1).
2. dmabuf zero-copy path — SHIPPED (#2).
3. **cursor-exclusion** ← THIS SPEC.
4. NixOS portal wiring + docs (the user's nix config is already applied).

## Goal

Honor the ScreenCast portal's cursor mode: when a client requests
`overlay_cursor=false` (the portal "hidden cursor" mode, which xdpw maps to
`overlay_cursor=0`), the captured frame **excludes** the compositor cursor;
`overlay_cursor=true` keeps it (the behavior #1/#2 already have). Applies to both
the shm and dmabuf capture paths.

## Background

- #1/#2 capture the **composited** frame: the DRM render path
  (`backend/drm/mod.rs::render_surface`) builds the content element list, then
  builds `cursor_elements: Vec<LayerElement>` SEPARATELY, then prepends:
  `let elements = cursor_elements.into_iter().chain(elements).collect()`. That
  combined list is rendered to scanout AND passed to
  `screencopy::service_screencopy`, so today every capture includes the cursor.
- `cursor_elements` is only non-empty for the output the pointer is currently
  over (the cursor is drawn on one output at a time, at output-local coords).
- #1 originally parsed `overlay_cursor` but **dropped** it (didn't store it),
  precisely because cursor-exclusion was deferred to here. `ScreencopyFrameData`
  is currently `{ output: Option<Output> }`; `PendingScreencopy` is
  `{ frame, output, buffer, kind }`.
- The wlr-screencopy `capture_output(frame, overlay_cursor: i32, output)` request
  already delivers the flag; the manager arm currently does `let _ =
  overlay_cursor; state.begin_screencopy(frame, output, data_init)`.

## Scope

- **In:** `overlay_cursor=false` excludes the cursor from the capture (both shm
  and dmabuf).
- **Out (dropped from the original #3 bundle, YAGNI):**
  - **Region capture** (`capture_output_region`) — stays `failed()`. The user's
    xdpw chooser is `chooser_type=dmenu` (whole-output), so region is never
    requested. Revisit only if the chooser changes to slurp.
  - **`copy_with_damage` damage events** — a pure optimization hint; every
    wlr-screencopy client works without it (assumes full-frame damage). Not worth
    the persistent per-stream damage tracking it would need.

## Architecture

All in `atlaswm/src/screencopy.rs` plus one edit in `backend/drm/mod.rs`.

### 1. Store the flag again
- `ScreencopyFrameData { output: Option<Output>, overlay_cursor: bool }`.
- `PendingScreencopy { frame, output, buffer, kind, overlay_cursor: bool }`.
- `begin_screencopy(frame, overlay_cursor: bool, output, data_init)` stores it in
  `ScreencopyFrameData`. The manager `CaptureOutput` arm passes
  `overlay_cursor != 0` (drop the `let _ = overlay_cursor;`).
  `CaptureOutputRegion` initializes its `ScreencopyFrameData` with
  `overlay_cursor: false` (it `failed()`s anyway; the field just needs a value).
- The `copy`/`copy_with_damage` handler copies `data.overlay_cursor` into the
  pushed `PendingScreencopy`.

### 2. Record the cursor count at the render→service handoff
**`LayerElement` is NOT `Clone`** (`Rescale`/`RelocateRenderElement` derive only
`Debug`), so the cursor and content cannot be cloned/recombined per frame.
Instead we exploit the existing layout: the combined list is built
**cursor-first** (`cursor_elements ++ content`), so the cursor occupies a known
prefix. In `render_surface`, capture `cursor_count = cursor_elements.len()`
BEFORE the existing `let elements = cursor_elements.into_iter().chain(elements)
.collect()` (which is otherwise unchanged — `render_frame(&elements)` stays
exactly as today, no clone, no new `scanout` var). Pass `&elements` +
`cursor_count` to `service_screencopy`, AFTER `render_frame` (unchanged ordering).

### 3. Slice the cursor prefix per-frame in `service_screencopy`
New signature:
```rust
pub fn service_screencopy(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[crate::winit::LayerElement],
    cursor_count: usize,
    pending: &mut Vec<PendingScreencopy>,
)
```
For each parked frame on this output (after the `is_alive` check), select a
sub-slice (no allocation, no clone):
```rust
let frame_elements: &[crate::winit::LayerElement] = if p.overlay_cursor {
    elements                       // cursor (prefix) + content
} else {
    &elements[cursor_count..]      // content only
};
match copy_one(renderer, output, frame_elements, &p) { … }
```
`cursor_count <= elements.len()` always (the cursor is a prefix of the combined
list), so the slice is always valid. `copy_one` / `copy_one_shm` /
`copy_one_dmabuf` are unchanged — they take `elements: &[LayerElement]` and now
receive the per-frame sub-slice.

## Why correct everywhere

- `overlay_cursor=true` → `cursor ++ content` = exactly today's combined list →
  byte-identical to #1/#2 behavior.
- `overlay_cursor=false` → `content` only → no cursor.
- A capture of an output the pointer is NOT over → `cursor` is empty → both flag
  values yield `content` only (there's no cursor on that monitor anyway). Correct.
- shm and dmabuf both go through `service_screencopy` → `copy_one`, so the split
  applies to both with no per-path code.

## Error handling / edge cases

Unchanged from #1/#2: region `failed()`, winit/locked/unresolved-output/bad-buffer
rejects, duplicate-park guard, `is_alive` check, one terminal event per frame.

## Config / IPC

None new.

## Testing

- **No new unit test.** The change is a stored bool + an element-list assembly;
  there is no pure logic worth testing (a `LayerElement` can't be constructed in a
  unit test — same as #1/#2's render-path tasks, which were build/clippy-gated).
- Build + clippy + the existing suite stay green.
- **Session-gated**, verified by the user: with a portal/app requesting
  cursor-hidden, the cursor is ABSENT from the shared frame; default (embedded
  cursor) keeps it present, as before. (OBS PipeWire capture / a Meet share toggled
  between cursor modes if the app exposes it; otherwise xdpw's cursor mode.)

## Non-goals / future

- Region capture, damage events (dropped above; each could be a small future spec
  if a real need appears).
- #4: NixOS portal wiring (the nix config is already applied) + user docs.
- Per-output / metadata-cursor modes (the portal's "metadata" cursor mode, where
  the cursor is sent out-of-band) — out of scope; we only do embedded vs hidden.
