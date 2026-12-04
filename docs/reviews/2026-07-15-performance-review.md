# Performance review — 2026-07-15 (master @ f6926b1)

Performance-focused audit run as 7 per-hot-path finders + an adversarial
verify pass tuned to **kill anything not genuinely on a hot path** (cold code,
dirty-gated work, small-`n` "O(n²)"). 17 candidates, **16 confirmed** (1 dropped;
two finders independently found the same `render.rs:277` defect, so **15 unique
items**). IDs are ordered by **impact-per-effort** (best bang-for-buck first) —
these are optimizations, not bugs, so PERF-01 is the top win, not the worst crime.

**Method note.** This is static analysis — no profiler in the loop. The
*frequencies* are code-verified (the whole point of the verify pass); the
*magnitudes* are reasoned frequency×cost estimates. Live daily-use on the
dual-monitor RTX 3080 is the real confirmation, especially for the DRM-path
items. Per project rules, treat DRM render-path changes as
iterate-on-a-TTY-one-change-at-a-time, not blind rebuild+relogin.

**Overall assessment.** Steady-state is broadly efficient: the on-demand render
architecture holds, and a truly static desktop (no animation, no chatty client)
does little work. Wasted work is concentrated in **two common transient
regimes**, not the idle baseline:

1. **The animation path bypasses the `fa8ba69` per-output localization** — while
   any pan/zoom/window animation runs, `render_surface` re-renders *every*
   output every frame instead of just the animating one (PERF-01).
2. **`sync_layout` is secretly a per-motion-event path** — interactive resize
   drives `sync_layout` on every pointer motion, so its "per-action" full-layout
   rebuilds and whole-Space clones run at mouse-report-rate frequency
   (PERF-05..08).

## Status board

| ID | Sev | Area | Item | Status |
|----|-----|------|------|--------|
| PERF-01 | 🟡 med | scheduling | Any animation re-renders **every** output every frame, not just the animating one | ✅ fixed 2026-07-15 (validated by daily-use time-box 2026-12-04) |
| PERF-02 | 🟡 low | render/frame | O(on-screen × total-windows) window→id lookup in the size/open-anim render path | ✅ fixed 2026-07-15 |
| PERF-03 | 🟡 med | render/frame | Divergent-output decoration + window clones recomputed every frame (no cache) | ✅ fixed 2026-07-16 (validated by daily-use time-box 2026-12-04) |
| PERF-04 | 🟡 low | render/frame | Linear `window_for()` scans in per-frame animation helpers | ✅ fixed 2026-07-16 |
| PERF-05 | 🟡 low | sync_layout | Float z-order pass re-walks the whole layout instead of reusing placements | ✅ fixed 2026-07-15 |
| PERF-06 | 🟡 low | sync_layout | `reconfigure_x11_positions` recomputes full placements once per X11 window (O(x·n)) | ✅ fixed 2026-07-15 |
| PERF-07 | 🟡 low | layout-core | `rect_of` does a full-layout rebuild for a single-window lookup | ✅ fixed 2026-07-15 (SMELL-A) |
| PERF-08 | 🟡 low | sync_layout | `update_focus` clones every window in the Space into a temp Vec each call | ✅ fixed 2026-07-16 |
| PERF-09 | 🟡 low | layout-core | `union_of` rebuilds the whole placement list once per window (seam highlight) | ✅ fixed 2026-07-15 (SMELL-A) |
| PERF-10 | 🟡 low | layout-core | `subtree_extent` rebuilds placements + O(N·k) membership scan | ✅ fixed 2026-07-15 (SMELL-A) |
| PERF-11 | 🟡 low | input/event | Output-union geometry (mutex-locking) recomputed on every motion event | ✅ fixed 2026-07-16 |
| PERF-12 | 🟡 low | input/event | `under` surface cloned 2–3× per motion event | ✅ fixed 2026-07-16 |
| PERF-13 | 🟡 low | input/event | Keyboard-focus lookup + surface clone every motion even though constraints are rare | ✅ fixed 2026-07-16 |
| PERF-14 | 🟡 low | render/frame | Two full `flush_clients()` passes per frame per output | ✅ fixed 2026-07-15 |
| PERF-15 | 🟡 low | scheduling | `PaceRepaint` inserts a fresh calloop Timer source (boxed closure) every empty frame | ⏸ deferred (delicate; see note) |

