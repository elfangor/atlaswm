# M5 — DRM backend + multi-output (the real session): design

**Date:** 2026-06-13 · **Status:** proposed (user-approved scope, model, and
decisions). The end-goal milestone: atlaswm as the user's **real
login-screen Wayland session** — a standalone compositor driving the GPU
directly via DRM/KMS, with **multiple monitors as viewports into the
infinite plane**.

This is a **large, multi-subsystem milestone**, specified as one document
(user's choice) but built in **phases** that are each independently
reviewable, and — for phase 0 — independently shippable and verifiable in the
existing nested winit backend. Phases: **0** extract the viewport off the
plane, **1** backend abstraction, **2** DRM plumbing, **3** multi-output +
shared-plane attachment, **4** session/`.desktop`.

**Hardware (confirmed 2026-06-13):** RTX 3080 (GA102, Ampere) on the
**`nvidia-open`** kernel modules, **driver 595.71.05**, driving **2
monitors** under Hyprland today. The KMS → GBM → EGL/GLES → **explicit-sync**
path is proven on this exact card, so this is a normal Smithay
`backend_drm` port (modeled on anvil's udev backend), not an NVIDIA bring-up
gamble.

## 0. Decisions (locked with the user, 2026-06-13)

- **Model:** each output shows **one plane**; **any number of outputs can show
  the SAME plane** — two monitors are two viewports into one shared canvas
  (monitor A at the left of plane P, monitor B at the right, each its own
  pan/zoom). Not mirroring/clone (those would share a view; here the views are
  independent).
- **Viewport is output-owned:** pan + zoom + scroll-to-focus live on the
  **output**, not the plane. (Resolves the M4a OPEN flag #1.) Because one plane
  can be shown by several outputs at different pan/zoom, the viewport **cannot**
  live on the plane — hence phase 0 extracts it.
- **Focus is plane-owned:** the focus indexes a window in a plane's tree (which
  travels with the plane). The **active output's attached plane's focus = the
  global keyboard focus**. (Confirmed: pan/zoom output-owned, focus plane-owned
  — the only coherent split when planes are shared.)
- **No attach collision:** attaching a plane another output already shows just
  adds a second viewport — nothing swaps or moves.
- **Winit stays** as the nested-dev backend; DRM is the new session path. The
  multi-output model degenerates cleanly to **N=1** for winit, so phases 0–1
  and the pure model are exercised nested before DRM exists.
- **Smithay-standard plumbing:** `LibSeatSession` (logind/seatd), libinput +
  udev input, `DrmCompositor` per output, GBM/EGL/`GlesRenderer`,
  explicit-sync, vblank-driven redraw. Single GPU (no multi-renderer).

## 1. The model

The M4a **plane pool** is unchanged: a `Vec<Plane>` of window canvases, plus
`window_plane`/tags/etc. New on top:

- **`OutputState`** per monitor: the Smithay `Output`, its backend surface
  (a `DrmCompositor` on DRM, the winit surface nested), a **`Viewport`**
  (pan/zoom/size — phase 0), and **`attached: PlaneId`** (which plane it
  shows).
- **`active_output: usize`** (index into the outputs) — the output with
  keyboard focus. Global keyboard focus = `outputs[active].attached`'s plane's
  `focus`.
- **Attachment is a function output → plane**, NOT injective: several outputs
  may map to the same `PlaneId`. A plane shown by zero outputs is "off-screen"
  but retains its windows (as M4a planes already do).

Rendering an output: take its attached plane's **placements** (plane
coordinates, viewport-independent), apply that output's `Viewport`
(pan/zoom) as the render transform. Same plane on two outputs → same
placements, two transforms.

## 2. Phase 0 — extract the viewport off the plane (atlas-layout refactor)

The foundational, highest-blast-radius phase. Today `Layout` bakes the
viewport in: it owns `viewport`, `viewport_size`, `zoom`, `at_fit`, and most
mutators call `scroll_to_focus()` internally. One plane can't hold the N
viewports the shared-plane model needs, so the viewport moves out.

**New pure type in `atlas-layout` — `Viewport`:**

```rust
pub struct Viewport {
    pan: Point,        // plane coords of the view top-left
    zoom: f32,         // 1.0 = 100%
    at_fit: bool,      // on the fit rung
    size: Size,        // output pixel size (the visible extent at zoom 1)
}
impl Viewport {
    pub fn visible_size(&self) -> Size;      // size / zoom
    pub fn viewport_center(&self) -> Point;  // pan + visible/2
    pub fn pan(&mut self, dx: i32, dy: i32);
    pub fn center_on(&mut self, p: Point);
    pub fn zoom_set/zoom_ladder/zoom_fit(...);   // the M3e ladder, moved here
    pub fn at_fit(&self) -> bool;
    /// Adjust `pan` to bring `target` (a plane-coord rect) into view — the
    /// old `scroll_to_focus`, now pure on (viewport, target).
    pub fn scroll_to(&mut self, target: Rect);
}
```

**`Layout` is reduced to content + focus:** keeps `rows`, `focus`,
`next_id`, `floating`; **drops** `viewport`/`viewport_size`/`zoom`/`at_fit`.
Its mutators (`insert_window`, `focus_dir`, `move_window_dir`,
`cycle_column_width`, `toggle_floating`, `toggle_tabbed`, `insert_float`, …)
**stop calling `scroll_to_focus`** — they only change geometry/focus. The
zoom-fit math that needed the content bbox (`zoom_fit`) takes the bbox as a
parameter or stays a `Layout`-computed input to `Viewport::zoom_fit`.

**Scroll-to-focus becomes an explicit shell step:** after any focus-changing
op on a plane, the shell calls
`viewport.scroll_to(plane.rect_of(plane.focus()))` (a thin `AtlasState`
helper). **In phase 0** there is a single shell-held `Viewport` (the one
winit output's) on `AtlasState`; **phase 1 generalizes it to one `Viewport`
per `OutputState`**, and scroll then runs on the **active output** only — a
non-active output showing the same plane keeps its own view (a focused window
may sit off its view; fine, it's looking elsewhere on the shared canvas).

**Pointer transform** (today: screen → unzoom → +viewport → plane coord)
moves to operate on the output's `Viewport` + the output's origin in the
global layout.

**Blast radius (all rewired in this phase):** `input.rs` (pan/zoom/focus
verbs → active output's `Viewport` + explicit scroll), `winit.rs` (render
reads the output's `Viewport`; the single winit output becomes one
`OutputState`), `state.rs` (`sync_layout`, viewport accessors), the M3e zoom
verbs, the M4d **overview** (already renders each plane at a computed scale
independent of the plane's stored viewport — compatible, but its
`viewport()` reads change to the active output's `Viewport`), and the
anchors `center_on`/`viewport_center` (move to `Viewport`). In phase 0 the
single winit output keeps using one shell-held `Viewport`; phase 1 moves it
into `OutputState`.

**Regression gate:** phase 0 is verifiable **nested in winit** (single
output) — the whole existing manual checklist (tile, pan, zoom, overview,
anchors, gather/summon) must behave identically. This is the phase's
acceptance; it ships before any DRM code.

## 3. Phase 1 — backend abstraction + N outputs

- `state.rs`'s `backend: Option<WinitGraphicsBackend<GlesRenderer>>` and
  single `output: Option<Output>` are replaced by a **`Backend` enum**
  `{ Winit(WinitData), Drm(UdevData) }` (anvil's split) and
  **`outputs: Vec<OutputState>`**. Backend-specific data (the winit graphics
  backend, or the udev/drm/session/allocator handles) lives in the enum's
  variant; the shared compositor state stays backend-agnostic.
- Startup selects the backend: a real session/TTY (no `WAYLAND_DISPLAY`/
  `DISPLAY`, or an explicit `--session`/`--tty` flag) → DRM; else → winit.
- `winit.rs` is refactored to populate ONE `OutputState` and drive its
  redraw through the same per-output render path the DRM backend will use, so
  the render code is shared (the backend differs only in surface
  allocation/presentation).

## 4. Phase 2 — DRM plumbing (Smithay-standard, anvil-modeled)

A new `atlaswm/src/drm/` (or `udev.rs`) module, the `UdevData` backend:

- **Session:** `LibSeatSession` — opens DRM/input devices without root
  (logind or seatd; libseat bridges both), and provides **VT switching**
  (active/pause on session change; release/reacquire devices).
- **Device discovery:** `udev` enumerates DRM devices + a hotplug monitor;
  the primary GPU's render node drives the `GbmAllocator` + `EglDisplay` +
  `GlesRenderer`.
- **Per connector → output:** on each connected connector, pick the preferred
  mode, create a Smithay `Output`, and a **`DrmCompositor`** (manages the
  DRM framebuffers/planes + atomic commits, incl. cursor plane). Wire
  `DrmDevice`/`DrmSurface` events.
- **Render loop:** **vblank-driven** — `DrmCompositor::render_frame` →
  `queue_frame`; the `VBlank` event schedules the next. Damage tracking via
  the compositor's element diffing. **Explicit-sync** (`drm-syncobj` /
  Smithay's sync points) on for the nvidia-open path.
- **Input:** `LibinputInputBackend` (udev seat) feeds the SAME `InputEvent`
  handling `input.rs` already has (Smithay's input is backend-agnostic);
  reuse the configured xkb keymap + repeat. Pointer/relative-pointer wired for
  later gaming protocols.
- **Hotplug:** connector add/remove events → create/destroy the
  `OutputState` (§5 hotplug rules).

NVIDIA notes baked in: GBM + explicit-sync + `nvidia-drm.modeset=1` (already
true — Hyprland runs); `DrmCompositor` (atomic) is the supported Ampere path.

## 5. Phase 3 — multi-output + shared-plane attachment

- **`OutputState { output, surface, viewport, attached: PlaneId, global_pos:
  Point }`** (`global_pos` = the output's origin in the global pointer-space
  layout). `active_output: usize`.
- **Attach** = set `outputs[i].attached = plane`; push the output's
  `viewport.size` (= its mode size) so its `visible_size` is right. No
  view reset — the output keeps its pan/zoom (output-owned). A plane may be
  the `attached` of several outputs simultaneously.
- **Active output** = `active_output`; verbs target it (below). Global
  keyboard focus follows: `set_keyboard_focus(outputs[active].plane.focus())`.
- **Hotplug add:** a new output attaches the **lowest-numbered plane not
  currently attached to any output** (or a fresh `create_plane()` if all are
  shown); its `viewport` starts at the new plane's content origin, zoom 1.
- **Hotplug remove:** drop the `OutputState`; its plane stays in the pool
  (windows intact, now off-screen unless another output shows it). If it was
  the active output, `active_output` moves to a surviving neighbor.
- **Verbs:**
  - `focus-output-next`/`-prev`/`focus-output:<dir>` — change `active_output`
    (and thus keyboard focus). New.
  - `plane-switch:N` / `plane-next` / `plane-prev` — now set the **active
    output's** `attached` plane (autocreate as M4a). Pointing two outputs at
    the same plane is just two `plane-switch` to the same N. No swap.
  - `window-to-plane-*` (M4a) — move the focused window to another plane,
    unchanged.
  - All existing pan/zoom/focus/spawn/resize/gather/summon/overview/anchor
    verbs retarget from the global `active_layout()` to **the active output's
    attached plane + the active output's `Viewport`** (the broad-but-mechanical
    rewire seeded in phase 0).
- **Input routing:** the pointer lives in a **global space** of outputs laid
  out by `global_pos` (auto side-by-side by connector order in v1). A motion
  event resolves to the output under the pointer → that output's attached
  plane via its `Viewport` (per-output version of today's single transform).
  Keyboard always goes to the active output's plane's focus.
- **Rendering:** each `OutputState` renders its attached plane's placements
  through its own `Viewport` — the **overview/M4d precedent** (render directly
  from a plane's layout, not via one shared `Space`). The `Space` (which
  assumes one mapped output) is retired from the render path in favor of
  per-output direct rendering; window `send_frame` runs per output (a window
  on two outputs gets callbacks from both — standard Smithay multi-output
  surface handling).

## 6. Phase 4 — session integration

- A `wayland-sessions/atlaswm.desktop` file + a launch wrapper script (sets up
  the environment, runs `atlaswm --session`), so atlaswm appears in the
  greeter's session list and runs as a primary login session.
- Documented as a NixOS snippet (the flake can expose the session file); the
  greeter (e.g. the user's display manager) lists it. Differs from a TTY
  launch only by this file + the launcher.

## 7. IPC

- **`query outputs`** → `[{name, x, y, w, h, refresh, active, plane}]` — `name`
  the connector (e.g. `DP-1`), `x,y,w,h` the global rect, `active` the active
  output flag, `plane` the attached `PlaneId` ordinal.
- Snapshot's `active_plane` becomes the **active output's** attached plane.
- Events: `output` `{change: "connected"|"disconnected"|"attached", name,
  plane?}`; `focus-output` is covered by the existing `focus`/snapshot.
- `query planes` may gain `outputs: [ordinals]` (which outputs show each
  plane) — or the `outputs` query covers it; keep planes as-is + add outputs.

## 8. Testing

- **Pure, unit-tested:** the `Viewport` type + scroll/zoom/center math
  (atlas-layout — the phase-0 extraction is heavily testable: scroll_to, the
  zoom ladder, pointer-transform math); and a pure **`outputs.rs`** model
  helper (attach, active-output movement, hotplug add/remove plane selection,
  view-vs-plane bookkeeping) — mirroring how every milestone isolates pure
  logic. Existing layout tests shrink (lose the viewport-coupled ones) but the
  geometry tests stay green.
- **Manual — the real gate, on the user's hardware:**
  - **Phase 0 (nested winit):** the full existing checklist behaves
    identically — tile/pan/zoom/overview/anchors/gather/summon. *This is
    phase 0's shippable acceptance.*
  - **Phases 2–4 (DRM, real session):** boot a TTY → `atlaswm --session`,
    **both monitors light up** at their preferred modes; windows tile; spawn a
    terminal; `focus-output` moves between monitors; `plane-switch:N` on the
    active monitor changes its plane; **point both monitors at the same plane
    and pan each independently** (the shared-canvas demo); VT-switch to a TTY
    and back (libseat); hotplug a monitor (unplug/replug); finally **pick
    atlaswm from the greeter** and run a real session. `atlasctl query
    outputs | jq` reflects the layout.

Because the DRM/KMS/session/render can't be unit-tested, the plan isolates
each phase and leans on the nested regression gate (phase 0) + incremental
manual smoke tests as each DRM piece lands (single output first, then
multi-output, then hotplug/VT, then the session file).

## 9. Out of scope (later / other milestones)

- **Mirroring/clone** (identical pixels on two outputs — distinct from the
  shared-plane-different-views this milestone ships).
- **Per-output configuration** — modes/refresh, scale (HiDPI/fractional),
  rotation/transform, explicit arrangement/position. v1 auto-detects the
  preferred mode and lays outputs side-by-side by connector order;
  a config `outputs { … }` section is a follow-up.
- **HDR, VRR/adaptive-sync, tearing-control, direct scanout** tuning (gaming
  perf — its own roadmap item).
- **Multi-GPU** / reverse-PRIME (single 3080 here).
- **Screen capture** (wlr-screencopy / portal — its own roadmap item).
- **XWayland** (its own roadmap item; required for Steam).
- **Touch/gesture** input on DRM (the core-spec §5 touch vocabulary — later).
- **Output power management / DPMS, idle-inhibit** (later).
