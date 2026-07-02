# atlaswm output scale (HiDPI)

Date: 2026-07-02
Status: approved (brainstormed interactively; scope + acceptance validated by the user)

## Summary

Support HiDPI monitors via **integer** output scaling. Each output gets an
explicit per-output integer `scale` (default 1); the compositor advertises
`wl_output.scale = n` so clients draw n× buffers, renders those buffers at
physical resolution, and scales its own drawn elements (borders, tabs, labels,
cursor, overview) by n. This is the idiomatic Wayland integer-scale model.

Motivation is forward-looking: nothing on the current dual-monitor RTX 3080 rig
needs it (see the `validate-via-daily-use` memory), but a future HiDPI panel
should show crisp, correctly-sized UI, and this is a public-release readiness
item. Fractional scaling is explicitly **out of scope** for v1.

## Why this is contained (the key structural fact)

The whole compositor already works in **logical** coordinates. `output_size()`
returns `Size<i32, Logical>` (`state.rs:829`), the viewport/layout/input all
operate in logical px, and the *only* place "physical" appears is the
render/backend layer — which today casts logical→physical with **no multiply**
(`drm/mod.rs:1109-1113`) and passes `Scale::from(1.0)` to every render call.

So integer scale is a **render-boundary change**, not a coordinate-system
rewrite:

- `atlas-layout` needs **zero** changes (confirmed: no `Physical`/`Scale`/
  `to_physical`/output-scale concept anywhere in the crate). This is the
  boundary test — if the layout crate stays untouched, the boundary is right.
- Input math (`input.rs:409` `pointer_moved`, `input.rs:321` `touch_plane_focus`)
  stays entirely logical and is essentially **unchanged**.
- The logical→physical multiply is (re)introduced only in `render.rs` + the two
  backends + output advertisement + cursor.

## Approach

**Chosen: client-side integer scaling, logical-canonical core.** Logical is the
source of truth for sizes/positions; physical is *derived at render time* as
`logical × scale`. Advertise `wl_output.scale = n`; clients render n× buffers
(smithay composites them at physical res); the compositor scales its own drawn
elements by n.

**Rejected alternatives:**

1. **Compositor supersampling** — render everything at 1× logical, then upscale
   the whole framebuffer to physical. Trivial in `render.rs` but blurry; it
   throws away the crisp-text payoff that is the entire point of HiDPI.
2. **Fractional scale** (`wp-fractional-scale-v1` + `viewporter`). Out of scope:
   it drags fractional-pixel math into every coordinate path and needs
   viewporter cooperation. Integer-only keeps every conversion an exact multiple.

## 1. Config surface & advertisement

Add an integer `scale` to the existing per-output config, mirroring `transform`:

```kdl
outputs {
    output "DP-1" scale=2 x=0 y=0     // 3840×2160 panel → 1920×1080 logical
    output "HDMI-A-1" x=1920 y=0      // scale 1 (default); sits at the logical edge (1920, not 3840)
}
```

- **`OutputCfg`** (`config.rs:393-406`): add `scale: i32` (default `1`).
- **Parser** (`config.rs:1153-1218`, the `outputs { … }` loop): parse a `scale=`
  property alongside `x=/y=/plane=/transform=`; validate `scale >= 1` (reject
  `0`/negative with a clear error, mirroring `transform_from_str` at
  `config.rs:589`). Integers only — a fractional value is a parse error.
- **Accessor**: add `configured_output_scale(name) -> Option<i32>` next to
  `configured_output_transform` / `configured_output_pos` /
  `configured_output_plane`.
- **Advertise** via the 3rd arg of
  `Output::change_current_state(mode, transform, Some(Scale::Integer(n)), pos)`
  at all three sites:
  - `winit.rs:57` (initial), and the resize handler `winit.rs:131-139`;
  - `drm/mod.rs:774` (initial);
  - `apply_output_config` (`state.rs:2201-2216`) so a **live config reload**
    re-advertises the scale.
  smithay then emits `wl_output.scale` and derives the reduced xdg-output
  logical size automatically (`OutputManagerState::new_with_xdg_output`,
  `state.rs:514`).

### Coordinate semantics

The combined screen space and output `pos` are **logical**. A scale-2 4K
(3840×2160) monitor occupies 1920×1080 logical, so the next monitor sits at
`x=1920`, not `x=3840`. This is consistent with how the plane, viewport, and
multi-output placement already work.

## 2. The logical↔physical boundary (the core mechanic)

- **`output_size()`** (`state.rs:829-844`): divide the mode/transformed size by
  scale → return true **logical** size. Everything downstream is already
  logical and keeps working unchanged: viewport visible size,
  `set_reference_size_all` (`state.rs:2262-2263`), the layout.
- **Backend physical size**: where the backend currently casts logical→physical
  directly (`drm/mod.rs:1109-1113`; winit uses `window_size()` which is already
  physical), multiply logical × scale → physical.
- **`output_elements`** (`render.rs:177`) and its siblings
  (`output_elements_for_plane` `:396`, `fullscreen_elements` `:573`,
  `override_redirect_elements` `:538`, `overview_backdrop` `:623`,
  `lock_elements` `:645`): take the scale and
  1. route **every** logical→physical coordinate through a **single helper**
     (`logical_to_physical(p, scale)`), so none of the ~10
     `Point::<i32, Physical>::from((logical…))` / `to_physical_precise_round(1.0)`
     sites (`render.rs:191,196-207,279-282,336,447,459,488,597`) is missed;
  2. pass `Scale::from(n as f64)` to every render call currently getting
     `Scale::from(1.0)` (`render.rs:252,291,357,455,505,558,605,609,632,654`;
     `winit.rs:484`; `drm/mod.rs:1389,1508-1514`). (The
     `to_physical_precise_round(1.0)` sites are counted under coordinate
     conversion above, not here.)