**Suggested tackle order:** PERF-01 (highest impact; extends the `fa8ba69` fix)
→ PERF-02 + PERF-04 (both dissolve once **root-cause B** is fixed) → PERF-05..10
(mostly dissolve once **root-cause A** is fixed) → PERF-03 (needs a per-plane
decoration cache) → PERF-11..15 (small per-event / per-frame wins).

## Root causes (two smells underlie most of the list)

> **SMELL-A — "full-layout rebuild for a single lookup" (no per-sync placement
> cache).** ✅ **Implemented 2026-07-15** — added `Layout::placement_map()` +
> `union_rect()` (one walk) and converted the multi-lookup hot callers; closes
> PERF-07/09/10. Spec/plan: `docs/superpowers/{specs,plans}/2026-07-15-smell-a-*`.
> `rect_of`, `union_of`, `subtree_extent`, and
> `reconfigure_x11_positions` each recompute the *entire* placement list
> (`Layout::placements()` → `layout_geometry()`, a full tree walk + 2 Vec allocs)
> to answer a one-window/one-seam question — several inside per-id loops or
> per-frame during a resize drag. Underlies PERF-05, PERF-06, PERF-07, PERF-09,
> PERF-10. Fix once: compute placements once per `sync_layout` / per frame and
> hand consumers a borrow or a `HashMap<WindowId, Rect>`.

> **SMELL-B — `self.windows` is a `Vec`, looked up by id via linear scan.**
> `window_for(id)` / `id_for_surface` / `space.elements().find(…)` are O(n) scans
> over the session-wide window list, called in per-frame animation helpers and
> the element builder. Underlies PERF-02, PERF-04. Fix once: keep a
> `HashMap<WindowId, Window>` index alongside (or replacing) the Vec so lookups
> are O(1). **Tracked as its own design-smell issue**, not just patched per-site.

## Cross-cutting themes
1. **Full-layout rebuild for a single lookup** (SMELL-A) — PERF-05/06/07/09/10.
2. **Work for ALL outputs when one changed** — the animation amplification
   (PERF-01), same class as the earlier all-outputs-amplification bug.
3. **`sync_layout` is secretly per-motion-event** — resize drags make its
   "per-action" costs run at motion frequency — PERF-05/06/08.
4. **Linear `Vec` scans where a `HashMap<WindowId,_>` is O(1)** (SMELL-B) —
   PERF-02/04.
5. **Per-motion-event allocation/locking** — PERF-11/12/13.

---

# 🟡 Medium

## PERF-01 — Any animation re-renders every output every frame

- **Loc:** `atlaswm/src/backend/drm/mod.rs:1901` (and `:1787`, `:1394`).
- **Hot path:** `render_surface`, per-frame (~60 Hz) for the whole duration of
  any pan/zoom/window animation.
- **Waste:** `is_animating(now)` (`state.rs:1251`) is **global** — true if *any*
  output's viewport or *any* window anim is live — and it is used output-blind in
  two places: (1) `state.schedule_render()` at `:1901` arms *all* crtcs on *all*
  devices, not just the animating output's; (2) the global `animating` flag is
  OR'd into `on_present(presented, client_committed || animating)` at `:1787`, so
  a static output that just rendered an empty frame is pushed into
  `PaceRepaint` and arms a refresh-interval timer. A viewport pan on monitor A
  thus drives monitor B (static, different plane) through a full element build +
  GL `render_frame` every frame — partially defeating the `fa8ba69` per-output
  `committed_since_render` fix, which localises *commit*-driven scheduling but is
  bypassed by the animation path.
