# Output rotation — design

**Date:** 2026-06-17
**Status:** design (pending implementation plan)

## Goal

Let a monitor be displayed rotated (portrait / 90°/180°/270°) on the **DRM
backend** — both rendering AND input correct — configured per-output. The
motivating case is a dual-monitor setup with one monitor physically rotated 90°
(portrait), which is currently a hard blocker: atlaswm only positions outputs
(`x=`/`y=`), it can't rotate them.

## Approach

Use Smithay's native **`Output` transform** (`smithay::utils::Transform`:
`Normal` / `_90` / `_180` / `_270`). The compositor places content in a
*logical* coordinate space; the output transform rotates the composited image
for scan-out to the physically-rotated panel. The cursor, layer-shell surfaces,
and windows all ride the same transform, so they come out correct on the
physical (rotated) display.

**Rejected alternatives:**
- *Rotate the framebuffer ourselves / a custom present rework* — reinvents what
  Smithay's transform already does, and would have to be redone for input.
- *Transform only the rendered window elements* — leaves the cursor,
  layer-shell, and scan-out orientation wrong; doesn't actually rotate the panel.

The real work is **threading the transform through atlaswm's per-output
geometry and the hand-rolled render paths** — not the rotation primitive itself.

## Architecture

### 1. Config — `OutputCfg.transform`

Add an optional `transform` property to `OutputCfg` (`config.rs:372`) and parse
it in the `outputs { }` block (`config.rs:~1131`, alongside `x`/`y`/`plane`):

```kdl
outputs {
    "DP-1"  x=0    y=0   plane=1
    "DP-2"  x=1920 y=0   plane=2  transform="90"
}
```

Accepted values: `normal` (default) / `90` / `180` / `270`, mapped to
`smithay::utils::Transform`. Flipped variants (`flipped`, `flipped-90`, …) are a
trivial later extension — **out of scope for v1 (YAGNI)**. An invalid value is a
config error → last-good config kept + logged (same as every other field).

### 2. Apply — `change_current_state`

At DRM output setup the transform arg is currently `None`
(`backend/drm/mod.rs:700`: `change_current_state(Some(wl_mode), None, None,
Some(position))`). Pass `Some(transform)` from the resolved per-output config,
both at init and on live-reload (when the `outputs` config changes the
transform, re-apply via `change_current_state`).

### 3. Logical geometry — the core threading

A 90°/270° output's *logical* size is H×W (a 1920×1080 panel → 1080×1920
logical). Source of truth: `Output::current_transform().transform_size(mode)`.
Everywhere atlaswm uses the output's size for layout must use the **transformed
(logical)** size, not the raw mode:

- The **combined screen space** layout (`OutputState.global_pos`, laid
  left-to-right) — a rotated output occupies its rotated logical footprint, so a
  portrait monitor next to a landscape one packs correctly.
- The per-output **layer-shell usable area** (`OutputState.usable`,
  `recompute_usable_area_for`) — bars anchor to the rotated edges.
- The **viewport** visible size + every plane's `reference_size` on that output.

### 4. Pointer

Input is already handled in *logical* coordinates: the DRM pointer accumulates
deltas onto `last_pointer_screen` and clamps to the output geometry
(`input.rs:593`), then `pointer_moved` maps screen→output-local→plane
(`input.rs:325-344`). Because the output's logical geometry is rotated by #3,
the mouse path should follow **without an explicit transform inverse** — the
pointer roams the same rotated logical space the content lives in. This is a
**verification step**, not expected to be a large change; confirm on hardware
that the cursor and clicks land correctly on the rotated output (absolute
devices like touchscreens/tablets, which carry device coords, are out of scope
for v1).

### 5. Render

The normal Space → `DrmCompositor` path composites with the output's transform,
so it rotates for free. The risk is atlaswm's **hand-rolled DRM render paths**,
which build their own element lists and must composite under the same output
transform: the per-output divergent-plane render, the cursor sprite, the
dedicated fullscreen path, the lock path, and the **screencopy** offscreen
re-render. Each must be verified/threaded so a rotated output is correct in
every mode (including a screen-share of a rotated monitor). winit (nested) is
single-output and dev-only; it inherits the transform if the path is shared,
otherwise rotation there is deferred.

## Scope

**In:** DRM backend; `normal`/`90`/`180`/`270`; rendering + mouse input + cursor
+ layer-shell + the custom render paths; dual-monitor mixed-orientation layout.

**Out (v1):** flipped transforms; per-output (fractional) scaling; nested-winit
rotation unless it falls out for free; absolute-coordinate input devices
(touch/tablet) on a rotated output.

## Testing

DRM-render change → **TTY-gated on real hardware** via `scripts/test-drm.sh`,
one change at a time, reading `session.log` — never a blind rebuild (the dmabuf
lesson). Success criteria:
1. A single monitor with `transform="90"` displays upright (content not clipped
   or off-screen), cursor + clicks land correctly.
2. A dual-monitor setup (one landscape, one portrait) lays out without overlap
   or gaps; the pointer crosses between them correctly; pan/zoom/focus follow
   the mouse's monitor.
3. A bar (waybar) anchors to the rotated monitor's edges (usable area correct).
4. `transform` absent / `normal` is byte-identical to today (the safety
   property).

## Risks

- The hand-rolled render paths (#5) are the main risk — each is a place the
  transform could be missed (esp. the screencopy offscreen + the cursor).
- Mixed-orientation `global_pos` layout (#3): getting the rotated footprint and
  the cross-monitor pointer hand-off right with one output portrait.
- Only real hardware (a rotated panel) validates it; gate incrementally on a TTY.