Centralizing the multiply in the helper + the `output_elements` signature is the
mitigation for the biggest risk here (a missed site → one misaligned element).

## 3. Compositor-drawn elements & cursor

- **Borders, tab strips, jump-to-window labels, resize/seam highlights, overview
  backdrop**: all flow through `output_elements`, so §2 scales them
  automatically — no per-element work.
- **Cursor** (`cursor.rs`): load the sprite at `XCURSOR_SIZE × scale`
  (`cursor.rs:20-31`) and scale the hotspot (`cursor.rs:13-16`,
  `MemoryRenderBuffer` buffer-scale at `cursor.rs:44-51,75-82`). DRM-only —
  winit draws no cursor (the host does). The DRM client-cursor path
  (`drm/mod.rs:1503-1542`) must position in physical space with the scaled
  hotspot.
- **Overview grid** (`overview.rs:49`): it computes its *own* preview scale in
  logical px; fed the (now logical) `output_size`, its cell math is unchanged
  and the output scale is applied by the render path. Its hit-test
  (`overview_hit`, `overview_label_pos`) stays logical, matching input.

## 4. Screencopy

Capture buffers stay at **physical (mode) size** — full-resolution screenshots,
which is the wlr-screencopy convention (`screencopy.rs:93-98` `capture_size`
already uses mode size, no scale divide). Action item: verify the region/rect
translation (`screencopy.rs:186-198`) is consistent now that logical ≠ physical
— regions arriving in logical/buffer coords must map to the physical capture
buffer. A screenshot of a scale-2 monitor comes out at 3840×2160.

## 5. Input — essentially unchanged

Pointer/touch math stays entirely logical (`input.rs:409` `pointer_moved`,
`input.rs:321` `touch_plane_focus`, `input.rs:361-395` touch gestures). Events
arrive from libinput/winit as logical `f64`; the screen→plane transform
`(local - content_offset)/zoom + pan` is logical; hit-testing
(`state.rs:2592` `surface_under`) is unchanged. No physical step is added on the
input side — this is precisely why the change is contained.

## 6. Success criteria & validation

**Success (v1):** with `scale=2` configured for an output, that output shows
crisp, correctly-sized UI — scale-aware clients render sharp at 2×; the cursor,
window borders, tab strips, jump labels, and overview are all sized for 2×;
pointer clicks land on the right target; xdg-output reports the halved logical
size; a live config reload can change scale without a restart; and a mixed
setup (one scaled output + one at scale 1) works because scale is per-output.

**Validation strategy:**

- **Nested (winit) — the shipping gate.** winit only reports the *host's* scale
  and cannot invent an integer scale independently (`winit.rs:130` currently
  drops the `scale_factor` from `WinitEvent::Resized`). So we validate by
  **forcing** `scale=2` via `OutputCfg.scale` applied through
  `change_current_state` on the winit output — the whole path (advertisement,
  render scale, cursor, overview, input landing) exercises on an ordinary
  monitor, rendering 2× into half the logical space. Test with the fr/azerty
  layout as usual.
- **DRM — code-complete, live-validation deferred.** The DRM path is implemented
  identically, but its live confirmation waits for actual HiDPI hardware (per
  `validate-via-daily-use`). **Accepted:** this spec ships as
  *"nested-validated, DRM code-complete, hardware-validation-deferred."* Iterate
  on the DRM path one change at a time via `scripts/test-drm.sh` when hardware
  is available (the standard GPU-path discipline).

## 7. Out of scope (v1)

- **Fractional scale** (`wp-fractional-scale-v1` + `viewporter`) — the natural
  follow-up; would reuse the advertisement seam but touches fractional-pixel
  math everywhere.
- **EDID auto-detect** — no heuristic default from physical size/DPI; explicit
  config only.
- **Per-window / per-app scale.**
- **Flipped transforms** — already out (pre-existing, `output-rotation` spec).
- **`atlas-layout` changes** — none; the crate staying untouched is the test
  that the logical/physical boundary is correct.

## Appendix: plumbing inventory (file:line map for the plan)

Grounded by a code sweep on 2026-07-02.

| Area | Sites | Change |
|------|-------|--------|
| Advertise scale | `winit.rs:57,131-139`; `drm/mod.rs:774`; `state.rs:2201-2216` | 3rd arg `Some(Scale::Integer(n))` |
| Logical size | `state.rs:829-844` `output_size()` | ÷ scale → logical |
| Backend physical | `drm/mod.rs:1109-1113`; winit `window_size()` | × scale → physical |
| Render scale arg | `render.rs:252,291,357,455,505,558,605,609,632,654`; `winit.rs:484`; `drm/mod.rs:1389,1508-1514` | `Scale::from(1.0)` → `Scale::from(n)` |
| Logical→physical coords | `render.rs:191,196-207,279-282,336,447,459,488,597` | route through one `logical_to_physical` helper |
| Cursor | `cursor.rs:13-16,20-31,44-51,75-82`; `drm/mod.rs:1503-1542` | sprite `size×scale`, scale hotspot |
| Overview | `overview.rs:49-76` | feed logical size; render path scales |
| Screencopy | `screencopy.rs:93-98,186-198,396-432` | keep physical buffer; verify region map |
| Config | `config.rs:393-406,589,1153-1218` | `scale: i32`, parse `scale=`, accessor |
| Input | `input.rs:321,361-395,409-490`; `state.rs:2592` | none (stays logical) |
| `atlas-layout` | — | none |