- **Impact:** animations fire on essentially every navigation action; each lasts
  ~200–300 ms at 60 Hz ≈ 12–18 wasted full renders on each non-animating output,
  plus a per-frame paced-timer insert. On the 2-monitor setup this roughly
  **doubles render load during every animation**.
- **Fix:** target the re-schedule — arm only actually-animating outputs
  (`schedule_render_for_outputs`; viewport anims are already per-output via
  `is_view_animating(now)`, window anims resolve to their home plane→outputs the
  same way `schedule_commit_render` does). Pass a *per-output* `animating` into
  `on_present` at `:1787` so a static output goes `Idle`, not `PaceRepaint`.
- **Confidence:** high (verified against callers + the `render_state` machine).
- **✅ Fixed 2026-07-15 (6295aae):** added `output_is_animating(idx, now)` and
  `animating_output_ids(now)` (viewport glide OR a window anim on the output's
  `attached` plane via `window_plane`), mirroring `schedule_commit_render`'s
  attribution + all-outputs fallback in complex view modes. `render_surface`
  feeds the per-output flag into `on_present` and schedules the continuation via
  `schedule_render_for_outputs`. winit (single output) unchanged. 417 tests
  green, clippy clean. **Pending live dual-monitor DRM check:** animations still
  play fully on their own monitor; a pan on A no longer re-renders a static B.

## PERF-03 — Divergent-output decoration recomputed every frame (no cache)

- **Loc:** `atlaswm/src/backend/drm/mod.rs:1287`.
- **Hot path:** `render_surface` → divergent-plane branch, per-frame (~60 Hz) on
  any non-active output whose attached plane ≠ `state.active`.
- **Waste:** every frame calls `state::decorate(layout, …)` — two full layout-tree
  walks (`placements()` + `tab_strips()`), a fresh `strips` Vec, a
  `SolidColorBuffer` per tab strip and per border edge (4/tiled window), then a
  second Vec cloning every window on the plane. None of it changes between frames
  unless that plane's layout mutates. The *active* output caches this in
  `state.tab_strips` (built once in `sync_layout`); the divergent path has no
  equivalent. The fresh-every-frame buffer `Id`s also defeat smithay's damage
  tracker → per-frame over-damage of the borders.
- **Impact:** the second monitor routinely shows a different plane; any client on
  it that drives frames (video, cursor blink, GTK anim) pays this every frame.
  Scales with windows on the divergent plane.
- **Fix:** cache the divergent plane's decoration keyed by `PlaneId`, computed in
  `sync_layout` on layout change; borrow windows from `state.windows` instead of
  cloning.
- **Confidence:** high.

---

# 🟡 Low — render / frame

## PERF-02 — O(on-screen × total-windows) window→id lookup in the anim render path

- **Loc:** `atlaswm/src/render.rs:277` *(independently found by two finders)*.
- **Hot path:** `output_elements` size/open-animation branch, per-frame while ≥1
  window is size- or open-animating.
- **Waste:** for each on-screen window, `windows.iter().find(|(_, w)| w ==
  window)` linearly scans the **session-wide** `self.windows` (all planes) to
  resolve its `WindowId` — O(on_screen × total_windows) per frame. Total can be
  dozens–hundreds while on_screen ≈ 10. Animation-scoped (the no-anim path uses
  the flat batch and avoids it). **Instance of SMELL-B.**
- **Fix:** build `HashMap<&Window, WindowId>` once before the loop (or O(1) via
  the SMELL-B index), turning each frame into O(total) build + O(on_screen)
  lookups.
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (2f84ed8):** one-shot `HashMap<&Window, WindowId>` before
  the loop; O(1) lookup. Scoped `#[allow(clippy::mutable_key_type)]` (Window
  hashes on its immutable id). Superseded by SMELL-B if that index lands. 417
  tests green.

## PERF-04 — Linear `window_for()` scans in per-frame animation helpers

- **Loc:** `atlaswm/src/state.rs:1333` (`apply_window_anims`) and `:1293`
  (`window_size_scales`).
- **Hot path:** both called once per frame in the render path while position/size
  animations are in flight.
- **Waste:** `window_for(id)` (`state.rs:2760`) is an O(total_windows) linear
  scan of `self.windows`; called per animating window → O(animating × total).
  `apply_window_anims` also collects a fresh `Vec<(Window, Point)>` (cloning each
  animating Window) every frame. Steady state is a genuine no-op (empty maps).
  **Instance of SMELL-B.**
- **Fix:** the SMELL-B `HashMap<WindowId, Window>` index makes these O(1);
  localised alternative is to pass an id→Window map built once per frame.
- **Confidence:** high.

## PERF-14 — Two full `flush_clients()` passes per frame per output

- **Loc:** `atlaswm/src/backend/drm/mod.rs:1834` (after screencopy) and `:1893`
  (end-of-frame).
- **Hot path:** `render_surface`, per-frame per output.
- **Waste:** each `flush_clients()` iterates every connected client and flushes
  its socket. The first flush only pushes screencopy `ready` events (not
  latency-critical) that the end-of-frame flush would deliver a few hundred µs
  later anyway.
- **Fix:** drop the `:1834` flush and rely on `:1893`; or gate it on
  `!state.screencopy_pending.is_empty()` so the common no-capture frame flushes
  once.
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (aab6f2e):** gated the post-screencopy flush on a
  pending-capture flag; screencopy latency unchanged, redundant flush skipped
  on no-capture frames.

---

# 🟡 Low — scheduling

## PERF-15 — `PaceRepaint` inserts a fresh calloop Timer source every empty frame

- **Loc:** `atlaswm/src/backend/drm/mod.rs:1912`.
- **Hot path:** `render_surface` tail, `PaceRepaint` branch — per-frame at refresh
  rate whenever a callback-driven client (Firefox/WebRender/swaylock) or an
  animation produces empty frames.
- **Waste:** each empty-but-driven frame allocates + registers a brand-new
  one-shot `Timer` source (heap-boxed closure capturing node+crtc, a TimerWheel
  insert) that fires once and drops itself. This is exactly the "static desktop
  still wakes ~124/s" scenario — one `insert_source` + one Box alloc + one wheel
  insert/remove **per frame per driven output, forever**.
- **Fix:** keep one persistent per-crtc pacing Timer (token in `SurfaceData`),
  re-armed via `TimeoutAction::ToDuration(frame_duration)` while `PaceRepaint`
  holds and disarmed when the client stops committing, reusing a single source.
- **Confidence:** high. *(Directly relevant to the unverified idle-wakeup-drop
  concern — [[render-scheduling-idle-test-pending]].)*
- **⏸ Deferred 2026-07-16:** the persistent-timer restructure is *feasible*
  (the pace→vblank handoff can mirror the one-shot model's guarantees: re-arm
  while the surface stays `Queued`-via-pace, drop when it reaches
  `WaitingForVblank`/`Idle`), but it rewires the carefully-tuned #22/#23 render
  pacing state machine, adds flip-in-flight race surface, and can only be
  validated with a live callback-driven client (Firefox/swaylock) on the DRM
  session. Low reward (one `Box` alloc + timer-wheel insert/remove per driven
  empty frame). Held pending an explicit go-ahead rather than risking a pacing
  regression right before daily use.

---

# 🟡 Low — sync_layout (secretly per-motion-event during resize)

## PERF-05 — Float z-order pass re-walks the whole layout

- **Loc:** `atlaswm/src/state.rs:3002`.
- **Hot path:** `sync_layout` float-raise loop — per-action, and per pointer-motion
  during an interactive resize drag (`drag_resize` → `sync_layout` every motion).
- **Waste:** `for (id, _) in self.active_layout().placements()` re-runs the full
  `layout_geometry()` tree walk + 2 Vec allocs, but the identical `placements`
  Vec is already in scope (captured at `:2861` via `decorate`) and unmutated
  since. Plus `is_floating(id)` (O(floats)) per placement. **Instance of SMELL-A.**
- **Fix:** iterate the already-captured `placements` slice instead of recomputing.
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (e92b157):** loop over the in-scope `&placements` (only
  ids needed; layout unmutated since `decorate`). Drops the second walk + allocs.

## PERF-06 — `reconfigure_x11_positions` recomputes full placements per X11 window (O(x·n))

- **Loc:** `atlaswm/src/state.rs:2396`.
- **Hot path:** called at the tail of every `sync_layout` (`:3102`) — per-action,
  per-motion during a resize drag.
- **Waste:** loops once per mapped X11 window and calls
  `active_layout().placements()` *inside* the loop (full O(n) walk + 2 Vec
  allocs), then `.find()`s the one id — O(x·n) + O(x) allocs per sync. Also clones
  every X11 Window into a temp Vec up front. **Instance of SMELL-A.**
- **Fix:** compute placements once before the loop (index into a
  `HashMap<WindowId, Rect>` for large planes) → O(n + x).
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (e92b157):** hoisted the active plane's placements into a
  `HashMap<WindowId, Rect>` before the loop; non-active-plane fallback kept.

## PERF-08 — `update_focus` clones every window in the Space each call

- **Loc:** `atlaswm/src/state.rs:3562`.
- **Hot path:** once per `sync_layout` (`:3079`) — per-action, per-motion during
  resize.
- **Waste:** `self.space.elements().cloned().collect::<Vec<Window>>()` — an O(n)
  alloc + n Arc-bumps every sync, only to iterate and `set_activated`. The clone
  exists to dodge a borrow conflict with the later `raise_element`.
- **Fix:** split the read pass (find focused id) from the mutation pass so the
  space isn't borrowed across the raise, or collect only the single window to
  raise. Avoids the full-set clone.
- **Confidence:** high.

---

# 🟡 Low — layout-core (SMELL-A cluster)

## PERF-07 — `rect_of` does a full-layout rebuild for a single-window lookup

- **Loc:** `atlas-layout/src/layout.rs:616`.
- **Hot path:** the shared primitive behind `union_of` (per-frame during
  drag/hover), `active_highlight_strips` (per-frame while the resize submap is
  active), `entry_leaf_for` (`layout.rs:851`, per-leaf in `focus_dir`), and the
  overview badge loops (`drm/mod.rs:1340/1350`).
- **Waste:** `rect_of(id) = self.placements().into_iter().find(…)` — rebuilds the
  whole tree geometry + allocs a Vec every call; callers needing k windows call it
  in a loop → O(k·N) with O(k) allocs. **Root of SMELL-A.**
- **Fix:** add a batch primitive (return `HashMap<WindowId, Rect>` or look up an
  id set from one walk); callers build placements once and index. Keep `rect_of`
  for genuine one-offs.
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (SMELL-A):** added `Layout::placement_map()` +
  `union_rect()`; converted `active_highlight_strips` (9adb309), `seam_segment`
  Cell/Split branches + `entry_leaf_for` (19ab5ed). One-off `rect_of` callers
  kept as-is.

## PERF-09 — `union_of` rebuilds the whole placement list once per window

- **Loc:** `atlas-layout/src/resize.rs:409`.
- **Hot path:** `active_seam_strips` (`state.rs:1110`) → `seam_lines` →
  `seam_segment` → `union_of`, in the per-frame output_elements builder while a
  `Mod+RightClick` resize drag is live (per motion → per frame) and on Mod-held
  hover.
- **Waste:** `union_of(ids)` calls `rect_of` per id, each a full rebuild; a
  column of k windows does k full rebuilds, ×2 for the x and y seam.
  **Instance of SMELL-A.**
- **Fix:** compute `placements()` once, fold the union out of that single Vec
  (match against a `HashSet<WindowId>`), or add a Layout union-rect helper.
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (SMELL-A):** `union_of` replaced by `Layout::union_rect`
  (one walk) and deleted (240c7cb).

## PERF-10 — `subtree_extent` rebuilds placements + O(N·k) membership scan

- **Loc:** `atlas-layout/src/resize.rs:523`.
- **Hot path:** `seam_grab` → `split_seam` → `subtree_extent`; `seam_grab` runs
  per-frame on the Mod-held hover preview (`state.rs:1147`) and at drag button-down.
- **Waste:** calls `placements()` (full rebuild + alloc) then filters it with
  `ids.contains(w)` where `ids` is a Vec → O(N·k). **Instance of SMELL-A.**
- **Fix:** fold the extent from a single shared `placements()` pass; use a
  `HashSet<WindowId>` for membership.
- **Confidence:** high.
- **✅ Fixed 2026-07-15 (SMELL-A):** `subtree_extent` now returns the
  `union_rect` axis size — one walk, no `Vec::contains` scan (379daca).

---

# 🟡 Low — input / per-event (gaming-mouse report rate)

## PERF-11 — Output-union geometry (mutex-locking) recomputed every motion event

- **Loc:** `atlaswm/src/input.rs:756`.
- **Hot path:** `InputEvent::PointerMotion` → `global_bounds()` then `pointer_moved`
  → `output_at_global()`; per relative motion event (hundreds–~1000 Hz on a
  gaming mouse).
- **Waste:** `global_bounds()` loops every output calling `output_size` →
  `current_mode()`/`current_transform()`/`current_scale()`, each locking the
  Output's `Arc<Mutex<_>>`; then `pointer_moved` re-derives the same rects. A
  dozen-plus uncontended mutex locks per event for geometry that changes only on
  hotplug/mode/transform/scale.
- **Fix:** cache the combined `global_bounds` (and/or per-output rects) on
  `AtlasState`, invalidated on output add/remove/mode/transform/scale change; at
  minimum compute the union once per event and reuse it.
- **Confidence:** high.

## PERF-12 — `under` surface cloned 2–3× per motion event

- **Loc:** `atlaswm/src/input.rs:530` (also `:525`, `:587`).
- **Hot path:** `pointer_moved`; per motion event.
- **Waste:** `under` is cloned at `:525` (stash), `:530` (destructure), and `:587`
  (`pointer.motion`). The `:530` clone exists only to destructure into
  `surface`/`surf_origin`, but `surf_origin` is `Copy` and the block only needs
  `&surface` — an owned WlSurface clone (atomic bump) per motion for a borrow.
- **Fix:** `if let Some((surface, surf_origin)) = under.as_ref()` at `:530`. The
  `:525`/`:587` clones genuinely need ownership; consider moving `under` into
  `pointer.motion` last and stashing once.
- **Confidence:** high.

## PERF-13 — Keyboard-focus lookup + surface clone every motion even though constraints are rare

- **Loc:** `atlaswm/src/input.rs:531`.
- **Hot path:** `pointer_moved` constraint lazy-activation block; per motion event
  whenever a surface is under the pointer (the common case).
- **Waste:** every motion does `get_keyboard().unwrap()`, `current_focus()`,
  `.wl_surface().into_owned()` (full WlSurface clone) + equality — purely to
  decide whether to lazily activate a pointer constraint, which almost never
  exists. Also re-fetches `get_pointer().unwrap()` at `:540` though `pointer` is
  already in scope.
- **Fix:** gate the block on a cheap "any pointer constraint exists" counter
  (inc/dec in the pointer-constraints handler), skipping it when zero; or enter
  `with_pointer_constraint(&surface, &pointer, …)` first and only do the
  keyboard-focus comparison when a constraint is present. Reuse the outer
  `pointer` binding.
- **Confidence:** high.
